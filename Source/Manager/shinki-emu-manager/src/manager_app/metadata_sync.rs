//! ShinkiEMU-metadata synchronization and the per-game views derived from it:
//! compatibility matching and the recommended configuration (and patch).

use super::*;
use crate::metadata_cache::{MetadataCatalog, MetadataSource};
use serde::{Deserialize, Serialize};
use shinki_emu_manager_ui_slint::tr;
use shinki_emu_manager_ui_slint::{CompatViewModel, NetworkViewModel};
use shinki_emu_metadata::{OFFICIAL_CORE_REPOSITORY, Preset, SyncOutcome};

pub(super) const METADATA_SYNC_KEY: &str = "metadata.v2.sync";
const REPORT_URL: &str =
    "https://github.com/Project-Shinkirou/shinki-metadata/issues/new?template=compatibility.yml";

fn host_compatibility_target() -> (&'static str, &'static str, &'static str) {
    let platform = if cfg!(target_env = "ohos") {
        "ohos"
    } else {
        std::env::consts::OS
    };
    let variant = if cfg!(all(
        target_os = "ios",
        any(target_abi = "sim", target_arch = "x86_64")
    )) {
        "simulator"
    } else if matches!(platform, "windows" | "linux" | "macos") {
        "desktop"
    } else {
        "device"
    };
    (platform, std::env::consts::ARCH, variant)
}

