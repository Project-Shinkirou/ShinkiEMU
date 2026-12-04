use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

use shinki_emu_metadata::{
    BangumiPlayUpdate, CoverAsset, MetadataLicenseManifest, MetadataProvider, MetadataProviderId,
    MetadataRecord, MetadataRelease, MetadataSearchQuery, MetadataSyncClient, NextmoeProvider,
    NextmoeProviderConfig, ReleaseUse, SyncOutcome, VndbProvider, VndbProviderConfig,
    is_vndb_vn_id,
};
// bangumi-api enables native-tls, which has no Android or OHOS OpenSSL provider.
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use shinki_emu_metadata::{BangumiProvider, BangumiProviderConfig};

const COMMAND_CAPACITY: usize = 64;

#[derive(Debug)]
pub enum MetadataCommandKind {
    Search(MetadataSearchQuery),
    Fetch(String),
    #[cfg_attr(any(target_os = "android", target_env = "ohos"), allow(dead_code))]
    SyncBangumi(BangumiPlayUpdate),
    /// Synchronize the ShinkiEMU-metadata index. Not tied to a provider; the
    /// command's `provider` field is a placeholder for this variant.
    Sync {
        base_url: String,
        etag: Option<String>,
        cached: BTreeMap<String, String>,
    },
    /// Fetch the concrete VNDB releases (rIDs) of a visual novel so a local
    /// installation can be pinned to a specific game version. VNDB is the
    /// authoritative source; Bangumi returns an empty list for this.
    FetchReleases(String),
}

#[derive(Debug)]
pub struct MetadataCommand {
    pub request_id: String,
    pub case_identity: String,
    pub provider: MetadataProviderId,
    #[cfg_attr(any(target_os = "android", target_env = "ohos"), allow(dead_code))]
    pub access_token: Option<String>,
    pub allow_sensitive_cover: bool,
    pub kind: MetadataCommandKind,
}

#[derive(Debug)]
pub enum MetadataPayload {
    Search(Vec<MetadataRecord>),
    Fetch(Box<WorkMetadata>),
    #[cfg_attr(any(target_os = "android", target_env = "ohos"), allow(dead_code))]
    BangumiPlaySynced,
    Synced(Box<SyncOutcome>),
    Releases(Vec<MetadataRelease>),
}

#[derive(Debug)]
pub struct WorkMetadata {
    pub vndb: MetadataRecord,
    pub nextmoe: Option<MetadataRecord>,
    pub bangumi_subject_id: Option<u32>,
    pub cover: Option<CoverAsset>,
}

#[cfg(test)]
impl MetadataPayload {
    pub fn fetched(vndb: MetadataRecord, cover: Option<CoverAsset>) -> Self {
        Self::Fetch(Box::new(WorkMetadata {
            vndb,
            nextmoe: None,
            bangumi_subject_id: None,
            cover,
        }))
    }
}

#[derive(Debug)]
pub struct MetadataCompletion {
    pub request_id: String,
    pub case_identity: String,
    pub provider: MetadataProviderId,
    pub result: Result<MetadataPayload, String>,
}

pub struct MetadataRuntime {
    commands: mpsc::SyncSender<MetadataCommand>,
    completions: mpsc::Receiver<MetadataCompletion>,
    wake: Arc<Mutex<Option<MetadataWake>>>,
}

pub type MetadataWake = Arc<dyn Fn() + Send + Sync + 'static>;

impl MetadataRuntime {
    pub fn start() -> Result<Self, String> {
        let (commands, command_rx) = mpsc::sync_channel(COMMAND_CAPACITY);
        let (completion_tx, completions) = mpsc::channel();
        let wake = Arc::new(Mutex::new(None));
        let worker_wake = Arc::clone(&wake);
        thread::Builder::new()
            .name("shinki-emu-metadata".into())
            .spawn(move || worker(command_rx, completion_tx, worker_wake))
            .map_err(|_| "SHINKI_EMU_METADATA_WORKER_START".to_owned())?;
        Ok(Self {
            commands,
            completions,
            wake,
        })
    }

