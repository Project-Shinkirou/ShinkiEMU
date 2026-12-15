use roukaku_media_core::Viewport2D;
use shinki_emu_manager_core::{FilterSettings, InputMapping};
use std::{
    cell::Cell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

pub(super) use shinki_emu_manager_ui_slint::{
    App, Cores, Dialogs, Filters, GameSettings, Library, Logs, ManagerViewModel, Network, Notices,
    Onboarding, Patch, Performance, Selection, Session, Settings, SlintManagerAdapter,
    describe_error, report_error,
};
use slint::ComponentHandle;
use thiserror::Error;

use crate::gamepad::GameInputPump;
use crate::graphics_backend::{self, Launch, Platform};
use crate::platform;
use wiring::{FieldScope, Wiring};

#[path = "host_filter_perf.rs"]
mod filter_perf;
#[path = "host_filters.rs"]
mod filters;
#[path = "host_game_callbacks.rs"]
mod game_callbacks;
#[path = "host_library_callbacks.rs"]
mod library_callbacks;
#[path = "host_modals.rs"]
mod modals;
// Desktop drives the native window through winit; Android's NativeActivity
// surface has no winit window, so these modules gate their winit code and
// provide Android implementations of the same functions.
#[path = "host_pointer.rs"]
mod pointer;
#[path = "host_settings_callbacks.rs"]
mod settings_callbacks;
#[path = "host_store_callbacks.rs"]
mod store_callbacks;
#[path = "host_web_login.rs"]
mod web_login;
#[path = "host_window_commands.rs"]
mod window_commands;
#[path = "host_events.rs"]
mod window_events;
#[cfg(target_env = "ohos")]
#[path = "host_software_frame.rs"]
mod software_frame;
#[path = "host_wiring.rs"]
mod wiring;

type HostCallback = Box<dyn FnMut()>;
type HostCallbackSlot = std::rc::Rc<std::cell::RefCell<Option<HostCallback>>>;

use shinki_emu_render::{HostWake, ShinkiUnderlayRenderer, WgpuFrameContext, StageTextureUpdate, FilterApplyState, FilterEvent};

pub trait ManagerController: 'static {
    fn graphics_library(&mut self) -> Option<&mut shinki_emu_manager_core::Library> {
        None
    }

    fn self_update_action(
        &mut self,
        action: shinki_emu_manager_ui_slint::SelfUpdateAction,
    ) -> Result<ManagerViewModel, String>;
    fn store_action(
        &mut self,
        action: shinki_emu_manager_ui_slint::StoreAction,
    ) -> Result<ManagerViewModel, String>;
    /// Sign-in rule the embedded webview follows for the selected store.
    fn store_web_login(&self) -> Result<&'static shinki_emu_store::WebLogin, String>;
    /// Sign the selected store in with the cookies its webview captured.
    fn store_web_signed_in(
        &mut self,
        cookies: Vec<shinki_emu_store::WebCookie>,
    ) -> Result<ManagerViewModel, String>;
    fn game_fullscreen(&self) -> bool {
        false
    }
    fn take_game_icon(&mut self) -> Option<shinki_emu_manager_core::model::FamilyWindowIcon> {
        None
    }
    fn take_game_pointer(
        &mut self,
    ) -> Option<shinki_emu_manager_core::model::FamilyPointerRequest> {
        None
    }
    fn game_title(&self) -> Option<&str> {
        None
    }
    fn take_modal_update(&mut self) -> Option<crate::modal_service::ModalUiUpdate> {
        None
    }
    fn respond_modal(
        &mut self,
        _id: crate::modal_service::ModalId,
        _response: shinki_emu_manager_core::model::ModalResponse,
    ) -> Result<(), String> {
        Err("SHINKI_EMU_MANAGER_MODAL_SERVICE_UNAVAILABLE".into())
    }
    fn take_window_request(&mut self) -> Option<crate::window_service::WindowPresentation> {
        None
    }
    fn respond_window(
        &mut self,
        _request: &crate::window_service::WindowPresentation,
        _result: Result<crate::window_service::WindowOutcome, String>,
    ) -> Result<(), String> {
        Err("SHINKI_EMU_WINDOW_SERVICE_UNAVAILABLE".into())
    }
    fn native_failure(&self) -> Option<(&str, bool)> {
        None
    }
    fn retry_native(&mut self) -> Result<(), String> {
        Err("SHINKI_EMU_CORE_RETRY_UNAVAILABLE".into())
    }
    fn set_menu_suspended(&mut self, open: bool) -> Result<(), String>;
    fn set_window_state(
        &mut self,
        state: shinki_emu_manager_core::model::WindowState,
    ) -> Result<(), String>;
    fn set_game_viewport(&mut self, _viewport: Option<(u32, u32)>) {}
    fn has_game_presentation_extensions(&self) -> bool {
        false
    }
    fn update_game_presentation(
        &mut self,
        _hint: shinki_emu_abi::FramePacingHint,
        _viewport: Option<(u32, u32)>,
    ) {
    }
    fn physical_event(
        &mut self,
        event: shinki_emu_manager_core::model::FamilyEvent,
    ) -> Result<(), String>;
    fn is_game_active(&self) -> bool;
    #[cfg(target_env = "ohos")]
    fn input_session_epoch(&self) -> Option<u64>;
    /// A launch waiting for the game viewport or its selected core.
    fn has_pending_game_launch(&self) -> bool {
        false
    }
    #[cfg(target_os = "android")]
    fn defer_game_launch(&mut self, game_id: &str) -> Result<(), String>;
    #[cfg(target_os = "android")]
    fn take_deferred_game_launch(&mut self) -> Option<String>;
    /// Refresh a ready library or retry a recoverable scan failure.
    fn refresh_library(&mut self) -> Result<ManagerViewModel, String>;
    /// Cancel a running scan; core loading cannot be cancelled.
    fn cancel_library_scan(&mut self) -> Result<ManagerViewModel, String>;
    /// Hide a game from the library and later scans; the snackbar offers undo.
    fn remove_from_library(&mut self, game_id: &str) -> Result<ManagerViewModel, String>;
    fn restore_game(&mut self, game_id: &str) -> Result<ManagerViewModel, String>;
    fn delete_excluded_game(&mut self, game_id: &str) -> Result<ManagerViewModel, String>;
    /// Run the current snackbar action (undo removal or request a restart).
    fn snackbar_action(&mut self) -> Result<SnackbarOutcome, String>;
    /// Start capturing the next keyboard key for `button`; `game_id` targets a per-game mapping.
    fn begin_key_capture(
        &mut self,
        button: &str,
        game_id: Option<&str>,
    ) -> Result<ManagerViewModel, String>;
    fn cancel_key_capture(&mut self) -> Result<ManagerViewModel, String>;
    fn key_capture(&self) -> Option<KeyCaptureState<'_>>;
    /// Bind the captured key; keys without a mapping name keep the capture
    /// waiting and set the hint to “这个键不能用于映射”.
    fn capture_key(
        &mut self,
        code: shinki_emu_manager_core::model::KeyCode,
    ) -> Result<ManagerViewModel, String>;
    fn remove_library_root(&mut self, path: &str) -> Result<ManagerViewModel, String>;
    fn onboarding_completed(&self) -> Result<bool, String>;
    /// Persisted `AppearanceSettings::language`.
    fn language(&self) -> String;
    fn finish_onboarding(&mut self) -> Result<ManagerViewModel, String>;
    fn game_location(&self, game_id: &str) -> Result<std::path::PathBuf, String>;
    fn data_dir(&self) -> &std::path::Path;
    fn model(&mut self) -> Result<ManagerViewModel, String>;
    fn select_case(&mut self, case_id: &str) -> Result<ManagerViewModel, String>;
    fn search(&mut self, query: &str) -> Result<ManagerViewModel, String>;
    /// Create (empty `provider_id`) or update a translation provider card; an
    /// empty `secret` keeps the card's stored key.
    fn save_translation_provider(
        &mut self,
        provider_id: &str,
        name: &str,
        preset: &str,
        form: &shinki_emu_manager_ui_slint::TranslationFormViewModel,
        secret: &str,
    ) -> Result<ManagerViewModel, String>;
    /// Fetch the model list of the form's endpoint; an empty secret uses the
    /// key stored for `provider_id`.
    fn test_translation_connection(
        &mut self,
        provider_id: &str,
        form: &shinki_emu_manager_ui_slint::TranslationFormViewModel,
        secret: &str,
    ) -> Result<ManagerViewModel, String>;
    /// Translate game sessions through card `provider_id`.
    fn activate_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String>;
    fn duplicate_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String>;
    /// Delete a card that is not enabled, with its key.
    fn delete_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String>;
    fn set_translation_enabled(&mut self, enabled: bool) -> Result<ManagerViewModel, String>;
    fn set_sensitive_covers(&mut self, enabled: bool) -> Result<ManagerViewModel, String>;
    fn set_metadata_provider(&mut self, provider: &str) -> Result<ManagerViewModel, String>;
    fn save_bangumi_token(&mut self, token: &str) -> Result<ManagerViewModel, String>;
    fn clear_bangumi_token(&mut self) -> Result<ManagerViewModel, String>;
    fn add_game_directory(&mut self, path: &std::path::Path) -> Result<ManagerViewModel, String>;
    /// Import a mounted disc picked from `platform::optical_volumes()`. The
    /// controller checks that the same medium is still mounted, then scans its
    /// root in place like any game directory.
    #[cfg(any(
        windows,
        target_os = "macos",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    fn add_optical_game_directory(
        &mut self,
        volume: crate::platform::OpticalVolume,
    ) -> Result<ManagerViewModel, String>;
    #[cfg(target_os = "android")]
    fn android_storage_access_changed(&mut self) -> Result<ManagerViewModel, String> {
        self.model()
    }
    fn search_patch_games(&mut self, query: &str) -> Result<ManagerViewModel, String>;
    /// Patch game list link filter: "all" | "linked" | "unlinked".
    fn set_patch_link_filter(&mut self, filter: &str) -> Result<ManagerViewModel, String>;
    /// Source game of the patch page; another game starts the flow over.
    fn select_patch_game(&mut self, game_id: &str) -> Result<ManagerViewModel, String>;
    /// Catalog recipe id that applies to the patch game.
    fn select_patch_recipe(&mut self, id: &str) -> Result<ManagerViewModel, String>;
    fn set_patch_mode(&mut self, in_place: bool) -> Result<ManagerViewModel, String>;
    fn restore_patch(&mut self) -> Result<ManagerViewModel, String>;
    fn set_patch_script(&mut self, path: &std::path::Path) -> Result<ManagerViewModel, String>;
    /// `kind` is `patch` or `output`.
    fn set_patch_directory(
        &mut self,
        kind: &str,
        path: &std::path::Path,
    ) -> Result<ManagerViewModel, String>;
    /// Convert the patch game with the chosen script and directories.
    fn start_patch(&mut self) -> Result<ManagerViewModel, String>;
    fn cancel_file_patch(&mut self) -> Result<ManagerViewModel, String>;
    /// Select the game imported from the finished conversion.
    fn open_patch_output(&mut self) -> Result<ManagerViewModel, String>;
    fn filter_settings(&self) -> FilterSettings;
    /// Roll back a persisted request if its first GPU dispatch rejects it.
    fn finish_filter_activation(
        &mut self,
        accepted: bool,
    ) -> Result<Option<ManagerViewModel>, String>;
    /// Filter changes are prepared on the renderer before persisting. The
    /// renderer keeps the previous active chain until the new one dispatches.
    fn set_filter_preset(
        &mut self,
        id: &str,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String>;
    fn edit_filter_chain(
        &mut self,
        edit: FilterChainEdit<'_>,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String>;
    fn set_filter_parameter(
        &mut self,
        key: &str,
        value: &str,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String>;
    fn reset_filter_parameters(
        &mut self,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String>;
    /// Load an external HLSL effect (at most 1 MiB).
    fn load_filter_source(
        &mut self,
        path: &std::path::Path,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String>;
    fn game_input(&mut self, control: &str, pressed: bool, value: f32) -> Result<(), String>;
    /// Send pending gameplay input to the active native owner without polling it.
    fn flush_game_input(&mut self) -> Result<(), String>;
    /// Clear physical keys and modifiers when focus leaves the game surface
    /// so a later focus cannot inherit a stuck input state.
    fn release_inputs(&mut self) -> Result<(), String>;
    fn launch(&mut self, case_id: &str) -> Result<ManagerViewModel, String>;
    fn leave_game(&mut self) -> Result<ManagerViewModel, String>;
    fn search_metadata(&mut self, query: &str) -> Result<ManagerViewModel, String>;
    fn refresh_metadata(&mut self) -> Result<ManagerViewModel, String>;
    fn accept_match(&mut self, _candidate_id: &str) -> Result<ManagerViewModel, String>;
    fn unlink_identity(&mut self) -> Result<ManagerViewModel, String>;
    fn update_bangumi_play_status(
        &mut self,
        _status: &str,
        _rating: i32,
        _note: &str,
    ) -> Result<ManagerViewModel, String>;
    fn poll_platform(&mut self) -> Result<Option<ManagerViewModel>, String>;
    fn set_host_wake(&mut self, _wake: HostWake);
    /// Next UI input/metadata service deadline. Native core clocks are independent.
    fn runtime_deadline(&self) -> Option<Instant>;
    /// Drain owner results and enqueue input; never execute a native core on UI.
    fn advance_runtime(&mut self) -> Result<Option<ManagerViewModel>, String>;
    fn set_appearance(
        &mut self,
        appearance: shinki_emu_manager_core::AppearanceSettings,
    ) -> Result<ManagerViewModel, String>;
    /// Stage a local `.zip` core package; applied before activation or on restart.
    fn install_core(&mut self, source: &std::path::Path) -> Result<ManagerViewModel, String>;
    /// Download the newest catalog release of a core; needs network permission.
    fn install_online_core(
        &mut self,
        package_id: &str,
        origin: &str,
    ) -> Result<ManagerViewModel, String>;
    fn add_core_source(&mut self, url: &str) -> Result<ManagerViewModel, String>;
    fn toggle_core_source(&mut self, id: &str, enabled: bool) -> Result<ManagerViewModel, String>;
    fn remove_core_source(&mut self, id: &str) -> Result<ManagerViewModel, String>;
    fn refresh_core_sources(&mut self) -> Result<ManagerViewModel, String>;
    fn confirm_core_replacement(&mut self) -> Result<ManagerViewModel, String>;
    fn cancel_core_replacement(&mut self) -> Result<ManagerViewModel, String>;
    /// Download every installed core with a newer release, a bounded number at a time.
    fn update_all_cores(&mut self) -> Result<ManagerViewModel, String>;
    /// Run the failed cores of the finished 全部更新 run again.
    fn retry_failed_cores(&mut self) -> Result<ManagerViewModel, String>;
    /// Stop a queued or transferring download; nothing is staged.
    fn cancel_core_download(&mut self, plugin_id: &str) -> Result<ManagerViewModel, String>;
    fn cancel_core_batch(&mut self) -> Result<ManagerViewModel, String>;
    /// Hide the summary of a finished 全部更新 run.
    fn dismiss_core_batch(&mut self) -> Result<ManagerViewModel, String>;
    /// Cancel or schedule removal of the exact directory from the core card.
    fn uninstall_core(&mut self, stem: &str) -> Result<ManagerViewModel, String>;
    fn log_text(&self, core: &str) -> Result<(String, usize), String>;
    fn engine_action(&mut self, control: u32) -> Result<(), String>;
    /// Every configuration setter below persists immediately and fails with
    /// `SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE` while a game runs.
    fn set_game_emulator(
        &mut self,
        game_id: &str,
        plugin_id: &str,
    ) -> Result<ManagerViewModel, String>;
    /// `raw` is an option value or its label; invalid values leave storage unchanged.
    fn set_game_config(
        &mut self,
        game_id: &str,
        field_id: &str,
        raw: &str,
    ) -> Result<ManagerViewModel, String>;
    fn reset_game_config(
        &mut self,
        game_id: &str,
        field_id: &str,
    ) -> Result<ManagerViewModel, String>;
    fn set_emulator_default(
        &mut self,
        plugin_id: &str,
        field_id: &str,
        raw: &str,
    ) -> Result<ManagerViewModel, String>;
    fn reset_emulator_default(
        &mut self,
        plugin_id: &str,
        field_id: &str,
    ) -> Result<ManagerViewModel, String>;
    /// Choose the emulator whose defaults the cores page edits; empty clears it.
    fn select_emulator_defaults(&mut self, plugin_id: &str) -> Result<ManagerViewModel, String>;
    /// Explicitly initialize only this game's selected implementation for advanced settings.
    fn prepare_game_configuration(&mut self, game_id: &str) -> Result<ManagerViewModel, String>;
    /// Explicitly initialize/describe one implementation without opening a game.
    fn diagnose_core(&mut self, plugin_id: &str) -> Result<ManagerViewModel, String>;
    /// How to pick a value for a path field: folder or file, title, file types.
    fn config_path_pick(&self, game_id: &str, field_id: &str) -> Result<ConfigPathPick, String>;
    /// Store the path picked for a path field.
    fn set_config_path(
        &mut self,
        game_id: &str,
        field_id: &str,
        path: &std::path::Path,
    ) -> Result<ManagerViewModel, String>;
    /// `None` follows the emulator default.
    fn set_render_preference(
        &mut self,
        game_id: &str,
        preference: Option<shinki_emu_manager_core::RenderPreference>,
    ) -> Result<ManagerViewModel, String>;
    fn set_emulator_render_default(
        &mut self,
        plugin_id: &str,
        preference: shinki_emu_manager_core::RenderPreference,
    ) -> Result<ManagerViewModel, String>;
    /// Library sort mode: "title" | "recent" | "play_time".
    fn set_library_sort(&mut self, _mode: &str) -> Result<ManagerViewModel, String>;
    /// Compatibility filter: "all" | "perfect" | "completable" | "flawed" |
    /// "boot_only" | "unplayable" | "unknown".
    fn set_compatibility_filter(&mut self, _filter: &str) -> Result<ManagerViewModel, String>;
    /// Engine family filter: "" (all) | "unrecognized" | canonical family ID.
    fn set_engine_filter(&mut self, _filter: &str) -> Result<ManagerViewModel, String>;
    /// Playability filter: "all" | "ready" | "missing_core" | "unrecognized".
    fn set_playability_filter(&mut self, _filter: &str) -> Result<ManagerViewModel, String>;
    /// Metadata link filter: "all" | "linked" | "unlinked".
    fn set_metadata_filter(&mut self, _filter: &str) -> Result<ManagerViewModel, String>;
    /// Play status filter: "all" | "played" | "unplayed".
    fn set_play_status_filter(&mut self, _filter: &str) -> Result<ManagerViewModel, String>;
    /// Clear search query and reset every library filter to its default value.
    fn reset_library_filters(&mut self) -> Result<ManagerViewModel, String>;
    /// Queue an ShinkiEMU-metadata synchronization.
    fn sync_metadata(&mut self) -> Result<ManagerViewModel, String>;
    /// Write the selected release's recommended configuration as game overrides.
    fn apply_recommended_config(&mut self, game_id: &str) -> Result<ManagerViewModel, String>;
    /// Fetch the VNDB releases (rIDs) of the selected work so its local
    /// installation can be pinned to a specific game version.
    fn fetch_releases(&mut self) -> Result<ManagerViewModel, String>;
    /// Pin the selected installation to a specific VNDB release (rID).
    fn pin_release(&mut self, _release_id: &str) -> Result<ManagerViewModel, String>;
    /// The pump mapping: the running game's mapping, otherwise the global one.
    /// Push it to `GameInputPump::set_mapping` after every mapping change.
    fn input_mapping(&self) -> InputMapping;
    fn set_gamepad_enabled(&mut self, enabled: bool) -> Result<ManagerViewModel, String>;
    fn set_gamepad_deadzone(&mut self, deadzone: &str) -> Result<ManagerViewModel, String>;
    /// Bind a global gamepad input to a key name; an empty key removes the binding.
    fn set_gamepad_binding(&mut self, button: &str, key: &str) -> Result<ManagerViewModel, String>;
    /// Restore the recommended VN button bindings.
    fn reset_gamepad_bindings(&mut self) -> Result<ManagerViewModel, String>;
    /// Enabling copies the global mapping to the game; disabling removes the override.
    fn set_game_input_override(
        &mut self,
        game_id: &str,
        enabled: bool,
    ) -> Result<ManagerViewModel, String>;
    fn set_game_gamepad_binding(
        &mut self,
        game_id: &str,
        button: &str,
        key: &str,
    ) -> Result<ManagerViewModel, String>;
}

/// A path field's picker request.
pub struct ConfigPathPick {
    /// Pick an existing directory instead of a file.
    pub directory: bool,
    pub title: String,
    /// File types offered for a file pick; absent accepts any file.
    pub filter: Option<shinki_emu_core_host::ConfigFileFilter>,
}

pub enum SnackbarOutcome {
    LibraryRoots,
    Model(Box<ManagerViewModel>),
    Restart,
}

/// The controller's pending key capture.
pub struct KeyCaptureState<'a> {
    pub button: &'a str,
    pub game_id: Option<&'a str>,
    /// Non-empty after an unmappable key; the capture keeps waiting.
    pub hint: &'a str,
}

/// What the host does with a window close request.
#[derive(Debug)]
pub enum CloseDecision {
    /// A game was running and has been left; the Manager window stays open.
    KeepWindow(Result<Box<ManagerViewModel>, String>),
    HideWindow,
}

/// Closing the window while a game runs only leaves the game.
pub fn close_requested<C: ManagerController>(controller: &mut C) -> CloseDecision {
    if controller.is_game_active() {
        CloseDecision::KeepWindow(controller.leave_game().map(Box::new))
    } else {
        CloseDecision::HideWindow
    }
}



/// Zero-based indices in the user-visible chain, before backend expansion.
pub enum FilterChainEdit<'a> {
    Restore,
    Select(i32),
    Add(&'a str),
    Remove(i32),
    Move { from: i32, to: i32 },
}
pub type FilterApply<'a> = &'a mut dyn FnMut(&FilterSettings) -> Result<FilterApplyState, String>;

fn fire_host_callback(slot: &HostCallbackSlot) {
    let Some(mut callback) = slot.borrow_mut().take() else {
        return;
    };
    callback();
    *slot.borrow_mut() = Some(callback);
}

fn release_session_mapping<C: ManagerController>(
    controller: &std::cell::RefCell<C>,
    gamepad: &std::cell::RefCell<GameInputPump>,
    holds_session: &Cell<bool>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
) {
    if holds_session.replace(false) {
        let mapping = controller.borrow().input_mapping();
        if let Err(error) = gamepad.borrow_mut().set_mapping(mapping) {
            report_error(window, &error);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HostExit {
    Quit,
    Restart,
}

#[derive(Debug, Error)]
pub enum HostError {
    #[error("SHINKI_EMU_HOST_BACKEND: {0}")]
    Backend(#[from] slint::PlatformError),
    #[error("SHINKI_EMU_HOST_RENDERER: {0}")]
    Renderer(String),
}

pub fn run_manager<C: ManagerController, R: ShinkiUnderlayRenderer>(
    controller: C,
    renderer: R,
) -> Result<HostExit, HostError> {
    run_manager_with_initial_state(controller, renderer, false)
}

const FOLLOW_REFRESH_RATE: &str = "refresh-rate";

fn presentation_interval_ns(limit: &str, refresh_period_ns: u64) -> u64 {
    match limit {
        FOLLOW_REFRESH_RATE => refresh_period_ns,
        "30" => 1_000_000_000_u64.div_ceil(30),
        "60" => 1_000_000_000_u64.div_ceil(60),
        "120" => 1_000_000_000_u64.div_ceil(120),
        _ => 0,
    }
}

fn valid_presentation_limit(limit: &str) -> bool {
    matches!(limit, "unlimited" | FOLLOW_REFRESH_RATE | "30" | "60" | "120")
}

#[test]
fn refresh_rate_presentation_limit_preserves_the_monitor_period() {
    assert_eq!(presentation_interval_ns(FOLLOW_REFRESH_RATE, 6_944_444), 6_944_444);
    assert_eq!(presentation_interval_ns(FOLLOW_REFRESH_RATE, 0), 0);
    assert_eq!(presentation_interval_ns("60", 6_944_444), 16_666_667);
    assert!(valid_presentation_limit(FOLLOW_REFRESH_RATE));
}

pub fn run_manager_with_initial_state<C: ManagerController, R: ShinkiUnderlayRenderer>(
    mut controller: C,
    renderer: R,
    game_active: bool,
) -> Result<HostExit, HostError> {
    let launch = Launch::begin(
        controller.graphics_library(),
        Platform::CURRENT,
        std::env::var_os("WGPU_BACKEND").is_some(),
    )
    .map_err(HostError::Renderer)?;
    crate::startup::mark("ui_backend_begin");
    #[cfg(not(target_env = "ohos"))]
    select_wgpu_backend(&launch)?;
    #[cfg(target_env = "ohos")]
    platform::ohos::set_graphics_choice(launch.choice);
    crate::startup::mark("ui_backend_selected");
    let adapter = std::rc::Rc::new(SlintManagerAdapter::new()?);
    crate::startup::mark("window_object_created");
    shinki_emu_manager_ui_slint::i18n::apply(&controller.language());
    adapter.apply(&controller.model().map_err(HostError::Renderer)?);
    if !controller
        .onboarding_completed()
        .map_err(HostError::Renderer)?
    {
        adapter
            .window()
            .global::<App>()
            .set_page("onboarding".into());
    }
    let settings = adapter.window().global::<Settings>();
    if let Some(library) = controller.graphics_library()
        && let Ok(Some(depth)) = library.app_state::<usize>(crate::SCAN_DEPTH_KEY)
        && depth <= crate::MAX_CONFIGURED_SCAN_DEPTH
    {
        settings.set_scan_depth(depth.to_string().into());
    }
    const LOG_LEVEL_KEY: &str = "diagnostics.log_level";
    settings.set_log_level_configurable(crate::diagnostics::level_is_configurable());
    if crate::diagnostics::level_is_configurable()
        && let Some(library) = controller.graphics_library()
        && let Ok(Some(level)) = library.app_state::<String>(LOG_LEVEL_KEY)
        && crate::diagnostics::valid_level(&level)
        && crate::diagnostics::set_level(&level).is_ok()
    {
        settings.set_log_level(level.into());
    }
    const PRESENTATION_LIMIT_KEY: &str = "graphics.presentation_limit";
    const OUTPUT_SCALING_KEY: &str = "graphics.output_scaling";
    if let Some(library) = controller.graphics_library()
        && let Ok(Some(scaling)) = library.app_state::<String>(OUTPUT_SCALING_KEY)
        && matches!(scaling.as_str(), "bilinear" | "nearest" | "lanczos3")
    {
        settings.set_output_scaling(scaling.into());
    }
    if let Some(library) = controller.graphics_library()
        && let Ok(Some(limit)) = library.app_state::<String>(PRESENTATION_LIMIT_KEY)
        && valid_presentation_limit(&limit)
    {
        settings.set_presentation_limit(limit.into());
    }
    settings.set_graphics_backend_choice(launch.choice.into());
    settings.set_graphics_backend_running_choice(launch.choice.into());
    settings.set_graphics_backend_recovered(launch.recovered);
    if !launch.overridden && controller.graphics_library().is_some() {
        let choices = Platform::CURRENT.choices();
        settings.set_graphics_backend_dx12(choices.contains(&"dx12"));
        settings.set_graphics_backend_vulkan(choices.contains(&"vulkan"));
        settings.set_graphics_backend_gl(choices.contains(&"gl"));
        #[cfg(target_env = "ohos")]
        settings.set_graphics_backend_software_choice(choices.contains(&"software"));
        settings.set_graphics_backend_can_restart(cfg!(any(
            target_os = "windows",
            all(target_os = "linux", not(target_env = "ohos")),
        )));
    }
    crate::startup::mark("initial_model_applied");
    adapter.set_session_active(game_active);
    let controller = std::rc::Rc::new(std::cell::RefCell::new(controller));
    let renderer = std::rc::Rc::new(std::cell::RefCell::new(renderer));
    let fatal_error = std::rc::Rc::new(std::cell::RefCell::new(None));
    let fatal_error_callback = fatal_error.clone();
    let window_weak = adapter.window().as_weak();
    let host_exit = std::rc::Rc::new(Cell::new(HostExit::Quit));
    let gamepad = std::rc::Rc::new(std::cell::RefCell::new(
        GameInputPump::new(controller.borrow().input_mapping()).map_err(HostError::Renderer)?,
    ));
    // Worker completions are edge-triggered.  The render callback only drains
    // the bounded completion queues when a worker has signalled this flag;
    // ordinary Slint repaints must not turn into a hidden polling loop.
    let async_events_pending = Arc::new(AtomicBool::new(true));
    let async_events_for_wake = async_events_pending.clone();
    let wake_queued = Arc::new(AtomicBool::new(false));
    let wake_window = adapter.window().as_weak();
    let host_wake: HostWake = Arc::new(move || {
        async_events_for_wake.store(true, Ordering::Release);
        if wake_queued.swap(true, Ordering::AcqRel) {
            return;
        }
        let weak = wake_window.clone();
        let queued = wake_queued.clone();
        if let Err(error) = slint::invoke_from_event_loop(move || {
            queued.store(false, Ordering::Release);
            if let Some(window) = weak.upgrade() {
                window.window().request_redraw();
            }
        }) {
            wake_queued.store(false, Ordering::Release);
            tracing::debug!(
                event = "shinki.emu.host.wake_rejected",
                diagnostic_code = "SHINKI_EMU_HOST_WAKE_REJECTED",
                error = %error
            );
        }
    });
    controller.borrow_mut().set_host_wake(host_wake.clone());
    let pointer = pointer::HostPointer::install(&adapter);
    window_events::install(
        &adapter,
        controller.clone(),
        pointer.clone(),
        gamepad.clone(),
    );
    gamepad
        .borrow_mut()
        .set_wake(host_wake)
        .map_err(HostError::Renderer)?;
    let runtime_timer = std::rc::Rc::new(slint::Timer::default());
    let runtime_schedule: HostCallbackSlot = std::rc::Rc::new(std::cell::RefCell::new(None));
    let runtime_schedule_slot = std::rc::Rc::downgrade(&runtime_schedule);
    let runtime_weak = adapter.window().as_weak();
    let runtime_controller = controller.clone();
    let runtime_renderer = renderer.clone();
    let runtime_adapter = std::rc::Rc::downgrade(&adapter);
    let schedule_timer = runtime_timer.clone();
    let runtime_pointer = pointer.clone();
    let runtime_gamepad = gamepad.clone();
    let runtime_pad_session = std::rc::Rc::new(Cell::new(false));
    let service_pad_session = runtime_pad_session.clone();
    *runtime_schedule.borrow_mut() = Some(Box::new(move || {
        let timer = schedule_timer.clone();
        let slot = runtime_schedule_slot.clone();
        let weak = runtime_weak.clone();
        let controller = runtime_controller.clone();
        let renderer = runtime_renderer.clone();
        let adapter = runtime_adapter.clone();
        let pointer = runtime_pointer.clone();
        let gamepad = runtime_gamepad.clone();
        let pad_session = runtime_pad_session.clone();
        if controller.borrow().is_game_active() {
            pad_session.set(true);
        }
        let Some(deadline) = controller.borrow().runtime_deadline() else {
            timer.stop();
            if let Some(window) = weak.upgrade() {
                release_session_mapping(&controller, &gamepad, &pad_session, &window);
            }
            return;
        };
        let delay = deadline.saturating_duration_since(Instant::now());
        timer.start(slint::TimerMode::SingleShot, delay, move || {
            if let Some(window) = weak.upgrade() {
                let mut needs_redraw = false;
                let result = controller.borrow_mut().advance_runtime();
                match result {
                    Ok(model) => {
                        needs_redraw |= model.is_some();
                        let visible = game_window_active(&*controller.borrow());
                        apply_session_progress(&window, &adapter, model, visible);
                    }
                    Err(error) => {
                        needs_redraw = true;
                        terminate_game(&controller, &adapter, &window, error);
                    }
                }
                let session = window.global::<Session>();
                let running = controller.borrow().is_game_active();
                let visible = game_window_active(&*controller.borrow());
                if session.get_active() != visible {
                    session.set_active(visible);
                    needs_redraw = true;
                }
                if !running {
                    release_session_mapping(&controller, &gamepad, &pad_session, &window);
                }
                let title =
                    slint::SharedString::from(controller.borrow().game_title().unwrap_or(""));
                if session.get_title() != title {
                    session.set_title(title);
                    needs_redraw = true;
                }
                let icon = controller.borrow_mut().take_game_icon();
                if (icon.is_some() || !controller.borrow().is_game_active())
                    && let Err(error) = window_commands::set_icon(window.window(), icon)
                {
                    needs_redraw = true;
                    terminate_game(&controller, &adapter, &window, error);
                }
                let pointer_request = controller.borrow_mut().take_game_pointer();
                if let Some(request) = pointer_request
                    && let Err(error) = pointer::HostPointer::apply(&pointer, &window, request)
                {
                    needs_redraw = true;
                    terminate_game(&controller, &adapter, &window, error);
                }
                let request = controller.borrow_mut().take_window_request();
                if let Some(request) = request {
                    needs_redraw = true;
                    // Cursor requests were already acknowledged when they were
                    // enqueued; only the newest one is delivered here, so there
                    // is nothing left to answer.
                    let acknowledged = matches!(
                        request.command,
                        crate::window_service::WindowCommand::Pointer(_)
                    );
                    let result = window_commands::execute(&window, &pointer, &request.command);
                    if acknowledged {
                        if let Err(error) = result {
                            report_error(&window, &error);
                        }
                    } else if let Err(error) = controller.borrow_mut().respond_window(&request, result)
                    {
                        report_error(&window, &error);
                    }
                }
                if let Some((failure, can_retry)) = controller.borrow().native_failure() {
                    needs_redraw = true;
                    apply_fatal(&window, failure, can_retry);
                }
                if needs_redraw || renderer.borrow().has_pending_frame() {
                    window.window().request_redraw();
                }
            }
            if let Some(slot) = slot.upgrade() {
                fire_host_callback(&slot);
            }
        });
    }));
    fire_host_callback(&runtime_schedule);
    let restart: std::rc::Rc<dyn Fn()> = {
        let host_exit = host_exit.clone();
        std::rc::Rc::new(move || {
            host_exit.set(HostExit::Restart);
            let _ = slint::quit_event_loop();
        })
    };
    let wiring = Wiring::new(&adapter, &controller, &gamepad);
    game_callbacks::install(&wiring, &renderer, &runtime_schedule);
    filter_perf::install(adapter.window(), &renderer);
    settings_callbacks::install(&wiring, &restart);
    {
        let controller = controller.clone();
        let weak = adapter.window().as_weak();
        let scan_controller = controller.clone();
        let scan_window = weak.clone();
        settings.on_scan_depth_changed(move |choice| {
            let Ok(depth) = choice.as_str().parse::<usize>() else { return; };
            if depth > crate::MAX_CONFIGURED_SCAN_DEPTH { return; }
            let Some(window) = scan_window.upgrade() else { return; };
            if let Some(library) = scan_controller.borrow_mut().graphics_library() {
                match library.set_app_state(crate::SCAN_DEPTH_KEY, &depth) {
                    Ok(()) => window.global::<Settings>().set_scan_depth(choice),
                    Err(error) => report_error(&window, &error.to_string()),
                }
            }
        });
        let scaling_controller = controller.clone();
        let scaling_window = weak.clone();
        settings.on_output_scaling_changed(move |choice| {
            if !matches!(choice.as_str(), "bilinear" | "nearest" | "lanczos3") {
                return;
            }
            let Some(window) = scaling_window.upgrade() else {
                return;
            };
            if let Some(library) = scaling_controller.borrow_mut().graphics_library() {
                match library.set_app_state(OUTPUT_SCALING_KEY, choice.as_str()) {
                    Ok(()) => {
                        window.global::<Settings>().set_output_scaling(choice);
                        window.window().request_redraw();
                    }
                    Err(error) => report_error(&window, &error.to_string()),
                }
            }
        });
        let log_controller = controller.clone();
        let log_window = weak.clone();
        settings.on_log_level_changed(move |level| {
            if !crate::diagnostics::level_is_configurable() || !crate::diagnostics::valid_level(level.as_str()) {
                return;
            }
            let Some(window) = log_window.upgrade() else {
                return;
            };
            if let Some(library) = log_controller.borrow_mut().graphics_library() {
                let result = library.set_app_state(LOG_LEVEL_KEY, level.as_str())
                    .map_err(|error| error.to_string())
                    .and_then(|()| crate::diagnostics::set_level(level.as_str()));
                match result {
                    Ok(()) => window.global::<Settings>().set_log_level(level),
                    Err(error) => report_error(&window, &error),
                }
            }
        });
        let limit_controller = controller.clone();
        let limit_window = weak.clone();
        settings.on_presentation_limit_changed(move |choice| {
            if !valid_presentation_limit(choice.as_str()) {
                return;
            }
            let Some(window) = limit_window.upgrade() else {
                return;
            };
            if let Some(library) = limit_controller.borrow_mut().graphics_library() {
                match library.set_app_state(PRESENTATION_LIMIT_KEY, choice.as_str()) {
                    Ok(()) => {
                        window.global::<Settings>().set_presentation_limit(choice);
                        window.window().request_redraw();
                    }
                    Err(error) => report_error(&window, &error.to_string()),
                }
            }
        });
        settings.on_graphics_backend_changed(move |choice| {
            if launch.overridden || !Platform::CURRENT.choices().contains(&choice.as_str()) {
                return;
            }
            let Some(window) = weak.upgrade() else {
                return;
            };
            if let Some(library) = controller.borrow_mut().graphics_library() {
                match graphics_backend::save(library, choice.as_str()) {
                    Ok(()) => window.global::<Settings>().set_graphics_backend_choice(choice),
                    Err(error) => report_error(&window, &error),
                }
            }
        });
    }
    library_callbacks::install(&wiring);
    store_callbacks::install(&wiring);
    {
        let close_controller = controller.clone();
        let close_adapter = std::rc::Rc::downgrade(&adapter);
        let close_window = adapter.window().as_weak();
        let close_schedule = runtime_schedule.clone();
        adapter.window().window().on_close_requested(move || {
            if let Some(window) = close_window.upgrade() {
                let session = window.global::<Session>();
                let dialogs = window.global::<Dialogs>();
                if session.get_active()
                    && session.get_phase().as_str() == "running"
                    && !dialogs.get_fatal_active()
                {
                    if !dialogs.get_modal_active() {
                        session.set_menu_page("leave".into());
                        session.set_menu_open(true);
                    }
                    return slint::CloseRequestResponse::KeepWindowShown;
                }
            }
            let decision = close_requested(&mut *close_controller.borrow_mut());
            match decision {
                CloseDecision::KeepWindow(result) => {
                    if let Some(window) = close_window.upgrade() {
                        finish_leave(&window, &close_adapter, result.map(|model| *model));
                    }
                    fire_host_callback(&close_schedule);
                    slint::CloseRequestResponse::KeepWindowShown
                }
                CloseDecision::HideWindow => slint::CloseRequestResponse::HideWindow,
            }
        });
    }
    let modal_ui = modals::install(&adapter, &controller);
    // Model/modal updates must run outside Slint's rendering borrow. WGPU
    // notifiers schedule this work on the event loop; OHOS calls it before
    // entering its software render pass.
    let service_frame = {
        let controller = controller.clone();
        let weak_adapter = std::rc::Rc::downgrade(&adapter);
        let gamepad = gamepad.clone();
        let weak_window = adapter.window().as_weak();
        let pending = async_events_pending.clone();
        let runtime_timer = runtime_timer.clone();
        let runtime_schedule = runtime_schedule.clone();
        let pad_session = service_pad_session;
        let pad_pressed = std::cell::RefCell::new(Vec::<String>::new());
        let pad_failed = Cell::new(false);
        let pad_controls = std::cell::RefCell::new(std::collections::BTreeSet::<String>::new());
        std::rc::Rc::new(move || {
            let Some(window) = weak_window.upgrade() else {
                return;
            };
            modals::service(&window, &controller, &modal_ui);
            let input_blocked = !session_input_open(&window);
            #[cfg(target_env = "ohos")]
            platform::ohos::set_text_target(if input_blocked {
                None
            } else {
                controller.borrow().input_session_epoch()
            });
            if input_blocked {
                let release = controller.borrow_mut().release_inputs();
                pad_controls.borrow_mut().clear();
                if let Err(error) = release {
                    terminate_game(&controller, &weak_adapter, &window, error);
                }
            }
            if !pending.swap(false, Ordering::Acquire) {
                return;
            }
            let launch_pending = controller.borrow().has_pending_game_launch();
            if launch_pending
                && let Ok(state) = window_events::current_window_state(window.window())
                && state.width > 0
                && state.height > 0
            {
                let synced =
                    window_events::sync_game_window(&window, &mut *controller.borrow_mut(), state);
                if let Err(error) = synced {
                    terminate_game(&controller, &weak_adapter, &window, error);
                    return;
                }
            }
            let session = window.global::<Session>();
            if !session.get_active() {
                session.set_caption(Default::default());
                session.set_caption_translation(Default::default());
                session.set_caption_available(false);
            } else if let Some((text, translated)) = shinki_emu_core_host::take_caption() {
                session.set_caption_available(true);
                session.set_caption(text.into());
                session.set_caption_translation(translated.into());
            }
            let poll_result = controller.borrow_mut().poll_platform();
            match poll_result {
                Ok(model) => {
                    let visible = game_window_active(&*controller.borrow());
                    apply_session_progress(&window, &weak_adapter, model, visible);
                    if !visible {
                        release_session_mapping(&controller, &gamepad, &pad_session, &window);
                    }
                    // A cold core can finish activation in poll_platform, after
                    // the initial Play callback found no active runtime.
                    if !runtime_timer.running() && controller.borrow().runtime_deadline().is_some()
                    {
                        fire_host_callback(&runtime_schedule);
                    }
                }
                Err(error) => terminate_game(&controller, &weak_adapter, &window, error),
            }
            // A stopped worker cannot recover by polling its disconnected channel.
            // Keep the platform pump and non-gamepad inputs alive.
            if pad_failed.get() {
                return;
            }
            let polled = gamepad.borrow_mut().poll();
            match polled {
                Ok(events) => {
                    let session = window.global::<Session>();
                    if !session.get_active()
                        && update_pad_state(&mut pad_pressed.borrow_mut(), &events)
                        && let Some(adapter) = weak_adapter.upgrade()
                    {
                        adapter.set_pad_state(&pad_pressed.borrow());
                    }
                    let shell = !session.get_active();
                    if !events.is_empty() && (shell || session.get_menu_open()) && pad_navigation_enabled(&window) {
                        let keys: Vec<_> = events
                            .iter()
                            .filter_map(|event| {
                                menu_key(event.button?).map(|key| (key, event.pressed))
                            })
                            .collect();
                        if !keys.is_empty() {
                            // Dispatching from inside rendering would re-enter Slint.
                            let weak = window.as_weak();
                            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                                if let Some(window) = weak.upgrade() {
                                    let session = window.global::<Session>();
                                    if shell != session.get_active()
                                        && (shell || session.get_menu_open())
                                        && pad_navigation_enabled(&window)
                                    {
                                        dispatch_menu_keys(&window, &keys);
                                    }
                                }
                            });
                        }
                    } else if !input_blocked && session.get_active() {
                        for event in events {
                            if event.control.is_empty() {
                                // Never steal an explicit game binding for the host shortcut.
                                if event.pressed
                                    && event.button == Some(shinki_emu_manager_core::GamepadInput::RightThumb)
                                    && session.get_phase().as_str() == "running"
                                    && pad_navigation_enabled(&window)
                                {
                                    session.set_menu_page("main".into());
                                    session.set_menu_open(true);
                                    break;
                                }
                                continue;
                            }
                            let input = controller.borrow_mut().game_input(
                                &event.control,
                                event.pressed,
                                event.value,
                            );
                            if let Err(error) = input {
                                report_input_error(&window, &error);
                                break;
                            }
                            if event.pressed {
                                pad_controls.borrow_mut().insert(event.control);
                            } else {
                                pad_controls.borrow_mut().remove(&event.control);
                            }
                        }
                    }
                }
                Err(error) => {
                    pad_failed.set(true);
                    pad_pressed.borrow_mut().clear();
                    if let Some(adapter) = weak_adapter.upgrade() {
                        adapter.set_pad_state(&[]);
                    }
                    if session_input_open(&window) {
                        for control in std::mem::take(&mut *pad_controls.borrow_mut()) {
                            let result = controller.borrow_mut().game_input(&control, false, 0.0);
                            if let Err(release_error) = result {
                                report_input_error(&window, &release_error);
                            }
                        }
                    }
                    report_input_error(&window, &error);
                }
            }
        })
    };
    let finish_frame = {
        let controller = controller.clone();
        let weak_adapter = std::rc::Rc::downgrade(&adapter);
        let weak_window = adapter.window().as_weak();
        let first_ui_frame_pending = Cell::new(true);
        move || -> Result<(), String> {
            if first_ui_frame_pending.replace(false) {
                crate::startup::mark("first_ui_frame_rendered");
                if launch.armed
                    && let Some(library) = controller.borrow_mut().graphics_library()
                    && let Err(error) = graphics_backend::clear_pending(library)
                {
                    tracing::warn!(%error, "Could not clear graphics startup watchdog");
                }
                let weak = weak_window.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                    if let Some(window) = weak.upgrade() {
                        window.global::<Library>().set_cover_loading(true);
                    }
                });
                let controller = controller.clone();
                let adapter = weak_adapter.clone();
                let weak = weak_window.clone();
                slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                    let result = controller.borrow_mut().sync_metadata();
                    match result {
                        Ok(model) => apply_model(&adapter, &model),
                        Err(error) => {
                            if let Some(window) = weak.upgrade() {
                                report_error(&window, &error);
                            }
                        }
                    }
                });
            }
            Ok(())
        }
    };
    {
        let event_controller = controller.clone();
        let event_window = adapter.window().as_weak();
        let event_adapter = std::rc::Rc::downgrade(&adapter);
        let renderer_callback = renderer.clone();
        let fatal_error_callback = fatal_error_callback.clone();
        let window_weak = window_weak.clone();
        let service_frame = service_frame.clone();
        #[cfg(not(any(target_os = "android", target_env = "ohos")))]
        let initial_window_pending = Cell::new(true);
        let service_timer = slint::Timer::default();
        let resize_timer = slint::Timer::default();
        let presentation_timer = slint::Timer::default();
        let last_presentation = Cell::new(None::<std::time::Instant>);
        let last_viewport = Cell::new(None);
        adapter
            .window()
            .window()
            .set_rendering_notifier(move |state, api| {
                let slint::GraphicsAPI::WGPU30 { device, queue, .. } = api else {
                    record_fatal(
                        &fatal_error_callback,
                        "rendering notifier did not provide WGPU 30".into(),
                    );
                    let _ = slint::quit_event_loop();
                    return;
                };
                let context = WgpuFrameContext { device, queue };
                let result =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match state {
                        slint::RenderingState::RenderingSetup => {
                            crate::startup::mark("ui_gpu_ready");
                            renderer_callback.borrow_mut().setup(context)?;
                            if let Some(window) = event_window.upgrade() {
                                let info = device.adapter_info();
                                let backend = match info.backend {
                                    wgpu::Backend::Dx12 => "DirectX 12",
                                    wgpu::Backend::Vulkan => "Vulkan",
                                    wgpu::Backend::Metal => "Metal",
                                    wgpu::Backend::Gl if cfg!(target_env = "ohos") => "OpenGL ES (EGL)",
                                    wgpu::Backend::Gl => "OpenGL",
                                    _ => info.backend.to_str(),
                                };
                                let settings = window.global::<Settings>();
                                settings.set_graphics_backend_active(
                                    format!("{backend} · {}", info.name).into(),
                                );
                                settings.set_graphics_backend_active_choice(
                                    info.backend.to_str().into(),
                                );
                                #[cfg(target_env = "ohos")]
                                settings.set_graphics_backend_software(false);
                                settings.set_output_scaling_gpu(true);
                                // Mobile windows always cover the full surface.
                                #[cfg(not(any(target_os = "android", target_env = "ohos")))]
                                if initial_window_pending.replace(false) {
                                    // Winit creates its native window when the event loop starts.
                                    // Defer fitting until the first render finishes applying size.
                                    let weak = window.as_weak();
                                    slint::Timer::single_shot(
                                        std::time::Duration::ZERO,
                                        move || {
                                            if let Some(window) = weak.upgrade() {
                                                window_commands::fit_initial_window(
                                                    window.window(),
                                                );
                                                #[cfg(any(target_os = "windows", target_os = "linux"))]
                                                if let Err(error) = window_commands::set_icon(
                                                    window.window(),
                                                    None,
                                                ) {
                                                    tracing::warn!(
                                                        event = "shinki.emu.host.window_icon_failed",
                                                        message = %error
                                                    );
                                                }
                                            }
                                        },
                                    );
                                }
                                if let Ok(dark) = window_events::system_theme(window.window()) {
                                    window.global::<App>().set_system_dark(dark);
                                }
                            }
                            if let Err(error) = renderer_callback
                                .borrow_mut()
                                .configure_filter(&event_controller.borrow().filter_settings())
                            {
                                if let Some(window) = event_window.upgrade() {
                                    report_error(&window, &error);
                                }
                            }
                            if let Some(update) =
                                renderer_callback.borrow_mut().take_stage_texture_update()?
                            {
                                let window = window_weak.upgrade().ok_or_else(|| {
                                    "Manager window disappeared during renderer setup".to_string()
                                })?;
                                apply_stage_texture_update(&window, update)?;
                            }
                            Ok(())
                        }
                        slint::RenderingState::BeforeRendering => {
                            if !service_timer.running() {
                                let service = service_frame.clone();
                                service_timer.start(
                                    slint::TimerMode::SingleShot,
                                    std::time::Duration::ZERO,
                                    move || service(),
                                );
                            }
                            #[cfg(target_os = "android")]
                            if let Some(window) = window_weak.upgrade()
                                && !window_events::prepare_android_frame(&window)
                            {
                                // Slint presents the resize cover in this buffer. Leave the
                                // last complete game frame in place until layout catches up.
                                return Ok(());
                            }
                            let mut renderer = renderer_callback.borrow_mut();
                            // Resolve deferred game scenes before Slint samples the
                            // stage on the same native render thread.
                            let now = std::time::Instant::now();
                            let window = window_weak.upgrade();
                            let send_presentation_hint = window.as_ref().is_some_and(|window| {
                                window.global::<Session>().get_active()
                                    && event_controller.borrow().has_game_presentation_extensions()
                            });
                            let (minimum_interval_ns, refresh_period_ns) =
                                window.as_ref().map_or((0, 0), |window| {
                                    let limit = window.global::<Settings>().get_presentation_limit();
                                    let period = if limit == FOLLOW_REFRESH_RATE || send_presentation_hint {
                                        window_events::estimated_refresh_period_ns(window.window())
                                    } else {
                                        0
                                    };
                                    (presentation_interval_ns(limit.as_str(), period), period)
                                });
                            let delay = last_presentation.get().and_then(|last| {
                                std::time::Duration::from_nanos(minimum_interval_ns)
                                    .checked_sub(now.saturating_duration_since(last))
                                    .filter(|delay| !delay.is_zero())
                            });
                            if let Some(delay) = delay.filter(|_| renderer.has_pending_frame()) {
                                if !presentation_timer.running() {
                                    let window = window_weak.clone();
                                    presentation_timer.start(slint::TimerMode::SingleShot, delay, move || {
                                        if let Some(window) = window.upgrade() {
                                            window.window().request_redraw();
                                        }
                                    });
                                }
                            } else {
                                let before = renderer.displayed_frame_count();
                                renderer.render(context)?;
                                if renderer.displayed_frame_count() != before {
                                    last_presentation.set(Some(now));
                                }
                            }
                            if let Some(window) = window {
                                let scaling = window.global::<Settings>().get_output_scaling();
                                let scale = window.window().scale_factor();
                                let active = window.global::<Session>().get_active();
                                let viewport = active.then(|| (
                                    (window.get_game_viewport_width() * scale).round() as u32,
                                    (window.get_game_viewport_height() * scale).round() as u32,
                                )).filter(|(width, height)| *width > 0 && *height > 0);
                                if last_viewport.replace(viewport) != viewport {
                                    resize_timer.stop();
                                    if viewport.is_some() {
                                        let window = window.as_weak();
                                        resize_timer.start(
                                            slint::TimerMode::SingleShot,
                                            std::time::Duration::from_millis(150),
                                            move || {
                                                if let Some(window) = window.upgrade() {
                                                    window.window().request_redraw();
                                                }
                                            },
                                        );
                                    }
                                }
                                let stable = viewport.filter(|_| !resize_timer.running());
                                renderer.scale_stage_for_window(
                                    context, stable.filter(|_| scaling == "lanczos3"),
                                );
                                if send_presentation_hint {
                                    event_controller.borrow_mut().update_game_presentation(
                                        shinki_emu_abi::FramePacingHint {
                                            next_refresh_in_ns: refresh_period_ns,
                                            refresh_period_ns,
                                            minimum_interval_ns,
                                        },
                                        stable,
                                    );
                                }
                            }
                            if let Some(update) = renderer.take_stage_texture_update()? {
                                let window = window_weak.upgrade().ok_or_else(|| {
                                    "Manager window disappeared during texture update".to_string()
                                })?;
                                apply_stage_texture_update(&window, update)?;
                            }
                            let event = renderer.take_filter_event();
                            drop(renderer);
                            if let Some(event) = event {
                                filters::finish_activation(
                                    &event_controller,
                                    &event_adapter,
                                    event,
                                );
                            }
                            Ok(())
                        }
                        #[cfg(not(target_env = "ohos"))]
                        slint::RenderingState::AfterRendering => finish_frame(),
                        slint::RenderingState::RenderingTeardown => {
                            resize_timer.stop();
                            presentation_timer.stop();
                            last_presentation.set(None);
                            last_viewport.set(None);
                            if let Some(window) = window_weak.upgrade() {
                                window
                                    .global::<Session>()
                                    .set_frame(slint::Image::default());
                            }
                            renderer_callback.borrow_mut().teardown()
                        }
                        _ => Ok(()),
                    }))
                    .unwrap_or_else(|_| Err("underlay renderer panicked".into()));
                if let Err(error) = result {
                    renderer_failed(&fatal_error_callback, error);
                }
            })
            .map_err(|error| HostError::Renderer(error.to_string()))?;
    }
    #[cfg(target_env = "ohos")]
    {
        if let Ok(dark) = window_events::system_theme(adapter.window().window()) {
            adapter.window().global::<App>().set_system_dark(dark);
        }
        let stage_renderer = renderer.clone();
        let software_controller = controller.clone();
        let software_adapter = std::rc::Rc::downgrade(&adapter);
        let initialized = Cell::new(false);
        let pixels = std::cell::RefCell::new(software_frame::SlintFrameBuffer::default());
        let before_fatal = fatal_error_callback.clone();
        let before = move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if let Some(window) = window_weak.upgrade() {
                    let settings = window.global::<Settings>();
                    if !initialized.replace(true) || !settings.get_graphics_backend_software() {
                        settings.set_graphics_backend_active("Software".into());
                        settings.set_graphics_backend_active_choice("software".into());
                        settings.set_graphics_backend_software(true);
                        if let Err(error) = stage_renderer
                            .borrow_mut()
                            .configure_filter(&software_controller.borrow().filter_settings())
                        {
                            report_error(&window, &error);
                        }
                    }
                }
                service_frame();
                let mut pixels = pixels.borrow_mut();
                let (update, event) = {
                    let mut renderer = stage_renderer.borrow_mut();
                    (renderer.take_stage_image_update(&mut *pixels)?, renderer.take_filter_event())
                };
                if let Some(update) = update {
                    let window = window_weak.upgrade().ok_or_else(|| {
                        "Manager window disappeared during stage update".to_string()
                    })?;
                    apply_stage_image(
                        &window,
                        pixels.present(update.has_pixels),
                        (update.logical_width, update.logical_height),
                        (update.raster_width, update.raster_height),
                        update.content,
                    );
                }
                if let Some(event) = event {
                    filters::finish_activation(&software_controller, &software_adapter, event);
                }
                Ok(())
            }))
            .unwrap_or_else(|_| Err("stage presentation panicked".into()));
            if let Err(error) = result {
                renderer_failed(&before_fatal, error);
            }
        };
        let after = move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(&finish_frame))
                .unwrap_or_else(|_| Err("frame completion panicked".into()));
            if let Err(error) = result {
                renderer_failed(&fatal_error_callback, error);
            }
        };
        platform::ohos::set_frame_hooks(Box::new(before), Box::new(after));
    }
    crate::startup::mark("window_show_requested");
    adapter.window().show()?;
    crate::startup::mark("window_show_returned");
    let run_result = adapter.window().run();
    adapter
        .window()
        .global::<Performance>()
        .invoke_set_visible(false);
    adapter
        .window()
        .global::<Session>()
        .set_frame(slint::Image::default());
    runtime_timer.stop();
    runtime_schedule.borrow_mut().take();
    let shutdown_result = controller.borrow_mut().leave_game();
    // A notifier can be torn down only when the window is dropped. Drain the
    // graphics owner explicitly before choosing the application's exit result.
    let graphics_result = renderer.borrow_mut().teardown();
    if let Err(error) = &graphics_result {
        tracing::error!(event = "shinki.emu.host.graphics_cleanup_failed", message = %error);
    }
    run_result?;
    shutdown_result.map_err(HostError::Renderer)?;
    graphics_result.map_err(HostError::Renderer)?;
    if let Some(error) = fatal_error.borrow_mut().take() {
        return Err(HostError::Renderer(error));
    }
    Ok(host_exit.get())
}

