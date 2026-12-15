//! Core source and release policy shared by native and browser transports.
use shinki_emu_manager_ui_slint::{
    CoreEngineViewModel, CoreImplementationViewModel, CoreViewModel, tr,
};
use shinki_emu_metadata::{
    CoreIdentity, OFFICIAL_CORE_REPOSITORY, RuntimeDescriptor, RuntimeRelease,
    canonical_core_source,
};
use shinki_emu_probe::engine_families;
use std::collections::BTreeSet;
use url::Url;
pub const MAX_SOURCES: usize = 8;
const MAX_URL_BYTES: usize = 2048;
pub fn third_party_url(raw: &str) -> Result<Url, String> {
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

pub fn admit_source<'a>(raw: &str, sources: impl Iterator<Item = &'a str>) -> Result<Url, String> {
    let url = third_party_url(raw)?;
    let mut count = 0;
    for existing in sources {
        if existing == url.as_str() {
            return Err(tr!("该软件源已存在。").into());
        }
        count += 1;
    }
    if count >= MAX_SOURCES {
        return Err(tr!("最多可添加 {n} 个第三方软件源。", n = MAX_SOURCES));
    }
    Ok(url)
}
pub fn newer_release(
    entry: &RuntimeRelease,
    version: &str,
    identity: Option<&CoreIdentity>,
) -> bool {
    super::release_order(
        (&entry.version, entry.identity.as_ref()),
        (version, identity),
    )
    .is_gt()
}
pub fn downloadable<'a>(
    entries: &'a [RuntimeRelease],
    target: &str,
    id: &str,
) -> Option<&'a RuntimeRelease> {
    entries
        .iter()
        .filter(|r| r.plugin_id == id && super::matches_target(r, target))
        .max_by(|a, b| super::order_releases(a, b))
}
pub fn apply_runtime(card: &mut CoreViewModel, runtime: &RuntimeDescriptor) {
    card.name.clone_from(&runtime.display_name);
    let families: BTreeSet<_> = runtime
        .implementations
        .iter()
        .map(|item| item.family_id.as_str())
        .collect();
    let mut names = Vec::new();
    for family in families {
        if let Some(label) = engine_families::label(family) {
            card.engine_ids.push(family.into());
            names.push(label);
            card.engines.push(CoreEngineViewModel {
                family_id: family.into(),
                name: label.into(),
                implementations: runtime
                    .implementations
                    .iter()
                    .filter(|item| item.family_id == family)
                    .map(|item| CoreImplementationViewModel {
                        id: item.plugin_id.clone(),
                        ..CoreImplementationViewModel::default()
                    })
                    .collect(),
            });
        } else {
            card.ignored_families.push(family.into());
        }
    }
    if let Some(family) = card.engine_ids.first() {
        card.engine_id.clone_from(family);
    }
    card.engine = names.join(" / ");
}

pub fn apply_upstream(card: &mut CoreViewModel, identity: Option<&CoreIdentity>) {
    if let Some(identity) = identity {
        let upstream = &identity.upstream;
        card.upstream_repo.clone_from(&upstream.repo);
        card.upstream_revision = format!("{} @ {}", upstream.ref_name, &upstream.commit[..8]);
        card.upstream_commit_url = format!("{}/commit/{}", upstream.repo, upstream.commit);
    }
}

pub fn batch_target(item: &CoreViewModel, running: bool) -> bool {
    !item.update_version.is_empty() && !running
}
pub fn removable_source(official: bool) -> Result<(), String> {
    if official {
        Err("SHINKI_EMU_CORE_SOURCE_OFFICIAL".into())
    } else {
        Ok(())
    }
}

/// Return the minimal change for a repository subscription. Transports
/// keep their cached snapshots and in-flight requests out of this layer.
pub fn subscription(
    action: &str,
    key: &str,
    builtin: &str,
    rows: &[serde_json::Value],
    origins: &[String],
) -> Result<serde_json::Value, String> {
    use serde_json::json;
    if action == "source" {
        let url = admit_source(
            key,
            rows.iter()
                .filter(|s| s["official"] != true && s["id"] != builtin)
                .filter_map(|s| s["url"].as_str()),
        )?;
        if url.as_str() == builtin {
            return Err(tr!("该软件源已存在。").into());
        }
        return Ok(
            json!({"insert":{"id":url.as_str(),"url":url.as_str(),"name":url.host_str(),"enabled":true}}),
        );
    }
    let row = rows
        .iter()
        .find(|s| s["id"] == key)
        .ok_or("SHINKI_EMU_CORE_SOURCE_UNKNOWN")?;
    match action {
        "forget" => {
            removable_source(row["official"] == true || key == builtin)?;
            if origins.iter().any(|s| s == key) {
                return Err("SHINKI_EMU_CORE_SOURCE_IN_USE".into());
            }
            Ok(json!({"remove":key}))
        }
        "enable" | "disable" => Ok(json!({"enabled":action=="enable"})),
        _ => Err("SHINKI_EMU_CORE_SOURCE_UNKNOWN".into()),
    }
}

/// Bind a local archive to the exact catalog revision, never by its filename.
pub fn identify_archive(
    sources: &[serde_json::Value],
    target: &str,
    size: u64,
    digest: &str,
) -> Result<(String, RuntimeRelease), String> {
    for source in sources.iter().filter(|s| s["enabled"] == true) {
        for value in source["entries"].as_array().into_iter().flatten() {
            if value["size"] != size || value["sha256"] != digest {
                continue;
            }
            let release: RuntimeRelease =
                serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
            release.validate().map_err(|e| e.to_string())?;
            if super::matches_target(&release, target) {
                return Ok((
                    source["id"]
                        .as_str()
                        .ok_or("SHINKI_EMU_CORE_SOURCE_UNKNOWN")?
                        .into(),
                    release,
                ));
            }
        }
    }
    Err(tr!("请从已启用的软件源选择与目录校验值一致的 Web 核心包。").into())
}

