use super::*;
use crate::core_download::Phase;
use crate::core_package::{
    self, CorePackageV2, InstallIntent, InstallSource, PendingKind, ReplacementConsent,
};
use shinki_emu_manager::diagnostics;
use shinki_emu_manager_core::{
    FamilyCapability, FamilyExtension, INDEPENDENT_FAMILY_ABI_FINGERPRINT, engine_families,
};
use shinki_emu_manager_ui_slint::tr;
use shinki_emu_manager_ui_slint::{
    ChoiceViewModel, CoreBatchViewModel, CoreDownloadViewModel, CoreReplacementViewModel,
    CoreViewModel, CoresViewModel, describe_error,
};
use shinki_emu_metadata::{CoreIdentity, RuntimeDescriptor, RuntimeRelease, target_platform};
use std::cmp::Ordering;
use std::io::{self, Read, Seek, SeekFrom};

/// One 全部更新 run: every member ends succeeded, failed or cancelled.
#[derive(Debug, Default)]
pub(super) struct CoreBatch {
    members: BTreeMap<String, BatchMember>,
    succeeded: BTreeSet<String>,
    failed: BTreeSet<String>,
    cancelled: BTreeSet<String>,
    /// The end-of-run snackbar was shown.
    summarized: bool,
}

#[derive(Debug)]
struct BatchMember {
    source: String,
    size: u64,
}

impl CoreBatch {
    fn is_done(&self, plugin_id: &str) -> bool {
        self.succeeded.contains(plugin_id)
            || self.failed.contains(plugin_id)
            || self.cancelled.contains(plugin_id)
    }

    fn finished(&self) -> bool {
        self.members.keys().all(|id| self.is_done(id))
    }

    /// A failed or cancelled member retried on its own leaves the run.
    fn forget(&mut self, plugin_id: &str) {
        if self.failed.remove(plugin_id) || self.cancelled.remove(plugin_id) {
            self.members.remove(plugin_id);
        }
    }
}

fn phase_name(phase: Phase) -> &'static str {
    match phase {
        Phase::Queued => "queued",
        Phase::Downloading => "downloading",
        Phase::Verifying => "verifying",
        Phase::Installing => "installing",
    }
}

/// Online core install and update in this build. The Cargo feature
/// `no-core-download` turns it off; iOS and OHOS never download cores.
pub(super) const fn online_core_downloads() -> bool {
    !cfg!(any(
        feature = "no-core-download",
        target_os = "ios",
        target_env = "ohos"
    ))
}

fn require_online_core_downloads() -> Result<(), String> {
    if online_core_downloads() {
        Ok(())
    } else {
        Err("SHINKI_EMU_CORE_DOWNLOAD_DISABLED".into())
    }
}

pub(super) fn core_engine_choices() -> Vec<ChoiceViewModel> {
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

fn local_core_installs() -> bool {
    !cfg!(any(target_os = "ios", target_env = "ohos"))
        && target_platform(env!("SHINKI_EMU_BUILD_TARGET")).is_some()
}

const OFFICIAL: &str = "official";
const REPLACE_REQUIRED: &str = "SHINKI_EMU_CORE_INSTALL_REPLACE_REQUIRED";
const INSTALL_COLLISION: &str = "SHINKI_EMU_CORE_INSTALL_COLLISION";
const NOT_AVAILABLE: &str = "SHINKI_EMU_CORE_NOT_AVAILABLE";

fn source_id(source: &InstallSource) -> &str {
    match source {
        InstallSource::Local => "",
        InstallSource::Official => OFFICIAL,
        InstallSource::ThirdParty(url) => url,
    }
}

fn online_source(id: &str) -> Result<InstallSource, String> {
    if id == OFFICIAL {
        Ok(InstallSource::Official)
    } else {
        InstallSource::third_party(id)
    }
}

fn source_kind(source: Option<&InstallSource>) -> &'static str {
    match source {
        None => "bundled",
        Some(InstallSource::Local) => "local",
        Some(InstallSource::Official) => "official",
        Some(InstallSource::ThirdParty(_)) => "third-party",
    }
}

fn apply_core_source(card: &mut CoreViewModel, source: Option<&InstallSource>) {
    card.source = source_kind(source).into();
    card.origin_kind.clone_from(&card.source);
    card.origin_id = source.map_or("", source_id).into();
    card.origin_label = match source {
        Some(InstallSource::Official) => tr!("ShinkiEMU 官方源").into(),
        Some(InstallSource::ThirdParty(url)) => url.strip_prefix("https://").unwrap_or(url).into(),
        _ => String::new(),
    };
}

fn apply_runtime(card: &mut CoreViewModel, runtime: &RuntimeDescriptor) {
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
        } else {
            card.ignored_families.push(family.into());
        }
    }
    if let Some(family) = card.engine_ids.first() {
        card.engine_id.clone_from(family);
    }
    card.engine = names.join(" / ");
}

fn apply_package(card: &mut CoreViewModel, package: &CorePackageV2) {
    apply_runtime(card, &package.manifest.runtime);
    apply_core_source(card, Some(&package.receipt.source));
    card.version = core_card_version(
        &package.manifest.version,
        package.manifest.identity.as_ref(),
    );
}

enum ReplacementInput {
    Local(PathBuf),
    Online {
        source: InstallSource,
        release: Box<RuntimeRelease>,
    },
}

struct IncomingPackage<'a> {
    package_id: &'a str,
    runtime: &'a RuntimeDescriptor,
    version: &'a str,
    identity: Option<&'a CoreIdentity>,
    archive_sha256: &'a str,
    source: &'a InstallSource,
}

pub(super) struct PendingReplacement {
    input: ReplacementInput,
    consent: ReplacementConsent,
    view: CoreReplacementViewModel,
}

#[derive(Default)]
struct InstallSlots {
    installed: Option<CorePackageV2>,
    pending: Option<CorePackageV2>,
}

impl InstallSlots {
    fn read(cores: &Path, package_id: &str) -> Result<Self, String> {
        // Capture both receipts together. The installer compares the exact
        // receipts again when it takes the installation lock to stage.
        let _lock = core_package::lock_install();
        let pending = cores.join(core_package::PENDING);
        let mut slots = Self::default();
        for (path, slot) in [
            (cores, &mut slots.installed),
            (&pending, &mut slots.pending),
        ] {
            core_package::check_directory_if_present(path)?;
            let entries = match fs::read_dir(path) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.to_string()),
            };
            for entry in entries {
                let entry = entry.map_err(|error| error.to_string())?;
                if entry
                    .file_name()
                    .to_str()
                    .is_none_or(|name| name.starts_with('.'))
                {
                    continue;
                }
                if let Ok(package) = core_package::read_package_v2(&entry.path())
                    && package.receipt.plugin_id == package_id
                    && slot.replace(package).is_some()
                {
                    return Err(format!("{INSTALL_COLLISION}: {package_id}"));
                }
            }
        }
        Ok(slots)
    }

    fn records(&self) -> impl Iterator<Item = &CorePackageV2> {
        self.installed.iter().chain(&self.pending)
    }

    fn needs_replacement(&self, source: &InstallSource, archive_sha256: &str) -> bool {
        if self.pending.as_ref().is_some_and(|package| {
            &package.receipt.source == source
                && package.receipt.archive_sha256 == archive_sha256
                && package
                    .receipt
                    .is_authorized_against(self.installed.as_ref().map(|package| &package.receipt))
        }) {
            return false;
        }
        self.records().any(|package| {
            &package.receipt.source != source
                || (*source == InstallSource::Local
                    && package.receipt.archive_sha256 != archive_sha256)
        })
    }

    fn replacement(
        &self,
        input: ReplacementInput,
        incoming: IncomingPackage<'_>,
    ) -> PendingReplacement {
        let origin = |source: &InstallSource| match source {
            InstallSource::Local => (tr!("本地导入"), "".to_owned()),
            InstallSource::Official => (
                tr!("官方源"),
                shinki_emu_metadata::OFFICIAL_CORE_REPOSITORY.to_owned(),
            ),
            InstallSource::ThirdParty(url) => (tr!("第三方源"), url.clone()),
        };
        let current = self
            .installed
            .as_ref()
            .or(self.pending.as_ref())
            .expect("replacement has a previous receipt");
        let (current_origin, current_origin_url) = origin(&current.receipt.source);
        let (incoming_origin, incoming_origin_url) = origin(incoming.source);
        let note = self
            .pending
            .as_ref()
            .filter(|_| self.installed.is_some())
            .map_or_else(String::new, |pending| {
                let (label, url) = origin(&pending.receipt.source);
                let version = core_card_version(
                    &pending.manifest.version,
                    pending.manifest.identity.as_ref(),
                );
                let pending_label = tr!("待更新");
                let source = if url.is_empty() {
                    label.to_owned()
                } else {
                    format!("{label} ({url})")
                };
                format!("{pending_label}: {source} · {version}")
            });
        PendingReplacement {
            input,
            consent: ReplacementConsent::new(
                incoming.archive_sha256,
                self.installed.as_ref().map(|item| &item.receipt),
                self.pending.as_ref().map(|item| &item.receipt),
            ),
            view: CoreReplacementViewModel {
                package_id: incoming.package_id.into(),
                display_name: incoming.runtime.display_name.clone(),
                current_origin: current_origin.into(),
                current_origin_url,
                current_version: core_card_version(
                    &current.manifest.version,
                    current.manifest.identity.as_ref(),
                ),
                incoming_origin: incoming_origin.into(),
                incoming_origin_url,
                incoming_version: core_card_version(incoming.version, incoming.identity),
                note,
            },
        }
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

fn capability_label(capability: FamilyCapability) -> &'static str {
    match capability {
        FamilyCapability::CpuFrame => tr!("软件渲染"),
        FamilyCapability::RenderExtent => tr!("可调渲染分辨率"),
        FamilyCapability::TextReplacement => tr!("实时翻译"),
        FamilyCapability::AsyncTextReplacement => tr!("非阻塞翻译"),
        FamilyCapability::NativeScriptIdentity => tr!("原生脚本存档隔离"),
        FamilyCapability::ConfiguredFontPriority => tr!("优先使用配置字体"),
        FamilyCapability::NativeEmbeddedText => tr!("原生内嵌译文"),
        FamilyCapability::NativeNameResources => tr!("原生姓名资源"),
        FamilyCapability::AuthoredGalleryClip => tr!("鉴赏图层裁剪"),
    }
}

fn extension_label(extension: FamilyExtension) -> &'static str {
    match extension {
        FamilyExtension::ModuleOwner => tr!("跨会话资源复用"),
        FamilyExtension::SessionMenu => tr!("会话菜单"),
        FamilyExtension::ConfigPaths => tr!("配置路径校验"),
        FamilyExtension::PatchTransform => tr!("离线补丁转换"),
        FamilyExtension::InputPointerCancel => tr!("指针取消输入"),
        FamilyExtension::AndroidContext => tr!("Android 上下文"),
    }
}

