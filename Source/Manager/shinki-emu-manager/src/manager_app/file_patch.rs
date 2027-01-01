use super::*;
use shinki_emu_manager_domain::patches::{self, Choice};
use shinki_emu_manager_ui_slint::tr;
use shinki_emu_manager_ui_slint::{PatchStateViewModel, RecipeViewModel};
use shinki_emu_patch::{
    OutputProfile, PatchError, PatchErrorKind, PatchMode, PatchProgress, PatchRequest, PatchResult,
    PatchTransform,
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, TryRecvError, sync_channel},
};
use std::thread::JoinHandle;

use recognition::RuntimeInventory;
use shinki_emu_manager_core::model::{ConfigEntry, ConfigField};

// v1 receipts refer to the original producer, which may have been uninstalled.
pub(super) fn matches_family(inv: &RuntimeInventory, id: &str, plugin: &str, family: &str) -> bool {
    let target = match id {
        "rfvp" => "fvp",
        "ethornell-rs" => "ethornell",
        "siglus_rs" => "siglus",
        "shinki.emu.musica" => "musica",
        "shinki.emu.lucifen" => "lucifen",
        "crysirror-qlie" => "qlie",
        _ => inv
            .resolve(id)
            .map_or(id, |(_, entry)| entry.family_id.as_str()),
    };
    id == plugin || target == family
}

fn profile_entries(
    profile: &OutputProfile,
    plugin: &str,
    schema: &[ConfigField],
) -> Result<Vec<ConfigEntry>, String> {
    let mut entries = BTreeMap::new();
    for (id, value) in &profile.configuration {
        let target = schema.iter().find(|f| f.id == *id).or_else(|| {
            if !matches!(id.as_str(), "script_encoding" | "text_encoding" | "nls") {
                return None;
            }
            ["nls", "script_encoding", "text_encoding"]
                .iter()
                .find_map(|alias| schema.iter().find(|f| f.id == *alias))
        });
        let Some(field) = target else {
            if plugin == profile.plugin_id {
                return Err(format!("SHINKI_EMU_FAMILY_CONFIG: {id}: unknown field"));
            }
            continue;
        };
        if entries.insert(field.id.as_str(), value.as_str()).is_some() {
            return Err(format!(
                "SHINKI_EMU_FAMILY_CONFIG: {id}: conflicting fields"
            ));
        }
    }
    family_config::parse_config_entries(schema, entries)
}

fn patch_file(directory: &Path, raw: &str) -> Result<String, String> {
    let invalid = || "SHINKI_EMU_PATCH_PATH: invalid game-relative file".to_owned();
    let relative = Path::new(raw);
    if !relative
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return Err(invalid());
    }
    let root = directory.canonicalize().map_err(|_| invalid())?;
    let path = root.join(relative).canonicalize().map_err(|_| invalid())?;
    if !path.starts_with(root) || !path.is_file() {
        return Err(invalid());
    }
    path.to_str().map(str::to_owned).ok_or_else(invalid)
}

pub(super) fn launch_profile(
    library: &Library,
    game: &str,
    directory: &Path,
    plugin: &str,
    schema: &[ConfigField],
    profile: Option<&OutputProfile>,
    values: &mut [ConfigEntry],
) -> Result<(), String> {
    let Some(profile) = profile else {
        return Ok(());
    };
    let overrides = library
        .family_overrides(plugin, game)
        .map_err(|e| e.to_string())?;
    for mut entry in profile_entries(profile, plugin, schema)? {
        if overrides
            .iter()
            .any(|v| v.id == entry.id && v.value != entry.value)
        {
            continue;
        }
        let Some(slot) = values.iter_mut().find(|v| v.id == entry.id) else {
            continue;
        };
        // Keep the persisted receipt portable. Only expand paths at launch for
        // adapters whose file picker expects an absolute file.
        if schema
            .iter()
            .any(|f| f.id == entry.id && f.flags.file_path && !f.flags.game_relative)
            && let shinki_emu_manager_core::model::ConfigValue::String(raw) = &mut entry.value
            && !raw.is_empty()
        {
            *raw = patch_file(directory, raw)?;
        }
        *slot = entry;
    }
    Ok(())
}

