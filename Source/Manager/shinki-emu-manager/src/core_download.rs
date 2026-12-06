//! Online core downloads. Each job streams a catalog package into
//! `cores/.pending/.download-*`, checks its length and SHA-256 against the
//! catalog entry and stages it through the runtime installer. At most
//! [`MAX_PARALLEL`] transfers run at once; later jobs wait in the queue.
//!
//! Cancelling drops the job's future: the temporary download file is removed
//! with it and nothing reaches `.pending/<stem>/`. Staging cannot be
//! cancelled once it has begun.

use std::{
    collections::BTreeMap,
    future::Future,
    io::Write,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use futures_util::{Stream, StreamExt};
use parking_lot::Mutex;
use sha2::{Digest, Sha256};
use shinki_emu_manager::HostWake;
use shinki_emu_metadata::{
    MAX_CORE_PACKAGE_BYTES, OFFICIAL_CORE_REPOSITORY, RuntimeRelease, canonical_core_source,
    is_https_asset, same_https_origin,
};

use crate::core_package::{self, ExpectedReleaseV2, InstallIntent, InstallSource};

#[cfg(target_os = "android")]
mod android;

pub(crate) const MAX_PARALLEL: usize = 2;
/// Progress wakes the UI at most this often per job.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);
/// Transfer rate is averaged over windows of at least this length.
const SPEED_WINDOW: Duration = Duration::from_millis(500);

const CORE_ASSET_CDN_HOSTS: [&str; 2] = [
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
const MAX_OFFICIAL_REDIRECTS: usize = 10;
const MAX_THIRD_PARTY_REDIRECTS: usize = 5;
const INVALID_URL: &str = "SHINKI_EMU_CORE_DOWNLOAD_URL";
const REDIRECT: &str = "SHINKI_EMU_CORE_DOWNLOAD_REDIRECT";

pub(crate) type Body = Pin<Box<dyn Stream<Item = Result<bytes::Bytes, String>> + Send>>;
type Opened = Pin<Box<dyn Future<Output = Result<(Option<u64>, Body), String>> + Send>>;
/// Opens a validated download target: announced length and byte stream.
pub(crate) type Fetch = Arc<dyn Fn(DownloadTarget) -> Opened + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Queued,
    Downloading,
    Verifying,
    Installing,
}

/// What the UI shows for one running job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Progress {
    pub(crate) phase: Phase,
    pub(crate) received: u64,
    /// Zero while the size is unknown.
    pub(crate) total: u64,
    pub(crate) bytes_per_second: u64,
}

/// A job that ended on its own; cancelled jobs report nothing.
#[derive(Debug)]
pub(crate) struct Finished {
    pub(crate) plugin_id: String,
    pub(crate) version: String,
    /// The staged core directory stem.
    pub(crate) result: Result<String, String>,
}

struct Shared {
    progress: Progress,
    cancelled: bool,
}

struct Job {
    serial: u64,
    shared: Arc<Mutex<Shared>>,
    task: tokio::task::JoinHandle<()>,
}

struct Download {
    entry: RuntimeRelease,
    target: DownloadTarget,
    source: InstallSource,
    intent: InstallIntent,
    cores: PathBuf,
}

pub(crate) struct CoreDownloads {
    fetch: Fetch,
    runtime: Option<tokio::runtime::Runtime>,
    permits: Arc<tokio::sync::Semaphore>,
    jobs: BTreeMap<String, Job>,
    serial: u64,
    sender: mpsc::Sender<(u64, Finished)>,
    receiver: mpsc::Receiver<(u64, Finished)>,
}

