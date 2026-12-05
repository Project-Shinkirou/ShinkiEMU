//! Subscriptions to third-party core repositories. The official catalog is
//! synchronized independently; this module owns only its subscription switch.

use super::{
    HostWake, Library, ManagerViewModel, ShinkiEmuManagerController, cores, local_time_label,
    unix_time_ms,
};
use serde::{Deserialize, Serialize};
use shinki_emu_manager_core::LibraryError;
use shinki_emu_manager_ui_slint::{CoreSourceViewModel, tr};
use shinki_emu_metadata::{
    CoreRepositorySnapshot, CoreRepositorySyncClient, CoreRepositorySyncOutcome,
    MAX_METADATA_FILE_BYTES, OFFICIAL_CORE_REPOSITORY, RuntimeRelease, canonical_core_source,
    same_https_origin,
};
use std::{
    collections::BTreeSet,
    sync::{Arc, mpsc},
    time::Duration,
};
use url::Url;

const OFFICIAL_ID: &str = "official";
const OFFICIAL_ENABLED_KEY: &str = "core_sources.v1.official_enabled";
const MAX_SOURCES: usize = 8;
const MAX_URL_BYTES: usize = 2048;
const MAX_ETAG_BYTES: usize = 256;
const MAX_ERROR_CHARS: usize = 256;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);
const INVALID_CACHE: &str = "SHINKI_EMU_CORE_SOURCE_CACHE_INVALID";
const CACHE_TOO_LARGE: &str = "SHINKI_EMU_CORE_SOURCE_CACHE_TOO_LARGE";
const WORKER_STOPPED: &str = "SHINKI_EMU_CORE_SOURCE_WORKER_STOPPED";

// Each source gets an independent, fixed app_state slot and its own SQLite
// app_state size limit. A large catalog or failed write cannot crowd out another
// source. Removing a subscription clears its snapshot in the same write.
fn slot_key(slot: usize) -> String {
    format!("core_sources.v1.slot.{slot}")
}

fn third_party_url(raw: &str) -> Result<Url, String> {
    let invalid = || tr!("请输入有效的 HTTPS 目录根地址。").to_owned();
    if raw.len() > MAX_URL_BYTES {
        return Err(invalid());
    }
    // URL parsing can repair an empty authority or drop an empty userinfo.
    let authority = raw
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .filter(|authority| !authority.is_empty() && !authority.contains('@'));
    if authority.is_none() {
        return Err(invalid());
    }
    let url = canonical_core_source(raw).map_err(|_| invalid())?;
    if url.as_str() == OFFICIAL_CORE_REPOSITORY {
        return Err(tr!("该软件源已存在。").into());
    }
    // Check the normalized URL too: URL serialization can expand a path.
    if url.as_str().len() > MAX_URL_BYTES {
        return Err(invalid());
    }
    Ok(url)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    url: String,
    enabled: bool,
    etag: Option<String>,
    last_synced: Option<i64>,
    snapshot: Option<Arc<CoreRepositorySnapshot>>,
    #[serde(default)]
    error: String,
}

impl Record {
    fn new(url: String) -> Self {
        Self {
            url,
            enabled: true,
            etag: None,
            last_synced: None,
            snapshot: None,
            error: String::new(),
        }
    }

    fn entries(&self) -> &[RuntimeRelease] {
        self.snapshot
            .as_ref()
            .map_or(&[], |snapshot| snapshot.repository.entries.as_slice())
    }

    fn validate_cache(&mut self, url: &Url) {
        if self.etag.as_ref().is_some_and(|etag| {
            etag.is_empty()
                || etag.len() > MAX_ETAG_BYTES
                || reqwest::header::HeaderValue::from_str(etag).is_err()
        }) {
            self.etag = None;
        }
        if self.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.source != url.as_str()
                || !(1..=MAX_METADATA_FILE_BYTES).contains(&snapshot.size)
                || snapshot.sha256.len() != 64
                || !snapshot
                    .sha256
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
                || snapshot.repository.validate().is_err()
                || snapshot.repository.entries.iter().any(|release| {
                    !release
                        .asset_url()
                        .is_ok_and(|asset| same_https_origin(url, &asset))
                })
        }) {
            self.snapshot = None;
            self.error = INVALID_CACHE.into();
        }
        if self.snapshot.is_none() {
            self.etag = None;
            self.last_synced = None;
        }
    }

    fn core_count(&self) -> i32 {
        self.entries()
            .iter()
            .map(|release| release.plugin_id.as_str())
            .collect::<BTreeSet<_>>()
            .len() as i32
    }
}