pub(super) fn require_profile_capabilities(
    inventory: &RuntimeInventory,
    profile: &OutputProfile,
    descriptor: &shinki_emu_probe::family::FamilyPluginDescriptor,
) -> Result<(), String> {
    if !matches_family(
        inventory,
        &profile.plugin_id,
        &descriptor.plugin_id,
        &descriptor.family_id,
    ) {
        return Err(format!(
            "SHINKI_EMU_PATCH_FAMILY_MISMATCH: {} ({})",
            tr!("所选核心与补丁的引擎家族不匹配"),
            descriptor.family_id
        ));
    }
    if profile.required_capabilities == 0 {
        return Ok(());
    }
    let mut supported = 0;
    if descriptor.has_capability(shinki_emu_probe::family::FamilyCapability::NativeScriptIdentity) {
        supported |= shinki_emu_patch::PROFILE_NATIVE_SCRIPT_IDENTITY;
    }
    if descriptor.has_capability(shinki_emu_probe::family::FamilyCapability::ConfiguredFontPriority)
    {
        supported |= shinki_emu_patch::PROFILE_CONFIGURED_FONT_PRIORITY;
    }
    if descriptor.has_capability(shinki_emu_probe::family::FamilyCapability::NativeEmbeddedText) {
        supported |= shinki_emu_patch::PROFILE_NATIVE_EMBEDDED_TEXT;
    }
    if descriptor.has_capability(shinki_emu_probe::family::FamilyCapability::NativeNameResources) {
        supported |= shinki_emu_patch::PROFILE_NATIVE_NAME_RESOURCES;
    }
    if descriptor.has_capability(shinki_emu_probe::family::FamilyCapability::AuthoredGalleryClip) {
        supported |= shinki_emu_patch::PROFILE_AUTHORED_GALLERY_CLIP;
    }
    if !profile.supported_by(supported) {
        return Err(format!(
            "SHINKI_EMU_PATCH_CAPABILITY_MISSING: {} ({}, 0x{:x})",
            tr!("所选核心缺少补丁要求的功能"),
            descriptor.plugin_id,
            profile.required_capabilities & !supported
        ));
    }
    Ok(())
}

enum PatchOperation {
    Apply(
        PatchRequest,
        Vec<shinki_emu_metadata::PatchRelease>,
        Option<Vec<shinki_emu_metadata::PatchDownload>>,
        Option<String>,
    ),
    Restore(PathBuf),
}

enum PatchCompletion {
    Applied(PatchResult),
    Restored,
}

pub(super) struct PatchJob {
    pub id: u64,
    pub source_game_id: String,
    pub cancelled: Arc<AtomicBool>,
    pub progress: Arc<Mutex<Vec<PatchProgress>>>,
    completion: Receiver<Result<PatchCompletion, PatchError>>,
    pub thread: Option<JoinHandle<()>>,
    pub restoring: bool,
    pub in_place: bool,
}

impl PatchJob {
    fn start(
        id: u64,
        source_game_id: String,
        operation: PatchOperation,
        wake: HostWake,
        owner: &owner::FamilyOwner,
    ) -> Result<Self, String> {
        let restoring = matches!(&operation, PatchOperation::Restore(_));
        let in_place = restoring
            || matches!(
                &operation,
                PatchOperation::Apply(
                    PatchRequest {
                        mode: PatchMode::InPlace,
                        ..
                    },
                    _,
                    _,
                    _,
                )
            );
        let cancelled = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(Mutex::new(Vec::<PatchProgress>::new()));
        let (sender, completion) = sync_channel(1);
        let signal = cancelled.clone();
        let slot = progress.clone();
        let progress_wake = wake.clone();
        let dispatch = if matches!(&operation, PatchOperation::Apply(_, _, _, Some(_))) {
            Some(owner.patch_dispatch()?)
        } else {
            None
        };
        let thread = std::thread::Builder::new()
            .name("shinki-file-patch".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let last_wake = std::sync::Mutex::new(Option::<Instant>::None);
                    let progress = move |value: PatchProgress| {
                        let mut events = slot.lock().unwrap_or_else(|poison| poison.into_inner());
                        let first = events.is_empty();
                        let previous =
                            events
                                .iter()
                                .position(|old| match (&old.activity, &value.activity) {
                                    (
                                        shinki_emu_patch::PatchActivity::Phase,
                                        shinki_emu_patch::PatchActivity::Phase,
                                    ) => true,
                                    (
                                        shinki_emu_patch::PatchActivity::Download {
                                            name: a, ..
                                        },
                                        shinki_emu_patch::PatchActivity::Download {
                                            name: b, ..
                                        },
                                    ) => a == b,
                                    (
                                        shinki_emu_patch::PatchActivity::Check { label: a, .. },
                                        shinki_emu_patch::PatchActivity::Check { label: b, .. },
                                    ) => a == b,
                                    _ => false,
                                });
                        let same_phase =
                            previous.is_some_and(|index| events[index].phase == value.phase);
                        let done = value.total.is_some_and(|total| value.completed >= total);
                        if let Some(index) = previous {
                            events[index] = value;
                        } else if events.len() < 513 {
                            events.push(value);
                        }
                        drop(events);
                        let now = Instant::now();
                        let should_wake = if first || !same_phase || done {
                            *last_wake.lock().unwrap_or_else(|p| p.into_inner()) = Some(now);
                            true
                        } else {
                            let mut guard = last_wake.lock().unwrap_or_else(|p| p.into_inner());
                            let elapsed = guard.is_none_or(|prev| {
                                now.saturating_duration_since(prev) >= Duration::from_millis(100)
                            });
                            if elapsed {
                                *guard = Some(now);
                            }
                            elapsed
                        };
                        if should_wake {
                            progress_wake();
                        }
                    };
                    match operation {
                        PatchOperation::Apply(request, releases, downloads, plugin_id) => {
                            let mut transform =
                                plugin_id.zip(dispatch).map(|(plugin_id, dispatch)| {
                                    let plugin_id: Arc<str> = plugin_id.into();
                                    let native_signal = signal.clone();
                                    move |operation: &str,
                                          input: &[u8],
                                          params: std::borrow::Cow<'static, [u8]>,
                                          _: &AtomicBool| {
                                        dispatch.transform(
                                            &plugin_id,
                                            operation,
                                            input,
                                            params,
                                            &native_signal,
                                        )
                                    }
                                });
                            shinki_emu_patch::apply_with_transform(
                                request,
                                &releases,
                                downloads.as_deref(),
                                signal,
                                progress,
                                transform.as_mut().map(|run| run as &mut PatchTransform<'_>),
                            )
                            .map(PatchCompletion::Applied)
                        }
                        PatchOperation::Restore(game) => {
                            shinki_emu_patch::restore_latest(&game, signal, progress)
                                .map(|()| PatchCompletion::Restored)
                        }
                    }
                }))
                .unwrap_or_else(|_| {
                    Err(PatchError::new(
                        PatchErrorKind::Script,
                        "conversion worker panicked",
                    ))
                });
                let _ = sender.send(result);
                wake();
            })
            .map_err(|cause| {
                format!("SHINKI_EMU_PATCH_IO: cannot start conversion worker: {cause}")
            })?;
        Ok(Self {
            restoring,
            in_place,
            id,
            source_game_id,
            cancelled,
            progress,
            completion,
            thread: Some(thread),
        })
    }

    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub(super) fn join(&mut self) -> Result<(), String> {
        if self
            .thread
            .take()
            .is_some_and(|thread| thread.join().is_err())
        {
            Err("SHINKI_EMU_PATCH_SCRIPT: conversion worker could not be joined".into())
        } else {
            Ok(())
        }
    }
}