#[cfg(not(target_env = "ohos"))]
fn select_wgpu_backend(launch: &Launch) -> Result<(), HostError> {
    let mut settings = slint::wgpu_30::WGPUSettings::default();
    if cfg!(target_os = "android") {
        settings.power_preference = wgpu::PowerPreference::LowPower;
        settings.device_memory_hints = wgpu::MemoryHints::MemoryUsage;
    } else {
        settings.power_preference = wgpu::PowerPreference::HighPerformance;
        settings.device_memory_hints = wgpu::MemoryHints::Performance;
    }
    // The final-frame effects use compute and storage textures; Slint's UI-only
    // WebGL2 defaults expose neither capability.
    #[cfg(not(target_os = "android"))]
    {
        settings.device_required_limits = wgpu::Limits::default();
    }
    #[cfg(target_os = "android")]
    {
        // Keep desktop-class compute and texture budgets; only the uniform
        // buffer baseline differs on Android. Slint negotiates texture
        // resolution against the selected adapter's limits.
        settings.device_required_limits = wgpu::Limits {
            max_uniform_buffer_binding_size: wgpu::Limits::downlevel_defaults()
                .max_uniform_buffer_binding_size,
            ..wgpu::Limits::default()
        };
    }
    let (backends, fallback) = launch.backends(Platform::CURRENT, settings.backends);
    settings.backends = backends;
    settings.device_required_features |= shinki_emu_filter::FilterEngine::format4_features();
    filter_perf::probe_adapter(&mut settings, fallback);
    let config = slint::wgpu_30::WGPUConfiguration::Automatic(settings);
    let selector = slint::BackendSelector::new();
    // Android has only the android-activity backend, installed by `android_main`;
    // selecting there requests the wgpu-30 Skia surface the stage underlay draws into.
    #[cfg(not(target_os = "android"))]
    let selector = selector.backend_name("winit".into());
    selector.require_wgpu_30(config).select()?;
    Ok(())
}