    pub fn set_wake(&mut self, wake: MetadataWake) {
        if let Ok(mut current) = self.wake.lock() {
            *current = Some(wake);
        }
        // Close the startup race: a completion may have been queued before the
        // UI installed its wake callback.  One explicit edge lets the host
        // drain it without reintroducing a timer.
        if let Ok(current) = self.wake.lock()
            && let Some(callback) = current.as_ref() {
                callback();
            }
    }

    pub fn submit(&self, command: MetadataCommand) -> Result<(), String> {
        self.commands
            .try_send(command)
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => "SHINKI_EMU_METADATA_QUEUE_FULL".into(),
                mpsc::TrySendError::Disconnected(_) => {
                    "SHINKI_EMU_METADATA_WORKER_DISCONNECTED".into()
                }
            })
    }

    pub fn try_recv(&self) -> Result<Option<MetadataCompletion>, String> {
        match self.completions.try_recv() {
            Ok(completion) => Ok(Some(completion)),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("SHINKI_EMU_METADATA_WORKER_DISCONNECTED".into())
            }
        }
    }

    /// A runtime without a worker: tests read the submitted commands and
    /// inject completions through the returned channel ends.
    #[cfg(test)]
    pub fn scripted() -> (
        Self,
        mpsc::Receiver<MetadataCommand>,
        mpsc::Sender<MetadataCompletion>,
    ) {
        let (commands, command_rx) = mpsc::sync_channel(COMMAND_CAPACITY);
        let (completion_tx, completions) = mpsc::channel();
        let runtime = Self {
            commands,
            completions,
            wake: Arc::new(Mutex::new(None)),
        };
        (runtime, command_rx, completion_tx)
    }
}

fn worker(
    commands: mpsc::Receiver<MetadataCommand>,
    completions: mpsc::Sender<MetadataCompletion>,
    wake: Arc<Mutex<Option<MetadataWake>>>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(_) => return,
    };
    // One client per primary provider for the worker's lifetime, so request
    // delays space consecutive commands during automatic linking batches.
    let mut vndb = None;
    let mut nextmoe = None;
    while let Ok(command) = commands.recv() {
        let result = runtime.block_on(execute(&command, &mut vndb, &mut nextmoe));
        if completions
            .send(MetadataCompletion {
                request_id: command.request_id,
                case_identity: command.case_identity,
                provider: command.provider,
                result,
            })
            .is_err()
        {
            break;
        }
        if let Some(callback) = wake.lock().ok().and_then(|guard| guard.clone()) {
            callback();
        }
    }
}

async fn execute(
    command: &MetadataCommand,
    vndb: &mut Option<VndbProvider>,
    nextmoe: &mut Option<NextmoeProvider>,
) -> Result<MetadataPayload, String> {
    if let MetadataCommandKind::Sync {
        base_url,
        etag,
        cached,
    } = &command.kind
    {
        let client = MetadataSyncClient::new(base_url, Duration::from_secs(20))
            .map_err(|error| error.to_string())?;
        let outcome = client
            .sync(etag.as_deref(), cached)
            .await
            .map_err(|error| error.to_string())?;
        return Ok(MetadataPayload::Synced(Box::new(outcome)));
    }
    if let MetadataCommandKind::Fetch(id) = &command.kind {
        return fetch_work(command, id, vndb, nextmoe).await;
    }
    match command.provider {
        MetadataProviderId::Vndb => execute_provider(vndb_client(vndb)?, command).await,
        MetadataProviderId::Nextmoe => execute_provider(nextmoe_client(nextmoe)?, command).await,
        MetadataProviderId::Bangumi => {
            #[cfg(any(target_os = "android", target_env = "ohos"))]
            {
                Err(
                    "SHINKI_EMU_BANGUMI_UNAVAILABLE: Bangumi progress sync requires the native-tls OpenSSL provider, unavailable on this mobile target"
                        .to_string(),
                )
            }
            #[cfg(not(any(target_os = "android", target_env = "ohos")))]
            {
                let provider = BangumiProvider::new(BangumiProviderConfig {
                    access_token: command.access_token.clone(),
                    timeout: Duration::from_secs(20),
                })
                .map_err(|error| error.to_string())?;
                if let MetadataCommandKind::SyncBangumi(update) = &command.kind {
                    provider
                        .sync_play_status(update)
                        .await
                        .map_err(|error| error.to_string())?;
                    return Ok(MetadataPayload::BangumiPlaySynced);
                }
                execute_provider(&provider, command).await
            }
        }
    }
}

