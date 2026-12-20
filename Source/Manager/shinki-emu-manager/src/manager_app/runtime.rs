use super::*;
use shinki_emu_manager_ui_slint::tr;

impl ShinkiEmuManagerController {
    pub(super) fn session_running(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|active| active.closing.is_none())
    }

    pub(super) fn ensure_owner_idle(&self) -> Result<(), String> {
        match &self.active {
            Some(active) if active.closing.is_some() => Err("SHINKI_EMU_SESSION_CLOSING".into()),
            Some(_) => Err("SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE".into()),
            None => Ok(()),
        }
    }

    pub(super) fn close_active(&mut self, reason: PlaySessionEndReason) -> Result<(), String> {
        self.cancel_contacts();
        if let Some(active) = self.active.as_mut()
            && active.closing.is_none()
        {
            self.registry
                .close(active.epoch, std::mem::take(&mut self.pending_events))?;
            active.closing = Some(reason);
        }
        self.clear_input_state();
        Ok(())
    }

    fn clear_input_state(&mut self) {
        self.contacts = Default::default();
        self.physical_keys.clear();
        self.held_controls.clear();
        self.key_modifiers = KeyModifiers {
            shift: false,
            control: false,
            alt: false,
            super_key: false,
        };
    }

    pub(super) fn flush_owner_events(&mut self) -> Result<(), String> {
        if self.pending_events.is_empty() {
            return Ok(());
        }
        if let Some(active) = self
            .active
            .as_ref()
            .filter(|active| active.closing.is_none())
        {
            self.registry
                .events(active.epoch, std::mem::take(&mut self.pending_events))?;
        }
        Ok(())
    }

    fn poll_owner(&mut self) -> Result<bool, String> {
        let Some(epoch) = self.active.as_ref().map(|active| active.epoch) else {
            return Ok(false);
        };
        let Some(update) = self.registry.take_update(epoch) else {
            return Ok(false);
        };
        if update.back_fallback && !update.closed && !self.menu_suspended {
            self.back_serial = self.back_serial.wrapping_add(1);
        }
        if let Some(error) = update.action_error {
            self.action_message = shinki_emu_manager_ui_slint::describe_error(&error).title;
            self.action_serial = self.action_serial.saturating_add(1);
        }
        let Some(active) = self.active.as_mut() else {
            return Ok(false);
        };
        active.failure = update.failure;
        let mut start_error = None;
        if update.opened && !active.opened {
            active.opened = true;
            match self
                .library
                .start_play_session(&active.game_id, unix_time_ms()?)
            {
                Ok(id) => self.active_play_session = Some(id),
                Err(error) => start_error = Some(error.to_string()),
            }
            if let (None, Some(surface)) = (&start_error, update.surface) {
                let game_id = active.game_id.clone();
                if let Err(error) = self.record_last_surface(&game_id, surface) {
                    self.diagnostic = error;
                    self.diagnostic_severity = "warning";
                }
            }
        }
        if !update.closed {
            if let Some(error) = start_error {
                self.close_active(PlaySessionEndReason::Crash)?;
                return Err(error);
            }
            return Ok(true);
        }
        self.menu_suspended = false;
        let active = self.active.take().expect("active view checked above");
        #[cfg(any(
            windows,
            target_os = "macos",
            all(target_os = "linux", not(target_env = "ohos"))
        ))]
        if update.error.as_deref() == Some(OPTICAL_MEDIA_UNAVAILABLE)
            && let Ok(game) = self.game(&active.game_id)
            && let Some(binding) = self.optical_games.get(&game.location)
        {
            self.opened_optical.remove(&binding.volume.root);
        }
        self.pending_events.clear();
        self.clear_input_state();
        let clear_error = self.mailbox.clear(active.epoch).err();
        // An explicit close (leave/shutdown) wins over a concurrent finish.
        // A game that ended itself stays "finished" even if cleanup failed;
        // the cleanup error is still reported below.
        let reason = match (active.closing, &update.error) {
            (Some(reason), _) => reason,
            (None, None) => PlaySessionEndReason::Finished,
            (None, Some(_)) if update.finished => PlaySessionEndReason::Finished,
            (None, Some(_)) => PlaySessionEndReason::Crash,
        };
        if reason == PlaySessionEndReason::Finished {
            tracing::info!(event = "shinki.emu.manager.session_finished");
            self.show_snackbar(tr!("游戏已结束"), None);
        }
        let play_error = self.finish_play_session(reason).err();
        let errors: Vec<_> = [start_error, update.error, clear_error, play_error]
            .into_iter()
            .flatten()
            .collect();
        if errors.is_empty() {
            Ok(true)
        } else {
            Err(errors.join("; "))
        }
    }

    pub(super) fn finish_play_session(
        &mut self,
        reason: PlaySessionEndReason,
    ) -> Result<(), String> {
        if let Some(id) = self.active_play_session.take() {
            self.library
                .end_play_session(&id, unix_time_ms()?, reason)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    pub(super) fn poll_platform(&mut self) -> Result<Option<ManagerViewModel>, String> {
        let background_changed = self.poll_background();
        let config_path_changed = self.poll_config_path();
        let patch_changed = self.poll_file_patch()?;
        let owner_changed = self.poll_owner()?;
        let scan_started = self.pump_library_scan();
        let connection_changed = self.poll_connection_test();
        let metadata_changed = self.poll_metadata()?;
        let store_changed = self.poll_store()?;
        let self_update_changed = self.poll_self_update();
        let cores_changed = self.poll_core_downloads();
        let sources_changed = self.poll_core_sources();
        if background_changed
            || config_path_changed
            || patch_changed
            || owner_changed
            || metadata_changed
            || scan_started
            || connection_changed
            || store_changed
            || self_update_changed
            || cores_changed
            || sources_changed
        {
            Ok(Some(self.model()?))
        } else {
            Ok(None)
        }
    }

    pub(super) fn set_host_wake(&mut self, wake: HostWake) {
        self.mailbox.set_wake(wake.clone());
        self.registry.set_wake(wake.clone());
        self.store.set_wake(wake.clone());
        self.host_wake = Some(wake.clone());
        self.metadata.set_wake(wake);
        if !self.cores_started()
            && self.refresh_cores().is_err()
            && let Some(wake) = &self.host_wake
        {
            wake();
        }
        self.start_self_update_once();
        self.submit_core_sources_sync();
    }

    pub(super) fn runtime_deadline(&self) -> Option<Instant> {
        // Frame delivery and owner updates wake the host directly via HostWake.
        // Keep only a low-frequency housekeeping cadence while active (and flush
        // queued input immediately when present).
        self.active.as_ref()?;
        if !self.pending_events.is_empty() {
            return Some(Instant::now());
        }
        let backgrounded = self
            .window_state
            .is_some_and(|state| state.suspended || !state.visible);
        let interval = if backgrounded {
            Duration::from_millis(500)
        } else {
            Duration::from_millis(50)
        };
        Some(Instant::now() + interval)
    }

    pub(super) fn advance_runtime(&mut self) -> Result<Option<ManagerViewModel>, String> {
        self.flush_owner_events()?;
        let owner_changed = self.poll_owner()?;
        let scan_started = self.pump_library_scan();
        if owner_changed || scan_started {
            Ok(Some(self.model()?))
        } else {
            Ok(None)
        }
    }
}