fn apply_stage_texture_update(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    update: StageTextureUpdate,
) -> Result<(), String> {
    let image = slint::Image::try_from(update.texture)
        .map_err(|_| "WGPU stage texture import failed".to_string())?;
    apply_stage_image(
        window,
        image,
        (update.logical_width, update.logical_height),
        (update.raster_width, update.raster_height),
        update.content,
    );
    Ok(())
}

/// Show `image` as the stage; `logical` and `raster` are (width, height).
fn apply_stage_image(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    image: slint::Image,
    logical: (u32, u32),
    raster: (u32, u32),
    content: Viewport2D,
) {
    let session = window.global::<Session>();
    session.set_output_aspect(raster.0 as f32 / raster.1 as f32);
    session.set_native_width(logical.0 as f32);
    session.set_native_height(logical.1 as f32);
    session.set_raster_width(raster.0 as f32);
    session.set_raster_height(raster.1 as f32);
    session.set_content_x(content.x as f32);
    session.set_content_y(content.y as f32);
    session.set_content_width(content.width as f32);
    session.set_content_height(content.height as f32);
    session.set_frame(image);
}

fn renderer_failed(slot: &std::cell::RefCell<Option<String>>, error: String) {
    tracing::error!(event = "shinki.emu.host.renderer_failed", diagnostic_code = "SHINKI_EMU_HOST_RENDERER", message = %error);
    record_fatal(slot, error);
    let _ = slint::quit_event_loop();
}

