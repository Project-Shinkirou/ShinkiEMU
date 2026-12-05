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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use shinki_emu_metadata::{
        AndroidContext, CORE_PACKAGE_V2_SCHEMA, CoreCatalogEntry, CoreImplementation,
        RuntimeDescriptor, target_platform,
    };

    const FIXTURE_SOURCE: &str = "https://example.test/cores/";

    fn descriptor(plugin_id: &str) -> RuntimeDescriptor {
        RuntimeDescriptor {
            target: env!("SHINKI_EMU_BUILD_TARGET").into(),
            display_name: "Shinki Fixture".into(),
            android_context: AndroidContext::Optional,
            implementations: vec![CoreImplementation {
                plugin_id: plugin_id.into(),
                family_id: "fvp".into(),
            }],
        }
    }

    pub(crate) fn runtime_entry(plugin_id: &str, bytes: &[u8]) -> RuntimeRelease {
        let runtime = descriptor(plugin_id);
        RuntimeRelease {
            plugin_id: plugin_id.into(),
            version: "0.2.0".into(),
            abi: shinki_emu_manager_core::INDEPENDENT_FAMILY_ABI_FINGERPRINT.into(),
            platform: target_platform(&runtime.target).unwrap().into(),
            url: format!("{FIXTURE_SOURCE}fixture.zip"),
            sha256: core_package::sha256_hex(bytes),
            size: bytes.len() as u64,
            license: "MIT".into(),
            release_tag: "core-fixture-v0.2.0".into(),
            runtime,
            identity: None,
            repo: None,
        }
    }

    pub(crate) fn runtime_package_for(plugin_id: &str, stem: &str) -> Vec<u8> {
        let library = format!("{stem}.{}", std::env::consts::DLL_EXTENSION);
        let binary = core_package::tests::host_test_library();
        let files: [(&str, &[u8]); 2] = [(&library, &binary), ("licenses/LICENSE.txt", b"license")];
        let mut listed: Vec<core_package::CoreFile> = files
            .iter()
            .map(|(path, bytes)| core_package::CoreFile {
                path: (*path).into(),
                sha256: core_package::sha256_hex(bytes),
            })
            .collect();
        listed.sort_by(|left, right| left.path.cmp(&right.path));
        let manifest = serde_json::to_vec(&core_package::CoreManifestV2 {
            schema: CORE_PACKAGE_V2_SCHEMA.into(),
            plugin_id: plugin_id.into(),
            library: library.clone(),
            version: "0.2.0".into(),
            identity: None,
            abi: shinki_emu_manager_core::INDEPENDENT_FAMILY_ABI_FINGERPRINT.into(),
            files: listed,
            runtime: descriptor(plugin_id),
        })
        .unwrap();
        zip_package(&files, &manifest)
    }

    fn fixture_source() -> InstallSource {
        InstallSource::third_party(FIXTURE_SOURCE).unwrap()
    }

    pub(crate) fn entry(plugin_id: &str, bytes: &[u8]) -> CoreCatalogEntry {
        CoreCatalogEntry {
            plugin_id: plugin_id.into(),
            display_name: "Shinki Fixture".into(),
            family_name: "Fixture".into(),
            version: "0.2.0".into(),
            abi: shinki_emu_manager_core::INDEPENDENT_FAMILY_ABI_FINGERPRINT.into(),
            platform: format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
            url: "https://github.com/Project-Shinkirou/ShinkiEMU/releases/download/emu-v0.2.0/core.zip"
                .into(),
            sha256: crate::metadata_cache::sha256_hex(bytes),
            size: bytes.len() as u64,
            license: "MIT".into(),
            release_tag: "emu-v0.2.0".into(),
            identity: None,
        }
    }

    /// Serves packages from memory. A plugin listed in `gates` sends its
    /// first half, then waits for its gate before sending the rest.
    pub(crate) struct Served {
        pub(crate) packages: BTreeMap<String, Vec<u8>>,
        pub(crate) gates: BTreeMap<String, Arc<tokio::sync::Notify>>,
        pub(crate) failing: Vec<String>,
    }

    pub(crate) fn serve(served: Served) -> Fetch {
        let served = Arc::new(served);
        Arc::new(move |entry: DownloadTarget| {
            let served = Arc::clone(&served);
            Box::pin(async move {
                if served.failing.contains(&entry.plugin_id) {
                    return Err("SHINKI_EMU_CORE_DOWNLOAD_NETWORK: http-503".to_owned());
                }
                let bytes = served
                    .packages
                    .get(&entry.plugin_id)
                    .cloned()
                    .ok_or_else(|| "SHINKI_EMU_CORE_DOWNLOAD_NETWORK: http-404".to_owned())?;
                let gate = served.gates.get(&entry.plugin_id).cloned();
                let length = bytes.len() as u64;
                let half = bytes.len() / 2;
                let first = bytes::Bytes::copy_from_slice(&bytes[..half]);
                let rest = bytes::Bytes::copy_from_slice(&bytes[half..]);
                let body = futures_util::stream::once(async move { Ok(first) }).chain(
                    futures_util::stream::once(async move {
                        if let Some(gate) = gate {
                            gate.notified().await;
                        }
                        Ok(rest)
                    }),
                );
                Ok((Some(length), Box::pin(body) as Body))
            })
        })
    }

    fn zip_package(files: &[(&str, &[u8])], manifest: &[u8]) -> Vec<u8> {
        use std::io::Cursor;
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default();
        for (name, bytes) in files
            .iter()
            .copied()
            .chain([(core_package::CORE_MANIFEST, manifest)])
        {
            writer.start_file(name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn wait_until(mut ready: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !ready() {
            assert!(Instant::now() < deadline, "timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn noop_wake() -> HostWake {
        Arc::new(|| {})
    }

    #[test]
    fn initial_download_rejects_spoofed_or_normalized_release_urls() {
        let mut entry = runtime_entry("shinki.emu.musica", b"core");
        let repo = "https://github.com/Project-Shinkirou/shinki-emu-musica";
        let base = format!("{repo}/releases/download/{}", entry.release_tag);
        entry.url = format!("{base}/core.zip");
        entry.repo = Some(repo.into());
        assert!(DownloadTarget::new(&entry, &InstallSource::Official).is_ok());
        assert!(DownloadTarget::new(&entry, &fixture_source()).is_err());
        assert!(DownloadTarget::new(&entry, &InstallSource::Local).is_err());
        for url in [
            format!("{base}/drop/../core.zip"),
            format!("{base}/core.zip").replace("shinki-emu-musica", "shinki-emu-cmvs"),
            format!("{base}/core.zip?download=1"),
            format!("{base}/nested/core.zip"),
            "https://release-assets.githubusercontent.com/github-production-release-asset/1".into(),
        ] {
            entry.url = url;
            assert!(
                DownloadTarget::new(&entry, &InstallSource::Official).is_err(),
                "{}",
                entry.url
            );
        }
    }

    #[test]
    fn redirects_stay_on_the_release_url_or_github_asset_cdns() {
        let mut entry = runtime_entry("shinki.emu.musica", b"core");
        let repo = "https://github.com/Project-Shinkirou/shinki-emu-musica";
        entry.url = format!("{repo}/releases/download/{}/core.zip", entry.release_tag);
        entry.repo = Some(repo.into());
        let target = DownloadTarget::new(&entry, &InstallSource::Official).unwrap();
        assert!(target.allows_redirect(1, &target.url));
        for allowed in [
            "https://objects.githubusercontent.com/github-production-release-asset/1",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1?signature=fixture",
        ] {
            let url = reqwest::Url::parse(allowed).unwrap();
            assert!(target.allows_redirect(1, &url), "{allowed}");
        }
        for rejected in [
            "http://release-assets.githubusercontent.com/x",
            "https://release-assets.githubusercontent.com:8443/x",
            "https://release-assets.githubusercontent.com.evil.example/x",
            "https://user:pass@release-assets.githubusercontent.com/x",
            "https://example.com/core.zip",
            "https://github.com/Project-Shinkirou/shinki-emu-cmvs/releases/download/emu-v0.2.0/core.zip",
        ] {
            let url = reqwest::Url::parse(rejected).unwrap();
            assert!(!target.allows_redirect(1, &url), "{rejected}");
        }
    }

    #[test]
    fn third_party_assets_and_redirects_require_the_selected_https_origin() {
        let mut entry = runtime_entry("demo.fvp", b"core");
        entry.url = "https://example.test:9443/assets/release.zip".into();
        entry.repo = Some("https://github.com/Project-Shinkirou/shinki-emu-musica".into());
        assert!(DownloadTarget::new(&entry, &fixture_source()).is_err());
        let source = InstallSource::third_party("https://example.test:9443/another").unwrap();
        let target = DownloadTarget::new(&entry, &source).unwrap();
        let same_origin = target.url.join("/other/mirror.zip?ticket=1").unwrap();
        assert!(target.allows_redirect(5, &same_origin));
        assert!(!target.allows_redirect(6, &same_origin));
        for rejected in [
            "http://example.test:9443/asset.zip",
            "https://example.test/asset.zip",
            "https://user:pw@example.test:9443/asset.zip",
            "https://example.test:9443/asset.zip#fragment",
            "https://release-assets.githubusercontent.com/asset.zip",
        ] {
            assert!(
                !target.allows_redirect(2, &reqwest::Url::parse(rejected).unwrap()),
                "{rejected}"
            );
        }
    }

    #[test]
    fn download_check_enforces_size_and_sha256() {
        let entry = runtime_entry("shinki.emu.musica", b"package bytes");
        let mut check = DownloadCheck::new(&entry, Some(entry.size)).unwrap();
        check.chunk(b"package ").unwrap();
        check.chunk(b"bytes").unwrap();
        check.finish().unwrap();

        assert_eq!(
            DownloadCheck::new(&entry, Some(entry.size + 1))
                .err()
                .unwrap(),
            "SHINKI_EMU_CORE_DOWNLOAD_SIZE"
        );
        let mut long = DownloadCheck::new(&entry, None).unwrap();
        assert_eq!(
            long.chunk(b"package bytes plus").unwrap_err(),
            "SHINKI_EMU_CORE_DOWNLOAD_SIZE"
        );
        let mut tampered = DownloadCheck::new(&entry, None).unwrap();
        tampered.chunk(b"package BYTES").unwrap();
        assert_eq!(
            tampered.finish().unwrap_err(),
            "SHINKI_EMU_CORE_DOWNLOAD_HASH_MISMATCH"
        );
    }

    #[test]
    fn progress_reports_bytes_then_stages_the_package() {
        let root = tempfile::tempdir().unwrap();
        let cores = root.path().join("cores");
        let pending = cores.join(core_package::PENDING);
        let bytes = runtime_package_for("shinki.emu.fixture", "shinki_emu_fixture");
        let gate = Arc::new(tokio::sync::Notify::new());
        let mut downloads = CoreDownloads::new(serve(Served {
            packages: BTreeMap::from([("shinki.emu.fixture".into(), bytes.clone())]),
            gates: BTreeMap::from([("shinki.emu.fixture".into(), Arc::clone(&gate))]),
            failing: Vec::new(),
        }));
        downloads
            .start(
                runtime_entry("shinki.emu.fixture", &bytes),
                fixture_source(),
                InstallIntent::Install,
                cores,
                noop_wake(),
            )
            .unwrap();
        let half = (bytes.len() / 2) as u64;
        wait_until(|| downloads.progress("shinki.emu.fixture").unwrap().received == half);
        let progress = downloads.progress("shinki.emu.fixture").unwrap();
        assert_eq!(progress.phase, Phase::Downloading);
        assert_eq!(progress.total, bytes.len() as u64);
        gate.notify_one();
        let mut finished = Vec::new();
        wait_until(|| {
            finished.extend(downloads.finished());
            !finished.is_empty()
        });
        assert_eq!(finished[0].result.as_deref(), Ok("shinki_emu_fixture"));
        let staged = core_package::read_package_v2(&pending.join("shinki_emu_fixture")).unwrap();
        assert_eq!(staged.receipt.source, fixture_source());
        assert_eq!(
            staged.receipt.archive_sha256,
            core_package::sha256_hex(&bytes)
        );
        assert!(!downloads.is_running("shinki.emu.fixture"));
    }

    #[test]
    fn cancel_discards_the_partial_download() {
        let root = tempfile::tempdir().unwrap();
        let cores = root.path().join("cores");
        let pending = cores.join(core_package::PENDING);
        let bytes = runtime_package_for("shinki.emu.fixture", "shinki_emu_fixture");
        let gate = Arc::new(tokio::sync::Notify::new());
        let mut downloads = CoreDownloads::new(serve(Served {
            packages: BTreeMap::from([("shinki.emu.fixture".into(), bytes.clone())]),
            gates: BTreeMap::from([("shinki.emu.fixture".into(), Arc::clone(&gate))]),
            failing: Vec::new(),
        }));
        downloads
            .start(
                runtime_entry("shinki.emu.fixture", &bytes),
                fixture_source(),
                InstallIntent::Install,
                cores,
                noop_wake(),
            )
            .unwrap();
        wait_until(|| downloads.progress("shinki.emu.fixture").unwrap().received > 0);
        let partial = || {
            std::fs::read_dir(&pending)
                .unwrap()
                .filter_map(Result::ok)
                .filter(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".download-")
                })
                .count()
        };
        assert_eq!(partial(), 1);
        assert!(downloads.cancel("shinki.emu.fixture").unwrap());
        assert!(!downloads.cancel("shinki.emu.fixture").unwrap());
        wait_until(|| partial() == 0);
        gate.notify_one();
        std::thread::sleep(Duration::from_millis(50));
        assert!(downloads.finished().is_empty());
        assert!(
            std::fs::read_dir(&pending).unwrap().next().is_none(),
            "cancel left files in pending"
        );
    }

    #[test]
    fn rejected_download_does_not_leave_a_staged_package() {
        for (expected_error, change_catalog) in [
            (
                "SHINKI_EMU_CORE_DOWNLOAD_HASH_MISMATCH",
                (|entry: &mut RuntimeRelease| entry.sha256 = "a".repeat(64))
                    as fn(&mut RuntimeRelease),
            ),
            ("SHINKI_EMU_CORE_PACKAGE_MANIFEST", |entry| {
                entry.runtime.display_name = "Different runtime".into()
            }),
        ] {
            let root = tempfile::tempdir().unwrap();
            let cores = root.path().join("cores");
            let bytes = runtime_package_for("demo.fvp", "shinki_emu_fixture");
            let mut entry = runtime_entry("demo.fvp", &bytes);
            change_catalog(&mut entry);
            let mut downloads = CoreDownloads::new(serve(Served {
                packages: BTreeMap::from([("demo.fvp".into(), bytes)]),
                gates: BTreeMap::new(),
                failing: Vec::new(),
            }));
            downloads
                .start(
                    entry,
                    fixture_source(),
                    InstallIntent::Install,
                    cores.clone(),
                    noop_wake(),
                )
                .unwrap();
            let mut finished = Vec::new();
            wait_until(|| {
                finished.extend(downloads.finished());
                !finished.is_empty()
            });
            assert_eq!(
                finished[0].result.as_deref().map_err(String::as_str),
                Err(expected_error)
            );
            assert!(
                cores
                    .join(core_package::PENDING)
                    .read_dir()
                    .unwrap()
                    .next()
                    .is_none()
            );
        }
    }
}