impl Drop for PatchJob {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.cancel();
            let _ = self.join();
        }
    }
}

pub(super) struct PendingImport {
    pub output: PathBuf,
    pub source_game_id: String,
    pub profile: OutputProfile,
    pub in_place: bool,
}

fn patch_busy_error() -> String {
    format!(
        "SHINKI_EMU_PATCH_INVALID_REQUEST: {}",
        tr!("已有文件补丁任务或导入正在进行")
    )
}

impl ShinkiEmuManagerController {
    pub(super) fn patch_busy(&self) -> bool {
        self.patch_job.is_some() || self.patch_import.is_some()
    }

    /// `step`: 0 not started, 4 running or failed, 5 imported.
    pub(super) fn patch_state_view(&self) -> PatchStateViewModel {
        let mut view = self.patch_state.clone();
        view.running = self.patch_job.is_some();
        let selected_game = self
            .patch_game_id
            .as_deref()
            .and_then(|id| self.game(id).ok());
        let source = selected_game
            .as_ref()
            .and_then(|game| self.mapped_game_directory(game));
        // A restore owns exclusive Windows backup handles; do not inspect its
        // changing namespace while the worker is active.
        view.has_backup = self.patch_job.is_none()
            && source.is_some_and(|path| shinki_emu_patch::has_backup(path).unwrap_or(false));
        if view.running || !view.error.is_empty() {
            view.step = 4;
        }
        view.can_start = !self.patch_busy()
            && !self.patch_release_mismatch
            && self.active.is_none()
            && !self.startup_busy()
            && self.cores_ready()
            && source.is_some();
        if view.phase.is_empty() && !view.can_start {
            view.phase = if self.session_running() {
                tr!("结束游戏后才能应用文件补丁").into()
            } else if self.active.is_some() {
                tr!("游戏正在关闭，请稍候").into()
            } else if self.native_action.is_some() {
                tr!("正在加载核心…").into()
            } else if self.startup_busy() || !self.cores_ready() {
                self.startup_status()
            } else if selected_game.is_some() && source.is_none() {
                tr!("此游戏文件夹无法通过本机路径读写，不能应用文件补丁。").into()
            } else {
                tr!("请先选择游戏").into()
            };
        }
        view
    }

    /// Catalog recipes for a game linked to VNDB work `vn_id`: the work is listed
    /// and the game's chosen emulator (else any probe candidate) consumes the
    /// output. The preset's patch for the game's release and emulator is marked.
    pub(super) fn patch_recipes(
        &self,
        game_id: &str,
        vn_id: &str,
    ) -> Result<Vec<RecipeViewModel>, String> {
        let Some(catalog) = &self.metadata_catalog else {
            return Ok(Vec::new());
        };
        let emulators = self.patch_emulators(game_id);
        let recommended = self
            .recommended_preset(game_id)?
            .and_then(|preset| preset.patch.as_deref());
        Ok(shinki_emu_manager_domain::patches::recipes(
            &catalog.patches,
            vn_id,
            &emulators,
            recommended,
        ))
    }

    fn patch_emulators(&self, game_id: &str) -> Vec<&str> {
        let choices = self
            .candidates
            .get(game_id)
            .map(std::slice::from_ref)
            .or_else(|| self.probe_choices.get(game_id).map(Vec::as_slice))
            .unwrap_or_default();
        self.metadata_catalog
            .iter()
            .flat_map(|catalog| &catalog.patches.entries)
            .flat_map(|entry| &entry.emulators)
            .map(String::as_str)
            .filter(|id| {
                choices.iter().any(|c| {
                    matches_family(self.registry.installed(), id, &c.plugin_id, &c.family_id)
                })
            })
            .collect()
    }