fn record_fatal(slot: &std::cell::RefCell<Option<String>>, error: String) {
    let mut slot = slot.borrow_mut();
    if slot.is_none() {
        *slot = Some(error);
    }
}

fn apply_model(adapter: &std::rc::Weak<SlintManagerAdapter>, model: &ManagerViewModel) {
    if let Some(adapter) = adapter.upgrade() {
        adapter.apply(model);
    }
}

fn game_window_active(controller: &impl ManagerController) -> bool {
    #[cfg(target_os = "android")]
    if controller.has_pending_game_launch() {
        return true;
    }
    controller.is_game_active()
}

/// Either poll can consume the owner's finished update. Tear down the game
/// view before applying its inactive model so "opening" cannot cover the library.
fn apply_session_progress(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    adapter: &std::rc::Weak<SlintManagerAdapter>,
    model: Option<ManagerViewModel>,
    running: bool,
) {
    if !running
        && window.global::<Session>().get_active()
        && let Err(error) = clear_game_view(window)
    {
        report_error(window, &error);
    }
    if let Some(model) = model {
        apply_model(adapter, &model);
    }
}

/// Track held gamepad buttons by binding id; true when the set changed.
fn update_pad_state(pressed: &mut Vec<String>, events: &[crate::gamepad::GameInput]) -> bool {
    let mut changed = false;
    for event in events {
        let Some(button) = event.button else {
            continue;
        };
        let id = button.as_str();
        let held = pressed.iter().position(|value| value == id);
        match (event.pressed, held) {
            (true, None) => pressed.push(id.to_owned()),
            (false, Some(index)) => {
                pressed.remove(index);
            }
            _ => continue,
        }
        changed = true;
    }
    changed
}