impl CoreDownloads {
    pub(crate) fn new(fetch: Fetch) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            fetch,
            runtime: None,
            permits: Arc::new(tokio::sync::Semaphore::new(MAX_PARALLEL)),
            jobs: BTreeMap::new(),
            serial: 0,
            sender,
            receiver,
        }
    }

    pub(crate) fn online() -> Self {
        #[cfg(target_os = "android")]
        use android::open;
        Self::new(Arc::new(|target| Box::pin(open(target))))
    }

    pub(crate) fn is_idle(&self) -> bool {
        self.jobs.is_empty()
    }

    pub(crate) fn is_running(&self, plugin_id: &str) -> bool {
        self.jobs.contains_key(plugin_id)
    }

    pub(crate) fn progress(&self, plugin_id: &str) -> Option<Progress> {
        self.jobs
            .get(plugin_id)
            .map(|job| job.shared.lock().progress)
    }

    /// Queue a download of `entry` from its selected source and stage it in `cores`.
    pub(crate) fn start(
        &mut self,
        entry: RuntimeRelease,
        source: InstallSource,
        intent: InstallIntent,
        cores: PathBuf,
        wake: HostWake,
    ) -> Result<(), String> {
        if self.jobs.contains_key(&entry.plugin_id) {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_PENDING".into());
        }
        if cfg!(any(target_os = "ios", target_env = "ohos"))
            || entry.runtime.target != env!("SHINKI_EMU_BUILD_TARGET")
        {
            return Err(format!(
                "SHINKI_EMU_CORE_PACKAGE_TARGET: {}",
                entry.runtime.target
            ));
        }
        let target = DownloadTarget::new(&entry, &source)?;
        if self.runtime.is_none() {
            self.runtime = Some(
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(MAX_PARALLEL)
                    .max_blocking_threads(MAX_PARALLEL)
                    .thread_name("shinki-emu-core-download")
                    .enable_all()
                    .build()
                    .map_err(|_| "SHINKI_EMU_CORE_DOWNLOAD_RUNTIME".to_owned())?,
            );
        }
        let runtime = self
            .runtime
            .as_ref()
            .ok_or("SHINKI_EMU_CORE_DOWNLOAD_RUNTIME")?;
        self.serial += 1;
        let serial = self.serial;
        let shared = Arc::new(Mutex::new(Shared {
            progress: Progress {
                phase: Phase::Queued,
                received: 0,
                total: entry.size,
                bytes_per_second: 0,
            },
            cancelled: false,
        }));
        let plugin_id = entry.plugin_id.clone();
        let task = runtime.spawn(run(
            Download {
                entry,
                target,
                source,
                intent,
                cores,
            },
            Arc::clone(&self.fetch),
            Arc::clone(&self.permits),
            Arc::clone(&shared),
            wake,
            serial,
            self.sender.clone(),
        ));
        self.jobs.insert(
            plugin_id,
            Job {
                serial,
                shared,
                task,
            },
        );
        Ok(())
    }

    /// Stop a queued or transferring job. `Ok(false)` when nothing runs for
    /// `plugin_id`; an error once the package is being installed.
    pub(crate) fn cancel(&mut self, plugin_id: &str) -> Result<bool, String> {
        let Some(job) = self.jobs.get(plugin_id) else {
            return Ok(false);
        };
        {
            let mut shared = job.shared.lock();
            if shared.progress.phase == Phase::Installing {
                return Err("SHINKI_EMU_CORE_DOWNLOAD_INSTALLING".into());
            }
            shared.cancelled = true;
        }
        job.task.abort();
        self.jobs.remove(plugin_id);
        tracing::info!(event = "shinki.emu.manager.core_download_cancelled", plugin_id = %plugin_id);
        Ok(true)
    }

    /// Jobs that ended since the last call.
    pub(crate) fn finished(&mut self) -> Vec<Finished> {
        let mut done = Vec::new();
        while let Ok((serial, finished)) = self.receiver.try_recv() {
            if self
                .jobs
                .get(&finished.plugin_id)
                .is_some_and(|job| job.serial == serial)
            {
                self.jobs.remove(&finished.plugin_id);
                done.push(finished);
            }
        }
        done
    }
}