use shinki_emu_manager_ui_slint::{ChoiceViewModel, CoreBatchViewModel};
use std::collections::BTreeMap;
pub fn core_engine_choices() -> Vec<ChoiceViewModel> {
    let mut engines: Vec<_> = engine_families::entries()
        .iter()
        .map(|&(id, label)| ChoiceViewModel {
            id: id.into(),
            label: label.into(),
        })
        .collect();
    engines.sort_unstable_by(|a, b| a.label.cmp(&b.label).then_with(|| a.id.cmp(&b.id)));
    engines
}

/// One 全部更新 run: every member ends succeeded, failed or cancelled.
#[derive(Debug, Default)]
pub struct CoreBatch {
    pub members: BTreeMap<String, BatchMember>,
    pub succeeded: BTreeSet<String>,
    pub failed: BTreeSet<String>,
    pub cancelled: BTreeSet<String>,
    /// The end-of-run snackbar was shown.
    pub summarized: bool,
}

#[derive(Debug)]
pub struct BatchMember {
    pub source: String,
    pub size: u64,
}

impl CoreBatch {
    pub fn is_done(&self, plugin_id: &str) -> bool {
        self.succeeded.contains(plugin_id)
            || self.failed.contains(plugin_id)
            || self.cancelled.contains(plugin_id)
    }

    pub fn finished(&self) -> bool {
        self.members.keys().all(|id| self.is_done(id))
    }

    /// A failed or cancelled member retried on its own leaves the run.
    pub fn forget(&mut self, plugin_id: &str) {
        if self.failed.remove(plugin_id) || self.cancelled.remove(plugin_id) {
            self.members.remove(plugin_id);
        }
    }
}

impl CoreBatch {
    pub fn view(&self, progress: impl Fn(&str, &BatchMember) -> f64) -> CoreBatchViewModel {
        let batch = self;
        let count = |set: &BTreeSet<String>| i32::try_from(set.len()).unwrap_or(i32::MAX);
        let done: f64 = batch
            .members
            .iter()
            .map(|(id, member)| {
                if batch.is_done(id) {
                    return 1.0;
                }
                progress(id, member)
            })
            .sum();
        CoreBatchViewModel {
            state: if batch.finished() {
                "finished"
            } else {
                "running"
            }
            .into(),
            total: i32::try_from(batch.members.len()).unwrap_or(i32::MAX),
            succeeded: count(&batch.succeeded),
            failed: count(&batch.failed),
            cancelled: count(&batch.cancelled),
            progress: if batch.members.is_empty() {
                0.0
            } else {
                (done / batch.members.len() as f64).clamp(0.0, 1.0) as f32
            },
        }
    }
    pub fn new(targets: Vec<(String, String)>) -> Self {
        let members = targets
            .into_iter()
            .map(|(id, source)| (id, BatchMember { source, size: 0 }))
            .collect();
        Self {
            members,
            ..Default::default()
        }
    }
    pub fn retry(&self) -> Vec<(String, String)> {
        self.failed
            .iter()
            .map(|id| (id.clone(), self.members[id].source.clone()))
            .collect()
    }
    pub fn record(&mut self, id: &str, status: &str) {
        if self.is_done(id) || !self.members.contains_key(id) {
            return;
        }
        let target = match status {
            "success" => &mut self.succeeded,
            "cancel" => &mut self.cancelled,
            _ => &mut self.failed,
        };
        target.insert(id.to_owned());
    }
}

pub fn requires_confirmation(same_source: bool, local: bool, same_content: bool) -> bool {
    !same_source || (local && !same_content)
}
pub fn release_card(
    entry: &RuntimeRelease,
    installed: bool,
    replacement: bool,
    download: shinki_emu_manager_ui_slint::CoreDownloadViewModel,
) -> CoreViewModel {
    let mut card = CoreViewModel {
        id: entry.plugin_id.clone(),
        version: super::core_card_version(&entry.version, entry.identity.as_ref()),
        state: if installed { "installed" } else { "available" }.into(),
        replace_action: replacement,
        download,
        ..Default::default()
    };
    apply_runtime(&mut card, &entry.runtime);
    apply_upstream(&mut card, entry.identity.as_ref());
    if installed {
        for implementation in &entry.runtime.implementations {
            add_implementation(
                &mut card,
                &implementation.plugin_id,
                &implementation.family_id,
            )
        }
    }
    card
}
pub fn add_implementation(card: &mut CoreViewModel, logical: &str, id: &str) {
    if let Some(family) = engine_families::label(id) {
        card.implementations.push(ChoiceViewModel {
            id: logical.into(),
            label: format!("{family} · {logical}"),
        })
    }
}
fn core_state_rank(state: &str) -> u8 {
    match state {
        "failed" | "unavailable" => 0,
        "pending-install" | "pending-update" | "pending-removal" => 1,
        "loading" => 2,
        "loaded" => 3,
        "installed" => 4,
        _ => 5,
    }
}

pub fn sort_cards(items: &mut [CoreViewModel]) {
    items.sort_unstable_by(|a, b| {
        core_state_rank(&a.state)
            .cmp(&core_state_rank(&b.state))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.stem.cmp(&b.stem))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.origin_id.cmp(&b.origin_id))
    });
}