fn session_input_open(window: &shinki_emu_manager_ui_slint::ManagerWindow) -> bool {
    let session = window.global::<Session>();
    let dialogs = window.global::<Dialogs>();
    session.get_active()
        && window.get_android_resize_cover_width() == 0.0
        && !session.get_menu_open()
        && !dialogs.get_fatal_active()
        && !dialogs.get_modal_active()
}

/// Drop a stale frame and its geometry so the next session never shows it.
fn clear_session_frame(session: &Session<'_>) {
    session.set_frame(slint::Image::default());
    session.set_output_aspect(0.0);
    session.set_native_width(0.0);
    session.set_native_height(0.0);
    session.set_raster_width(0.0);
    session.set_raster_height(0.0);
    session.set_content_x(0.0);
    session.set_content_y(0.0);
    session.set_content_width(0.0);
    session.set_content_height(0.0);
}

/// Shared UI side of leaving a game: Session.leave, window close, and terminate.
fn finish_leave(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    adapter: &std::rc::Weak<SlintManagerAdapter>,
    result: Result<ManagerViewModel, String>,
) {
    let icon_result = clear_game_view(window);
    match (result, icon_result) {
        (Ok(model), Ok(())) => apply_model(adapter, &model),
        (Err(error), Ok(())) | (Ok(_), Err(error)) => report_error(window, &error),
        (Err(error), Err(cleanup)) => report_error(window, &format!("{error}; {cleanup}")),
    }
}