impl Drop for CoreDownloads {
    fn drop(&mut self) {
        for job in self.jobs.values() {
            job.task.abort();
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

async fn run(
    download: Download,
    fetch: Fetch,
    permits: Arc<tokio::sync::Semaphore>,
    shared: Arc<Mutex<Shared>>,
    wake: HostWake,
    serial: u64,
    sender: mpsc::Sender<(u64, Finished)>,
) {
    let Download {
        entry,
        target,
        source,
        intent,
        cores,
    } = download;
    let result = transfer(
        &entry, target, source, intent, cores, fetch, permits, &shared, &wake,
    )
    .await;
    if let Err(error) = &result {
        if error == CANCELLED {
            return;
        }
        tracing::warn!(
            event = "shinki.emu.manager.core_download_failed",
            plugin_id = %entry.plugin_id,
            diagnostic_code = %error
        );
    }
    let finished = Finished {
        plugin_id: entry.plugin_id,
        version: entry.version,
        result,
    };
    if sender.send((serial, finished)).is_ok() {
        wake();
    }
}

const CANCELLED: &str = "SHINKI_EMU_CORE_DOWNLOAD_CANCELLED";

#[allow(clippy::too_many_arguments)]
async fn transfer(
    entry: &RuntimeRelease,
    target: DownloadTarget,
    source: InstallSource,
    intent: InstallIntent,
    cores: PathBuf,
    fetch: Fetch,
    permits: Arc<tokio::sync::Semaphore>,
    shared: &Mutex<Shared>,
    wake: &HostWake,
) -> Result<String, String> {
    let _permit = permits
        .acquire_owned()
        .await
        .map_err(|_| "SHINKI_EMU_CORE_DOWNLOAD_RUNTIME".to_owned())?;
    shared.lock().progress.phase = Phase::Downloading;
    wake();
    let (announced, mut body) = fetch(target).await?;
    let mut check = DownloadCheck::new(entry, announced)?;
    let mut archive = {
        let _lock = core_package::lock_install();
        let pending = cores.join(core_package::PENDING);
        core_package::check_directory_if_present(&cores)?;
        core_package::check_directory_if_present(&pending)?;
        std::fs::create_dir_all(&pending).map_err(|_| "SHINKI_EMU_CORE_INSTALL_COPY")?;
        tempfile::Builder::new()
            .prefix(".download-")
            .tempfile_in(&pending)
            .map_err(|_| "SHINKI_EMU_CORE_INSTALL_COPY")?
    };
    let mut window_start = Instant::now();
    let mut window_bytes = 0u64;
    let mut last_wake = Instant::now();
    while let Some(chunk) = body.next().await {
        let chunk = chunk?;
        check.chunk(&chunk)?;
        archive
            .write_all(&chunk)
            .map_err(|_| "SHINKI_EMU_CORE_INSTALL_COPY")?;
        window_bytes += chunk.len() as u64;
        let elapsed = window_start.elapsed();
        {
            let mut shared = shared.lock();
            shared.progress.received = check.received;
            if elapsed >= SPEED_WINDOW {
                shared.progress.bytes_per_second =
                    (u128::from(window_bytes) * 1000 / elapsed.as_millis().max(1)) as u64;
                window_start = Instant::now();
                window_bytes = 0;
            }
        }
        if last_wake.elapsed() >= PROGRESS_INTERVAL {
            last_wake = Instant::now();
            wake();
        }
    }
    {
        let mut shared = shared.lock();
        shared.progress.phase = Phase::Verifying;
        shared.progress.bytes_per_second = 0;
    }
    wake();
    check.finish()?;
    archive
        .as_file()
        .sync_all()
        .map_err(|_| "SHINKI_EMU_CORE_INSTALL_COPY")?;
    {
        let mut shared = shared.lock();
        if shared.cancelled {
            return Err(CANCELLED.into());
        }
        shared.progress.phase = Phase::Installing;
    }
    wake();
    let package = core_package::stage_package_v2(
        archive.path(),
        &cores,
        source,
        intent,
        Some(ExpectedReleaseV2::from(entry)),
    )?;
    let stem = package.receipt.stem;
    tracing::info!(
        event = "shinki.emu.manager.core_downloaded",
        plugin_id = %entry.plugin_id,
        version = %entry.version,
        core = %stem
    );
    Ok(stem)
}

#[cfg(not(target_os = "android"))]
fn network(error: reqwest::Error) -> String {
    if error.is_redirect() {
        return REDIRECT.into();
    }
    format!("SHINKI_EMU_CORE_DOWNLOAD_NETWORK: {}", error.without_url())
}

#[cfg(not(target_os = "android"))]
async fn open(target: DownloadTarget) -> Result<(Option<u64>, Body), String> {
    let url = target.url.clone();
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .referer(false)
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if target.allows_redirect(attempt.previous().len(), attempt.url()) {
                attempt.follow()
            } else {
                attempt.error(REDIRECT)
            }
        }))
        .build()
        .map_err(network)?;
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(network)?;
    if !response.status().is_success() {
        return Err(format!(
            "SHINKI_EMU_CORE_DOWNLOAD_NETWORK: http-{}",
            response.status().as_u16()
        ));
    }
    let length = response.content_length();
    let body = response.bytes_stream().map(|chunk| chunk.map_err(network));
    Ok((length, Box::pin(body)))
}