fn vndb_client(slot: &mut Option<VndbProvider>) -> Result<&VndbProvider, String> {
    match slot {
        Some(client) => Ok(client),
        slot => Ok(slot.insert(VndbProvider::new(VndbProviderConfig {
            license: MetadataLicenseManifest {
                release_use: ReleaseUse::NonCommercial,
                vndb_commercial_license_id: None,
            },
            timeout: Duration::from_secs(20),
            minimum_request_delay: Duration::from_millis(1_000),
        }).map_err(|error| error.to_string())?)),
    }
}

fn nextmoe_client(slot: &mut Option<NextmoeProvider>) -> Result<&NextmoeProvider, String> {
    match slot {
        Some(client) => Ok(client),
        slot => Ok(slot.insert(NextmoeProvider::new(NextmoeProviderConfig::default())
            .map_err(|error| error.to_string())?)),
    }
}

async fn fetch_work(
    command: &MetadataCommand,
    id: &str,
    vndb: &mut Option<VndbProvider>,
    nextmoe: &mut Option<NextmoeProvider>,
) -> Result<MetadataPayload, String> {
    let source = command.provider;
    if source == MetadataProviderId::Vndb && !is_vndb_vn_id(id) {
        return Err("SHINKI_EMU_METADATA_REMOTE_ID_INVALID".into());
    }
    let nextmoe = nextmoe_client(nextmoe)?;
    let related = match nextmoe.resolve_work(source, id).await {
        Ok(related) => related,
        Err(error) if source == MetadataProviderId::Vndb => {
            tracing::warn!(event = "shinki.emu.metadata.external_mapping_failed", error = %error);
            None
        }
        Err(error) => return Err(error.to_string()),
    };
    let vndb_id = match &related {
        Some(related) => related.vndb_id.as_str(),
        None if source == MetadataProviderId::Vndb => id,
        None => return Err("SHINKI_EMU_METADATA_VNDB_MAPPING_REQUIRED".into()),
    };
    let vndb = vndb_client(vndb)?;
    let record = vndb.fetch_by_id(vndb_id).await.map_err(|error| error.to_string())?;
    if record.remote_id != vndb_id {
        return Err("SHINKI_EMU_METADATA_RESPONSE_IDENTITY_MISMATCH".into());
    }
    let nextmoe_record = related.as_ref().map(|related| &related.record);
    let cover = if let Some(metadata) = nextmoe_record
        && metadata.cover.is_some()
        && (!metadata.sensitive || command.allow_sensitive_cover)
    {
        nextmoe.fetch_cover(metadata, command.allow_sensitive_cover).await.ok()
    } else {
        None
    };
    let cover = if cover.is_none() && record.cover.is_some()
        && (!record.sensitive || command.allow_sensitive_cover)
    {
        vndb.fetch_cover(&record, command.allow_sensitive_cover).await.ok()
    } else {
        cover
    };
    let bangumi_subject_id = related.as_ref().and_then(|related| related.bangumi_subject_id);
    Ok(MetadataPayload::Fetch(Box::new(WorkMetadata {
        vndb: record,
        nextmoe: related.map(|related| related.record),
        bangumi_subject_id,
        cover,
    })))
}

async fn execute_provider(
    provider: &impl MetadataProvider,
    command: &MetadataCommand,
) -> Result<MetadataPayload, String> {
    match &command.kind {
        MetadataCommandKind::Search(query) => provider
            .search(query)
            .await
            .map(MetadataPayload::Search)
            .map_err(|error| error.to_string()),
        MetadataCommandKind::Fetch(_) | MetadataCommandKind::SyncBangumi(_) | MetadataCommandKind::Sync { .. } => {
            Err("SHINKI_EMU_METADATA_PROVIDER_MISMATCH".into())
        }
        MetadataCommandKind::FetchReleases(remote_id) => provider
            .fetch_releases(remote_id)
            .await
            .map(MetadataPayload::Releases)
            .map_err(|error| error.to_string()),
    }
}