    /// Applicable recipes and the hint shown with them; a game without a VNDB
    /// link has no catalog recipes.
    pub(super) fn patch_choices(
        &self,
        game_id: &str,
        identities: &[shinki_emu_manager_core::ExternalIdentityRecord],
    ) -> Result<(Vec<RecipeViewModel>, String), String> {
        let Some(vn_id) = Self::vndb_id(identities) else {
            return Ok((
                Vec::new(),
                tr!("先在 游戏设置→作品资料 关联 VNDB 作品").into(),
            ));
        };
        let recipes = self.patch_recipes(game_id, vn_id)?;
        let hint = shinki_emu_manager_domain::patches::hint(
            self.metadata_catalog.as_ref().map(|v| &v.patches),
            vn_id,
            &self.patch_emulators(game_id),
            recipes.is_empty(),
        );
        Ok((recipes, hint))
    }

    pub(super) fn search_patch_games(&mut self, query: &str) -> Result<ManagerViewModel, String> {
        self.patch_query = shinki_emu_manager_domain::patches::query(query)?;
        self.model()
    }

    pub(super) fn set_patch_link_filter(
        &mut self,
        filter: &str,
    ) -> Result<ManagerViewModel, String> {
        self.patch_link_filter = shinki_emu_manager_domain::patches::filter(filter)?;
        self.model()
    }

    /// Choose the source game. Another game, or a finished or failed run, starts
    /// over with the game directory as patch input.
    pub(super) fn select_patch_game(&mut self, game_id: &str) -> Result<ManagerViewModel, String> {
        if self.patch_busy() {
            return Err(patch_busy_error());
        }
        let game = self.game(game_id)?;
        let path = self.patch_game_path(&game)?;
        if self.patch_release_mismatch && self.patch_game_id.as_deref() == Some(game_id) {
            return self.model();
        }
        let unchanged = self.patch_game_id.as_deref() == Some(game_id)
            && self.patch_state.step == 0
            && self.patch_state.error.is_empty();
        if !unchanged {
            let patch_directory = dunce::simplified(path)
                .to_str()
                .ok_or("SHINKI_EMU_GAME_PATH_UTF8")?
                .to_owned();
            self.patch_release_mismatch = false;
            self.patch_state = PatchStateViewModel {
                patch_directory,
                ..Default::default()
            };
            self.patch_game_id = Some(game.game_id);
        }
        self.model()
    }

    fn patch_game(&self) -> Result<GameRecord, String> {
        let id = self
            .patch_game_id
            .as_deref()
            .ok_or("SHINKI_EMU_PATCH_GAME_REQUIRED")?;
        let game = self.game(id)?;
        let path = self.patch_game_path(&game)?;
        let location = path.to_str().ok_or("SHINKI_EMU_GAME_PATH_UTF8")?.to_owned();
        Ok(GameRecord { location, ..game })
    }

    /// Configs are not interchangeable between members of an engine family.
    /// Do not infer a release from a lone compatibility report or a work ID.
    pub(super) fn patch_config(
        &self,
        game_id: &str,
        vn: &str,
    ) -> Option<&shinki_emu_metadata::IndexedFile> {
        let catalog = self.metadata_catalog.as_ref()?;
        let release = self.pinned_releases.get(game_id)?;
        let plugin = &self.candidates.get(game_id)?.plugin_id;
        shinki_emu_patch::game_config(&catalog.index, vn, &release.release_id, plugin)
    }

    pub(super) fn install_game_config(
        &mut self,
        game_id: &str,
        path: &str,
        sha256: &str,
    ) -> Result<ManagerViewModel, String> {
        const CHANGED: &str = "SHINKI_EMU_PATCH_CHANGED: game configuration selection changed";
        self.ensure_owner_idle()?;
        if self.patch_busy() || self.startup_busy() || !self.cores_ready() {
            return Err(patch_busy_error());
        }
        let game = self.patch_game()?;
        if game.game_id != game_id {
            return Err(CHANGED.into());
        }
        let identities = self.library.external_identities(game_id).map_err(|e| e.to_string())?;
        let vn = Self::vndb_id(&identities).ok_or(CHANGED)?;
        let entry = self.patch_config(game_id, vn).ok_or(CHANGED)?;
        if entry.path != path || entry.sha256 != sha256 {
            return Err(CHANGED.into());
        }
        let catalog = self.metadata_catalog.as_ref().ok_or(CHANGED)?;
        let release = self.pinned_releases.get(game_id).ok_or(CHANGED)?;
        let plugin = &self.candidates.get(game_id).ok_or(CHANGED)?.plugin_id;
        shinki_emu_patch::install_game_config(
            &catalog.root, &catalog.index, self.patch_game_path(&game)?, vn,
            &release.release_id, plugin,
        ).map_err(|e| e.to_string())?;
        self.show_snackbar(tr!("已将 config.toml 保存到游戏目录"), None);
        self.model()
    }