/// Short commits only in the Manager's core list. The identity still owns
/// the full commits used to compare versions, select packages, and verify installs.
fn core_card_version(version: &str, identity: Option<&CoreIdentity>) -> String {
    let Some(identity) = identity else {
        return version.to_owned();
    };
    format!(
        "{}@{} (adapter {})",
        identity.upstream.ref_name,
        &identity.upstream.commit[..8],
        &identity.adapter.commit[..8],
    )
}

fn release_matches_target(entry: &RuntimeRelease) -> bool {
    entry.runtime.target == env!("SHINKI_EMU_BUILD_TARGET")
        && target_platform(&entry.runtime.target) == Some(entry.platform.as_str())
        && entry.abi == INDEPENDENT_FAMILY_ABI_FINGERPRINT
        && entry
            .runtime
            .implementations
            .iter()
            .any(|item| engine_families::label(&item.family_id).is_some())
}

fn release_order(
    left: (&str, Option<&CoreIdentity>),
    right: (&str, Option<&CoreIdentity>),
) -> Ordering {
    match (left.1, right.1) {
        (Some(left), Some(right)) => left.release_sequence.cmp(&right.release_sequence),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => match (
            semver::Version::parse(left.0),
            semver::Version::parse(right.0),
        ) {
            (Ok(left), Ok(right)) => left.cmp_precedence(&right),
            _ => Ordering::Equal,
        },
    }
}

fn order_releases(left: &RuntimeRelease, right: &RuntimeRelease) -> Ordering {
    release_order(
        (&left.version, left.identity.as_ref()),
        (&right.version, right.identity.as_ref()),
    )
    .then_with(|| left.version.cmp(&right.version))
}

fn newer_release(entry: &RuntimeRelease, installed: &recognition::InstalledCore) -> bool {
    release_order(
        (&entry.version, entry.identity.as_ref()),
        (&installed.version, installed.identity.as_ref()),
    )
    .is_gt()
}

fn usable_native_ids<'a>(
    inventory: &'a recognition::RuntimeInventory,
    installed: &'a recognition::InstalledCore,
) -> impl Iterator<Item = &'a str> {
    installed.runtime.implementations.iter().filter_map(|item| {
        inventory
            .resolve(&item.plugin_id)
            .is_some_and(|(owner, _)| owner.package_id == installed.package_id)
            .then_some(item.plugin_id.as_str())
    })
}

impl ShinkiEmuManagerController {
    fn cores_dir(&self) -> Result<PathBuf, String> {
        core_directory(&self.data_dir)
    }

    fn online_feeds(&self) -> impl Iterator<Item = (&str, &[RuntimeRelease])> {
        let enabled = self.core_sources.official_enabled();
        self.metadata_catalog
            .as_ref()
            .filter(|_| enabled)
            .and_then(|catalog| catalog.runtime_cores.as_ref())
            .map(|repository| (OFFICIAL, repository.entries.as_slice()))
            .into_iter()
            .chain(self.core_sources.entries())
    }

    fn latest_core_releases(&self) -> BTreeMap<&str, BTreeMap<&str, &RuntimeRelease>> {
        if !online_core_downloads() {
            return BTreeMap::new();
        }
        self.online_feeds()
            .map(|(origin, entries)| {
                let mut latest = BTreeMap::<&str, &RuntimeRelease>::new();
                for entry in entries.iter().filter(|entry| release_matches_target(entry)) {
                    latest
                        .entry(entry.plugin_id.as_str())
                        .and_modify(|previous| {
                            if order_releases(entry, previous).is_gt() {
                                *previous = entry;
                            }
                        })
                        .or_insert(entry);
                }
                (origin, latest)
            })
            .collect()
    }

    fn downloadable_core(&self, package_id: &str, source: &str) -> Option<&RuntimeRelease> {
        if !online_core_downloads() {
            return None;
        }
        self.online_feeds()
            .find(|(id, _)| *id == source)?
            .1
            .iter()
            .filter(|entry| entry.plugin_id == package_id && release_matches_target(entry))
            .max_by(|left, right| order_releases(left, right))
    }

    pub(super) fn core_release(&self, plugin_id: &str) -> (&str, Option<&CoreIdentity>) {
        self.registry
            .installed()
            .resolve(plugin_id)
            .map_or(("", None), |(core, _)| {
                (core.version.as_str(), core.identity.as_ref())
            })
    }

    /// Loaded, installed-but-unloaded, failed, pending and online-available cores.
    pub(super) fn cores_view(&self) -> Result<CoresViewModel, String> {
        let cores = self.cores_dir()?;
        let local_install = local_core_installs();
        let pending = if local_install {
            core_package::pending_entries(&cores)?
        } else {
            BTreeMap::new()
        };
        let releases = self.latest_core_releases();
        let staged: BTreeMap<_, _> = pending
            .iter()
            .filter(|(_, kind)| **kind == PendingKind::Install)
            .map(|(stem, _)| {
                (
                    stem.as_str(),
                    core_package::read_package_v2(&cores.join(core_package::PENDING).join(stem))
                        .ok(),
                )
            })
            .collect();
        let inventory = self.registry.installed();
        let mut items = Vec::new();
        let mut installed_paths = BTreeSet::new();
        let mut readonly_stems = BTreeSet::new();
        let staged_by_id: BTreeMap<_, _> = staged
            .iter()
            .filter_map(|(&stem, package)| {
                package
                    .as_ref()
                    .map(|package| (package.receipt.plugin_id.as_str(), (stem, package)))
            })
            .collect();
        let mut shown_stages = BTreeSet::new();
        let mut blocked = BTreeSet::new();
        for (id, installed) in inventory.packages() {
            let bundled = installed.bundled();
            let source = installed.source();
            let stem = installed
                .standalone
                .as_ref()
                .map_or("", |package| package.receipt.stem.as_str());
            let path = installed.library.parent();
            installed_paths.extend(path);
            let writable =
                local_install && !bundled && path.and_then(Path::parent) == Some(cores.as_path());
            if !writable && !stem.is_empty() {
                readonly_stems.insert(stem);
            }
            let staged_update = if writable {
                staged_by_id
                    .get(id.as_str())
                    .copied()
                    .filter(|(stem, _)| !self.plugin_errors.contains_key(*stem))
            } else {
                None
            };
            let logical_ids: Vec<_> = usable_native_ids(inventory, installed).collect();
            let loading = self
                .native_action
                .as_ref()
                .is_some_and(|action| logical_ids.contains(&action.plugin_id()));
            let failure = logical_ids
                .iter()
                .find_map(|logical| self.native_failures.get(*logical));
            let loaded = logical_ids
                .iter()
                .any(|logical| self.registry.descriptor(logical).is_some());
            let removing = writable && pending.get(stem) == Some(&PendingKind::Remove);
            let state = if removing {
                "pending-removal"
            } else if staged_update.is_some() {
                "pending-update"
            } else if loading {
                "loading"
            } else if loaded {
                "loaded"
            } else if failure.is_some() {
                "failed"
            } else {
                "installed"
            };
            let origin = source.map_or("", source_id);
            let update_version = if writable
                && !origin.is_empty()
                && !staged_by_id.contains_key(id.as_str())
                && matches!(state, "installed" | "loaded")
            {
                releases
                    .get(origin)
                    .and_then(|packages| packages.get(id.as_str()))
                    .filter(|entry| newer_release(entry, installed))
                    .map(|entry| core_card_version(&entry.version, entry.identity.as_ref()))
                    .unwrap_or_default()
            } else {
                String::new()
            };
            let staged_update = staged_update.filter(|_| !removing);
            let card_stem = if let Some((next, _)) = staged_update {
                shown_stages.insert(next);
                next
            } else {
                stem
            };
            let mut card = CoreViewModel {
                id: id.clone(),
                stem: card_stem.into(),
                state: state.into(),
                message: failure.cloned().unwrap_or_default(),
                removable: writable
                    && matches!(state, "pending-update" | "installed" | "loaded" | "failed"),
                update_version,
                download: self.download_view(id, origin),
                ..CoreViewModel::default()
            };
            if let Some((_, package)) = staged_update {
                apply_package(&mut card, package);
            } else {
                apply_runtime(&mut card, &installed.runtime);
                apply_core_source(&mut card, source);
                card.version = core_card_version(&installed.version, installed.identity.as_ref());
            }
            for logical in logical_ids.into_iter().filter(|_| staged_update.is_none()) {
                let (_, implementation) =
                    inventory.resolve(logical).expect("resolved implementation");
                let family = engine_families::label(&implementation.family_id)
                    .expect("known implementation");
                card.implementations.push(ChoiceViewModel {
                    id: logical.into(),
                    label: format!("{family} · {logical}"),
                });
                if let Some(descriptor) = self.registry.descriptor(logical) {
                    for label in descriptor
                        .capabilities
                        .iter()
                        .copied()
                        .map(capability_label)
                    {
                        if !card.capabilities.iter().any(|existing| existing == label) {
                            card.capabilities.push(label.into());
                        }
                    }
                }
                for label in self
                    .registry
                    .extensions(logical)
                    .iter()
                    .copied()
                    .map(extension_label)
                {
                    if !card.extensions.iter().any(|existing| existing == label) {
                        card.extensions.push(label.into());
                    }
                }
            }
            if !writable || removing {
                blocked.insert(id.clone());
            }
            items.push(card);
        }
        for directory in recognition::directories(&self.data_dir)? {
            for entry in fs::read_dir(&directory).map_err(|error| error.to_string())? {
                let entry = entry.map_err(|error| error.to_string())?;
                let Some(stem) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                let path = entry.path();
                if directory == cores && readonly_stems.contains(stem.as_str()) {
                    continue;
                }
                if stem.starts_with('.')
                    || installed_paths.contains(path.as_path())
                    || (directory == cores && self.plugin_errors.contains_key(&stem))
                    || !entry
                        .file_type()
                        .map_err(|error| error.to_string())?
                        .is_dir()
                {
                    continue;
                }
                let removing =
                    directory == cores && pending.get(&stem) == Some(&PendingKind::Remove);
                let mut card = CoreViewModel {
                    name: stem.clone(),
                    state: if removing {
                        "pending-removal"
                    } else {
                        "unavailable"
                    }
                    .into(),
                    message: describe_error("SHINKI_EMU_CORE_PACKAGE_MANIFEST").title,
                    removable: directory == cores && !removing,
                    stem,
                    ..CoreViewModel::default()
                };
                apply_core_source(
                    &mut card,
                    (directory == cores).then_some(&InstallSource::Local),
                );
                if let Ok(package) = core_package::read_package_v2(&path) {
                    blocked.insert(package.receipt.plugin_id.clone());
                    apply_package(&mut card, &package);
                    card.state = if removing {
                        "pending-removal"
                    } else {
                        "failed"
                    }
                    .into();
                    card.message = describe_error(INSTALL_COLLISION).title;
                }
                items.push(card);
            }
        }
        if local_install {
            for (stem, raw) in &self.plugin_errors {
                let kind = pending.get(stem);
                let package = if kind == Some(&PendingKind::Install) {
                    staged.get(stem.as_str()).and_then(Option::as_ref)
                } else {
                    None
                };
                let live = cores.join(stem);
                let mut card = CoreViewModel {
                    stem: stem.clone(),
                    name: stem.clone(),
                    state: if kind == Some(&PendingKind::Remove) {
                        "pending-removal"
                    } else {
                        "failed"
                    }
                    .into(),
                    message: describe_error(raw).title,
                    removable: kind == Some(&PendingKind::Install)
                        || (kind != Some(&PendingKind::Remove)
                            && !installed_paths.contains(live.as_path())
                            && live.is_dir()),
                    ..CoreViewModel::default()
                };
                apply_core_source(&mut card, Some(&InstallSource::Local));
                if let Some(package) = package {
                    apply_package(&mut card, package);
                }
                items.push(card);
            }
        }
        for (stem, package) in &staged {
            if shown_stages.contains(*stem) || self.plugin_errors.contains_key(*stem) {
                continue;
            }
            let mut card = CoreViewModel {
                name: (*stem).into(),
                stem: (*stem).into(),
                state: "pending-install".into(),
                removable: true,
                ..CoreViewModel::default()
            };
            apply_core_source(&mut card, Some(&InstallSource::Local));
            if let Some(package) = package {
                card.id.clone_from(&package.receipt.plugin_id);
                apply_package(&mut card, package);
            }
            items.push(card);
        }
        let updates_available = items
            .iter()
            .filter(|item| !item.update_version.is_empty())
            .count();
        let update_all_count = items
            .iter()
            .filter(|item| self.can_batch_update(item))
            .count();
        for (origin, packages) in releases {
            let source = online_source(origin)?;
            for (id, entry) in packages {
                if blocked.contains(id) {
                    continue;
                }
                let installed = inventory.packages().get(id);
                let staged_source = staged_by_id
                    .get(id)
                    .map(|(_, package)| &package.receipt.source);
                if installed.is_some_and(|core| core.source() == Some(&source))
                    || staged_source == Some(&source)
                {
                    continue;
                }
                let mut card = CoreViewModel {
                    id: id.into(),
                    version: core_card_version(&entry.version, entry.identity.as_ref()),
                    state: "available".into(),
                    replace_action: installed.is_some() || staged_source.is_some(),
                    download: self.download_view(id, origin),
                    ..CoreViewModel::default()
                };
                apply_runtime(&mut card, &entry.runtime);
                apply_core_source(&mut card, Some(&source));
                items.push(card);
            }
        }
        let mut sources = if online_core_downloads() {
            self.core_sources.view()
        } else {
            Vec::new()
        };
        let official_sync =
            self.core_sources.official_enabled() && self.metadata_sync.request.is_some();
        if let Some(official) = sources
            .iter_mut()
            .find(|source| source.official && source.enabled)
        {
            let repository = self
                .metadata_catalog
                .as_ref()
                .and_then(|catalog| catalog.runtime_cores.as_ref());
            if let Some(repository) = repository {
                official.core_count = i32::try_from(
                    repository
                        .entries
                        .iter()
                        .filter(|entry| release_matches_target(entry))
                        .map(|entry| entry.plugin_id.as_str())
                        .collect::<BTreeSet<_>>()
                        .len(),
                )
                .unwrap_or(i32::MAX);
                official.last_synced = self
                    .metadata_sync
                    .record
                    .synced_at_unix_ms
                    .map(local_time_label)
                    .unwrap_or_default();
            }
            official.status = if official_sync {
                "syncing"
            } else if self.metadata_sync.error.is_some() {
                "error"
            } else if repository.is_some() {
                "ready"
            } else {
                "idle"
            }
            .into();
            if !official_sync {
                official.error = self
                    .metadata_sync
                    .error
                    .as_deref()
                    .map(|error| describe_error(error).title)
                    .unwrap_or_default();
            }
        }
        items.sort_unstable_by(|a, b| {
            core_state_rank(&a.state)
                .cmp(&core_state_rank(&b.state))
                .then_with(|| a.name.cmp(&b.name))
                .then_with(|| a.stem.cmp(&b.stem))
                .then_with(|| a.id.cmp(&b.id))
                .then_with(|| a.origin_id.cmp(&b.origin_id))
        });
        Ok(CoresViewModel {
            items,
            engines: core_engine_choices(),
            restart_required: self.staged_cores_need_restart()
                && pending
                    .keys()
                    .any(|stem| !self.plugin_errors.contains_key(stem)),
            updates_available: i32::try_from(updates_available).unwrap_or(i32::MAX),
            update_all_count: i32::try_from(update_all_count).unwrap_or(i32::MAX),
            online_downloads: online_core_downloads(),
            local_install,
            sources_syncing: online_core_downloads()
                && (official_sync || self.core_sources.syncing()),
            sources,
            source_error: self.core_sources.error().into(),
            source_added: self.core_sources.added(),
            pending_replacement: self
                .core_replacement
                .as_ref()
                .map(|pending| pending.view.clone())
                .unwrap_or_default(),
            batch: self.batch_view(),
            ..CoresViewModel::default()
        })
    }

