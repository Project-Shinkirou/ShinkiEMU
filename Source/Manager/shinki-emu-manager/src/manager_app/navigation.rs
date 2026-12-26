use super::*;

impl ShinkiEmuManagerController {
    pub(super) fn launch_candidate_for_game(
        &self,
        game: &GameRecord,
        selected_plugin: Option<&str>,
    ) -> Option<&Candidate> {
        if !self.cores_ready() {
            return None;
        }
        let candidate = self.candidates.get(&game.game_id)?;
        if game.family_id.as_deref() != Some(candidate.family_id.as_str())
            || selected_plugin != Some(candidate.plugin_id.as_str())
            || !self.installed_candidate(candidate)
        {
            return None;
        }
        Some(candidate)
    }

    pub(super) fn select_case(&mut self, case_id: &str) -> Result<ManagerViewModel, String> {
        if self.session_running() {
            return Err("SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE".into());
        }
        if case_id.is_empty() {
            self.navigation.select("");
        } else {
            if self.missing_local_games.contains(case_id) {
                return Err("SHINKI_EMU_GAME_NOT_FOUND".into());
            }
            self.game(case_id)?;
            self.navigation.select(case_id);
        }
        self.model()
    }

    pub(super) fn search(&mut self, query: &str) -> Result<ManagerViewModel, String> {
        self.navigation.search(query)?;
        self.model()
    }

    pub(super) fn launch(&mut self, case_id: &str) -> Result<ManagerViewModel, String> {
        let retired_before = self.diagnostic.clone();
        let result = self.try_launch(case_id);
        if let Err(error) = &result
            && self.diagnostic == retired_before
        {
            self.diagnostic.clone_from(error);
            self.diagnostic_severity = "error";
        }
        result
    }

    pub(super) fn ensure_game_launch_ready(&self) -> Result<(), String> {
        tracing::info!(event = "shinki.emu.manager.launch.opening");
        shinki_emu_manager_domain::lifecycle::ready(
            self.patch_busy(), || self.ensure_owner_idle(), self.startup_busy() || !self.cores_ready()
        )
    }