    pub(super) fn patch_game_path<'a>(&'a self, game: &'a GameRecord) -> Result<&'a Path, String> {
        #[cfg(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        ))]
        if optical::is_optical(&game.location) {
            return Err(
                "SHINKI_EMU_PATCH_INVALID_REQUEST: mounted optical media is read-only".into(),
            );
        }
        self.native_game_directory(game).map_err(|_| {
            format!(
                "SHINKI_EMU_PATCH_INVALID_REQUEST: {}",
                tr!("此游戏文件夹无法通过本机路径读写，不能应用文件补丁。")
            )
        })
    }

    /// Choose a catalog recipe that applies to the selected game.
    pub(super) fn select_patch_recipe(&mut self, id: &str) -> Result<ManagerViewModel, String> {
        let game = self.patch_game()?;
        let identities = self
            .library
            .external_identities(&game.game_id)
            .map_err(|error| error.to_string())?;
        let (recipes, _) = self.patch_choices(&game.game_id, &identities)?;
        if !recipes.iter().any(|recipe| recipe.id == id) {
            return Err("SHINKI_EMU_PATCH_RECIPE_UNKNOWN".into());
        }
        self.set_patch_selection(Choice::Script(id.into()))
    }

    /// Choose a trusted local Luau script.
    pub(super) fn set_patch_script(&mut self, path: &Path) -> Result<ManagerViewModel, String> {
        let path = path
            .to_str()
            .ok_or("SHINKI_EMU_PATCH_PATH: script path must be Unicode")?
            .to_owned();
        self.set_patch_selection(Choice::Script(path))
    }

    pub(super) fn set_patch_mode(&mut self, in_place: bool) -> Result<ManagerViewModel, String> {
        self.set_patch_selection(Choice::InPlace(in_place))
    }

    pub(super) fn restore_patch(&mut self) -> Result<ManagerViewModel, String> {
        if self.patch_busy() {
            return Err(patch_busy_error());
        }
        self.ensure_owner_idle()?;
        let game = self.patch_game()?;
        let wake = self
            .host_wake
            .clone()
            .ok_or("SHINKI_EMU_HOST_WAKE_REQUIRED")?;
        let id = self
            .patch_sequence
            .checked_add(1)
            .ok_or("SHINKI_EMU_PATCH_BOUNDS")?;
        let game_path = PathBuf::from(&game.location);
        self.patch_job = Some(PatchJob::start(
            id,
            game.game_id,
            PatchOperation::Restore(game_path.clone()),
            wake,
            &self.registry,
        )?);
        self.patch_sequence = id;
        self.patch_state.in_place = true;
        self.patch_state.output = game_path.to_string_lossy().into_owned();
        self.patch_state.phase = tr!("正在还原最近一次补丁…").into();
        self.patch_state.error.clear();
        self.model()
    }

    /// `kind` is `patch` (input directory, initially the game directory) or `output`.
    pub(super) fn set_patch_directory(
        &mut self,
        kind: &str,
        path: &Path,
    ) -> Result<ManagerViewModel, String> {
        let path = dunce::simplified(path)
            .to_str()
            .ok_or("SHINKI_EMU_PATCH_PATH: directory path must be Unicode")?
            .to_owned();
        match kind {
            "patch" => self.set_patch_selection(Choice::Input(path)),
            "output" => self.set_patch_selection(Choice::Output(path)),
            _ => Err("SHINKI_EMU_PATCH_INVALID_REQUEST: unknown directory kind".into()),
        }
    }

    fn set_patch_selection(&mut self, choice: Choice) -> Result<ManagerViewModel, String> {
        if self.patch_busy() {
            return Err(patch_busy_error());
        }
        self.patch_game()?;
        patches::choose(
            &mut self.patch_state,
            &mut self.patch_release_mismatch,
            choice,
        );
        self.model()
    }

    fn recipe_script(&self, id: &str) -> Result<PathBuf, String> {
        let catalog = self
            .metadata_catalog
            .as_ref()
            .ok_or("SHINKI_EMU_PATCH_RECIPE_UNKNOWN")?;
        catalog
            .patches
            .entries
            .iter()
            .find(|patch| patch.id == id)
            .map(|patch| catalog.patch_directory().join(&patch.recipe.script))
            .ok_or_else(|| "SHINKI_EMU_PATCH_RECIPE_UNKNOWN".into())
    }

    /// Start the selected recipe or local script on the selected game.
    pub(super) fn start_patch(&mut self) -> Result<ManagerViewModel, String> {
        let state = &self.patch_state;
        let script = if state.script.is_empty() {
            PathBuf::new()
        } else {
            self.recipe_script(&state.script)
                .unwrap_or_else(|_| PathBuf::from(&state.script))
        };
        let patch = PathBuf::from(&state.patch_directory);
        let output = PathBuf::from(&state.output_directory);
        self.start_file_patch(&script, &patch, &output)
    }

    /// Select the game imported from the finished conversion.
    pub(super) fn open_patch_output(&mut self) -> Result<ManagerViewModel, String> {
        let output = fs::canonicalize(&self.patch_state.output)
            .map_err(|_| "SHINKI_EMU_PATCH_PATH: completed output is no longer available")?;
        let game = self
            .library
            .list_games()
            .map_err(|error| error.to_string())?
            .into_iter()
            .find(|game| self.mapped_game_directory(game) == Some(output.as_path()))
            .ok_or("SHINKI_EMU_GAME_NOT_FOUND")?;
        self.select_case(&game.game_id)
    }