type SyncResult = Result<CoreRepositorySyncOutcome, String>;

struct Job {
    // The result channel belongs to this exact job. Dropping it on removal or
    // disable also discards results already queued for the previous subscription.
    result: mpsc::Receiver<SyncResult>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.task.abort();
    }
}

struct Source {
    record: Record,
    name: String,
    core_count: i32,
    job: Option<Job>,
}

impl Source {
    fn new(url: &Url, record: Record) -> Self {
        Self {
            name: url.host_str().unwrap_or_default().to_owned(),
            core_count: record.core_count(),
            record,
            job: None,
        }
    }

    fn save(&mut self, library: &mut Library, slot: usize, record: Record) -> Result<(), String> {
        library
            .set_app_state(&slot_key(slot), &record)
            .map_err(|error| match error {
                LibraryError::Settings => CACHE_TOO_LARGE.into(),
                _ => error.to_string(),
            })?;
        if !same_snapshot(&self.record.snapshot, &record.snapshot) {
            self.core_count = record.core_count();
        }
        self.record = record;
        Ok(())
    }

    fn record_error(&mut self, library: &mut Library, slot: usize, error: String) {
        tracing::warn!(
            event = "shinki.emu.core_source.sync_failed",
            source = %self.record.url,
            diagnostic_code = %error,
        );
        let error: String = error.chars().take(MAX_ERROR_CHARS).collect();
        let mut record = self.record.clone();
        record.error = error.clone();
        if let Err(storage_error) = self.save(library, slot, record) {
            tracing::warn!(
                event = "shinki.emu.core_source.state_write_failed",
                source = %self.record.url,
                diagnostic_code = %storage_error,
            );
            self.record.error = error;
        }
    }

    fn apply(
        &mut self,
        library: &mut Library,
        slot: usize,
        outcome: CoreRepositorySyncOutcome,
    ) -> Result<(), String> {
        let mut record = self.record.clone();
        match outcome {
            CoreRepositorySyncOutcome::Unchanged if record.snapshot.is_some() => {}
            CoreRepositorySyncOutcome::Unchanged => return Err(INVALID_CACHE.into()),
            CoreRepositorySyncOutcome::Updated { etag, snapshot } => {
                record.etag = etag;
                record.snapshot = Some(Arc::new(snapshot));
            }
        }
        record.last_synced = Some(unix_time_ms()?);
        record.error.clear();
        self.save(library, slot, record)
    }

    fn view(&self) -> CoreSourceViewModel {
        let status = if self.job.is_some() {
            "syncing"
        } else if !self.record.error.is_empty() {
            "error"
        } else if self.record.snapshot.is_some() {
            "ready"
        } else {
            "idle"
        };
        CoreSourceViewModel {
            id: self.record.url.clone(),
            name: self.name.clone(),
            url: self.record.url.clone(),
            official: false,
            enabled: self.record.enabled,
            status: status.into(),
            last_synced: self
                .record
                .last_synced
                .map(local_time_label)
                .unwrap_or_default(),
            core_count: self.core_count,
            error: if self.job.is_none() {
                self.record.error.clone()
            } else {
                String::new()
            },
        }
    }
}

fn same_snapshot(
    left: &Option<Arc<CoreRepositorySnapshot>>,
    right: &Option<Arc<CoreRepositorySnapshot>>,
) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Arc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

pub(super) struct State {
    sources: [Option<Source>; MAX_SOURCES],
    official_enabled: bool,
    error: String,
    added: u32,
    runtime: Option<tokio::runtime::Runtime>,
}