    fn staged_cores_need_restart(&self) -> bool {
        cfg!(target_os = "android") || self.cores_started()
    }

    /// Stage a user-selected core ZIP independently of the download catalog.
    pub(super) fn install_core(&mut self, source: &Path) -> Result<ManagerViewModel, String> {
        if self.core_replacement.is_some() {
            return Err(REPLACE_REQUIRED.into());
        }
        if !source
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            return Err("SHINKI_EMU_CORE_PACKAGE_FORMAT".into());
        }
        let cores = self.cores_dir()?;
        let preview = core_package::preview_local_package_v2(source, &cores)?;
        let manifest = &preview.manifest;
        self.require_writable_package(&cores, &manifest.plugin_id)?;
        let slots = InstallSlots::read(&cores, &manifest.plugin_id)?;
        if slots.needs_replacement(&InstallSource::Local, &preview.archive_sha256) {
            self.core_replacement = Some(slots.replacement(
                ReplacementInput::Local(source.to_owned()),
                IncomingPackage {
                    package_id: &manifest.plugin_id,
                    runtime: &manifest.runtime,
                    version: &manifest.version,
                    identity: manifest.identity.as_ref(),
                    archive_sha256: &preview.archive_sha256,
                    source: &InstallSource::Local,
                },
            ));
        } else {
            self.stage_local(
                source,
                InstallIntent::InstallPreviewed(preview.archive_sha256),
            )?;
            self.forget_batch_member(&manifest.plugin_id);
        }
        self.model()
    }

    fn stage_local(&mut self, archive: &Path, intent: InstallIntent) -> Result<(), String> {
        let package = core_package::stage_package_v2(archive, &self.cores_dir()?, InstallSource::Local, intent, None)
            .inspect_err(|error| {
                tracing::warn!(event = "shinki.emu.manager.core_install_failed", diagnostic_code = %error);
            })?;
        self.plugin_errors.remove(&package.receipt.stem);
        self.core_failures.remove(&package.receipt.plugin_id);
        self.core_download_sources
            .remove(&package.receipt.plugin_id);
        Ok(())
    }

    fn require_writable_package(&self, cores: &Path, package_id: &str) -> Result<(), String> {
        if self.core_downloads.is_running(package_id) {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_PENDING".into());
        }
        if self
            .registry
            .installed()
            .packages()
            .get(package_id)
            .is_some_and(|package| {
                package.bundled() || package.library.parent().and_then(Path::parent) != Some(cores)
            })
        {
            return Err(format!("{INSTALL_COLLISION}: {package_id}"));
        }
        Ok(())
    }

    fn download_view(&self, plugin_id: &str, origin: &str) -> CoreDownloadViewModel {
        if self
            .core_download_sources
            .get(plugin_id)
            .is_none_or(|source| source != origin)
        {
            return CoreDownloadViewModel::default();
        }
        if let Some(progress) = self.core_downloads.progress(plugin_id) {
            return CoreDownloadViewModel {
                phase: phase_name(progress.phase).into(),
                received: progress.received,
                total: progress.total,
                bytes_per_second: progress.bytes_per_second,
                error: String::new(),
            };
        }
        self.core_failures
            .get(plugin_id)
            .map(|raw| {
                let message = describe_error(raw);
                CoreDownloadViewModel {
                    phase: "failed".into(),
                    error: if message.detail.is_empty() {
                        message.title
                    } else {
                        format!("{}\n{}", message.title, message.detail)
                    },
                    ..CoreDownloadViewModel::default()
                }
            })
            .unwrap_or_default()
    }

    fn batch_view(&self) -> CoreBatchViewModel {
        let Some(batch) = &self.core_batch else {
            return CoreBatchViewModel::default();
        };
        let count = |set: &BTreeSet<String>| i32::try_from(set.len()).unwrap_or(i32::MAX);
        let done: f64 = batch
            .members
            .iter()
            .map(|(id, member)| {
                if batch.is_done(id) {
                    return 1.0;
                }
                match self.core_downloads.progress(id) {
                    Some(progress)
                        if matches!(progress.phase, Phase::Verifying | Phase::Installing) =>
                    {
                        1.0
                    }
                    Some(progress) if member.size > 0 => {
                        progress.received as f64 / member.size as f64
                    }
                    _ => 0.0,
                }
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

    fn queue_core_download(
        &mut self,
        entry: RuntimeRelease,
        source: InstallSource,
        intent: InstallIntent,
    ) -> Result<u64, String> {
        require_online_core_downloads()?;
        let wake = self
            .host_wake
            .clone()
            .ok_or("SHINKI_EMU_HOST_WAKE_REQUIRED")?;
        let size = entry.size;
        let cores = self.cores_dir()?;
        let package_id = entry.plugin_id.clone();
        let origin = source_id(&source).to_owned();
        self.core_downloads
            .start(entry, source, intent, cores, wake)?;
        self.core_download_sources
            .insert(package_id.clone(), origin);
        self.core_failures.remove(&package_id);
        Ok(size)
    }

    /// Install, update, or ask to replace the package from the selected source.
    pub(super) fn install_online_core(
        &mut self,
        package_id: &str,
        origin: &str,
    ) -> Result<ManagerViewModel, String> {
        require_online_core_downloads()?;
        if self.core_replacement.is_some() {
            return Err(REPLACE_REQUIRED.into());
        }
        let source = online_source(origin)?;
        let entry = self
            .downloadable_core(package_id, source_id(&source))
            .cloned()
            .ok_or(NOT_AVAILABLE)?;
        let cores = self.cores_dir()?;
        self.require_writable_package(&cores, package_id)?;
        let slots = InstallSlots::read(&cores, package_id)?;
        if slots.needs_replacement(&source, &entry.sha256) {
            let replacement = slots.replacement(
                ReplacementInput::Online {
                    source: source.clone(),
                    release: Box::new(entry.clone()),
                },
                IncomingPackage {
                    package_id,
                    runtime: &entry.runtime,
                    version: &entry.version,
                    identity: entry.identity.as_ref(),
                    archive_sha256: &entry.sha256,
                    source: &source,
                },
            );
            self.core_replacement = Some(replacement);
        } else {
            self.queue_core_download(entry, source, InstallIntent::Install)?;
            self.forget_batch_member(package_id);
        }
        self.model()
    }

    pub(super) fn confirm_core_replacement(&mut self) -> Result<ManagerViewModel, String> {
        let Some(PendingReplacement {
            input,
            consent,
            view,
        }) = self.core_replacement.take()
        else {
            return self.model();
        };
        let package_id = &view.package_id;
        let intent = InstallIntent::Replace(consent);
        self.require_writable_package(&self.cores_dir()?, package_id)?;
        match input {
            ReplacementInput::Local(archive) => self.stage_local(&archive, intent)?,
            ReplacementInput::Online { source, release } => {
                // Do not fetch a different release or a now-disabled/removed source.
                if self.downloadable_core(package_id, source_id(&source)) != Some(release.as_ref())
                {
                    return Err(NOT_AVAILABLE.into());
                }
                self.queue_core_download(*release, source, intent)?;
            }
        }
        self.forget_batch_member(package_id);
        self.model()
    }

    pub(super) fn cancel_core_replacement(&mut self) -> Result<ManagerViewModel, String> {
        self.core_replacement = None;
        self.model()
    }

    fn forget_batch_member(&mut self, package_id: &str) {
        if let Some(batch) = &mut self.core_batch {
            batch.forget(package_id);
            if batch.members.is_empty() {
                self.core_batch = None;
            }
        }
    }

    fn can_batch_update(&self, item: &CoreViewModel) -> bool {
        !item.update_version.is_empty() && !self.core_downloads.is_running(&item.id)
    }

    /// The currently installed source and package must still match the batch choice.
    fn start_batch_update(&mut self, package_id: &str, origin: &str) -> Result<u64, String> {
        let cores = self.cores_dir()?;
        self.require_writable_package(&cores, package_id)?;
        let source = online_source(origin)?;
        let entry = self
            .downloadable_core(package_id, origin)
            .cloned()
            .ok_or(NOT_AVAILABLE)?;
        let slots = InstallSlots::read(&cores, package_id)?;
        let installed = slots.installed.as_ref().ok_or(NOT_AVAILABLE)?;
        if installed.receipt.source != source
            || slots.pending.is_some()
            || core_package::pending_entries(&cores)?.get(&installed.receipt.stem)
                == Some(&PendingKind::Remove)
            || !release_order(
                (&entry.version, entry.identity.as_ref()),
                (
                    &installed.manifest.version,
                    installed.manifest.identity.as_ref(),
                ),
            )
            .is_gt()
        {
            return Err(NOT_AVAILABLE.into());
        }
        self.queue_core_download(entry, source, InstallIntent::Install)
    }

    /// Download every installed core that has a newer release, at most
    /// `core_download::MAX_PARALLEL` at a time.
    pub(super) fn update_all_cores(&mut self) -> Result<ManagerViewModel, String> {
        require_online_core_downloads()?;
        if self
            .core_batch
            .as_ref()
            .is_some_and(|batch| !batch.finished())
        {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_PENDING".into());
        }
        let targets = self
            .cores_view()?
            .items
            .into_iter()
            .filter(|item| self.can_batch_update(item))
            .map(|item| (item.id, item.origin_id))
            .collect();
        self.start_core_batch(targets)
    }

    /// Start a new run with the failed members of the last one.
    pub(super) fn retry_failed_cores(&mut self) -> Result<ManagerViewModel, String> {
        require_online_core_downloads()?;
        let failed = self
            .core_batch
            .as_ref()
            .filter(|batch| batch.finished())
            .map(|batch| {
                batch
                    .failed
                    .iter()
                    .map(|id| (id.clone(), batch.members[id].source.clone()))
                    .collect()
            })
            .unwrap_or_default();
        self.start_core_batch(failed)
    }

    fn start_core_batch(
        &mut self,
        targets: Vec<(String, String)>,
    ) -> Result<ManagerViewModel, String> {
        if targets.is_empty() {
            return Err("SHINKI_EMU_CORE_NO_UPDATES".into());
        }
        let mut batch = CoreBatch::default();
        for (id, source) in targets {
            let size = match self.start_batch_update(&id, &source) {
                Ok(size) => size,
                Err(error) => {
                    batch.failed.insert(id.clone());
                    if !self.core_downloads.is_running(&id) {
                        self.core_download_sources
                            .insert(id.clone(), source.clone());
                        self.core_failures.insert(id.clone(), error);
                    }
                    0
                }
            };
            batch.members.insert(id, BatchMember { source, size });
        }
        tracing::info!(
            event = "shinki.emu.manager.core_batch_started",
            cores = batch.members.len()
        );
        self.core_batch = Some(batch);
        self.summarize_core_batch();
        self.model()
    }

    pub(super) fn cancel_core_download(
        &mut self,
        plugin_id: &str,
    ) -> Result<ManagerViewModel, String> {
        if self.core_downloads.cancel(plugin_id)? {
            self.core_download_sources.remove(plugin_id);
            match &mut self.core_batch {
                Some(batch)
                    if batch.members.contains_key(plugin_id) && !batch.is_done(plugin_id) =>
                {
                    batch.cancelled.insert(plugin_id.into());
                    self.summarize_core_batch();
                }
                _ => self.show_snackbar(tr!("已取消下载"), None),
            }
        }
        self.model()
    }

    /// Cancel every member still queued or transferring; members already
    /// being installed finish normally.
    pub(super) fn cancel_core_batch(&mut self) -> Result<ManagerViewModel, String> {
        let running: Vec<String> = self
            .core_batch
            .as_ref()
            .map(|batch| {
                batch
                    .members
                    .keys()
                    .filter(|id| !batch.is_done(id))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        for plugin_id in running {
            if self.core_downloads.cancel(&plugin_id).unwrap_or(false) {
                self.core_download_sources.remove(&plugin_id);
                if let Some(batch) = &mut self.core_batch {
                    batch.cancelled.insert(plugin_id);
                }
            }
        }
        self.summarize_core_batch();
        self.model()
    }

    /// Hide the summary of a finished run.
    pub(super) fn dismiss_core_batch(&mut self) -> Result<ManagerViewModel, String> {
        if self.core_batch.as_ref().is_some_and(CoreBatch::finished) {
            self.core_batch = None;
        }
        self.model()
    }

    /// Collect finished downloads; true while anything changed or runs.
    pub(super) fn poll_core_downloads(&mut self) -> bool {
        let finished = self.core_downloads.finished();
        let changed = !finished.is_empty() || !self.core_downloads.is_idle();
        let restart_required = self.staged_cores_need_restart();
        for done in finished {
            let batch = self.core_batch.as_mut().filter(|batch| {
                batch.members.contains_key(&done.plugin_id) && !batch.is_done(&done.plugin_id)
            });
            match done.result {
                Ok(stem) => {
                    self.core_failures.remove(&done.plugin_id);
                    self.core_download_sources.remove(&done.plugin_id);
                    self.plugin_errors.remove(&stem);
                    tracing::info!(
                        event = "shinki.emu.manager.core_staged",
                        core = %stem,
                        version = %done.version
                    );
                    match batch {
                        Some(batch) => {
                            batch.succeeded.insert(done.plugin_id);
                        }
                        None if restart_required => self.show_snackbar(
                            tr!("核心已下载，重启后生效"),
                            Some(snackbar::SnackbarAction::Restart),
                        ),
                        None => self.show_snackbar(tr!("核心已下载"), None),
                    }
                }
                Err(error) => {
                    let title = describe_error(&error).title;
                    self.core_failures.insert(done.plugin_id.clone(), error);
                    match batch {
                        Some(batch) => {
                            batch.failed.insert(done.plugin_id);
                        }
                        None => self.show_snackbar(title, None),
                    }
                }
            }
        }
        self.summarize_core_batch();
        changed
    }

    /// One snackbar per finished run, offering a single restart.
    fn summarize_core_batch(&mut self) {
        let Some(batch) = &mut self.core_batch else {
            return;
        };
        if batch.summarized || !batch.finished() {
            return;
        }
        batch.summarized = true;
        let (succeeded, failed) = (batch.succeeded.len(), batch.failed.len());
        tracing::info!(
            event = "shinki.emu.manager.core_batch_finished",
            succeeded,
            failed,
            cancelled = batch.cancelled.len()
        );
        let text = match (succeeded, failed) {
            (0, 0) => tr!("已取消全部更新").to_owned(),
            (_, 0) => tr!("已更新 {count} 个核心，重启后生效", count = succeeded),
            (0, _) => tr!("{count} 个核心更新失败，可以在核心页重试", count = failed),
            _ => tr!(
                "已更新 {succeeded} 个核心，{failed} 个失败",
                succeeded = succeeded,
                failed = failed
            ),
        };
        let action = (succeeded > 0).then_some(snackbar::SnackbarAction::Restart);
        self.show_snackbar(text, action);
    }

    /// Cancel a pending install, or mark an installed user core for removal.
    pub(super) fn uninstall_core(&mut self, stem: &str) -> Result<ManagerViewModel, String> {
        let view = self.cores_view()?;
        let card = view
            .items
            .iter()
            .find(|item| !stem.is_empty() && item.stem == stem && item.removable)
            .ok_or("SHINKI_EMU_CORE_UNINSTALL_BUNDLED")?;
        if !card.id.is_empty() && self.core_downloads.is_running(&card.id) {
            return Err("SHINKI_EMU_CORE_DOWNLOAD_PENDING".into());
        }
        let cores = self.cores_dir()?;
        let staged = cores.join(core_package::PENDING).join(stem);
        let installed = cores.join(stem);
        let rejected_stage = self.plugin_errors.contains_key(stem);
        let staged = fs::symlink_metadata(staged).is_ok_and(|metadata| metadata.is_dir());
        let installed = fs::symlink_metadata(installed).is_ok_and(|metadata| metadata.is_dir());
        if staged
            && (matches!(card.state.as_str(), "pending-install" | "pending-update")
                || !installed
                || rejected_stage)
        {
            core_package::cancel_pending_install(&cores, stem)?;
            self.plugin_errors.remove(stem);
        } else if installed {
            core_package::mark_removal(&cores, stem)?;
        } else {
            return Err("SHINKI_EMU_CORE_UNINSTALL_BUNDLED".into());
        }
        self.model()
    }

    /// Filter diagnostics directly by directory stem, or by ID for a bundled
    /// core without a package directory. An empty filter returns all logs.
    pub(super) fn log_text(&self, core: &str) -> Result<(String, usize), String> {
        const MAX_LINES: usize = 200;
        // Keep the snapshot small enough to copy through Android's clipboard service.
        let mut remaining = 256 * 1024;
        let mut lines = Vec::new();
        let directory = self.data_dir.join("diagnostics");
        for archive in 0..=diagnostics::ARCHIVES {
            let name = if archive == 0 {
                diagnostics::FILE_NAME.to_owned()
            } else {
                format!("{}.{archive}", diagnostics::FILE_NAME)
            };
            let tail = read_log_tail(&directory.join(name), &mut remaining)
                .map_err(|_| "SHINKI_EMU_LOG_READ")?;
            lines.extend(
                tail.rsplit(|&byte| byte == b'\n')
                    .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
                    .filter(|value| core.is_empty() || log_matches_core(value, core))
                    .take(MAX_LINES - lines.len())
                    .map(|value| render_log_line(&value)),
            );
            if remaining == 0 || lines.len() == MAX_LINES {
                break;
            }
        }
        Ok((lines.join("\n"), lines.len()))
    }

    pub(super) fn engine_action(&mut self, control: u32) -> Result<(), String> {
        let (epoch, plugin_id) = {
            let active = self
                .active
                .as_ref()
                .filter(|active| active.opened && active.closing.is_none())
                .ok_or_else(|| "SHINKI_EMU_ENGINE_ACTION_UNAVAILABLE".to_owned())?;
            let plugin_id = self
                .candidates
                .get(&active.game_id)
                .map(|candidate| candidate.plugin_id.clone())
                .ok_or_else(|| "SHINKI_EMU_ENGINE_ACTION_UNAVAILABLE".to_owned())?;
            (active.epoch, plugin_id)
        };
        let listed = self.registry.core_metadata().any(|meta| {
            meta.descriptor.plugin_id == plugin_id
                && meta.menu.iter().any(|item| item.control == control)
        });
        if !listed {
            return Err("SHINKI_EMU_ENGINE_ACTION_UNAVAILABLE".into());
        }
        self.action_message.clear();
        self.registry.action(epoch, control)
    }
}

fn log_event(value: &serde_json::Value) -> Option<&str> {
    value
        .get("event")
        .and_then(serde_json::Value::as_str)
        .or_else(|| {
            value
                .get("fields")
                .and_then(|fields| fields.get("event"))
                .and_then(serde_json::Value::as_str)
        })
}

fn log_fields(value: &serde_json::Value) -> Option<&serde_json::Value> {
    value.get("fields")
}

fn json_contains_core(value: &serde_json::Value, core: &str) -> bool {
    match value {
        serde_json::Value::String(text) => text_mentions_core(text, core),
        serde_json::Value::Array(items) => items.iter().any(|item| json_contains_core(item, core)),
        serde_json::Value::Object(map) => map.values().any(|item| json_contains_core(item, core)),
        _ => false,
    }
}

fn text_mentions_core(text: &str, core: &str) -> bool {
    text.split(|ch: char| !(ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_')))
        .any(|word| {
            let word = word.trim_end_matches('.');
            word == core
                || [".dll", ".so", ".dylib", ".remove"]
                    .into_iter()
                    .any(|suffix| word.strip_suffix(suffix) == Some(core))
        })
}

fn read_log_tail(path: &Path, remaining: &mut u64) -> io::Result<Vec<u8>> {
    let mut file = match fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let end = file.metadata()?.len();
    let size = end.min(*remaining);
    file.seek(SeekFrom::Start(end - size))?;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size).read_to_end(&mut bytes)?;
    *remaining -= size;
    if let Some(last) = bytes.iter().rposition(|&byte| byte == b'\n') {
        bytes.truncate(last);
    } else {
        bytes.clear();
    }
    if end > size {
        let start = bytes
            .iter()
            .position(|&byte| byte == b'\n')
            .map_or(bytes.len(), |i| i + 1);
        bytes.drain(..start);
    }
    Ok(bytes)
}

fn log_matches_core(value: &serde_json::Value, core: &str) -> bool {
    log_event(value).is_some_and(|event| event.contains(core))
        || log_fields(value).is_some_and(|fields| json_contains_core(fields, core))
}

fn render_field_value(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn render_log_line(value: &serde_json::Value) -> String {
    let timestamp = value
        .get("timestamp")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let stamp = timestamp.replace('T', " ");
    let level = value
        .get("level")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_ascii_uppercase();
    let event = log_event(value).unwrap_or("");
    let mut pairs = Vec::new();
    if let Some(fields) = log_fields(value).and_then(serde_json::Value::as_object) {
        let mut keys: Vec<_> = fields.keys().cloned().collect();
        keys.sort();
        for key in keys {
            if let Some(field) = fields.get(&key) {
                pairs.push(format!("{key}={}", render_field_value(field)));
            }
        }
    }
    let rendered = format!("{stamp} {level} {event}");
    if pairs.is_empty() {
        rendered
    } else {
        format!("{rendered} {}", pairs.join(" "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(not(feature = "no-core-download"))]
    fn cores_view_lists_online_cores_and_gates_downloads() {
        let root = tempfile::tempdir().unwrap();
        let mut app = ShinkiEmuManagerController::open_library(
            root.path().into(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        let id = "example.bundle";
        let mut entry = official_entry(id, "0.2.0", b"package");
        entry.runtime.display_name = "Published core name".into();
        entry.runtime.implementations = [
            ("example.fvp", "fvp"),
            ("example.musica", "musica"),
            ("example.unknown", "future-engine"),
        ]
        .into_iter()
        .map(
            |(plugin_id, family_id)| shinki_emu_metadata::CoreImplementation {
                plugin_id: plugin_id.into(),
                family_id: family_id.into(),
            },
        )
        .collect();
        let mut latest = entry.clone();
        latest.version = "0.10.0".into();
        let mut wrong_target = latest.clone();
        wrong_target.version = "1.0.0".into();
        wrong_target.runtime.target = "aarch64-apple-ios".into();
        set_official(&mut app, vec![latest, wrong_target, entry]);
        let online = item(&app, id);
        assert_eq!(
            (online.state.as_str(), online.origin_id.as_str()),
            ("available", OFFICIAL)
        );
        assert_eq!(online.name, "Published core name");
        assert_eq!(online.engine_ids, ["fvp", "musica"]);
        assert_eq!(online.ignored_families, ["future-engine"]);
        assert_eq!(online.version, "0.10.0");
        assert_eq!(app.cores_view().unwrap().updates_available, 0);
        assert_eq!(
            app.install_online_core("example.fvp", OFFICIAL)
                .unwrap_err(),
            NOT_AVAILABLE
        );
    }

    #[test]
    fn log_text_filters_by_core_and_counts_all() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("diagnostics");
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join(diagnostics::FILE_NAME),
            concat!(
                r#"{"timestamp":"2024-01-02T03:04:05.000Z","level":"INFO","event":"alpha","fields":{"x":"1"}}"#,
                "\n",
                r#"{"timestamp":"2024-01-02T03:04:06.000Z","level":"ERROR","event":"plugin","fields":{"core":"shinki_emu_rfvp.dll"}}"#,
                "\n",
                r#"{"timestamp":"2024-01-02T03:04:07.000Z","level":"WARN","event":"gamma","fields":{"y":"2"}}"#,
                "\n",
            ),
        )
        .unwrap();
        let app = ShinkiEmuManagerController::open_library(
            root.path().into(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        let (_, count) = app.log_text("shinki_emu_rfvp.dll").unwrap();
        assert_eq!(count, 1);
        let archive = directory.join(format!("{}.1", diagnostics::FILE_NAME));
        fs::write(archive, "{\"event\":\"archived\"}\n").unwrap();
        let (log, count_all) = app.log_text("").unwrap();
        assert_eq!(count_all, 4);
        assert!(log.lines().next().unwrap().contains("gamma"));
        assert!(log.lines().last().unwrap().contains("archived"));
    }

    use crate::core_download::{
        CoreDownloads,
        tests::{Served, runtime_entry, runtime_package_for, serve},
    };
    use shinki_emu_metadata::{CORE_REPOSITORY_SCHEMA, CoreRepository};

    #[cfg(not(feature = "no-core-download"))]
    const THIRD_PARTY: &str = "https://example.test/cores/";
    #[cfg(not(feature = "no-core-download"))]
    const MIRROR: &str = "https://example.test/mirror/";

    fn official_entry(id: &str, version: &str, bytes: &[u8]) -> RuntimeRelease {
        let mut entry = runtime_entry(id, bytes);
        let repo = "https://github.com/Project-Shinkirou/ShinkiEMU";
        entry.version = version.into();
        entry.release_tag = format!("core-fixture-v{version}");
        entry.url = format!("{repo}/releases/download/{}/core.zip", entry.release_tag);
        entry.repo = Some(repo.into());
        entry
    }

    fn set_official(app: &mut ShinkiEmuManagerController, entries: Vec<RuntimeRelease>) {
        let mut catalog = crate::metadata_cache::tests::sample_catalog(&app.data_dir);
        catalog.runtime_cores = Some(CoreRepository {
            schema: CORE_REPOSITORY_SCHEMA.into(),
            entries,
        });
        app.metadata_catalog = Some(catalog);
    }

    fn package_version(id: &str, stem: &str, version: &str) -> Vec<u8> {
        use std::io::{Cursor, Write};

        let original = runtime_package_for(id, stem);
        let mut original = zip::ZipArchive::new(Cursor::new(original)).unwrap();
        let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for index in 0..original.len() {
            let mut file = original.by_index(index).unwrap();
            let mut bytes = Vec::new();
            file.read_to_end(&mut bytes).unwrap();
            let name = file.name().unwrap();
            if name == core_package::CORE_MANIFEST {
                let mut manifest: core_package::CoreManifestV2 =
                    serde_json::from_slice(&bytes).unwrap();
                manifest.version = version.into();
                bytes = serde_json::to_vec(&manifest).unwrap();
            }
            output
                .start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            output.write_all(&bytes).unwrap();
        }
        output.finish().unwrap().into_inner()
    }

    const PLUGINS: [(&str, &str); 3] = [
        ("rfvp", "shinki_emu_alpha"),
        ("siglus_rs", "shinki_emu_beta"),
        ("ethornell-rs", "shinki_emu_gamma"),
    ];

    /// A controller whose catalog lists the three fixture cores and whose
    /// downloads come from memory.
    fn online_app(root: &Path) -> (ShinkiEmuManagerController, BTreeMap<String, Vec<u8>>) {
        let mut app =
            ShinkiEmuManagerController::open_library(root.into(), FrameMailbox::new(), Vec::new())
                .unwrap();
        let packages: BTreeMap<String, Vec<u8>> = PLUGINS
            .iter()
            .map(|(id, stem)| ((*id).to_owned(), runtime_package_for(id, stem)))
            .collect();
        set_official(
            &mut app,
            packages
                .iter()
                .map(|(id, bytes)| official_entry(id, "0.2.0", bytes))
                .collect(),
        );
        app.host_wake = Some(std::sync::Arc::new(|| {}));
        (app, packages)
    }

    #[cfg(not(feature = "no-core-download"))]
    fn batch_app(root: &Path) -> (ShinkiEmuManagerController, BTreeMap<String, Vec<u8>>) {
        let (mut app, _) = online_app(root);
        let cores = root.join("cores");
        for (id, stem) in PLUGINS {
            let package = runtime_package_for(id, stem);
            let (source, release) = if id == PLUGINS[2].0 {
                (
                    online_source(THIRD_PARTY).unwrap(),
                    runtime_entry(id, &package),
                )
            } else {
                (
                    InstallSource::Official,
                    official_entry(id, "0.2.0", &package),
                )
            };
            stage_as(root, &package, source, Some(&release));
        }
        assert!(core_package::apply_pending_v2(&cores).is_empty());
        app.registry.scan_installed_for_test(&[cores]);
        let packages: BTreeMap<_, _> = PLUGINS
            .iter()
            .map(|(id, stem)| ((*id).to_owned(), package_version(id, stem, "0.3.0")))
            .collect();
        set_official(
            &mut app,
            packages
                .iter()
                .map(|(id, bytes)| official_entry(id, "0.3.0", bytes))
                .collect(),
        );
        let id = PLUGINS[2].0;
        let mut release = runtime_entry(id, &packages[id]);
        release.version = "0.3.0".into();
        release.release_tag = "core-fixture-v0.3.0".into();
        app.core_sources
            .set_entries_for_test(THIRD_PARTY, vec![release]);
        (app, packages)
    }

    /// Poll until every download ended and its result was applied.
    fn settle(app: &mut ShinkiEmuManagerController) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let changed = app.poll_core_downloads();
            if !changed && app.core_downloads.is_idle() {
                break;
            }
            assert!(Instant::now() < deadline, "downloads did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn item(app: &ShinkiEmuManagerController, id: &str) -> CoreViewModel {
        app.cores_view()
            .unwrap()
            .items
            .into_iter()
            .filter(|item| item.id == id)
            .min_by_key(|item| item.state == "available")
            .unwrap()
    }

    #[test]
    fn supported_engine_choices_include_known_families_before_core_startup() {
        let choices = core_engine_choices();
        let label = |id: &str| {
            choices
                .iter()
                .find(|choice| choice.id == id)
                .map(|choice| choice.label.as_str())
        };
        assert_eq!(
            choices
                .iter()
                .map(|choice| &choice.id)
                .collect::<BTreeSet<_>>()
                .len(),
            choices.len()
        );
        assert_eq!(label("musica"), Some("Musica"));
        assert_eq!(label("fvp"), Some("FVP"));
        assert_eq!(label("krkr"), Some("KiriKiri"));
        assert_eq!(label("future_engine"), None);
    }

    #[test]
    #[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
    fn offline_core_list_keeps_unknown_packages_and_orders_pending_rows() {
        let root = tempfile::tempdir().unwrap();
        let mut app = ShinkiEmuManagerController::open_library(
            root.path().into(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        app.metadata_catalog = None;
        assert!(!app.cores_started());
        let initial = app.cores_view().unwrap();
        assert!(initial.items.is_empty());
        assert_eq!(
            initial
                .engines
                .iter()
                .find(|engine| engine.id == "fvp")
                .unwrap()
                .label,
            "FVP"
        );

        let unknown_stem = "shinki_emu_unknown";
        fs::create_dir(root.path().join("cores").join(unknown_stem)).unwrap();
        let (id, stem) = PLUGINS[0];
        stage_fixture(root.path(), id, stem);
        let view = app.cores_view().unwrap();
        assert_eq!(view.engines, initial.engines);
        let unknown = view
            .items
            .iter()
            .find(|item| item.stem == unknown_stem)
            .unwrap();
        let pending = view.items.iter().find(|item| item.stem == stem).unwrap();
        assert_eq!(
            (unknown.state.as_str(), unknown.engine_id.as_str()),
            ("unavailable", "")
        );
        assert!(unknown.removable);
        assert_eq!(
            (
                pending.stem.as_str(),
                pending.state.as_str(),
                pending.engine_id.as_str(),
                pending.engine.as_str()
            ),
            (stem, "pending-install", "fvp", "FVP")
        );
    }

    #[test]
    fn installed_mixed_package_routes_card_actions_by_logical_id() {
        let root = tempfile::tempdir().unwrap();
        let package = "demo.runtime";
        super::recognition_tests::install_fixture(
            root.path(),
            package,
            "mixed",
            &[
                ("demo.fvp", "fvp"),
                ("demo.musica", "musica"),
                ("demo.other", "future-engine"),
            ],
            &core_package::tests::host_test_library(),
        );
        let app = ShinkiEmuManagerController::open_library(
            root.path().into(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        let card = item(&app, package);
        assert_eq!(card.engine_ids, ["fvp", "musica"]);
        assert_eq!(card.ignored_families, ["future-engine"]);
        assert_eq!(
            card.implementations
                .iter()
                .map(|choice| choice.id.as_str())
                .collect::<Vec<_>>(),
            ["demo.fvp", "demo.musica"]
        );
        assert_eq!(app.core_release(package).0, "");
        assert_eq!(app.core_release("demo.fvp").0, "0.2.0");
    }

    #[test]
    fn core_cards_shorten_only_validated_commit_fields() {
        use shinki_emu_metadata::{AdapterIdentity, UpstreamIdentity, UpstreamRefKind};

        let mut identity = CoreIdentity {
            upstream: UpstreamIdentity {
                repo: "https://github.com/upstream/engine".into(),
                ref_kind: UpstreamRefKind::Tag,
                ref_name: "v0.6.1-beta.12".into(),
                commit: "02c366a518d278eb4c2746c107baea061203c98d".into(),
            },
            adapter: AdapterIdentity {
                repo: "https://github.com/Project-Shinkirou/engine".into(),
                branch: "android/runtime".into(),
                commit: "e83a23bf7d03a36b5d3d53e2dc1752fd5f428dd1".into(),
            },
            release_sequence: 17,
        };
        identity.validate().unwrap();
        let original = identity.version();
        assert_eq!(
            core_card_version(&original, Some(&identity)),
            "v0.6.1-beta.12@02c366a5 (adapter e83a23bf)"
        );
        assert_eq!(identity.version(), original);

        identity.upstream.ref_kind = UpstreamRefKind::Branch;
        identity.upstream.ref_name = "feature/02c366a518d278eb".into();
        identity.validate().unwrap();
        assert_eq!(
            core_card_version(&identity.version(), Some(&identity)),
            "feature/02c366a518d278eb@02c366a5 (adapter e83a23bf)"
        );
        let semver = "0.6.1-beta.12+e83a23bf7d03a36b";
        assert_eq!(core_card_version(semver, None), semver);
    }

    #[test]
    fn restart_applies_install_update_and_removal_before_prepare() {
        let root = tempfile::tempdir().unwrap();
        let (id, stem) = PLUGINS[0];
        let archive = root.path().join("official.zip");
        let package = runtime_package_for(id, stem);
        let open = || {
            ShinkiEmuManagerController::open_library(
                root.path().into(),
                FrameMailbox::new(),
                Vec::new(),
            )
            .unwrap()
        };
        let mut app = open();
        let cores = root.path().join("cores");
        fs::write(&archive, &package).unwrap();
        app.metadata_catalog = None;
        let bare = root
            .path()
            .join(format!("{stem}.{}", env::consts::DLL_EXTENSION));
        fs::write(&bare, b"unidentified library bytes").unwrap();
        assert!(app.install_core(&bare).is_err());
        fs::write(&archive, b"not a zip").unwrap();
        assert!(
            app.install_core(&archive).is_err(),
            "invalid ZIP cannot be staged"
        );
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());
        fs::write(&archive, &package).unwrap();
        app.install_core(&archive).unwrap();
        assert_eq!(item(&app, id).state, "pending-install");
        drop(app);

        let mut app = open();
        assert!(!app.cores_started());
        assert_eq!(item(&app, id).state, "installed");
        assert!(!app.cores_view().unwrap().restart_required);
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());
        assert_eq!(
            fs::read(
                cores
                    .join(stem)
                    .join(format!("{stem}.{}", env::consts::DLL_EXTENSION))
            )
            .unwrap(),
            core_package::tests::host_test_library(),
        );

        let update = package_version(id, stem, "0.3.0");
        fs::write(&archive, &update).unwrap();
        app.install_core(&archive).unwrap();
        assert_eq!(item(&app, id).state, "installed");
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());
        let consent = app.cores_view().unwrap().pending_replacement;
        assert_eq!(
            (
                consent.current_version.as_str(),
                consent.incoming_version.as_str()
            ),
            ("0.2.0", "0.3.0")
        );
        app.confirm_core_replacement().unwrap();
        assert_eq!(item(&app, id).state, "pending-update");
        app.install_core(&archive).unwrap();
        assert!(
            app.cores_view()
                .unwrap()
                .pending_replacement
                .package_id
                .is_empty()
        );
        app.uninstall_core(stem).unwrap();
        assert_eq!(item(&app, id).version, "0.2.0");
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());
        app.install_core(&archive).unwrap();
        app.confirm_core_replacement().unwrap();
        drop(app);

        let mut app = open();
        let installed = item(&app, id);
        assert_eq!(installed.state, "installed");
        assert_eq!(installed.version, "0.3.0");
        assert!(!app.cores_started());
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());

        app.uninstall_core(&installed.stem).unwrap();
        assert_eq!(item(&app, id).state, "pending-removal");
        drop(app);
        let app = open();
        assert!(!cores.join(stem).exists());
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());
        assert!(
            !app.cores_view()
                .unwrap()
                .items
                .iter()
                .any(|item| item.id == id)
        );
    }

    fn stage_fixture(root: &Path, id: &str, stem: &str) {
        stage_as(
            root,
            &runtime_package_for(id, stem),
            InstallSource::Local,
            None,
        );
    }

    fn stage_as(root: &Path, bytes: &[u8], source: InstallSource, entry: Option<&RuntimeRelease>) {
        let archive = root.join("fixture.zip");
        fs::write(&archive, bytes).unwrap();
        core_package::stage_package_v2(
            &archive,
            &root.join("cores"),
            source,
            InstallIntent::Install,
            entry.map(Into::into),
        )
        .unwrap();
    }

    #[test]
    fn duplicate_plugin_rows_cancel_remove_and_filter_the_selected_directory() {
        let root = tempfile::tempdir().unwrap();
        let (id, keep) = PLUGINS[0];
        let remove = "shinki_emu_alpha_old";
        let cores = root.path().join("cores");
        let open = || {
            let mut app = ShinkiEmuManagerController::open_library(
                root.path().into(),
                FrameMailbox::new(),
                Vec::new(),
            )
            .unwrap();
            set_official(&mut app, vec![official_entry(id, "0.2.0", b"package")]);
            app
        };
        let mut app = open();
        stage_fixture(root.path(), id, keep);
        let duplicate = tempfile::tempdir().unwrap();
        stage_fixture(duplicate.path(), id, remove);
        let elsewhere = duplicate
            .path()
            .join("cores")
            .join(core_package::PENDING)
            .join(remove);
        let pending_remove = cores.join(core_package::PENDING).join(remove);
        // Model a pre-existing invalid duplicate without bypassing admission to stage it.
        fs::rename(&elsewhere, &pending_remove).unwrap();
        let view = app.cores_view().unwrap();
        let selected = view.items.iter().find(|item| item.stem == remove).unwrap();
        assert_eq!(selected.id, id);
        assert_eq!(selected.state, "pending-install");
        app.uninstall_core(&selected.stem).unwrap();
        assert_eq!(
            core_package::pending_entries(&cores).unwrap(),
            BTreeMap::from([(keep.into(), PendingKind::Install)])
        );
        // Keep the first package, then introduce the conflicting directory to the live inventory.
        drop(app);
        assert!(core_package::apply_pending_v2(&cores).is_empty());
        stage_fixture(duplicate.path(), id, remove);
        fs::rename(&elsewhere, cores.join(remove)).unwrap();

        let mut app = open();
        for stem in [keep, remove] {
            assert_eq!(
                core_package::read_package_v2(&cores.join(stem))
                    .unwrap()
                    .manifest
                    .plugin_id,
                id
            );
        }
        let view = app.cores_view().unwrap();
        let remaining = view.items.iter().find(|item| item.stem == keep).unwrap();
        let selected = view.items.iter().find(|item| item.stem == remove).unwrap();
        assert_eq!(remaining.state, "failed");
        assert_eq!(selected.state, "failed");
        assert_eq!(
            view.items
                .iter()
                .map(|item| item.stem.as_str())
                .collect::<Vec<_>>(),
            [keep, remove]
        );
        for row in [remaining, selected] {
            assert_eq!(
                (row.engine_id.as_str(), row.engine.as_str()),
                ("fvp", "FVP")
            );
            assert!(
                row.id.is_empty(),
                "duplicate package rows must not offer plugin-level diagnosis"
            );
        }
        assert!(selected.removable);
        let diagnostics = root.path().join("diagnostics");
        fs::create_dir_all(&diagnostics).unwrap();
        fs::write(diagnostics.join(diagnostics::FILE_NAME), concat!(
            r#"{"event":"keep-log","fields":{"path":"cores/shinki_emu_alpha/shinki_emu_alpha.dll"}}"#,
            "\n",
            r#"{"event":"remove-log","fields":{"path":"cores/shinki_emu_alpha_old/shinki_emu_alpha_old.dll"}}"#,
            "\n",
        )).unwrap();
        let (log, count) = app.log_text(&remaining.stem).unwrap();
        assert_eq!(count, 1);
        assert!(log.contains("keep-log"));
        let (log, count) = app.log_text(&selected.stem).unwrap();
        assert_eq!(count, 1);
        assert!(log.contains("remove-log"));
        app.uninstall_core(&selected.stem).unwrap();
        assert_eq!(
            core_package::pending_entries(&cores).unwrap(),
            BTreeMap::from([(remove.into(), PendingKind::Remove)])
        );
        drop(app);

        let mut app = open();
        assert!(!cores.join(remove).exists());
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());
        let installed = item(&app, id);
        assert_eq!(
            (
                installed.stem.as_str(),
                installed.state.as_str(),
                installed.version.as_str()
            ),
            (keep, "installed", "0.2.0")
        );
        assert!(!app.cores_started());
        app.host_wake = Some(std::sync::Arc::new(|| {}));
        app.diagnose_core(id).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while app.native_action.is_some() {
            app.poll_background();
            assert!(Instant::now() < deadline, "native load did not finish");
            std::thread::sleep(Duration::from_millis(5));
        }
        let failed = item(&app, id);
        assert_eq!(
            (
                failed.stem.as_str(),
                failed.state.as_str(),
                failed.version.as_str()
            ),
            (keep, "failed", "0.2.0")
        );
        drop(app);

        let app = open();
        let reopened = item(&app, id);
        assert_eq!(
            (
                reopened.stem.as_str(),
                reopened.state.as_str(),
                reopened.version.as_str()
            ),
            (keep, "installed", "0.2.0")
        );
        assert!(!reopened.replace_action);
    }

    #[test]
    fn error_notice_logs_use_the_failed_stem_even_if_the_inventory_is_unreadable() {
        let root = tempfile::tempdir().unwrap();
        let (id, installed) = PLUGINS[0];
        let pending = root.path().join("cores").join(core_package::PENDING);
        stage_fixture(root.path(), id, installed);
        fs::create_dir(pending.join(id)).unwrap();
        let mut app = ShinkiEmuManagerController::open_library(
            root.path().into(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(item(&app, id).state, "installed");
        let model = app.model().unwrap();
        let notice = model
            .notices
            .items
            .iter()
            .find(|notice| notice.core == id)
            .unwrap();
        let diagnostics = root.path().join("diagnostics");
        fs::create_dir_all(&diagnostics).unwrap();
        fs::write(
            diagnostics.join(diagnostics::FILE_NAME),
            concat!(
                r#"{"event":"invalid-package","fields":{"core":"rfvp"}}"#,
                "\n",
                r#"{"event":"working-package","fields":{"core":"shinki_emu_alpha"}}"#,
                "\n",
            ),
        )
        .unwrap();
        let (log, count) = app.log_text(&notice.core).unwrap();
        assert_eq!(count, 1);
        assert!(log.contains("invalid-package"));
        fs::remove_dir_all(&pending).unwrap();
        fs::write(pending, b"not a directory").unwrap();
        assert_eq!(app.log_text(&notice.core).unwrap(), (log, count));
    }

    #[test]
    fn bundled_card_cannot_remove_a_user_directory_with_the_same_stem() {
        let data = tempfile::tempdir().unwrap();
        let bundle = tempfile::tempdir().unwrap();
        let (id, stem) = PLUGINS[0];
        let user_cores = data.path().join("cores");
        let bundled_cores = bundle.path().join("cores");
        stage_fixture(bundle.path(), id, stem);
        assert!(core_package::apply_pending_v2(&bundled_cores).is_empty());
        let mut app = ShinkiEmuManagerController::open_library(
            data.path().into(),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        app.registry
            .scan_installed_for_test(&[user_cores.clone(), bundled_cores.clone()]);
        fs::create_dir(user_cores.join(stem)).unwrap();

        let card = item(&app, id);
        assert_eq!((card.source.as_str(), card.stem.as_str()), ("local", stem));
        assert_eq!(
            (card.engine_id.as_str(), card.engine.as_str()),
            ("fvp", "FVP")
        );
        assert!(!card.removable);
        assert!(app.uninstall_core(&card.stem).is_err());
        assert!(
            app.install_core(&bundle.path().join("fixture.zip"))
                .unwrap_err()
                .contains(INSTALL_COLLISION)
        );
        assert!(
            core_package::pending_entries(&user_cores)
                .unwrap()
                .is_empty()
        );
        assert!(user_cores.join(stem).is_dir());
        assert!(core_package::read_package_v2(&bundled_cores.join(stem)).is_ok());
    }

    #[test]
    fn local_replacement_rejects_changed_bytes_and_changed_pending_receipt() {
        let root = tempfile::tempdir().unwrap();
        let (id, stem) = PLUGINS[0];
        stage_fixture(root.path(), id, stem);
        let cores = root.path().join("cores");
        assert!(core_package::apply_pending_v2(&cores).is_empty());
        let (mut app, _) = online_app(root.path());
        app.metadata_catalog = None;
        let archive = root.path().join("replacement.zip");
        let next = package_version(id, stem, "0.3.0");
        let different = package_version(id, stem, "0.4.0");
        fs::write(&archive, &next).unwrap();
        app.install_core(&archive).unwrap();
        fs::write(&archive, &different).unwrap();
        assert!(
            app.confirm_core_replacement()
                .unwrap_err()
                .starts_with(REPLACE_REQUIRED)
        );
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());

        fs::write(&archive, &next).unwrap();
        app.install_core(&archive).unwrap();
        let slots = InstallSlots::read(&cores, id).unwrap();
        let changed = root.path().join("changed.zip");
        fs::write(&changed, &different).unwrap();
        let digest = core_package::sha256_hex(&different);
        let consent =
            ReplacementConsent::new(&digest, slots.installed.as_ref().map(|p| &p.receipt), None);
        core_package::stage_package_v2(
            &changed,
            &cores,
            InstallSource::Local,
            InstallIntent::Replace(consent),
            None,
        )
        .unwrap();
        assert!(
            app.confirm_core_replacement()
                .unwrap_err()
                .starts_with(REPLACE_REQUIRED)
        );
        let staged =
            core_package::read_package_v2(&cores.join(core_package::PENDING).join(stem)).unwrap();
        assert_eq!(staged.receipt.archive_sha256, digest);
    }

    #[test]
    #[cfg(not(feature = "no-core-download"))]
    fn same_origin_subscriptions_keep_separate_update_and_replacement_authority() {
        let root = tempfile::tempdir().unwrap();
        let (id, stem) = PLUGINS[0];
        let original = runtime_package_for(id, stem);
        let entry = runtime_entry(id, &original);
        let source = online_source(THIRD_PARTY).unwrap();
        stage_as(root.path(), &original, source.clone(), Some(&entry));
        let cores = root.path().join("cores");
        assert!(core_package::apply_pending_v2(&cores).is_empty());
        let (mut app, _) = online_app(root.path());
        let next = package_version(id, stem, "0.3.0");
        let mut newer = runtime_entry(id, &next);
        newer.version = "0.3.0".into();
        newer.release_tag = "core-fixture-v0.3.0".into();
        app.core_sources
            .set_entries_for_test(THIRD_PARTY, vec![entry.clone()]);
        app.core_sources
            .set_entries_for_test(MIRROR, vec![newer.clone()]);
        let view = app.cores_view().unwrap();
        assert_eq!(view.update_all_count, 0);
        let current = view
            .items
            .iter()
            .find(|card| card.id == id && card.origin_id == THIRD_PARTY)
            .unwrap();
        assert_eq!(current.state, "installed");
        assert!(current.update_version.is_empty());
        let mirror = view
            .items
            .iter()
            .find(|card| card.id == id && card.origin_id == MIRROR)
            .unwrap();
        assert!(mirror.replace_action);
        assert_eq!(
            app.update_all_cores().unwrap_err(),
            "SHINKI_EMU_CORE_NO_UPDATES"
        );
        app.install_online_core(id, MIRROR).unwrap();
        assert!(app.core_downloads.is_idle());
        let modal = app.cores_view().unwrap().pending_replacement;
        assert_eq!(
            (
                modal.current_origin_url.as_str(),
                modal.incoming_origin_url.as_str()
            ),
            (THIRD_PARTY, MIRROR)
        );
        app.cancel_core_replacement().unwrap();
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());

        app.install_online_core(id, MIRROR).unwrap();
        app.core_sources.set_entries_for_test(MIRROR, vec![entry]);
        assert_eq!(app.confirm_core_replacement().unwrap_err(), NOT_AVAILABLE);
        assert!(app.core_downloads.is_idle());

        app.core_sources.set_entries_for_test(MIRROR, vec![newer]);
        let gate = std::sync::Arc::new(tokio::sync::Notify::new());
        app.core_downloads = CoreDownloads::new(serve(Served {
            packages: BTreeMap::from([(id.into(), next)]),
            gates: BTreeMap::from([(id.into(), std::sync::Arc::clone(&gate))]),
            failing: Vec::new(),
        }));
        app.install_online_core(id, MIRROR).unwrap();
        app.confirm_core_replacement().unwrap();
        let view = app.cores_view().unwrap();
        assert_eq!(
            view.items
                .iter()
                .find(|card| card.id == id && card.origin_id == THIRD_PARTY)
                .unwrap()
                .download
                .phase,
            ""
        );
        assert!(
            !view
                .items
                .iter()
                .find(|card| card.id == id && card.origin_id == MIRROR)
                .unwrap()
                .download
                .phase
                .is_empty()
        );
        gate.notify_one();
        settle(&mut app);
        let pending =
            core_package::read_package_v2(&cores.join(core_package::PENDING).join(stem)).unwrap();
        assert_eq!(pending.receipt.source, online_source(MIRROR).unwrap());
        assert_eq!(pending.receipt.version, "0.3.0");
        assert!(core_package::apply_pending_v2(&cores).is_empty());
        app.registry.scan_installed_for_test(&[cores]);
        app.remove_core_source(MIRROR).unwrap();
        let view = app.cores_view().unwrap();
        assert_eq!(view.update_all_count, 0);
        let installed = view
            .items
            .iter()
            .find(|card| card.id == id && card.state == "installed")
            .unwrap();
        assert_eq!(installed.origin_id, MIRROR);
    }

    #[test]
    #[cfg(not(feature = "no-core-download"))]
    fn download_shows_byte_progress_then_stages_with_the_correct_restart_prompt() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, packages) = online_app(root.path());
        let (id, stem) = PLUGINS[0];
        let gate = std::sync::Arc::new(tokio::sync::Notify::new());
        app.core_downloads = CoreDownloads::new(serve(Served {
            packages: packages.clone(),
            gates: BTreeMap::from([(id.to_owned(), std::sync::Arc::clone(&gate))]),
            failing: Vec::new(),
        }));
        app.install_online_core(id, OFFICIAL).unwrap();
        assert_eq!(
            app.install_online_core(id, OFFICIAL).unwrap_err(),
            "SHINKI_EMU_CORE_DOWNLOAD_PENDING"
        );
        let half = (packages[id].len() / 2) as u64;
        let deadline = Instant::now() + Duration::from_secs(10);
        while item(&app, id).download.received != half {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        let downloading = item(&app, id).download;
        assert_eq!(downloading.phase, "downloading");
        assert_eq!(downloading.total, packages[id].len() as u64);
        gate.notify_one();
        settle(&mut app);
        let staged = item(&app, id);
        assert_eq!(staged.state, "pending-install");
        assert_eq!(staged.download.phase, "");
        assert!(
            root.path()
                .join("cores")
                .join(core_package::PENDING)
                .join(stem)
                .is_dir()
        );
        let snackbar = app.snackbar.view();
        if app.staged_cores_need_restart() {
            assert_eq!(snackbar.text, tr!("核心已下载，重启后生效"));
            assert_eq!(snackbar.action, tr!("立即重启"));
        } else {
            assert_eq!(snackbar.text, tr!("核心已下载"));
            assert!(snackbar.action.is_empty());
        }
    }

    #[test]
    #[cfg(not(feature = "no-core-download"))]
    fn cancel_leaves_no_package_and_records_no_failure() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, packages) = online_app(root.path());
        let (id, _) = PLUGINS[1];
        let gate = std::sync::Arc::new(tokio::sync::Notify::new());
        app.core_downloads = CoreDownloads::new(serve(Served {
            packages: packages.clone(),
            gates: BTreeMap::from([(id.to_owned(), gate)]),
            failing: Vec::new(),
        }));
        app.install_online_core(id, OFFICIAL).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while item(&app, id).download.received == 0 {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        app.cancel_core_download(id).unwrap();
        assert!(app.core_downloads.is_idle());
        let cancelled = item(&app, id);
        assert_eq!(cancelled.state, "available");
        assert_eq!(cancelled.download.phase, "");
        assert_eq!(app.snackbar.view().text, tr!("已取消下载"));
        let pending = root.path().join("cores").join(core_package::PENDING);
        while std::fs::read_dir(&pending).is_ok_and(|mut entries| entries.next().is_some()) {
            assert!(Instant::now() < deadline, "cancelled download left files");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(
            core_package::pending_entries(&root.path().join("cores"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    #[cfg(not(feature = "no-core-download"))]
    fn batch_continues_past_a_failure_summarizes_once_and_retries_the_failed() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, packages) = batch_app(root.path());
        let failing = PLUGINS[2].0;
        app.core_downloads = CoreDownloads::new(serve(Served {
            packages: packages.clone(),
            gates: BTreeMap::new(),
            failing: vec![failing.to_owned()],
        }));
        app.update_all_cores().unwrap();
        assert_eq!(app.batch_view().state, "running");
        assert_eq!(
            app.update_all_cores().unwrap_err(),
            "SHINKI_EMU_CORE_DOWNLOAD_PENDING"
        );
        let serial = app.snackbar.view().serial;
        settle(&mut app);
        let batch = app.batch_view();
        assert_eq!(
            (
                batch.state.as_str(),
                batch.total,
                batch.succeeded,
                batch.failed
            ),
            ("finished", 3, 2, 1)
        );
        assert_eq!(batch.progress, 1.0);
        let snackbar = app.snackbar.view();
        assert_eq!(
            snackbar.serial,
            serial.wrapping_add(1),
            "one summary per run"
        );
        assert_eq!(
            snackbar.text,
            tr!(
                "已更新 {succeeded} 个核心，{failed} 个失败",
                succeeded = 2,
                failed = 1
            )
        );
        assert_eq!(snackbar.action, tr!("立即重启"));
        assert_eq!(item(&app, failing).download.phase, "failed");
        for (id, _) in &PLUGINS[..2] {
            assert_eq!(item(&app, id).state, "pending-update");
        }

        app.core_downloads = CoreDownloads::new(serve(Served {
            packages,
            gates: BTreeMap::new(),
            failing: Vec::new(),
        }));
        app.retry_failed_cores().unwrap();
        settle(&mut app);
        let retried = app.batch_view();
        assert_eq!(
            (retried.total, retried.succeeded, retried.failed),
            (1, 1, 0)
        );
        assert_eq!(item(&app, failing).state, "pending-update");
        let stem = PLUGINS[2].1;
        let staged = core_package::read_package_v2(
            &root
                .path()
                .join("cores")
                .join(core_package::PENDING)
                .join(stem),
        )
        .unwrap();
        assert_eq!(staged.receipt.source, online_source(THIRD_PARTY).unwrap());
        assert!(app.core_failures.is_empty());
        app.dismiss_core_batch().unwrap();
        assert_eq!(app.batch_view().state, "");
    }

    #[test]
    #[cfg(not(feature = "no-core-download"))]
    fn cancelling_a_batch_stops_queued_members() {
        let root = tempfile::tempdir().unwrap();
        let (mut app, packages) = batch_app(root.path());
        let gates: BTreeMap<String, std::sync::Arc<tokio::sync::Notify>> = PLUGINS
            .iter()
            .map(|(id, _)| {
                (
                    (*id).to_owned(),
                    std::sync::Arc::new(tokio::sync::Notify::new()),
                )
            })
            .collect();
        app.core_downloads = CoreDownloads::new(serve(Served {
            packages,
            gates,
            failing: Vec::new(),
        }));
        app.update_all_cores().unwrap();
        let queued = PLUGINS
            .iter()
            .filter(|(id, _)| item(&app, id).download.phase == "queued")
            .count();
        assert!(
            queued >= 1,
            "at most {} run at once",
            crate::core_download::MAX_PARALLEL
        );
        app.cancel_core_batch().unwrap();
        settle(&mut app);
        let batch = app.batch_view();
        assert_eq!((batch.state.as_str(), batch.cancelled), ("finished", 3));
        assert_eq!(app.snackbar.view().text, tr!("已取消全部更新"));
        assert_eq!(app.snackbar.view().action, "");
    }

    /// Default builds list and fetch catalog releases; `no-core-download`
    /// builds list installed cores only, never call the fetcher and still
    /// accept local official packages. Run under both feature sets.
    #[test]
    fn online_core_downloads_follow_the_build_switch() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let root = tempfile::tempdir().unwrap();
        let (mut app, packages) = online_app(root.path());
        let fetches = std::sync::Arc::new(AtomicUsize::new(0));
        let counter = std::sync::Arc::clone(&fetches);
        let served = serve(Served {
            packages: packages.clone(),
            gates: BTreeMap::new(),
            failing: Vec::new(),
        });
        app.core_downloads = CoreDownloads::new(std::sync::Arc::new(move |entry| {
            counter.fetch_add(1, Ordering::SeqCst);
            served(entry)
        }));
        let cores = root.path().join("cores");
        let (id, stem) = PLUGINS[0];
        let view = app.cores_view().unwrap();
        assert_eq!(view.online_downloads, online_core_downloads());
        if online_core_downloads() {
            assert!(
                view.items
                    .iter()
                    .any(|item| item.id == id && item.state == "available")
            );
            app.install_online_core(id, OFFICIAL).unwrap();
            settle(&mut app);
            assert_eq!(fetches.load(Ordering::SeqCst), 1);
            assert_eq!(item(&app, id).state, "pending-install");
            return;
        }
        assert!(
            view.items
                .iter()
                .all(|item| item.state != "available" && item.update_version.is_empty())
        );
        assert_eq!((view.updates_available, view.update_all_count), (0, 0));
        for result in [
            app.install_online_core(id, OFFICIAL),
            app.update_all_cores(),
            app.retry_failed_cores(),
        ] {
            assert_eq!(result.unwrap_err(), "SHINKI_EMU_CORE_DOWNLOAD_DISABLED");
        }
        assert!(app.core_downloads.is_idle());
        assert_eq!(
            fetches.load(Ordering::SeqCst),
            0,
            "no fetch while downloads are off"
        );
        assert!(core_package::pending_entries(&cores).unwrap().is_empty());

        let archive = root.path().join("official.zip");
        fs::write(&archive, &packages[id]).unwrap();
        app.install_core(&archive).unwrap();
        assert_eq!(item(&app, id).state, "pending-install");
        assert!(cores.join(core_package::PENDING).join(stem).is_dir());
    }

    #[test]
    fn loaded_core_view_exposes_supported_extension_labels() {
        let root = tempfile::tempdir().unwrap();
        let app = super::family_config::tests::configured_controller(root.path(), |fixture| {
            fixture.module_owner = true;
            fixture.patch_transform = true;
            fixture.pointer_cancel = true;
        });
        let plugin_id = app.candidates["game"].plugin_id.clone();
        let view = app.cores_view().unwrap();
        let row = view
            .items
            .iter()
            .find(|item| {
                item.implementations
                    .iter()
                    .any(|implementation| implementation.id == plugin_id)
            })
            .unwrap();
        assert_eq!(row.state, "loaded");
        assert_eq!(
            row.extensions,
            vec![
                tr!("跨会话资源复用").to_owned(),
                tr!("会话菜单").to_owned(),
                tr!("离线补丁转换").to_owned(),
                tr!("指针取消输入").to_owned(),
            ]
        );
    }
}