    pub(super) fn start_file_patch(
        &mut self,
        script: &Path,
        patch: &Path,
        output: &Path,
    ) -> Result<ManagerViewModel, String> {
        if self.patch_busy() {
            return Err(patch_busy_error());
        }
        self.ensure_owner_idle()?;
        if self.patch_release_mismatch {
            return Err(self.patch_state.error.clone());
        }
        if self.startup_busy() {
            return Err("SHINKI_EMU_FAMILY_INITIALIZING".into());
        }
        if !self.cores_ready() {
            return Err("SHINKI_EMU_CORES_NOT_READY".into());
        }
        patches::validate_selection(
            !script.as_os_str().is_empty(),
            self.patch_state.in_place,
            !output.as_os_str().is_empty(),
        )?;
        let game = self.patch_game()?;
        let source = PathBuf::from(&game.location);
        let (releases, downloads) = self
            .metadata_catalog
            .as_ref()
            .and_then(|catalog| {
                catalog
                    .patches
                    .entries
                    .iter()
                    .find(|entry| {
                        entry.id == self.patch_state.script
                            && catalog.patch_directory().join(&entry.recipe.script) == script
                    })
                    .map(|entry| (entry.releases.clone(), Some(entry.downloads.clone())))
            })
            .map(Ok)
            .unwrap_or_else(|| {
                if script.with_extension("patch.json").exists() {
                    shinki_emu_patch::read_release_bindings(script).map(|releases| (releases, None))
                } else {
                    Ok((Vec::new(), None))
                }
            })
            .map_err(|error| format!("SHINKI_EMU_PATCH_RELEASE_REQUIRED: {error}"))?;
        let request = PatchRequest {
            script: script.to_owned(),
            patch: if patch.as_os_str().is_empty() {
                source.clone()
            } else {
                patch.to_owned()
            },
            source,
            mode: if self.patch_state.in_place {
                PatchMode::InPlace
            } else {
                PatchMode::NewDirectory {
                    output: output.to_owned(),
                }
            },
        };
        let id = self
            .patch_sequence
            .checked_add(1)
            .ok_or("SHINKI_EMU_PATCH_BOUNDS: conversion identity exhausted")?;
        let wake = self
            .host_wake
            .clone()
            .ok_or("SHINKI_EMU_HOST_WAKE_REQUIRED")?;
        let plugin_id = self
            .candidates
            .get(&game.game_id)
            .filter(|candidate| self.plugin_available(&candidate.plugin_id))
            .map(|candidate| candidate.plugin_id.clone());
        let job = PatchJob::start(
            id,
            game.game_id,
            PatchOperation::Apply(request, releases, downloads, plugin_id),
            wake,
            &self.registry,
        )?;
        self.patch_sequence = id;
        self.patch_job = Some(job);
        self.patch_state = PatchStateViewModel {
            phase: tr!("准备文件补丁任务…").into(),
            output: if self.patch_state.in_place {
                game.location
            } else {
                output.to_string_lossy().into_owned()
            },
            script: std::mem::take(&mut self.patch_state.script),
            patch_directory: std::mem::take(&mut self.patch_state.patch_directory),
            output_directory: std::mem::take(&mut self.patch_state.output_directory),
            in_place: self.patch_state.in_place,
            ..Default::default()
        };
        self.model()
    }

    pub(super) fn cancel_file_patch(&mut self) -> Result<ManagerViewModel, String> {
        if let Some(job) = &self.patch_job {
            job.cancel();
            self.patch_state.phase = tr!("正在取消，等待文件句柄和工作线程回收…").into();
        }
        self.model()
    }