fn format_report_title(vn_id: &str, release_id: &str, emulator: &str) -> String {
    match (release_id.is_empty(), emulator.is_empty()) {
        (false, false) => format!("[Compatibility] {vn_id} ({release_id}) - {emulator}"),
        (true, false) => format!("[Compatibility] {vn_id} - {emulator}"),
        (false, true) => format!("[Compatibility] {vn_id} ({release_id})"),
        (true, true) => format!("[Compatibility] {vn_id}"),
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SyncRecord {
    pub(super) etag: Option<String>,
    pub(super) synced_at_unix_ms: Option<i64>,
}

#[derive(Debug, Default)]
pub(super) struct SyncState {
    pub(super) record: SyncRecord,
    pub(super) request: Option<String>,
    pub(super) error: Option<String>,
}

/// The release a game is matched by: the pinned rID, otherwise the only rID
/// recorded for its vID. `None` when undecided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CompatibilityMatch<'a> {
    NotLinked,
    ReleaseUndecided,
    NoEmulator { release_id: String },
    Found(&'a CompatibilityEntry),
    NoRecord { release_id: String },
}

impl ShinkiEmuManagerController {
    pub(super) fn vndb_id(
        identities: &[shinki_emu_manager_core::ExternalIdentityRecord],
    ) -> Option<&str> {
        identities
            .iter()
            .find(|identity| identity.provider == MetadataProviderId::Vndb.as_str())
            .map(|identity| identity.remote_id.as_str())
    }

    /// rID used for matching: the pinned one, or the only rID with records for
    /// this vID in either database.
    fn matched_release(&self, game_id: &str, vn_id: &str) -> Option<String> {
        if let Some(pinned) = self.pinned_releases.get(game_id) {
            return Some(pinned.release_id.clone());
        }
        let catalog = self.metadata_catalog.as_ref()?;
        let mut only: Option<&str> = None;
        for release_id in catalog
            .compatibility
            .entries
            .iter()
            .filter(|entry| entry.vn_id == vn_id)
            .map(|entry| entry.release_id.as_str())
            .chain(
                catalog
                    .presets
                    .entries
                    .iter()
                    .filter(|preset| preset.vn_id == vn_id)
                    .map(|preset| preset.release_id.as_str()),
            )
        {
            match only {
                None => only = Some(release_id),
                Some(prev) if prev == release_id => {}
                Some(_) => return None,
            }
        }
        only.map(str::to_owned)
    }

    fn game_emulator(&self, game_id: &str) -> Option<&str> {
        self.candidates
            .get(game_id)
            .map(|candidate| candidate.plugin_id.as_str())
    }

    pub(super) fn compatibility_match(
        &self,
        game_id: &str,
        identities: &[shinki_emu_manager_core::ExternalIdentityRecord],
    ) -> CompatibilityMatch<'_> {
        let Some(vn_id) = Self::vndb_id(identities) else {
            return CompatibilityMatch::NotLinked;
        };
        let Some(release_id) = self.matched_release(game_id, vn_id) else {
            return CompatibilityMatch::ReleaseUndecided;
        };
        let Some(emulator) = self.game_emulator(game_id) else {
            return CompatibilityMatch::NoEmulator { release_id };
        };
        let (platform, architecture, variant) = host_compatibility_target();
        match self.metadata_catalog.as_ref().and_then(|catalog| {
            catalog.compatibility.entry(
                vn_id,
                &release_id,
                emulator,
                platform,
                architecture,
                variant,
            )
        }) {
            Some(entry) => CompatibilityMatch::Found(entry),
            None => CompatibilityMatch::NoRecord { release_id },
        }
    }

    /// Card badge and filter value: the matched status, empty when unrated.
    pub(super) fn compatibility_status(
        &self,
        game_id: &str,
        identities: &[shinki_emu_manager_core::ExternalIdentityRecord],
    ) -> String {
        match self.compatibility_match(game_id, identities) {
            CompatibilityMatch::Found(entry) => entry.status.as_str().into(),
            _ => String::new(),
        }
    }

    pub(super) fn report_url(
        &self,
        game_id: &str,
        identities: &[shinki_emu_manager_core::ExternalIdentityRecord],
    ) -> String {
        let Some(vn_id) = Self::vndb_id(identities) else {
            return String::new();
        };
        let release_id = self.matched_release(game_id, vn_id).unwrap_or_default();
        let saved_emulator = self.saved_emulator(game_id).ok().flatten();
        let emulator = self
            .candidates
            .get(game_id)
            .map(|candidate| candidate.plugin_id.as_str())
            .or(saved_emulator.as_deref())
            .unwrap_or_default();
        let version = if emulator.is_empty() {
            ""
        } else {
            self.core_release(emulator).0
        };
        let (platform, architecture, variant) = host_compatibility_target();
        let title = format_report_title(vn_id, &release_id, emulator);
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        query.append_pair("title", &title);
        query.append_pair("vid", vn_id);
        if !release_id.is_empty() {
            query.append_pair("rid", &release_id);
        }
        if !emulator.is_empty() {
            query.append_pair("emulator", emulator);
        }
        query.append_pair("platform", platform);
        query.append_pair("architecture", architecture);
        query.append_pair("variant", variant);
        if !version.is_empty() {
            query.append_pair("emulator_version", version);
        }
        query.append_pair("manager_version", shinki_emu_manager::version());
        format!("{REPORT_URL}&{}", query.finish())
    }

    pub(super) fn compat_view(
        &self,
        game_id: &str,
        identities: &[shinki_emu_manager_core::ExternalIdentityRecord],
        now_ms: i64,
    ) -> CompatViewModel {
        let emulator_label = self
            .candidates
            .get(game_id)
            .map(|candidate| self.emulator_label(&candidate.plugin_id))
            .unwrap_or_default();
        let report_url = self.report_url(game_id, identities);
        let mut view = CompatViewModel {
            emulator_label,
            report_url,
            ..CompatViewModel::default()
        };
        match self.compatibility_match(game_id, identities) {
            CompatibilityMatch::NotLinked => view.hint = tr!("先关联 VNDB 作品").into(),
            CompatibilityMatch::ReleaseUndecided => {
                view.hint = tr!("选择发行版本以查看兼容性").into()
            }
            CompatibilityMatch::NoEmulator { release_id }
            | CompatibilityMatch::NoRecord { release_id } => view.release_id = release_id,
            CompatibilityMatch::Found(entry) => {
                view.status = entry.status.as_str().into();
                view.notes = entry.notes.clone().unwrap_or_default();
                view.updated = human_relative(entry.updated_at_unix_ms, now_ms);
                view.release_id.clone_from(&entry.release_id);
            }
        }
        view
    }

    /// Preset for the game's release and current emulator.
    pub(super) fn recommended_preset(&self, game_id: &str) -> Result<Option<&Preset>, String> {
        let identities = self
            .library
            .external_identities(game_id)
            .map_err(|error| error.to_string())?;
        let Some(vn_id) = Self::vndb_id(&identities) else {
            return Ok(None);
        };
        let (Some(release_id), Some(emulator)) = (
            self.matched_release(game_id, vn_id),
            self.game_emulator(game_id),
        ) else {
            return Ok(None);
        };
        Ok(self
            .metadata_catalog
            .as_ref()
            .and_then(|catalog| catalog.presets.preset(vn_id, &release_id, emulator)))
    }

    /// Write every preset entry as a game override. Any invalid entry restores
    /// the overrides stored before the call.
    pub(super) fn apply_recommended_config(
        &mut self,
        game_id: &str,
    ) -> Result<ManagerViewModel, String> {
        self.ensure_no_session()?;
        let preset = self
            .recommended_preset(game_id)?
            .cloned()
            .ok_or_else(|| "SHINKI_EMU_PRESET_UNAVAILABLE".to_owned())?;
        let plugin = preset.emulator.clone();
        let schema = self.registry.configuration(&plugin)?;
        let original = self
            .library
            .family_overrides(&plugin, game_id)
            .map_err(|error| error.to_string())?;
        let applied = preset.configuration.iter().try_for_each(|(field, raw)| {
            let entry =
                family_config::parse_config_entries(&schema, [(field.as_str(), raw.as_str())])?
                    .pop()
                    .ok_or_else(|| "SHINKI_EMU_PRESET_INVALID".to_owned())?;
            self.library
                .set_family_override(&plugin, game_id, &schema, entry)
                .map_err(|error| error.to_string())
        });
        if let Err(error) = applied {
            tracing::warn!(
                event = "shinki.emu.manager.preset_rejected",
                plugin_id = %plugin,
                diagnostic_code = %error
            );
            let restored = if original.is_empty() {
                self.library
                    .family_overrides(&plugin, game_id)
                    .map_err(|error| error.to_string())?
                    .into_iter()
                    .try_for_each(|entry| {
                        self.library
                            .remove_family_override(&plugin, game_id, &entry.id)
                            .map(drop)
                    })
            } else {
                self.library
                    .save_family_configuration(&plugin, game_id, &schema, &original)
            };
            restored.map_err(|error| error.to_string())?;
            return Err("SHINKI_EMU_PRESET_INVALID".into());
        }
        self.model()
    }

    /// Queue a metadata synchronization. Requires network permission.
    pub(super) fn sync_metadata(&mut self) -> Result<ManagerViewModel, String> {
        self.submit_metadata_sync()?;
        self.model()
    }

    pub(super) fn submit_metadata_sync(&mut self) -> Result<(), String> {
        if self.metadata_sync.request.is_some() {
            return Ok(());
        }
        let cached = self
            .metadata_catalog
            .as_ref()
            .filter(|catalog| {
                catalog.source == MetadataSource::Synchronized && catalog.runtime_cores.is_some()
            })
            .map(MetadataCatalog::cached_files)
            .unwrap_or_default();
        let etag = if cached.is_empty() {
            None
        } else {
            self.metadata_sync.record.etag.clone()
        };
        let request_id = self.next_metadata_id("sync")?;
        if let Err(error) = self.metadata.submit(MetadataCommand {
            request_id: request_id.clone(),
            case_identity: String::new(),
            provider: MetadataProviderId::Vndb,
            access_token: None,
            allow_sensitive_cover: false,
            kind: MetadataCommandKind::Sync {
                base_url: OFFICIAL_CORE_REPOSITORY.into(),
                etag,
                cached,
            },
        }) {
            self.record_sync_error(error);
            return Ok(());
        }
        self.pending_metadata.insert(
            request_id.clone(),
            PendingMetadata {
                game_id: None,
                fetching_releases: false,
            },
        );
        self.metadata_sync.request = Some(request_id);
        self.metadata_sync.error = None;
        Ok(())
    }

    pub(super) fn record_sync_error(&mut self, error: String) {
        tracing::warn!(event = "shinki.emu.metadata.sync_failed", diagnostic_code = %error);
        self.metadata_sync.error = Some(error);
    }

    pub(super) fn apply_sync_outcome(&mut self, outcome: SyncOutcome) -> Result<(), String> {
        let now = unix_time_ms()?;
        let etag = match outcome {
            SyncOutcome::Unchanged => self.metadata_sync.record.etag.clone(),
            SyncOutcome::Updated { index, etag, files } => {
                let current = self.metadata_catalog.as_ref().filter(|catalog| {
                    catalog.source == MetadataSource::Synchronized
                        && catalog.runtime_cores.is_some()
                });
                let catalog =
                    metadata_cache::store_runtime(&self.data_dir, current, &index, files)?;
                let changed = self
                    .metadata_catalog
                    .as_ref()
                    .is_none_or(|previous| previous.index != catalog.index);
                self.metadata_catalog = Some(catalog);
                if changed {
                    self.show_snackbar(tr!("元数据已更新"), None);
                }
                etag
            }
        };
        self.metadata_sync.record = SyncRecord {
            etag,
            synced_at_unix_ms: Some(now),
        };
        self.library
            .set_app_state(METADATA_SYNC_KEY, &self.metadata_sync.record)
            .map_err(|error| error.to_string())
    }

    pub(super) fn network_view(&self, now_ms: i64) -> NetworkViewModel {
        let sync_status = if self.metadata_sync.request.is_some() {
            tr!("正在同步…").into()
        } else if let Some(error) = &self.metadata_sync.error {
            tr!("同步失败：{error}", error = error)
        } else {
            match (
                &self.metadata_catalog,
                self.metadata_sync.record.synced_at_unix_ms,
            ) {
                (None, _) => tr!("未同步").into(),
                (Some(_), Some(synced)) => {
                    tr!("已同步 · {when}", when = human_relative(synced, now_ms))
                }
                (Some(catalog), None) if catalog.source == MetadataSource::Bundled => {
                    tr!("使用随包数据").into()
                }
                (Some(_), None) => tr!("使用本地缓存").into(),
            }
        };
        NetworkViewModel {
            syncing: self.metadata_sync.request.is_some(),
            sync_status,
            source: OFFICIAL_CORE_REPOSITORY.into(),
        }
    }

    pub(super) fn compatibility_summary(&self) -> String {
        match &self.metadata_catalog {
            Some(catalog) => tr!(
                "已收录 {records} 条兼容性记录、{presets} 份推荐配置",
                records = catalog.compatibility.entries.len(),
                presets = catalog.presets.entries.len()
            ),
            None => tr!("未同步").into(),
        }
    }
}

#[cfg(test)]
mod report_url_tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn report_title_formats_available_identifiers() {
        assert_eq!(
            format_report_title("v17", "r1234", "crysirror-siglus"),
            "[Compatibility] v17 (r1234) - crysirror-siglus"
        );
        assert_eq!(
            format_report_title("v17", "", "crysirror-siglus"),
            "[Compatibility] v17 - crysirror-siglus"
        );
        assert_eq!(
            format_report_title("v17", "r1234", ""),
            "[Compatibility] v17 (r1234)"
        );
        assert_eq!(format_report_title("v17", "", ""), "[Compatibility] v17");
    }

    #[test]
    fn report_url_encodes_all_autofill_fields_and_skips_empty_optional_fields() {
        let root = tempfile::tempdir().unwrap();
        let mut app = ShinkiEmuManagerController::open_library(
            root.path().to_owned(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        app.candidates.insert(
            "g1".into(),
            recognition::Candidate {
                plugin_id: "crysirror-siglus".into(),
                family_id: "siglus".into(),
            },
        );
        app.pinned_releases.insert(
            "g1".into(),
            GameRelease {
                release_id: "r1234".into(),
                title: "Original".into(),
            },
        );
        let identities = [shinki_emu_manager_core::ExternalIdentityRecord {
            game_id: "g1".into(),
            provider: MetadataProviderId::Vndb.as_str().into(),
            remote_id: "v17".into(),
            provenance: "test".into(),
            linked_at_unix_ms: 0,
        }];
        let raw = app.report_url("g1", &identities);
        let parsed = url::Url::parse(&raw).unwrap();
        let params: BTreeMap<String, String> = parsed.query_pairs().into_owned().collect();
        let (platform, architecture, variant) = host_compatibility_target();
        assert_eq!(params.get("template").map(String::as_str), Some("compatibility.yml"));
        assert_eq!(
            params.get("title").map(String::as_str),
            Some("[Compatibility] v17 (r1234) - crysirror-siglus")
        );
        assert_eq!(params.get("vid").map(String::as_str), Some("v17"));
        assert_eq!(params.get("rid").map(String::as_str), Some("r1234"));
        assert_eq!(params.get("emulator").map(String::as_str), Some("crysirror-siglus"));
        assert_eq!(params.get("platform").map(String::as_str), Some(platform));
        assert_eq!(params.get("architecture").map(String::as_str), Some(architecture));
        assert_eq!(params.get("variant").map(String::as_str), Some(variant));
        assert_eq!(
            params.get("manager_version").map(String::as_str),
            Some(shinki_emu_manager::version())
        );
        assert!(!params.contains_key("emulator_version"));
    }
}

