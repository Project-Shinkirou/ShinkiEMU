use super::*;
use shinki_emu_core_distribution::core_package::{CorePackageV2, InstallSource};
use shinki_emu_probe::{detection::{DeclaredRules, EngineDetection}, engine_families};
use shinki_emu_metadata::{CoreIdentity, CoreImplementation, RuntimeDescriptor};

/// An explicit action for an identified core.
#[derive(Clone)]
pub(super) enum NativeAction {
    ConfigureGame { game_id: String, plugin_id: String },
    Diagnose(String),
    Defaults(String),
    Launch { game_id: String, plugin_id: String },
}

impl NativeAction {
    pub(super) fn is_launch(&self) -> bool {
        matches!(self, Self::Launch { .. })
    }

    pub(super) fn plugin_id(&self) -> &str {
        match self {
            Self::ConfigureGame { plugin_id, .. } | Self::Launch { plugin_id, .. } => plugin_id,
            Self::Diagnose(id) | Self::Defaults(id) => id,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Candidate {
    pub(super) plugin_id: String,
    pub(super) family_id: String,
}

pub(super) struct GameConfigurationError {
    pub(super) plugin_id: String,
    pub(super) message: String,
}

pub(super) fn directories(data_dir: &Path) -> Result<Vec<PathBuf>, String> {
    #[cfg(not(any(target_os = "ios", target_env = "ohos")))]
    {
        Ok(vec![core_directory(data_dir)?])
    }
    #[cfg(any(target_os = "ios", target_env = "ohos"))]
    {
        let _ = data_dir;
        Ok(Vec::new())
    }
}

#[derive(Clone)]
pub(super) struct InstalledCore {
    pub(super) package_id: String,
    pub(super) runtime: RuntimeDescriptor,
    pub(super) version: String,
    pub(super) identity: Option<CoreIdentity>,
    pub(super) library: PathBuf,
    pub(super) standalone: Option<std::sync::Arc<CorePackageV2>>,
}

impl InstalledCore {
    pub(super) fn bundled(&self) -> bool {
        self.standalone.is_none()
    }

    pub(super) fn source(&self) -> Option<&InstallSource> {
        self.standalone
            .as_ref()
            .map(|package| &package.receipt.source)
    }
}

#[derive(Clone, Default)]
pub(super) struct RuntimeInventory {
    packages: BTreeMap<String, InstalledCore>,
    implementations: BTreeMap<String, (String, usize)>,
}

impl RuntimeInventory {
    #[cfg(test)]
    pub(super) fn test_core(plugin_id: &str, family_id: &str) -> Self {
        Self::test_package(plugin_id, &[(plugin_id, family_id)])
    }

    #[cfg(test)]
    pub(super) fn test_package(package_id: &str, implementations: &[(&str, &str)]) -> Self {
        let package = InstalledCore {
            package_id: package_id.into(),
            runtime: RuntimeDescriptor {
                display_name: "Test core".into(),
                target: String::new(),
                android_context: shinki_emu_metadata::AndroidContext::Optional,
                implementations: implementations
                    .iter()
                    .map(|&(plugin_id, family_id)| CoreImplementation {
                        plugin_id: plugin_id.into(),
                        family_id: family_id.into(),
                    })
                    .collect(),
            },
            version: "1.0.0".into(),
            identity: None,
            library: PathBuf::new(),
            standalone: None,
        };
        Self {
            packages: BTreeMap::from([(package_id.into(), package)]),
            implementations: implementations
                .iter()
                .enumerate()
                .map(|(index, &(id, _))| (id.into(), (package_id.into(), index)))
                .collect(),
        }
    }

    pub(super) fn packages(&self) -> &BTreeMap<String, InstalledCore> {
        &self.packages
    }

    pub(super) fn resolve(&self, id: &str) -> Option<(&InstalledCore, &CoreImplementation)> {
        let (package, index) = self.implementations.get(id)?;
        let package = self.packages.get(package)?;
        Some((package, &package.runtime.implementations[*index]))
    }
}

pub(super) fn runnable_core<'a>(
    inventory: &'a RuntimeInventory,
    id: &str,
) -> Result<(&'a InstalledCore, &'a CoreImplementation), &'static str> {
    inventory.resolve(id).ok_or("SHINKI_EMU_CORE_MISSING")
}

pub(super) fn choices(
    inventory: &RuntimeInventory,
    detections: &[EngineDetection],
) -> Vec<Candidate> {
    let mut choices: Vec<_> = inventory
        .implementations
        .keys()
        .filter_map(|id| {
            let (package, entry) = inventory.resolve(id)?;
            let candidate_only = detections
                .iter()
                .filter(|hit| hit.declared.is_none() && hit.family_id == entry.family_id)
                .map(EngineDetection::is_candidate)
                .min()?;
            let multi_family = package.runtime.implementations.iter().any(|implementation| {
                implementation.family_id != entry.family_id
            });
            Some((
                (candidate_only, multi_family, id),
                Candidate {
                    plugin_id: id.clone(),
                    family_id: entry.family_id.clone(),
                },
            ))
        })
        .collect();
    // Validated evidence outranks candidate-only evidence. When evidence is
    // equal, prefer a dedicated core and use the plugin ID as a stable fallback.
    choices.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    choices.into_iter().map(|(_, candidate)| candidate).collect()
}

pub(super) fn scan_rules(_: &RuntimeInventory) -> DeclaredRules {
    DeclaredRules::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_rank_evidence_before_core_priority() {
        let mut inventory = RuntimeInventory::test_package(
            "multi",
            &[("a-krkr", "krkr"), ("a-bgi", "ethornell")],
        );
        for (id, family) in [("z-krkr", "krkr"), ("y-krkr", "krkr"), ("b-bgi", "ethornell")] {
            let dedicated = RuntimeInventory::test_core(id, family);
            inventory.packages.extend(dedicated.packages);
            inventory.implementations.extend(dedicated.implementations);
        }
        let detections = [
            EngineDetection {
                family_id: "ethornell".into(),
                format: "bgi-bp-arc".into(),
                declared: None,
            },
            EngineDetection {
                family_id: "krkr".into(),
                format: "xp3".into(),
                declared: None,
            },
        ];
        let ids: Vec<_> = choices(&inventory, &detections)
            .into_iter()
            .map(|candidate| candidate.plugin_id)
            .collect();
        assert_eq!(ids, ["y-krkr", "z-krkr", "a-krkr", "b-bgi", "a-bgi"]);
    }
}

pub(super) fn installed(directories: &[PathBuf]) -> Result<RuntimeInventory, String> {
    let mut records = Vec::new();
    #[cfg(any(target_os = "ios", target_env = "ohos"))]
    {
        let _ = directories;
        for package in shinki_emu_manager::platform::verified_bundled_cores()? {
            records.push(InstalledCore {
                package_id: package.package_id,
                library: package.library,
                runtime: package.runtime,
                version: package.version,
                identity: package.identity,
                standalone: None,
            });
        }
    }
    #[cfg(not(any(target_os = "ios", target_env = "ohos")))]
    for root in directories {
        if !root.exists() {
            continue;
        }
        for entry in
            fs::read_dir(root).map_err(|err| format!("SHINKI_EMU_CORE_DIRECTORY: {err}"))?
        {
            let entry = entry.map_err(|err| err.to_string())?;
            if !entry.file_type().map_err(|err| err.to_string())?.is_dir()
                || entry
                    .file_name()
                    .to_str()
                    .is_none_or(|name| name.starts_with('.'))
            {
                continue;
            }
            let path = entry.path();
            let Ok(package) = core_package::read_package_v2(&path) else {
                continue;
            };
            records.push(InstalledCore {
                package_id: package.manifest.plugin_id.clone(),
                library: path.join(&package.manifest.library),
                runtime: package.manifest.runtime.clone(),
                version: package.manifest.version.clone(),
                identity: package.manifest.identity.clone(),
                standalone: Some(std::sync::Arc::new(package)),
            });
        }
    }
    let mut claims = BTreeMap::<&str, usize>::new();
    let mut stems = BTreeMap::<String, usize>::new();
    for core in &records {
        let keys: BTreeSet<_> = std::iter::once(core.package_id.as_str())
            .chain(
                core.runtime
                    .implementations
                    .iter()
                    .map(|entry| entry.plugin_id.as_str()),
            )
            .collect();
        for key in keys {
            *claims.entry(key).or_default() += 1;
        }
        *stems
            .entry(shinki_emu_core_host::library_stem(&core.library))
            .or_default() += 1;
    }
    let mut inventory = RuntimeInventory::default();
    for core in &records {
        if claims[core.package_id.as_str()] != 1
            || stems[&shinki_emu_core_host::library_stem(&core.library)] != 1
            || core
                .runtime
                .implementations
                .iter()
                .any(|entry| claims[entry.plugin_id.as_str()] != 1)
        {
            continue;
        }
        for (index, entry) in core.runtime.implementations.iter().enumerate() {
            if engine_families::label(&entry.family_id).is_some() {
                inventory
                    .implementations
                    .insert(entry.plugin_id.clone(), (core.package_id.clone(), index));
            }
        }
        inventory
            .packages
            .insert(core.package_id.clone(), core.clone());
    }
    Ok(inventory)
}

impl ShinkiEmuManagerController {
    pub(super) fn plugin_available(&self, plugin_id: &str) -> bool {
        runnable_core(self.registry.installed(), plugin_id).is_ok()
    }