impl State {
    pub(super) fn load(library: &Library) -> Result<Self, String> {
        let official_enabled = library
            .app_state(OFFICIAL_ENABLED_KEY)
            .map_err(|error| error.to_string())?
            .unwrap_or(true);
        let mut state = Self {
            sources: std::array::from_fn(|_| None),
            official_enabled,
            error: String::new(),
            added: 0,
            runtime: None,
        };
        for slot in 0..MAX_SOURCES {
            let Some(mut record) = library
                .app_state::<Record>(&slot_key(slot))
                .map_err(|error| error.to_string())?
            else {
                continue;
            };
            let Ok(url) = third_party_url(&record.url) else {
                continue;
            };
            if record.url != url.as_str() || state.find(url.as_str()).is_some() {
                continue;
            }
            record.validate_cache(&url);
            state.sources[slot] = Some(Source::new(&url, record));
        }
        Ok(state)
    }

    pub(super) fn official_enabled(&self) -> bool {
        self.official_enabled
    }

    pub(super) fn entries(&self) -> impl Iterator<Item = (&str, &[RuntimeRelease])> {
        self.sources
            .iter()
            .flatten()
            .filter(|source| source.record.enabled)
            .map(|source| (source.record.url.as_str(), source.record.entries()))
    }

    pub(super) fn view(&self) -> Vec<CoreSourceViewModel> {
        let official = CoreSourceViewModel {
            id: OFFICIAL_ID.into(),
            name: tr!("ShinkiEMU 官方源").into(),
            url: OFFICIAL_CORE_REPOSITORY.into(),
            official: true,
            enabled: self.official_enabled,
            status: "idle".into(),
            ..Default::default()
        };
        std::iter::once(official)
            .chain(self.sources.iter().flatten().map(Source::view))
            .collect()
    }

    pub(super) fn syncing(&self) -> bool {
        self.sources
            .iter()
            .flatten()
            .any(|source| source.job.is_some())
    }

    pub(super) fn error(&self) -> &str {
        &self.error
    }

    pub(super) fn added(&self) -> u32 {
        self.added
    }

    fn find(&self, key: &str) -> Option<usize> {
        self.sources.iter().position(|source| {
            source
                .as_ref()
                .is_some_and(|source| source.record.url == key)
        })
    }

    fn add(&mut self, library: &mut Library, raw: &str) -> Result<usize, String> {
        let url = third_party_url(raw)?;
        if self.find(url.as_str()).is_some() {
            return Err(tr!("该软件源已存在。").into());
        }
        let slot = self
            .sources
            .iter()
            .position(Option::is_none)
            .ok_or_else(|| tr!("最多可添加 {n} 个第三方软件源。", n = MAX_SOURCES))?;
        let record = Record::new(url.as_str().into());
        library
            .set_app_state(&slot_key(slot), &record)
            .map_err(|error| error.to_string())?;
        self.sources[slot] = Some(Source::new(&url, record));
        self.added = self.added.wrapping_add(1);
        Ok(slot)
    }

    fn toggle(
        &mut self,
        library: &mut Library,
        key: &str,
        enabled: bool,
    ) -> Result<Option<usize>, String> {
        if key == OFFICIAL_ID {
            if self.official_enabled != enabled {
                library
                    .set_app_state(OFFICIAL_ENABLED_KEY, &enabled)
                    .map_err(|error| error.to_string())?;
                self.official_enabled = enabled;
            }
            return Ok(None);
        }
        let slot = self.find(key).ok_or("SHINKI_EMU_CORE_SOURCE_UNKNOWN")?;
        let source = self.sources[slot].as_mut().expect("resolved source slot");
        if source.record.enabled != enabled {
            let mut record = source.record.clone();
            record.enabled = enabled;
            source.save(library, slot, record)?;
            if !enabled {
                source.job = None;
            }
            return Ok(enabled.then_some(slot));
        }
        Ok(None)
    }