fn clear_game_view(window: &shinki_emu_manager_ui_slint::ManagerWindow) -> Result<(), String> {
    let result = clear_game_surface(window);
    let dialogs = window.global::<Dialogs>();
    dialogs.set_fatal_active(false);
    dialogs.set_fatal_retryable(false);
    result
}

fn clear_game_surface(window: &shinki_emu_manager_ui_slint::ManagerWindow) -> Result<(), String> {
    let dialogs = window.global::<Dialogs>();
    if dialogs.get_modal_active() {
        modals::dismiss(&dialogs);
    }
    window.global::<Performance>().invoke_set_visible(false);
    let icon_result = window_commands::set_icon(window.window(), None);
    let session = window.global::<Session>();
    session.set_active(false);
    session.set_fullscreen(false);
    session.set_menu_open(false);
    clear_session_frame(&session);
    #[cfg(target_os = "android")]
    let icon_result = icon_result.and(platform::android::set_game_window(false, false));
    window.window().set_fullscreen(false);
    icon_result
}

/// Input never ends a session: a full queue drops the event, other errors are reported.
fn report_input_error(window: &shinki_emu_manager_ui_slint::ManagerWindow, error: &str) {
    if is_input_queue_full(error) {
        tracing::warn!(
            event = "shinki.emu.host.input_dropped",
            diagnostic_code = "SHINKI_EMU_INPUT_QUEUE_FULL"
        );
    } else {
        report_error(window, error);
    }
}