    pub(super) fn restore_recognition(&mut self) -> Result<(), String> {
        for game in self
            .library
            .list_games()
            .map_err(|error| error.to_string())?
        {
            let detections = self.game_detections(&game.game_id)?;
            self.set_probe_candidates(&game.game_id, &detections)?;
        }
        Ok(())
    }

    pub(super) fn set_recognition(
        &mut self,
        game_id: &str,
        detections: Vec<EngineDetection>,
    ) -> Result<(), String> {
        let detections: Vec<_> = detections
            .into_iter()
            .filter(|hit| {
                hit.declared.is_none() && engine_families::label(&hit.family_id).is_some()
            })
            .collect();
        self.library
            .set_app_state(&format!("recognition:{game_id}"), &detections)
            .map_err(|error| error.to_string())?;
        self.set_probe_candidates(game_id, &detections)
    }
}

impl ShinkiEmuManagerController {
    pub(super) fn configuration_state(&self, plugin_id: Option<&str>) -> &'static str {
        let Some(id) = plugin_id else {
            return "selection-required";
        };
        if self
            .native_action
            .as_ref()
            .is_some_and(|action| action.plugin_id() == id)
        {
            return "loading";
        }
        if !self.plugin_available(id) {
            return "missing-core";
        }
        if self.native_failures.contains_key(id) {
            return "failed";
        }
        if self.registry.descriptor(id).is_some() {
            return "ready";
        }
        "unprepared"
    }

