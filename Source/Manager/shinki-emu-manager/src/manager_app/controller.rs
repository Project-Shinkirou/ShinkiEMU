use super::*;

impl ManagerController for ShinkiEmuManagerController {
    fn self_update_action(
        &mut self,
        action: shinki_emu_manager_ui_slint::SelfUpdateAction,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::self_update_action(self, action)
    }
    fn store_action(
        &mut self,
        action: shinki_emu_manager_ui_slint::StoreAction,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::store_action(self, action)
    }
    fn store_web_login(&self) -> Result<&'static shinki_emu_store::WebLogin, String> {
        ShinkiEmuManagerController::store_web_login(self)
    }

    fn store_web_signed_in(
        &mut self,
        cookies: Vec<shinki_emu_store::WebCookie>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::store_web_signed_in(self, cookies)
    }

    fn refresh_library(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::refresh_library(self)
    }

    fn cancel_library_scan(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::cancel_library_scan(self)
    }

    fn remove_from_library(&mut self, game_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::remove_from_library(self, game_id)
    }

    fn restore_game(&mut self, game_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::restore_game(self, game_id)
    }

    fn snackbar_action(&mut self) -> Result<shinki_emu_manager::SnackbarOutcome, String> {
        ShinkiEmuManagerController::snackbar_action(self)
    }

    fn begin_key_capture(
        &mut self,
        button: &str,
        game_id: Option<&str>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::begin_key_capture(self, button, game_id)
    }

    fn cancel_key_capture(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::cancel_key_capture(self)
    }

    fn key_capture(&self) -> Option<shinki_emu_manager::KeyCaptureState<'_>> {
        ShinkiEmuManagerController::key_capture(self)
    }

    fn capture_key(&mut self, code: KeyCode) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::capture_key(self, code)
    }

    fn take_modal_update(&mut self) -> Option<shinki_emu_manager::modal_service::ModalUiUpdate> {
        self.registry.take_modal_update()
    }

    fn respond_modal(
        &mut self,
        id: shinki_emu_manager::modal_service::ModalId,
        response: shinki_emu_manager_core::model::ModalResponse,
    ) -> Result<(), String> {
        self.registry.respond_modal(id, response)
    }
    fn take_window_request(
        &mut self,
    ) -> Option<shinki_emu_manager::window_service::WindowPresentation> {
        self.registry.take_window_request()
    }
    fn respond_window(
        &mut self,
        request: &shinki_emu_manager::window_service::WindowPresentation,
        result: Result<shinki_emu_manager::window_service::WindowOutcome, String>,
    ) -> Result<(), String> {
        if let Ok(outcome) = &result
            && let Some(active) = self
                .active
                .as_mut()
                .filter(|active| active.epoch == request.session_epoch)
        {
            if let shinki_emu_manager::window_service::WindowCommand::Title(title) =
                &request.command
            {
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

    fn add_game_directory(&mut self, path: &Path) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::add_game_directory(self, path)
    }

    #[cfg(any(
        windows,
        target_os = "macos",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    fn add_optical_game_directory(
        &mut self,
        volume: OpticalVolume,
    ) -> Result<ManagerViewModel, String> {
        self.scan_optical_volume(volume)?;
        self.model()
    }

    #[cfg(target_os = "android")]
    fn android_storage_access_changed(&mut self) -> Result<ManagerViewModel, String> {
        self.refresh_android_game_paths()?;
        self.model()
    }
    fn remove_library_root(&mut self, path: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::remove_library_root(self, path)
    }
    fn language(&self) -> String {
        self.appearance.language.clone()
    }
    fn onboarding_completed(&self) -> Result<bool, String> {
        ShinkiEmuManagerController::onboarding_completed(self)
    }
    fn finish_onboarding(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::finish_onboarding(self)
    }
    fn game_location(&self, game_id: &str) -> Result<PathBuf, String> {
        ShinkiEmuManagerController::game_location(self, game_id)
    }
    fn data_dir(&self) -> &Path {
        &self.data_dir
    }
    fn search_patch_games(&mut self, query: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::search_patch_games(self, query)
    }
    fn select_patch_game(&mut self, game_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::select_patch_game(self, game_id)
    }
    fn select_patch_recipe(&mut self, id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::select_patch_recipe(self, id)
    }
    fn set_patch_mode(&mut self, in_place: bool) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_patch_mode(self, in_place)
    }
    fn restore_patch(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::restore_patch(self)
    }
    fn set_patch_script(&mut self, path: &Path) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_patch_script(self, path)
    }
    fn set_patch_directory(&mut self, kind: &str, path: &Path) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_patch_directory(self, kind, path)
    }
    fn start_patch(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::start_patch(self)
    }
    fn cancel_file_patch(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::cancel_file_patch(self)
    }
    fn open_patch_output(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::open_patch_output(self)
    }
    fn test_translation_connection(
        &mut self,
        provider_id: &str,
        form: &shinki_emu_manager_ui_slint::TranslationFormViewModel,
        secret: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::test_translation_connection(self, provider_id, form, secret)
    }
    fn set_window_state(&mut self, state: WindowState) -> Result<(), String> {
        self.update_window_state(state)
    }
    fn set_game_viewport(&mut self, viewport: Option<(u32, u32)>) {
        self.game_viewport = viewport;
    }
    fn physical_event(&mut self, event: FamilyEvent) -> Result<(), String> {
        self.handle_physical_event(event)
    }
    fn is_game_active(&self) -> bool {
        self.session_running()
    }
    #[cfg(target_env = "ohos")]
    fn input_session_epoch(&self) -> Option<u64> {
        self.active
            .as_ref()
            .filter(|active| active.opened && active.closing.is_none())
            .map(|active| active.epoch)
    }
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
    fn model(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::model(self)
    }

    fn select_case(&mut self, case_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::select_case(self, case_id)
    }

    fn search(&mut self, query: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::search(self, query)
    }

    fn save_translation_provider(
        &mut self,
        provider_id: &str,
        name: &str,
        preset: &str,
        form: &shinki_emu_manager_ui_slint::TranslationFormViewModel,
        secret: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::save_translation_provider(
            self,
            provider_id,
            name,
            preset,
            form,
            secret,
        )
    }

    fn activate_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::activate_translation_provider(self, provider_id)
    }

    fn duplicate_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::duplicate_translation_provider(self, provider_id)
    }

    fn delete_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::delete_translation_provider(self, provider_id)
    }

    fn set_translation_enabled(&mut self, enabled: bool) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_translation_enabled(self, enabled)
    }

    fn set_sensitive_covers(&mut self, enabled: bool) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_sensitive_covers(self, enabled)
    }

    fn set_metadata_provider(&mut self, provider: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_primary_metadata_provider(self, provider)
    }

    fn save_bangumi_token(&mut self, token: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::save_bangumi_token(self, token)
    }

    fn clear_bangumi_token(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::clear_bangumi_token(self)
    }

    fn filter_settings(&self) -> shinki_emu_manager_core::FilterSettings {
        self.filter_settings.clone()
    }
    fn finish_filter_activation(
        &mut self,
        accepted: bool,
    ) -> Result<Option<ManagerViewModel>, String> {
        ShinkiEmuManagerController::finish_filter_activation(self, accepted)
    }
    fn set_filter_preset(
        &mut self,
        id: &str,
        apply: shinki_emu_manager::FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_filter_preset(self, id, apply)
    }
    fn edit_filter_chain(
        &mut self,
        edit: shinki_emu_manager::FilterChainEdit<'_>,
        apply: shinki_emu_manager::FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::edit_filter_chain(self, edit, apply)
    }
    fn set_filter_parameter(
        &mut self,
        key: &str,
        value: &str,
        apply: shinki_emu_manager::FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_filter_parameter(self, key, value, apply)
    }
    fn reset_filter_parameters(
        &mut self,
        apply: shinki_emu_manager::FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::reset_filter_parameters(self, apply)
    }
    fn load_filter_source(
        &mut self,
        path: &Path,
        apply: shinki_emu_manager::FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::load_filter_source(self, path, apply)
    }

    fn game_input(&mut self, control: &str, pressed: bool, value: f32) -> Result<(), String> {
        ShinkiEmuManagerController::game_input(self, control, pressed, value)
    }

    fn flush_game_input(&mut self) -> Result<(), String> {
        self.flush_owner_events()
    }

    fn release_inputs(&mut self) -> Result<(), String> {
        ShinkiEmuManagerController::release_inputs(self)
    }

    fn launch(&mut self, case_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::launch(self, case_id)
    }

    fn leave_game(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::leave_game(self)
    }

    fn search_metadata(&mut self, query: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::search_metadata(self, query)
    }

    fn refresh_metadata(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::refresh_metadata(self)
    }

    fn accept_match(&mut self, candidate_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::accept_match(self, candidate_id)
    }

    fn unlink_identity(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::unlink_identity(self)
    }

    fn update_bangumi_play_status(
        &mut self,
        status: &str,
        rating: i32,
        note: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::update_bangumi_play_status(self, status, rating, note)
    }

    fn poll_platform(&mut self) -> Result<Option<ManagerViewModel>, String> {
        ShinkiEmuManagerController::poll_platform(self)
    }

    fn set_host_wake(&mut self, wake: HostWake) {
        ShinkiEmuManagerController::set_host_wake(self, wake)
    }

    fn runtime_deadline(&self) -> Option<Instant> {
        ShinkiEmuManagerController::runtime_deadline(self)
    }

    fn advance_runtime(&mut self) -> Result<Option<ManagerViewModel>, String> {
        ShinkiEmuManagerController::advance_runtime(self)
    }

    fn game_fullscreen(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.closing.is_none() && active.fullscreen)
    }

    fn take_game_icon(&mut self) -> Option<shinki_emu_manager_core::model::FamilyWindowIcon> {
        self.active
            .as_mut()
            .filter(|active| active.closing.is_none())
            .and_then(|active| active.pending_icon.take())
    }

    fn take_game_pointer(
        &mut self,
    ) -> Option<shinki_emu_manager_core::model::FamilyPointerRequest> {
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

    fn set_game_emulator(
        &mut self,
        game_id: &str,
        plugin_id: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_game_emulator(self, game_id, plugin_id)
    }

    fn set_game_config(
        &mut self,
        game_id: &str,
        field_id: &str,
        raw: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_game_config(self, game_id, field_id, raw)
    }

    fn reset_game_config(
        &mut self,
        game_id: &str,
        field_id: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::reset_game_config(self, game_id, field_id)
    }

    fn set_emulator_default(
        &mut self,
        plugin_id: &str,
        field_id: &str,
        raw: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_emulator_default(self, plugin_id, field_id, raw)
    }

    fn reset_emulator_default(
        &mut self,
        plugin_id: &str,
        field_id: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::reset_emulator_default(self, plugin_id, field_id)
    }

    fn select_emulator_defaults(&mut self, plugin_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::select_emulator_defaults(self, plugin_id)
    }

    fn prepare_game_configuration(&mut self, game_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::prepare_game_configuration(self, game_id)
    }

    fn diagnose_core(&mut self, plugin_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::diagnose_core(self, plugin_id)
    }

    fn config_path_pick(
        &self,
        game_id: &str,
        field_id: &str,
    ) -> Result<shinki_emu_manager::ConfigPathPick, String> {
        ShinkiEmuManagerController::config_path_pick(self, game_id, field_id)
    }

    fn set_config_path(
        &mut self,
        game_id: &str,
        field_id: &str,
        path: &std::path::Path,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_config_path(self, game_id, field_id, path)
    }

    fn set_render_preference(
        &mut self,
        game_id: &str,
        preference: Option<shinki_emu_manager_core::RenderPreference>,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_render_preference(self, game_id, preference)
    }

    fn set_emulator_render_default(
        &mut self,
        plugin_id: &str,
        preference: shinki_emu_manager_core::RenderPreference,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_emulator_render_default(self, plugin_id, preference)
    }

    fn set_library_sort(&mut self, mode: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_library_sort(self, mode)
    }

    fn set_compatibility_filter(&mut self, filter: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_compatibility_filter(self, filter)
    }

    fn sync_metadata(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::sync_metadata(self)
    }

    fn apply_recommended_config(&mut self, game_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::apply_recommended_config(self, game_id)
    }

    fn fetch_releases(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::fetch_releases(self)
    }

    fn pin_release(&mut self, release_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::pin_release(self, release_id)
    }

    fn input_mapping(&self) -> shinki_emu_manager_core::InputMapping {
        ShinkiEmuManagerController::input_mapping(self)
    }

    fn set_gamepad_enabled(&mut self, enabled: bool) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_gamepad_enabled(self, enabled)
    }

    fn set_gamepad_deadzone(&mut self, deadzone: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_gamepad_deadzone(self, deadzone)
    }

    fn set_gamepad_binding(&mut self, button: &str, key: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_gamepad_binding(self, button, key)
    }

    fn reset_gamepad_bindings(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::reset_gamepad_bindings(self)
    }

    fn set_game_input_override(
        &mut self,
        game_id: &str,
        enabled: bool,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_game_input_override(self, game_id, enabled)
    }

    fn set_game_gamepad_binding(
        &mut self,
        game_id: &str,
        button: &str,
        key: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_game_gamepad_binding(self, game_id, button, key)
    }

    fn set_appearance(
        &mut self,
        appearance: shinki_emu_manager_core::AppearanceSettings,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::set_appearance(self, appearance)
    }

    fn install_core(&mut self, source: &std::path::Path) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::install_core(self, source)
    }

    fn install_online_core(
        &mut self,
        package_id: &str,
        origin: &str,
    ) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::install_online_core(self, package_id, origin)
    }

    fn add_core_source(&mut self, url: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::add_core_source(self, url)
    }

    fn toggle_core_source(&mut self, id: &str, enabled: bool) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::toggle_core_source(self, id, enabled)
    }

    fn remove_core_source(&mut self, id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::remove_core_source(self, id)
    }

    fn refresh_core_sources(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::refresh_core_sources(self)
    }

    fn confirm_core_replacement(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::confirm_core_replacement(self)
    }

    fn cancel_core_replacement(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::cancel_core_replacement(self)
    }

    fn update_all_cores(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::update_all_cores(self)
    }

    fn retry_failed_cores(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::retry_failed_cores(self)
    }

    fn cancel_core_download(&mut self, plugin_id: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::cancel_core_download(self, plugin_id)
    }

    fn cancel_core_batch(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::cancel_core_batch(self)
    }

    fn dismiss_core_batch(&mut self) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::dismiss_core_batch(self)
    }

    fn uninstall_core(&mut self, stem: &str) -> Result<ManagerViewModel, String> {
        ShinkiEmuManagerController::uninstall_core(self, stem)
    }

    fn log_text(&self, core: &str) -> Result<(String, usize), String> {
        ShinkiEmuManagerController::log_text(self, core)
    }

    fn engine_action(&mut self, control: u32) -> Result<(), String> {
        ShinkiEmuManagerController::engine_action(self, control)
    }
}
