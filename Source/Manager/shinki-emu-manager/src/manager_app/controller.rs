use super::*;
use shinki_emu_manager::{
    ConfigPathPick, FilterApply, FilterChainEdit, KeyCaptureState, SnackbarOutcome,
    modal_service::{ModalId, ModalUiUpdate},
    window_service::{WindowCommand, WindowOutcome, WindowPresentation},
};
use shinki_emu_manager_core::{AppearanceSettings, FilterSettings, InputMapping, RenderPreference, model::{FamilyPointerRequest, FamilyWindowIcon, ModalResponse}};
use shinki_emu_manager_ui_slint::{SelfUpdateAction, StoreAction, TranslationFormViewModel};
use shinki_emu_store::{WebCookie, WebLogin};

type ModelResult = Result<ManagerViewModel, String>;

macro_rules! delegate_methods {
    ($(
        fn $name:ident(&mut self $(, $arg:ident : $ty:ty)* $(,)?) $(-> $ret:ty)? $(=> $target:ident)?;
    )*) => {
        $(
            fn $name(&mut self $(, $arg: $ty)*) $(-> $ret)? {
                delegate_methods!(@call self, $name $(, $target)? ; $($arg),*)
            }
        )*
    };
    (@call $self:ident, $name:ident, $target:ident ; $($arg:ident),*) => {
        ShinkiEmuManagerController::$target($self $(, $arg)*)
    };
    (@call $self:ident, $name:ident ; $($arg:ident),*) => {
        ShinkiEmuManagerController::$name($self $(, $arg)*)
    };
}

macro_rules! delegate_ref_methods {
    ($(
        fn $name:ident(&self $(, $arg:ident : $ty:ty)* $(,)?) -> $ret:ty $(=> $target:ident)?;
    )*) => {
        $(
            fn $name(&self $(, $arg: $ty)*) -> $ret {
                delegate_ref_methods!(@call self, $name $(, $target)? ; $($arg),*)
            }
        )*
    };
    (@call $self:ident, $name:ident, $target:ident ; $($arg:ident),*) => {
        ShinkiEmuManagerController::$target($self $(, $arg)*)
    };
    (@call $self:ident, $name:ident ; $($arg:ident),*) => {
        ShinkiEmuManagerController::$name($self $(, $arg)*)
    };
}

impl ManagerController for ShinkiEmuManagerController {
    delegate_ref_methods! {
        fn browser_games(&self) -> Vec<(String, String)>;
        fn browser_source(&self, id: &str) -> Result<shinki_emu_manager::browser::BrowserSource, String>;
    }

    fn graphics_library(&mut self) -> Option<&mut Library> {
        Some(&mut self.library)
    }