    fn remove(&mut self, library: &mut Library, key: &str) -> Result<(), String> {
        if key == OFFICIAL_ID {
            return Err("SHINKI_EMU_CORE_SOURCE_OFFICIAL".into());
        }
        let slot = self.find(key).ok_or("SHINKI_EMU_CORE_SOURCE_UNKNOWN")?;
        library
            .set_app_state(&slot_key(slot), &Option::<Record>::None)
            .map_err(|error| error.to_string())?;
        self.sources[slot] = None;
        Ok(())
    }

    fn submit(&mut self, library: &mut Library, wake: Option<&HostWake>, only: Option<usize>) {
        for (slot, source) in self.sources.iter_mut().enumerate() {
            if only.is_some_and(|only| slot != only) {
                continue;
            }
            let Some(source) = source
                .as_mut()
                .filter(|source| source.record.enabled && source.job.is_none())
            else {
                continue;
            };
            let result = start_job(&mut self.runtime, &source.record, wake.cloned());
            match result {
                Ok(job) => source.job = Some(job),
                Err(error) => source.record_error(library, slot, error),
            }
        }
    }

    fn poll(&mut self, library: &mut Library) -> bool {
        let mut changed = false;
        for (slot, source) in self.sources.iter_mut().enumerate() {
            let Some(source) = source else { continue };
            let Some(job) = &source.job else { continue };
            let outcome = match job.result.try_recv() {
                Ok(outcome) => outcome,
                Err(mpsc::TryRecvError::Empty) => continue,
                Err(mpsc::TryRecvError::Disconnected) => Err(WORKER_STOPPED.into()),
            };
            source.job = None;
            if let Err(error) = outcome.and_then(|outcome| source.apply(library, slot, outcome)) {
                source.record_error(library, slot, error);
            }
            changed = true;
        }
        changed
    }

    #[cfg(test)]
    pub(super) fn set_entries_for_test(&mut self, root: &str, entries: Vec<RuntimeRelease>) {
        let url = third_party_url(root).unwrap();
        let slot = self
            .find(url.as_str())
            .or_else(|| self.sources.iter().position(Option::is_none))
            .unwrap();
        let mut record = Record::new(url.as_str().into());
        record.snapshot = Some(Arc::new(CoreRepositorySnapshot {
            source: record.url.clone(),
            sha256: "0".repeat(64),
            size: 1,
            repository: shinki_emu_metadata::CoreRepository {
                schema: shinki_emu_metadata::CORE_REPOSITORY_SCHEMA.into(),
                entries,
            },
        }));
        self.sources[slot] = Some(Source::new(&url, record));
    }
}

impl Drop for State {
    fn drop(&mut self) {
        for source in self.sources.iter_mut().flatten() {
            source.job = None;
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }
}

fn start_job(
    runtime: &mut Option<tokio::runtime::Runtime>,
    record: &Record,
    wake: Option<HostWake>,
) -> Result<Job, String> {
    if runtime.is_none() {
        *runtime = Some(
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(1)
                .max_blocking_threads(MAX_SOURCES)
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?,
        );
    }
    let url = record.url.clone();
    let snapshot = record.snapshot.clone();
    let etag = record.etag.clone();
    let (sender, result) = mpsc::sync_channel(1);
    let task = runtime
        .as_ref()
        .expect("initialized source runtime")
        .spawn(async move {
            let outcome = match CoreRepositorySyncClient::new(&url, REQUEST_TIMEOUT) {
                Ok(client) => client.sync(etag.as_deref(), snapshot.as_deref()).await,
                Err(error) => Err(error),
            };
            if sender
                .send(outcome.map_err(|error| error.to_string()))
                .is_ok()
                && let Some(wake) = wake
            {
                wake();
            }
        });
    Ok(Job { result, task })
}

fn require_online() -> Result<(), String> {
    if cores::online_core_downloads() {
        Ok(())
    } else {
        Err("SHINKI_EMU_CORE_DOWNLOAD_DISABLED".into())
    }
}

impl ShinkiEmuManagerController {
    pub(super) fn add_core_source(&mut self, url: &str) -> Result<ManagerViewModel, String> {
        require_online()?;
        match self.core_sources.add(&mut self.library, url) {
            Ok(slot) => {
                self.core_sources.error.clear();
                self.core_sources
                    .submit(&mut self.library, self.host_wake.as_ref(), Some(slot));
            }
            Err(error) => self.core_sources.error = error,
        }
        self.model()
    }