    pub(super) fn game_configuration_error(&self, game_id: &str, plugin_id: Option<&str>) -> &str {
        let Some(plugin_id) = plugin_id else {
            return "";
        };
        self.configuration_errors
            .get(game_id)
            .filter(|error| error.plugin_id == plugin_id)
            .map(|error| error.message.as_str())
            .or_else(|| self.native_failures.get(plugin_id).map(String::as_str))
            .unwrap_or("")
    }

    pub(super) fn request_activation(&mut self, action: NativeAction) -> Result<(), String> {
        self.ensure_owner_idle()?;
        if self.native_action.is_some() || self.startup_busy() {
            return Err("SHINKI_EMU_PREPARE_BUSY".into());
        }
        let plugin = action.plugin_id().to_owned();
        runnable_core(self.registry.installed(), &plugin)?;
        self.native_failures.remove(&plugin);
        if let NativeAction::ConfigureGame { game_id, .. } | NativeAction::Launch { game_id, .. } =
            &action
        {
            self.configuration_errors.remove(game_id);
        }
        self.native_action = Some(action);
        if self.registry.is_ready() {
            if let Err(error) = self.registry.activate(&plugin) {
                self.native_action = None;
                return Err(error);
            }
        } else if !self.cores_started() {
            if let Err(error) = self.refresh_cores() {
                self.native_action = None;
                return Err(error);
            }
        } else {
            self.native_action = None;
            return Err("SHINKI_EMU_PREPARE_RESTART_REQUIRED".into());
        }
        Ok(())
    }

    pub(super) fn prepare_game_configuration(
        &mut self,
        game_id: &str,
    ) -> Result<ManagerViewModel, String> {
        let plugin_id = self.configurable_emulator(game_id)?;
        self.request_activation(NativeAction::ConfigureGame {
            game_id: game_id.into(),
            plugin_id,
        })?;
        self.model()
    }

    pub(super) fn diagnose_core(&mut self, plugin_id: &str) -> Result<ManagerViewModel, String> {
        self.request_activation(NativeAction::Diagnose(plugin_id.into()))?;
        self.model()
    }

    pub(super) fn activated(
        &mut self,
        plugin_id: String,
        result: Result<owner::CoreMetadata, String>,
    ) -> Result<(), String> {
        #[cfg(target_os = "android")]
        if self
            .native_action
            .as_ref()
            .is_some_and(|action| action.plugin_id() != plugin_id)
        {
            // A canceled launch's activation can finish after a newer request.
            return Ok(());
        }
        let Some(action) = self.native_action.take() else {
            return Ok(());
        };
        if action.plugin_id() != plugin_id {
            return Err("SHINKI_EMU_CORE_ACTIVATION_MISMATCH".into());
        }
        match result {
            Err(error) => {
                self.native_failures.insert(plugin_id, error.clone());
                self.diagnostic = error;
                self.diagnostic_severity = "error";
            }
            Ok(_) => {
                self.native_failures.remove(&plugin_id);
                let game_id = match &action {
                    NativeAction::ConfigureGame { game_id, .. }
                    | NativeAction::Launch { game_id, .. } => Some(game_id.clone()),
                    _ => None,
                };
                let completion = match action {
                    NativeAction::Launch { game_id, .. } => self.launch(&game_id).map(|_| ()),
                    NativeAction::ConfigureGame { game_id, .. } => {
                        self.configurable_emulator(&game_id).and_then(|current| {
                            if current != plugin_id {
                                return Err("SHINKI_EMU_FAMILY_BINDING_MISMATCH".into());
                            }
                            self.apply_pending_profile(&game_id, &plugin_id)
                        })
                    }
                    NativeAction::Defaults(_) => Ok(()),
                    NativeAction::Diagnose(_) => Ok(()),
                };
                if let Err(error) = completion {
                    if let Some(game_id) = game_id {
                        self.configuration_errors.insert(
                            game_id,
                            GameConfigurationError {
                                plugin_id,
                                message: error.clone(),
                            },
                        );
                    }
                    self.diagnostic = error;
                    self.diagnostic_severity = "error";
                }
            }
        }
        Ok(())
    }
}