pub(crate) struct DownloadTarget {
    url: reqwest::Url,
    #[cfg(test)]
    plugin_id: String,
    policy: RedirectPolicy,
}

enum RedirectPolicy {
    Official,
    ThirdParty(reqwest::Url),
}

impl DownloadTarget {
    fn new(entry: &RuntimeRelease, source: &InstallSource) -> Result<Self, String> {
        let invalid = |_| INVALID_URL.to_owned();
        let url = entry.asset_url().map_err(invalid)?;
        let policy = match source {
            InstallSource::Local => return Err(INVALID_URL.into()),
            InstallSource::Official => {
                // This branch is selected only for the built-in feed, where
                // publication assigns the reviewed repository to each entry.
                entry
                    .validate_official(entry.repo.as_deref().ok_or(INVALID_URL)?)
                    .map_err(invalid)?;
                RedirectPolicy::Official
            }
            InstallSource::ThirdParty(source) => {
                let origin = canonical_core_source(source).map_err(invalid)?;
                if origin.as_str() != source
                    || origin.as_str() == OFFICIAL_CORE_REPOSITORY
                    || !same_https_origin(&origin, &url)
                {
                    return Err(INVALID_URL.into());
                }
                entry.validate().map_err(invalid)?;
                RedirectPolicy::ThirdParty(origin)
            }
        };
        Ok(Self {
            url,
            #[cfg(test)]
            plugin_id: entry.plugin_id.clone(),
            policy,
        })
    }

    fn max_redirects(&self) -> usize {
        match self.policy {
            RedirectPolicy::Official => MAX_OFFICIAL_REDIRECTS,
            RedirectPolicy::ThirdParty(_) => MAX_THIRD_PARTY_REDIRECTS,
        }
    }

    /// `hop` is one for the first redirect response.
    fn allows_redirect(&self, hop: usize, url: &reqwest::Url) -> bool {
        hop <= self.max_redirects()
            && match &self.policy {
                RedirectPolicy::Official => {
                    url == &self.url
                        || (is_https_asset(url)
                            && url.port().is_none()
                            && url
                                .host_str()
                                .is_some_and(|host| CORE_ASSET_CDN_HOSTS.contains(&host)))
                }
                RedirectPolicy::ThirdParty(origin) => same_https_origin(origin, url),
            }
    }
}

/// Running length/SHA-256 check of a core package download against its
/// catalog entry.
pub(crate) struct DownloadCheck<'a> {
    entry: &'a RuntimeRelease,
    received: u64,
    hasher: Sha256,
}

impl<'a> DownloadCheck<'a> {
    pub(crate) fn new(entry: &'a RuntimeRelease, announced: Option<u64>) -> Result<Self, String> {
        if !(1..=MAX_CORE_PACKAGE_BYTES).contains(&entry.size)
            || announced.is_some_and(|length| length != entry.size)
        {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_SIZE".into());
        }
        Ok(Self {
            entry,
            received: 0,
            hasher: Sha256::new(),
        })
    }

    pub(crate) fn chunk(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.received = self.received.saturating_add(bytes.len() as u64);
        if self.received > self.entry.size {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_SIZE".into());
        }
        self.hasher.update(bytes);
        Ok(())
    }

    pub(crate) fn finish(self) -> Result<(), String> {
        if self.received != self.entry.size {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_SIZE".into());
        }
        let digest = hex::encode(self.hasher.finalize());
        if digest != self.entry.sha256 {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_HASH_MISMATCH".into());
        }
        Ok(())
    }
}