    delegate_methods! {
        fn self_update_action(&mut self, action: SelfUpdateAction) -> ModelResult;
        fn store_action(&mut self, action: StoreAction) -> ModelResult;
        fn store_web_signed_in(&mut self, cookies: Vec<WebCookie>) -> ModelResult;
        fn refresh_library(&mut self) -> ModelResult;
        fn cancel_library_scan(&mut self) -> ModelResult;
        fn remove_from_library(&mut self, game_id: &str) -> ModelResult;
        fn restore_game(&mut self, game_id: &str) -> ModelResult;
        fn delete_excluded_game(&mut self, game_id: &str) -> ModelResult;
        fn snackbar_action(&mut self) -> Result<SnackbarOutcome, String>;
        fn begin_key_capture(&mut self, button: &str, game_id: Option<&str>) -> ModelResult;
        fn cancel_key_capture(&mut self) -> ModelResult;
        fn capture_key(&mut self, code: KeyCode) -> ModelResult;
        fn add_game_directory(&mut self, path: &Path) -> ModelResult;
        fn remove_library_root(&mut self, path: &str) -> ModelResult;
        fn finish_onboarding(&mut self) -> ModelResult;
        fn search_patch_games(&mut self, query: &str) -> ModelResult;
        fn set_patch_link_filter(&mut self, filter: &str) -> ModelResult;
        fn select_patch_game(&mut self, game_id: &str) -> ModelResult;
        fn select_patch_recipe(&mut self, id: &str) -> ModelResult;
        fn install_game_config(&mut self, game_id: &str, path: &str, sha256: &str) -> ModelResult;
        fn set_patch_mode(&mut self, in_place: bool) -> ModelResult;
        fn restore_patch(&mut self) -> ModelResult;
        fn set_patch_script(&mut self, path: &Path) -> ModelResult;
        fn set_patch_directory(&mut self, kind: &str, path: &Path) -> ModelResult;
        fn start_patch(&mut self) -> ModelResult;
        fn cancel_file_patch(&mut self) -> ModelResult;
        fn open_patch_output(&mut self) -> ModelResult;
        fn test_translation_connection(&mut self, provider_id: &str, form: &TranslationFormViewModel, secret: &str) -> ModelResult;
        fn test_translation_sample(&mut self, provider_id: &str, form: &TranslationFormViewModel, secret: &str) -> ModelResult;
        fn set_menu_suspended(&mut self, open: bool) -> Result<(), String>;
        fn set_window_state(&mut self, state: WindowState) -> Result<(), String> => update_window_state;
        fn game_contact(&mut self,event:shinki_emu_abi::RoutedInput,position:[f32;2])->Result<(),String>;
        fn physical_event(&mut self, event: FamilyEvent) -> Result<(), String> => handle_physical_event;
        fn model(&mut self) -> ModelResult;
        fn select_case(&mut self, case_id: &str) -> ModelResult;
        fn search(&mut self, query: &str) -> ModelResult;
        fn save_translation_provider(&mut self, provider_id: &str, name: &str, preset: &str, form: &TranslationFormViewModel, secret: &str) -> ModelResult;
        fn activate_translation_provider(&mut self, provider_id: &str) -> ModelResult;
        fn duplicate_translation_provider(&mut self, provider_id: &str) -> ModelResult;
        fn delete_translation_provider(&mut self, provider_id: &str) -> ModelResult;
        fn set_translation_enabled(&mut self, enabled: bool) -> ModelResult;
        fn set_sensitive_covers(&mut self, enabled: bool) -> ModelResult;
        fn set_metadata_provider(&mut self, provider: &str) -> ModelResult => set_primary_metadata_provider;
        fn save_bangumi_token(&mut self, token: &str) -> ModelResult;
        fn clear_bangumi_token(&mut self) -> ModelResult;
        fn finish_filter_activation(&mut self, accepted: bool) -> Result<Option<ManagerViewModel>, String>;
        fn set_filter_preset(&mut self, id: &str, apply: FilterApply<'_>) -> ModelResult;
        fn edit_filter_chain(&mut self, edit: FilterChainEdit<'_>, apply: FilterApply<'_>) -> ModelResult;
        fn set_filter_parameter(&mut self, key: &str, value: &str, apply: FilterApply<'_>) -> ModelResult;
        fn reset_filter_parameters(&mut self, apply: FilterApply<'_>) -> ModelResult;
        fn load_filter_source(&mut self, path: &Path, apply: FilterApply<'_>) -> ModelResult;
        fn game_input(&mut self, control: &str, pressed: bool, value: f32) -> Result<(), String>;
        fn flush_game_input(&mut self) -> Result<(), String> => flush_owner_events;
        fn release_inputs(&mut self) -> Result<(), String>;
        fn launch(&mut self, case_id: &str) -> ModelResult;
        fn leave_game(&mut self) -> ModelResult;
        fn search_metadata(&mut self, query: &str) -> ModelResult;
        fn refresh_metadata(&mut self) -> ModelResult;
        fn accept_match(&mut self, candidate_id: &str) -> ModelResult;
        fn unlink_identity(&mut self) -> ModelResult;
        fn update_bangumi_play_status(&mut self, status: &str, rating: i32, note: &str) -> ModelResult;
        fn poll_platform(&mut self) -> Result<Option<ManagerViewModel>, String>;
        fn set_host_wake(&mut self, wake: HostWake);
        fn advance_runtime(&mut self) -> Result<Option<ManagerViewModel>, String>;
        fn set_game_emulator(&mut self, game_id: &str, plugin_id: &str) -> ModelResult;
        fn set_game_config(&mut self, game_id: &str, field_id: &str, raw: &str) -> ModelResult;
        fn reset_game_config(&mut self, game_id: &str, field_id: &str) -> ModelResult;
        fn set_emulator_default(&mut self, plugin_id: &str, field_id: &str, raw: &str) -> ModelResult;
        fn reset_emulator_default(&mut self, plugin_id: &str, field_id: &str) -> ModelResult;
        fn select_emulator_defaults(&mut self, plugin_id: &str) -> ModelResult;
        fn prepare_game_configuration(&mut self, game_id: &str) -> ModelResult;
        fn diagnose_core(&mut self, plugin_id: &str) -> ModelResult;
        fn set_config_path(&mut self, game_id: &str, field_id: &str, path: &Path) -> ModelResult;
        fn set_render_preference(&mut self, game_id: &str, preference: Option<RenderPreference>) -> ModelResult;
        fn set_emulator_render_default(&mut self, plugin_id: &str, preference: RenderPreference) -> ModelResult;
        fn set_library_sort(&mut self, mode: &str) -> ModelResult;
        fn set_compatibility_filter(&mut self, filter: &str) -> ModelResult;
        fn set_engine_filter(&mut self, filter: &str) -> ModelResult;
        fn set_playability_filter(&mut self, filter: &str) -> ModelResult;
        fn set_metadata_filter(&mut self, filter: &str) -> ModelResult;
        fn set_play_status_filter(&mut self, filter: &str) -> ModelResult;
        fn reset_library_filters(&mut self) -> ModelResult;
        fn sync_metadata(&mut self) -> ModelResult;
        fn apply_recommended_config(&mut self, game_id: &str) -> ModelResult;
        fn fetch_releases(&mut self) -> ModelResult;
        fn pin_release(&mut self, release_id: &str) -> ModelResult;
        fn set_gamepad_enabled(&mut self, enabled: bool) -> ModelResult;
        fn set_gamepad_deadzone(&mut self, deadzone: &str) -> ModelResult;
        fn set_gamepad_binding(&mut self, button: &str, key: &str) -> ModelResult;
        fn edit_input_rule(&mut self, game: &str, old: &str, source: &str, target: &str) -> ModelResult;
        fn reset_gamepad_bindings(&mut self) -> ModelResult;
        fn set_game_input_override(&mut self, game_id: &str, enabled: bool) -> ModelResult;
        fn set_game_gamepad_binding(&mut self, game_id: &str, button: &str, key: &str) -> ModelResult;
        fn set_appearance(&mut self, appearance: AppearanceSettings) -> ModelResult;
        fn install_core(&mut self, source: &Path) -> ModelResult;
        fn install_online_core(&mut self, package_id: &str, origin: &str) -> ModelResult;
        fn add_core_source(&mut self, url: &str) -> ModelResult;
        fn toggle_core_source(&mut self, id: &str, enabled: bool) -> ModelResult;
        fn remove_core_source(&mut self, id: &str) -> ModelResult;
        fn refresh_core_sources(&mut self) -> ModelResult;
        fn confirm_core_replacement(&mut self) -> ModelResult;
        fn cancel_core_replacement(&mut self) -> ModelResult;
        fn update_all_cores(&mut self) -> ModelResult;
        fn retry_failed_cores(&mut self) -> ModelResult;
        fn cancel_core_download(&mut self, plugin_id: &str) -> ModelResult;
        fn cancel_core_batch(&mut self) -> ModelResult;
        fn dismiss_core_batch(&mut self) -> ModelResult;
        fn uninstall_core(&mut self, stem: &str) -> ModelResult;
        fn engine_action(&mut self, control: u32) -> Result<(), String>;
    }

    delegate_ref_methods! {
        fn store_web_login(&self) -> Result<&'static WebLogin, String>;
        fn key_capture(&self) -> Option<KeyCaptureState<'_>>;
        fn onboarding_completed(&self) -> Result<bool, String>;
        fn game_location(&self, game_id: &str) -> Result<PathBuf, String>;
        fn is_game_active(&self) -> bool => session_running;
        fn runtime_deadline(&self) -> Option<Instant>;
        fn config_path_pick(&self, game_id: &str, field_id: &str) -> Result<ConfigPathPick, String>;
        fn input_mapping(&self) -> InputMapping;
        fn log_text(&self, core: &str) -> Result<(String, usize), String>;
    }

    fn extension_store(&self)->shinki_emu_manager_core::extensions::ExtensionStore {
        shinki_emu_manager_core::extensions::ExtensionStore::new(&self.data_dir)
    }

    fn save_overlay(&mut self, portrait:bool, keys:Vec<shinki_emu_manager_core::OverlayBinding>) -> Result<(),String> {
        if let Some(active) = &self.active {
            let game = &active.game_id;
            if let Some(mut settings) = self.library.game_settings(game).map_err(|e| e.to_string())?
                && let Some(mapping) = &mut settings.input_mapping
            {
                if portrait { mapping.portrait_overlay = Some(keys); } else { mapping.overlay = keys; }
                self.library.set_game_settings(game, &settings).map_err(|e| e.to_string())?;
                self.session_mapping = settings.input_mapping;
                return Ok(());
            }
        }
        let mut mapping = self.input_mapping.clone();
        if portrait { mapping.portrait_overlay = Some(keys); } else { mapping.overlay = keys; }
        self.library.save_input_mapping(&mapping).map_err(|e|e.to_string())?;
        self.input_mapping = mapping;
        Ok(())
    }

    fn take_modal_update(&mut self) -> Option<ModalUiUpdate> {
        self.registry.take_modal_update()
    }
    fn respond_modal(&mut self, id: ModalId, response: ModalResponse) -> Result<(), String> {
        self.registry.respond_modal(id, response)
    }
    fn take_window_request(&mut self) -> Option<WindowPresentation> {
        self.registry.take_window_request()
    }
    fn respond_window(
        &mut self,
        request: &WindowPresentation,
        result: Result<WindowOutcome, String>,
    ) -> Result<(), String> {
        if let Ok(outcome) = &result
            && let Some(active) = self
                .active
                .as_mut()
                .filter(|active| active.epoch == request.session_epoch)
        {
            if let WindowCommand::Title(title) = &request.command {
                active.title = Some(title.clone());
            }
            if outcome.valid_fields & shinki_emu_abi::WINDOW_RESULT_MODE != 0 {
                active.fullscreen = outcome.fullscreen != shinki_emu_abi::FULLSCREEN_WINDOWED;
            }
        }
        self.registry.respond_window(request, result)
    }
    fn native_failure(&self) -> Option<(&str, bool)> {
        self.active
            .as_ref()
            .filter(|active| active.closing.is_none())
            .and_then(|active| {
                active
                    .failure
                    .as_ref()
                    .map(|failure| (failure.message.as_str(), failure.can_retry))
            })
    }
    fn retry_native(&mut self) -> Result<(), String> {
        let active = self.active.as_mut().ok_or("SHINKI_EMU_CORE_CLOSED")?;
        if active
            .failure
            .as_ref()
            .is_none_or(|failure| !failure.can_retry)
        {
            return Err("SHINKI_EMU_CORE_RETRY_UNAVAILABLE".into());
        }
        self.registry.events(
            active.epoch,
            vec![FamilyEvent::Control {
                command: shinki_emu_abi::CONTROL_RETRY,
            }],
        )?;
        active.failure = None;
        Ok(())
    }

    #[cfg(any(
        windows,
        target_os = "macos",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    fn add_optical_game_directory(&mut self, volume: OpticalVolume) -> ModelResult {
        self.scan_optical_volume(volume)?;
        self.model()
    }

    #[cfg(target_os = "android")]
    fn android_storage_access_changed(&mut self) -> ModelResult {
        self.refresh_android_game_paths()?;
        self.model()
    }

    fn language(&self) -> String {
        self.appearance.language.clone()
    }
    fn assembly_titles(&self) -> std::collections::BTreeMap<String, String> {
        self.metadata_catalog
            .as_ref()
            .map(|catalog| catalog.core_titles.clone())
            .unwrap_or_default()
    }

    fn data_dir(&self) -> &Path {
        &self.data_dir
    }
    fn set_game_viewport(&mut self, viewport: Option<(u32, u32)>) {
        self.game_viewport = viewport;
    }
    fn has_game_presentation_extensions(&self) -> bool {
        self.active.as_ref().is_some_and(|active| {
            active.opened && active.closing.is_none() && (active.frame_pacing || active.adaptive_extent)
        })
    }

    fn update_game_presentation(
        &mut self,
        hint: shinki_emu_abi::FramePacingHint,
        viewport: Option<(u32, u32)>,
    ) {
        let Some(active) = self
            .active
            .as_mut()
            .filter(|active| active.opened && active.closing.is_none())
        else {
            return;
        };
        let viewport = viewport
            .filter(|extent| active.adaptive_extent && active.last_viewport != Some(*extent));
        let pacing = active.frame_pacing.then(|| (Instant::now(), hint));
        if (pacing.is_some() || viewport.is_some())
            && self
                .registry
                .presentation(owner::PresentationUpdate {
                    epoch: active.epoch,
                    pacing,
                    viewport,
                })
                .is_ok()
            && viewport.is_some()
        {
            active.last_viewport = viewport;
        }
    }

    fn input_session_epoch(&self) -> Option<u64> {
        self.active
            .as_ref()
            .filter(|active| active.opened && active.closing.is_none())
            .map(|active| active.epoch)
    }
    fn take_caption(&self)->Option<String>{self.mailbox.take_caption()}
    fn has_pending_game_launch(&self) -> bool {
        #[cfg(target_os = "android")]
        if self.deferred_game_launch.is_some() {
            return true;
        }
        self.native_action
            .as_ref()
            .is_some_and(recognition::NativeAction::is_launch)
    }
    #[cfg(target_os = "android")]
    fn defer_game_launch(&mut self, game_id: &str) -> Result<(), String> {
        self.ensure_game_launch_ready()?;
        if self.deferred_game_launch.is_some() || self.native_action.is_some() {
            return Err("SHINKI_EMU_PREPARE_BUSY".into());
        }
        self.game(game_id)?;
        self.deferred_game_launch = Some(game_id.into());
        Ok(())
    }
    #[cfg(target_os = "android")]
    fn take_deferred_game_launch(&mut self) -> Option<String> {
        self.deferred_game_launch.take()
    }
    fn filter_settings(&self) -> FilterSettings {
        self.filter_settings.clone()
    }
    fn game_fullscreen(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.closing.is_none() && active.fullscreen)
    }
    fn take_game_icon(&mut self) -> Option<FamilyWindowIcon> {
        self.active
            .as_mut()
            .filter(|active| active.closing.is_none())
            .and_then(|active| active.pending_icon.take())
    }
    fn take_game_pointer(&mut self) -> Option<FamilyPointerRequest> {
        self.active
            .as_mut()
            .filter(|active| active.closing.is_none())
            .and_then(|active| active.pending_pointer.take())
    }
    fn game_title(&self) -> Option<&str> {
        self.active
            .as_ref()
            .filter(|active| active.closing.is_none())
            .and_then(|active| active.title.as_deref())
    }
}