fn is_input_queue_full(error: &str) -> bool {
    error.starts_with("SHINKI_EMU_INPUT_QUEUE_FULL")
}

fn pad_navigation_enabled(window: &shinki_emu_manager_ui_slint::ManagerWindow) -> bool {
    let settings = window.global::<Settings>();
    settings.get_gamepad_enabled()
        && settings.get_capture_button().is_empty()
        && window.global::<GameSettings>().get_capture_button().is_empty()
        && window_events::current_window_state(window.window())
            .is_ok_and(|state| state.focused && state.visible && !state.suspended)
}

/// Session-menu navigation key for a gamepad button.
fn menu_key(button: shinki_emu_manager_core::GamepadInput) -> Option<slint::platform::Key> {
    use shinki_emu_manager_core::GamepadInput as Pad;
    use slint::platform::Key;
    Some(match button {
        Pad::DpadUp | Pad::LeftStickUp => Key::UpArrow,
        Pad::DpadDown | Pad::LeftStickDown => Key::DownArrow,
        Pad::DpadLeft | Pad::LeftStickLeft => Key::LeftArrow,
        Pad::DpadRight | Pad::LeftStickRight => Key::RightArrow,
        Pad::LeftShoulder => Key::Backtab,
        Pad::RightShoulder => Key::Tab,
        Pad::South => Key::Return,
        Pad::East => Key::Escape,
        _ => return None,
    })
}