    fn try_launch(&mut self, case_id: &str) -> Result<ManagerViewModel, String> {
        self.ensure_game_launch_ready()?;
        let game = self.game(case_id)?;
        #[cfg(target_os = "android")]
        let game = if shinki_emu_manager::platform::android_tree::is_library_uri(&game.location) {
            let path = self.native_game_directory(&game)?;
            let location = path.to_str().ok_or("SHINKI_EMU_GAME_PATH_UTF8")?.to_owned();
            GameRecord { location, ..game }
        } else {
            game
        };
        #[cfg(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        ))]
        let optical = self.validate_optical_launch(&game)?;
        #[cfg(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        ))]
        let game = if let Some(binding) = &optical {
            let location = binding
                .path
                .to_str()
                .ok_or("SHINKI_EMU_GAME_PATH_UTF8")?
                .to_owned();
            GameRecord { location, ..game }
        } else {
            game
        };
        if shinki_emu_patch::is_staging_path(Path::new(&game.location)) {
            return Err(
                "SHINKI_EMU_PATCH_INVALID_REQUEST: private staging is not a published game".into(),
            );
        }
        let detections = self.game_detections(case_id)?;
        if detections.is_empty() {
            return Err("SHINKI_EMU_FAMILY_PROBE_REQUIRED".into());
        }
        let saved_plugin = self.recognized_emulator(&game, &detections)?;
        let candidate = self
            .candidates
            .get(case_id)
            .cloned()
            .ok_or_else(|| match saved_plugin.as_deref() {
                Some(id) if !self.plugin_available(id) => "SHINKI_EMU_CORE_MISSING",
                Some(_) => "SHINKI_EMU_FAMILY_PROBE_REQUIRED",
                None if self.probe_selection_for_game(case_id).is_none() => {
                    "SHINKI_EMU_CORE_MISSING"
                }
                None => "SHINKI_EMU_FAMILY_PROVIDER_SELECTION_REQUIRED",
            })?;
        shinki_emu_manager_domain::lifecycle::check_binding(
            &candidate, saved_plugin.as_deref(), game.family_id.as_deref(),
            self.plugin_available(&candidate.plugin_id),self.installed_candidate(&candidate)
        )?;
        let session_mapping = self.game_input_mapping(case_id)?;
        let Some(descriptor) = self.registry.descriptor(&candidate.plugin_id).cloned() else {
            self.request_activation(recognition::NativeAction::Launch {
                game_id: case_id.into(),
                plugin_id: candidate.plugin_id,
            })?;
            return self.model();
        };
        if descriptor.family_id != candidate.family_id {
            return Err("SHINKI_EMU_FAMILY_BINDING_MISMATCH".into());
        }
        self.apply_pending_profile(case_id, &candidate.plugin_id)?;
        let patch_profile = shinki_emu_patch::read_output_profile(
            Path::new(&game.location),
            &std::sync::atomic::AtomicBool::new(false),
        )
        .map_err(|error| error.to_string())?;
        if let Some(profile) = &patch_profile {
            file_patch::require_profile_capabilities(
                self.registry.installed(),
                profile,
                &descriptor,
            )?;
        }
        let epoch = shinki_emu_manager_core::model::allocate_session_epoch()
            .map_err(|error| error.to_string())?;
        // Caption-only cores can use the same provider without gaining writeback.
        let profile = self.launch_translation_profile()?;
        let text = {
            let extensions =
                shinki_emu_manager_core::extensions::ExtensionStore::new(&self.data_dir).list()?;
            if profile.is_some() || extensions.iter().any(|extension| extension.enabled) {
                if self.extensions.is_none() {
                    self.extensions = Some(
                        crate::text_service::ExtensionRuntime::new()
                            .map_err(|error| error.to_string())?,
                    );
                }
                let secrets = std::sync::Arc::new(
                    ManagerSecretStore::open().map_err(|error| error.to_string())?,
                );
                Some(
                    TextReplacementBridge::new(epoch, profile, secrets, extensions)
                        .map_err(|error| error.to_string())?,
                )
            } else {
                None
            }
        };
        let wake = self
            .host_wake
            .clone()
            .ok_or("SHINKI_EMU_HOST_WAKE_REQUIRED")?;
        let schema = self
            .registry
            .configuration(&candidate.plugin_id)
            .map_err(|error| error.to_string())?;
        let configuration = self
            .library
            .family_configuration(&candidate.plugin_id, case_id, &schema)
            .map_err(|error| error.to_string())?;
        let retired_path_reported = self.report_retired_configuration(&configuration.retired);
        let mut configuration = configuration.values;
        file_patch::launch_profile(
            &self.library,
            case_id,
            Path::new(&game.location),
            &candidate.plugin_id,
            &schema,
            patch_profile.as_ref(),
            &mut configuration,
        )?;
        family_config::reset_headless_audio(&schema, &mut configuration);
        let window = self
            .window_state
            .ok_or("SHINKI_EMU_WINDOW_STATE_REQUIRED")?;
        let settings = self
            .library
            .game_settings(case_id)
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        let preference = self.effective_render_preference(&candidate.plugin_id, &settings)?;
        let render_extent = render_extent::resolve_render_extent(
            descriptor.render.as_ref(),
            &preference,
            self.game_viewport.unwrap_or((window.width, window.height)),
            settings
                .last_surface
                .map(|surface| (surface.logical_width, surface.logical_height)),
        )?;
        self.mailbox
            .activate(epoch)
            .map_err(|error| error.to_string())?;
        let input = self
            .registry
            .core_metadata()
            .find(|m| m.descriptor.plugin_id == candidate.plugin_id)
            .map(|m| m.input)
            .unwrap_or_default();
        let extensions = self.registry.extensions(&candidate.plugin_id);
        let direct_pad = session_mapping.direct_pad() && extensions.contains(&shinki_emu_probe::family::FamilyExtension::Gamepad);
        let frame_pacing =
            extensions.contains(&shinki_emu_probe::family::FamilyExtension::FramePacing);
        let adaptive_extent = preference == shinki_emu_manager_core::RenderPreference::Adaptive
            && extensions.contains(&shinki_emu_probe::family::FamilyExtension::DynamicRenderExtent);
        self.registry.open(owner::OpenSession {
            epoch,
            game,
            #[cfg(any(
                windows,
                target_os = "macos",
                all(target_os = "linux", not(target_env = "ohos"))
            ))]
            optical: optical.map(|binding| binding.volume),
            candidate,
            configuration,
            window,
            render_extent,
            adaptive_extent,
            text,
            wake,
            modal: None,
            window_service: None,
            cancellation: shinki_emu_manager_core::NativeCancellation::new(epoch),
        })?;
        self.navigation.select(case_id);
        self.session_mapping = Some(session_mapping);
        self.pending_events.clear();
        let mut active = owner::ActiveSessionView::opening(epoch, case_id.into());
        active.frame_pacing = frame_pacing;
        active.input = input;
        active.direct_pad = direct_pad;
        active.adaptive_extent = adaptive_extent;
        self.active = Some(active);
        if !retired_path_reported {
            self.diagnostic.clear();
        }
        self.model()
    }

    pub(super) fn leave_game(&mut self) -> Result<ManagerViewModel, String> {
        #[cfg(target_os = "android")]
        self.cancel_pending_game_launch();
        self.close_active(PlaySessionEndReason::Leave)?;
        self.pending_events.clear();
        self.model()
    }

    #[cfg(target_os = "android")]
    pub(super) fn cancel_pending_game_launch(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.deferred_game_launch = None;
        }
        if self
            .native_action
            .as_ref()
            .is_some_and(recognition::NativeAction::is_launch)
        {
            self.native_action = None;
        }
    }

    pub(super) fn set_library_sort(&mut self, mode: &str) -> Result<ManagerViewModel, String> {
        self.navigation.set_library_sort(mode)?;
        self.model()
    }

    pub(super) fn set_compatibility_filter(
        &mut self,
        filter: &str,
    ) -> Result<ManagerViewModel, String> {
        self.navigation.set_compatibility_filter(filter)?;
        self.model()
    }

    pub(super) fn set_engine_filter(&mut self, filter: &str) -> Result<ManagerViewModel, String> {
        self.navigation.set_engine_filter(filter)?;
        self.model()
    }

    pub(super) fn set_playability_filter(
        &mut self,
        filter: &str,
    ) -> Result<ManagerViewModel, String> {
        self.navigation.set_playability_filter(filter)?;
        self.model()
    }

    pub(super) fn set_metadata_filter(&mut self, filter: &str) -> Result<ManagerViewModel, String> {
        self.navigation.set_metadata_filter(filter)?;
        self.model()
    }

    pub(super) fn set_play_status_filter(
        &mut self,
        filter: &str,
    ) -> Result<ManagerViewModel, String> {
        self.navigation.set_play_status_filter(filter)?;
        self.model()
    }

    pub(super) fn reset_library_filters(&mut self) -> Result<ManagerViewModel, String> {
        self.navigation.reset_library_filters()?;
        self.model()
    }
}