    pub(super) fn poll_file_patch(&mut self) -> Result<bool, String> {
        let Some(job) = self.patch_job.as_ref() else {
            return Ok(false);
        };
        let mut changed = false;
        let events = std::mem::take(
            &mut *job
                .progress
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()),
        );
        for progress in events {
            patches::progress(
                &mut self.patch_state,
                progress,
                job.cancelled.load(Ordering::Acquire),
            );
            changed = true;
        }
        let result = match job.completion.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(changed),
            Err(TryRecvError::Disconnected) => Err(PatchError::new(
                PatchErrorKind::Script,
                "conversion worker disconnected",
            )),
        };
        let mut job = self
            .patch_job
            .take()
            .expect("completed job retained until join");
        let joined = job.join();
        if job.id != self.patch_sequence {
            return Err("SHINKI_EMU_PATCH_INTEGRITY: stale conversion completion".into());
        }
        match result {
            Ok(PatchCompletion::Applied(result)) => {
                self.patch_state.output = result.output.to_string_lossy().into_owned();
                self.patch_state.completed = 1;
                self.patch_state.total = Some(1);
                if let Err(error) = joined {
                    self.patch_import_failed(error);
                    return Ok(true);
                }
                self.patch_state.phase = tr!("文件转换完成，正在导入独立目录…").into();
                let scan_root = if job.in_place {
                    // Keep the original library identity (including a SAF URI).
                    PathBuf::from(self.game(&job.source_game_id)?.location)
                } else {
                    result.output.clone()
                };
                self.patch_import = Some(PendingImport {
                    output: result.output.clone(),
                    source_game_id: std::mem::take(&mut job.source_game_id),
                    profile: result.profile,
                    in_place: job.in_place,
                });
                if let Err(error) = self.begin_scan(probe_worker::ScanKind::Import, vec![scan_root])
                {
                    self.patch_import.take();
                    self.patch_import_failed(error);
                }
            }
            Ok(PatchCompletion::Restored) => {
                if let Err(error) = joined {
                    self.patch_import_failed(error);
                    return Ok(true);
                }
                self.patch_state.phase = tr!("原文件已还原，正在重新探测游戏…").into();
                self.patch_state.error.clear();
                self.patch_state.step = 5;
                let game = self.game(&job.source_game_id)?;
                if let Err(error) = self.begin_scan(
                    probe_worker::ScanKind::Import,
                    vec![PathBuf::from(game.location)],
                ) {
                    self.patch_import_failed(error);
                }
            }
            Err(error) => {
                self.patch_release_mismatch = error.kind() == PatchErrorKind::ReleaseMismatch;
                self.patch_state.rolled_back = joined.is_ok() && error.rolled_back();
                if error.kind() == PatchErrorKind::Cancelled && joined.is_ok() {
                    self.patch_state.phase = tr!("已取消，游戏文件保持不变").into();
                    self.patch_state.error.clear();
                } else {
                    self.patch_state.phase = if job.restoring {
                        tr!("还原失败")
                    } else {
                        tr!("文件补丁处理失败")
                    }
                    .into();
                    self.patch_state.error = joined.err().unwrap_or_else(|| {
                        if error.kind() == PatchErrorKind::ReleaseMismatch {
                            format!("{}: {error}", tr!("游戏文件与补丁适用的发行版本不匹配"))
                        } else {
                            error.to_string()
                        }
                    });
                }
            }
        }
        Ok(true)
    }

    pub(super) fn patch_import_failed(&mut self, error: String) {
        self.patch_state.phase = tr!("文件转换完成，导入失败").into();
        self.patch_state.error = tr!("文件转换完成，导入失败：{error}", error = error);
    }

    pub(super) fn patch_import_succeeded(&mut self) {
        self.patch_state.phase = tr!("文件转换完成，已加入独立库条目").into();
        self.patch_state.error.clear();
        self.patch_state.step = 5;
    }

    pub(super) fn select_import_profile(
        &self,
        choices: &[Candidate],
        profile: &OutputProfile,
        source: Option<&str>,
    ) -> Result<usize, String> {
        let preferred = source.and_then(|id| self.candidates.get(id));
        choices.iter().enumerate()
            .filter(|(_, c)| matches_family(self.registry.installed(), &profile.plugin_id, &c.plugin_id, &c.family_id))
            .min_by_key(|(_, c)| (
                !preferred.is_some_and(|selected| selected.plugin_id == c.plugin_id),
                c.plugin_id != profile.plugin_id,
            ))
            .map(|(index, _)| index)
            .ok_or_else(|| "SHINKI_EMU_EMULATOR_SELECTION_INVALID: no compatible engine family for patch output".into())
    }

    pub(super) fn apply_import_profile(
        &mut self,
        game_id: &str,
        choices: Vec<Candidate>,
        selected: usize,
        profile: &OutputProfile,
    ) -> Result<(), String> {
        let selected = choices[selected].clone();
        self.library
            .defer_patch_configuration(
                game_id,
                &selected.family_id,
                &selected.plugin_id,
                &profile.configuration,
            )
            .map_err(|error| error.to_string())?;
        self.probe_choices.insert(game_id.to_owned(), choices);
        self.candidates.insert(game_id.to_owned(), selected);
        Ok(())
    }

    pub(super) fn apply_pending_profile(
        &mut self,
        game_id: &str,
        plugin_id: &str,
    ) -> Result<(), String> {
        let Some(configuration) = self
            .library
            .app_state::<BTreeMap<String, String>>(&format!(
                "pending-patch-configuration:{game_id}"
            ))
            .map_err(|error| error.to_string())?
        else {
            return Ok(());
        };
        let game = self.game(game_id)?;
        let profile = shinki_emu_patch::read_output_profile(
            self.native_game_directory(&game)?,
            &std::sync::atomic::AtomicBool::new(false),
        )
        .map_err(|error| error.to_string())?
        .ok_or("SHINKI_EMU_PATCH_INTEGRITY: receipt missing")?;
        if profile.configuration != configuration {
            return Err(
                "SHINKI_EMU_PATCH_INTEGRITY: output receipt changed before configuration".into(),
            );
        }
        let descriptor = self
            .registry
            .descriptor(plugin_id)
            .ok_or("SHINKI_EMU_CORE_MISSING")?;
        require_profile_capabilities(self.registry.installed(), &profile, descriptor)?;
        let family = descriptor.family_id.clone();
        let schema = self.registry.configuration(plugin_id)?;
        let values = profile_entries(&profile, plugin_id, &schema)?;
        self.library
            .apply_patch_profile(game_id, &family, plugin_id, &schema, &values)
            .map_err(|error| error.to_string())
    }

    /// A patch output is another installed copy of the source's work: it
    /// takes the source's VNDB identity, cached metadata and cover, but not
    /// its pinned release, settings or play records.
    pub(super) fn inherit_source_work(
        &mut self,
        source_game_id: &str,
        game_id: &str,
    ) -> Result<(), String> {
        let inherited = self
            .library
            .inherit_external_identity(
                source_game_id,
                game_id,
                MetadataProviderId::Vndb.as_str(),
                unix_time_ms()?,
            )
            .map_err(|error| error.to_string())?;
        if inherited {
            copy_cover(&self.data_dir, source_game_id, game_id)?;
        }
        Ok(())
    }
}