    pub(super) fn toggle_core_source(
        &mut self,
        key: &str,
        enabled: bool,
    ) -> Result<ManagerViewModel, String> {
        require_online()?;
        if let Some(slot) = self.core_sources.toggle(&mut self.library, key, enabled)? {
            self.core_sources
                .submit(&mut self.library, self.host_wake.as_ref(), Some(slot));
        }
        self.model()
    }

    pub(super) fn remove_core_source(&mut self, key: &str) -> Result<ManagerViewModel, String> {
        require_online()?;
        self.core_sources.remove(&mut self.library, key)?;
        self.model()
    }

    pub(super) fn refresh_core_sources(&mut self) -> Result<ManagerViewModel, String> {
        require_online()?;
        self.submit_core_sources_sync();
        self.submit_metadata_sync()?;
        self.model()
    }

    pub(super) fn submit_core_sources_sync(&mut self) {
        if cores::online_core_downloads() {
            self.core_sources
                .submit(&mut self.library, self.host_wake.as_ref(), None);
        }
    }

    pub(super) fn poll_core_sources(&mut self) -> bool {
        self.core_sources.poll(&mut self.library)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIRST: &str = "https://cores.example.test/first/";
    const SECOND: &str = "https://cores.example.test/second/";

    fn updated(url: &str) -> CoreRepositorySyncOutcome {
        CoreRepositorySyncOutcome::Updated {
            etag: Some("\"index-1\"".into()),
            snapshot: CoreRepositorySnapshot {
                source: url.into(),
                sha256: "a".repeat(64),
                size: 54,
                repository: shinki_emu_metadata::CoreRepository {
                    schema: shinki_emu_metadata::CORE_REPOSITORY_SCHEMA.into(),
                    entries: Vec::new(),
                },
            },
        }
    }

    fn attach_job(
        state: &mut State,
        slot: usize,
        runtime: &tokio::runtime::Runtime,
    ) -> mpsc::Sender<SyncResult> {
        let (sender, result) = mpsc::channel();
        state.sources[slot].as_mut().unwrap().job = Some(Job {
            result,
            task: runtime.spawn(std::future::pending()),
        });
        sender
    }

    #[test]
    fn canonical_subscriptions_are_bounded_and_persisted() {
        let mut library = Library::in_memory().unwrap();
        let mut state = State::load(&library).unwrap();

        for invalid in [
            "http://cores.example.test/",
            "https://user@cores.example.test/",
            "https://@cores.example.test/",
            "https:///cores.example.test/",
            "https://cores.example.test/?q=1",
            "https://cores.example.test/#fragment",
            OFFICIAL_CORE_REPOSITORY.trim_end_matches('/'),
        ] {
            assert!(state.add(&mut library, invalid).is_err(), "{invalid}");
        }
        state
            .add(&mut library, "https://CORES.EXAMPLE.TEST:443/first")
            .unwrap();
        assert!(state.add(&mut library, FIRST).is_err());
        state.add(&mut library, SECOND).unwrap();

        state.toggle(&mut library, FIRST, false).unwrap();
        state.toggle(&mut library, OFFICIAL_ID, false).unwrap();
        assert!(state.remove(&mut library, OFFICIAL_ID).is_err());
        assert_eq!(state.added(), 2);
        let mut restored = State::load(&library).unwrap();
        assert!(!restored.official_enabled());
        assert_eq!(
            restored.entries().map(|(url, _)| url).collect::<Vec<_>>(),
            [SECOND],
        );
        assert!(
            restored
                .view()
                .iter()
                .any(|row| row.id == FIRST && !row.enabled)
        );

        for index in 2..MAX_SOURCES {
            let url = format!("https://cores.example.test/{index}/");
            restored.add(&mut library, &url).unwrap();
        }
        const EXTRA: &str = "https://cores.example.test/over-limit/";
        assert!(restored.add(&mut library, EXTRA).is_err());
        restored.remove(&mut library, FIRST).unwrap();
        restored.add(&mut library, EXTRA).unwrap();
        let restored = State::load(&library).unwrap();
        assert!(restored.view().iter().all(|row| row.id != FIRST));
    }

    #[test]
    fn failure_keeps_the_last_success_and_does_not_block_another_source() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut library = Library::in_memory().unwrap();
        let mut state = State::load(&library).unwrap();
        let first = state.add(&mut library, FIRST).unwrap();
        let second = state.add(&mut library, SECOND).unwrap();
        attach_job(&mut state, first, &runtime)
            .send(Ok(updated(FIRST)))
            .unwrap();
        assert!(state.poll(&mut library));
        let before: Record = library.app_state(&slot_key(first)).unwrap().unwrap();
        assert!(before.last_synced.is_some());

        attach_job(&mut state, first, &runtime)
            .send(Err("http-503".into()))
            .unwrap();
        attach_job(&mut state, second, &runtime)
            .send(Ok(updated(SECOND)))
            .unwrap();
        assert!(state.poll(&mut library));

        let mut restored = State::load(&library).unwrap();
        let rows = restored.view();
        assert!(
            rows.iter()
                .any(|row| { row.id == FIRST && row.status == "error" && row.error == "http-503" })
        );
        assert!(
            rows.iter()
                .any(|row| row.id == SECOND && row.status == "ready")
        );
        let retained = &restored.sources[first].as_ref().unwrap().record;
        assert_eq!(retained.last_synced, before.last_synced);
        assert_eq!(retained.etag, before.etag);
        assert_eq!(retained.snapshot, before.snapshot);

        attach_job(&mut restored, first, &runtime)
            .send(Ok(CoreRepositorySyncOutcome::Unchanged))
            .unwrap();
        assert!(restored.poll(&mut library));
        let recovered: Record = library.app_state(&slot_key(first)).unwrap().unwrap();
        assert!(recovered.error.is_empty());
        assert_eq!(recovered.snapshot, before.snapshot);
    }