fn dispatch_menu_keys(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    keys: &[(slint::platform::Key, bool)],
) {
    let session = window.global::<Session>();
    let page = window.global::<App>().get_page();
    let active = session.get_active();
    let menu = session.get_menu_page();
    for &(key, pressed) in keys {
        // Do not carry the tail of a polled batch across a launch or confirmation.
        if session.get_active() != active
            || (active && (!session.get_menu_open() || session.get_menu_page() != menu))
            || window.global::<App>().get_page() != page
        {
            break;
        }
        let text = slint::SharedString::from(key);
        window.window().dispatch_event(if pressed {
            slint::platform::WindowEvent::KeyPressed { text }
        } else {
            slint::platform::WindowEvent::KeyReleased { text }
        });
    }
}

fn apply_fatal(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    message: &str,
    retryable: bool,
) {
    let text = describe_error(message);
    let dialogs = window.global::<Dialogs>();
    #[cfg(target_os = "android")]
    if !dialogs.get_fatal_active()
        && window.global::<Session>().get_active()
        && window.global::<Session>().get_phase().as_str() == "opening"
        && let Err(error) = platform::android::set_game_window(false, false)
    {
        report_error(window, &error);
    }
    dialogs.set_fatal_title(text.title.into());
    dialogs.set_fatal_detail(text.detail.into());
    dialogs.set_fatal_code(text.code.into());
    dialogs.set_fatal_retryable(retryable);
    dialogs.set_fatal_active(true);
}

fn terminate_game<C: ManagerController>(
    controller: &std::cell::RefCell<C>,
    adapter: &std::rc::Weak<SlintManagerAdapter>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    error: String,
) {
    let cleanup = controller.borrow_mut().leave_game();
    let window_cleanup = clear_game_surface(window);
    let message = match cleanup {
        Ok(model) => {
            apply_model(adapter, &model);
            error
        }
        Err(cleanup) => format!("{error}; {cleanup}"),
    };
    let message = match window_cleanup {
        Ok(()) => message,
        Err(cleanup) => format!("{message}; {cleanup}"),
    };
    let diagnostic_code = message
        .split(':')
        .next()
        .filter(|code| {
            (code.starts_with("SHINKI_EMU_") || code.starts_with("ROUKAKU_"))
                && code.len() <= 128
                && code
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        })
        .unwrap_or("SHINKI_EMU_SESSION_FAILED");
    tracing::error!(event = "shinki.emu.host.game_terminated", diagnostic_code, message = %message);
    report_error(window, &message);
    apply_fatal(window, &message, false);
}