/// Copies the source's stored cover, whatever its extension, to `game_id`.
fn copy_cover(data_dir: &Path, source_game_id: &str, game_id: &str) -> Result<(), String> {
    const EXTENSIONS: [&str; 5] = ["png", "jpg", "webp", "gif", "bmp"];
    let directory = data_dir.join("covers");
    let Some(extension) = EXTENSIONS.into_iter().find(|extension| {
        directory
            .join(format!("{source_game_id}.{extension}"))
            .is_file()
    }) else {
        return Ok(());
    };
    for previous in EXTENSIONS {
        match fs::remove_file(directory.join(format!("{game_id}.{previous}"))) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("SHINKI_EMU_METADATA_COVER_REMOVE".into()),
        }
    }
    fs::copy(
        directory.join(format!("{source_game_id}.{extension}")),
        directory.join(format!("{game_id}.{extension}")),
    )
    .map(drop)
    .map_err(|_| "SHINKI_EMU_METADATA_COVER_WRITE".into())
}

#[cfg(test)]
mod patch_compatibility {
    use super::*;
    use shinki_emu_manager_core::model::{ConfigKind, ConfigValue};
    use shinki_emu_probe::family::{FamilyCapability, FamilyPluginDescriptor};

    #[test]
    fn patch_family_is_required_even_without_flags_and_capabilities_remain_mandatory() {
        let inv = RuntimeInventory::default();
        let mut profile = OutputProfile {
            plugin_id: "rfvp".into(),
            configuration: Default::default(),
            required_capabilities: 0,
        };
        let mut desc = FamilyPluginDescriptor {
            plugin_id: "alternate".into(),
            family_id: "ethornell".into(),
            abi_fingerprint: String::new(),
            version: String::new(),
            capabilities: vec![],
            supported_formats: vec![],
            display_name: String::new(),
            family_name: String::new(),
            render: None,
        };
        assert!(require_profile_capabilities(&inv, &profile, &desc).is_err());
        desc.family_id = "fvp".into();
        require_profile_capabilities(&inv, &profile, &desc).unwrap();
        profile.required_capabilities = 192;
        desc.capabilities
            .push(FamilyCapability::NativeScriptIdentity);
        assert!(require_profile_capabilities(&inv, &profile, &desc).is_err());
        desc.capabilities
            .push(FamilyCapability::ConfiguredFontPriority);
        require_profile_capabilities(&inv, &profile, &desc).unwrap();
    }

    #[test]
    fn patch_relative_files_stay_beneath_game_root() {
        let root = tempfile::tempdir().unwrap();
        let game = root.path().join("game");
        std::fs::create_dir_all(game.join("font")).unwrap();
        let font = game.join("font/custom.ttf");
        std::fs::write(&font, b"test").unwrap();
        assert!(patch_file(&game, "../font/custom.ttf").is_err());
        assert!(patch_file(&game, "font").is_err());
        assert!(patch_file(&game, "missing.ttf").is_err());
        assert!(patch_file(&game, font.to_str().unwrap()).is_err());
        assert_eq!(
            Path::new(&patch_file(&game, "font/custom.ttf").unwrap()),
            font.canonicalize().unwrap()
        );
    }

    #[test]
    fn patch_maps_encoding_to_target_schema_and_validates_values() {
        let schema = [ConfigField {
            id: "nls".into(),
            label: "Encoding".into(),
            group: String::new(),
            kind: ConfigKind::Enum {
                choices: vec!["auto".into(), "gbk".into()],
            },
            default: ConfigValue::Enum("auto".into()),
            description: String::new(),
            choice_labels: vec![],
            flags: Default::default(),
            step: None,
            unit: String::new(),
        }];
        for id in ["script_encoding", "text_encoding"] {
            let mut p = OutputProfile {
                plugin_id: "source".into(),
                configuration: BTreeMap::from([
                    (id.into(), "gbk".into()),
                    ("subtitle_map".into(), "sub.json".into()),
                ]),
                required_capabilities: 0,
            };
            assert_eq!(
                profile_entries(&p, "alternate", &schema).unwrap(),
                vec![ConfigEntry {
                    id: "nls".into(),
                    value: ConfigValue::Enum("gbk".into())
                }]
            );
            p.configuration.insert(id.into(), "invalid".into());
            assert!(profile_entries(&p, "alternate", &schema).is_err());
        }
    }
}