    #[test]
    fn a_cache_bound_to_another_source_is_not_reused() {
        let mut library = Library::in_memory().unwrap();
        let mut state = State::load(&library).unwrap();
        let slot = state.add(&mut library, FIRST).unwrap();
        let CoreRepositorySyncOutcome::Updated { etag, snapshot } = updated(SECOND) else {
            unreachable!();
        };
        let mut record = Record::new(FIRST.into());
        record.etag = etag;
        record.last_synced = Some(1);
        record.snapshot = Some(Arc::new(snapshot));
        library.set_app_state(&slot_key(slot), &record).unwrap();

        let restored = State::load(&library).unwrap();
        let source = restored.sources[slot].as_ref().unwrap();
        assert!(source.record.etag.is_none());
        let row = source.view();
        assert_eq!(row.error, INVALID_CACHE);
        assert!(row.last_synced.is_empty());
    }

    #[test]
    fn queued_work_cannot_cross_a_disable_or_removal() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        let mut library = Library::in_memory().unwrap();
        let mut state = State::load(&library).unwrap();
        let slot = state.add(&mut library, FIRST).unwrap();

        attach_job(&mut state, slot, &runtime)
            .send(Ok(updated(FIRST)))
            .unwrap();
        assert!(state.syncing());
        state.toggle(&mut library, FIRST, false).unwrap();
        state.toggle(&mut library, FIRST, true).unwrap();
        assert!(!state.poll(&mut library));
        assert!(
            state.sources[slot]
                .as_ref()
                .unwrap()
                .record
                .snapshot
                .is_none()
        );

        let stale = attach_job(&mut state, slot, &runtime);
        state.remove(&mut library, FIRST).unwrap();
        state.add(&mut library, FIRST).unwrap();
        assert!(stale.send(Ok(updated(FIRST))).is_err());
        assert!(!state.poll(&mut library));
        let restored = State::load(&library).unwrap();
        assert_eq!(
            restored
                .view()
                .iter()
                .find(|row| row.id == FIRST)
                .unwrap()
                .status,
            "idle"
        );
    }
}
