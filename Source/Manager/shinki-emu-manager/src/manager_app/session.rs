use super::*;
use shinki_emu_manager::window_service::WindowBridge;
use shinki_emu_manager_core::model::FramePoll;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct NativeFailure {
    pub(super) message: String,
    pub(super) can_retry: bool,
}
pub(super) struct SessionServices {
    pub(super) text: Option<TextReplacementBridge>,
    pub(super) modal: Option<ModalBridge>,
    pub(super) window: Option<WindowBridge>,
    pub(super) cancellation: shinki_emu_manager_core::NativeCancellation,
}
pub(super) struct ActiveFamilySession {
    session_epoch: u64,
    plugin_id: String,
    session: Option<NativeSession>,
    text: Option<TextReplacementBridge>,
    modal: Option<ModalBridge>,
    window: Option<WindowBridge>,
    mailbox: FrameMailbox,
    pub(super) status: FamilyStatus,
    next_poll: Instant,
    render_support: Option<shinki_emu_probe::family::RenderSupport>,
    last_requested_extent: Option<(u32, u32)>,
    idle_polls: u8,
    suspended: bool,
    observed_gpu_frame: Option<shinki_emu_manager_core::model::FrameIdentity>,
    pub(super) failure: Option<NativeFailure>,
    pub(super) surface: shinki_emu_manager_core::SurfaceRecord,
}
impl ActiveFamilySession {
    pub(super) fn open(
        game_config: (
            &GameRecord,
            Vec<shinki_emu_manager_core::model::ConfigEntry>,
            u64,
        ),
        candidate: &FamilyPluginDescriptor,
        registry: &mut FamilyProviderRegistry,
        mailbox: FrameMailbox,
        initial_window: WindowState,
        render_extent: Option<(u32, u32)>,
        adaptive_extent: bool,
        services: SessionServices,
    ) -> Result<Self, String> {
        let (game, configuration, epoch) = game_config;
        if game.family_id.as_deref() != Some(candidate.family_id.as_str())
        {
            return Err("SHINKI_EMU_FAMILY_BINDING_MISMATCH".into());
        }
        mailbox.activate(epoch).map_err(|e| e.to_string())?;
        let mut host = shinki_emu_core_host::no_host_services(&services.cancellation);
        if let Some(text) = &services.text {
            host.text = text.sink();
        }
        if let Some(window) = &services.window {
            host.window = window.sink();
        }
        let opened = (|| {
            #[cfg(target_os = "android")]
            let (tree, local) = {
                use shinki_emu_manager::platform::android_tree::{
                    SafSource, document, is_library_uri, local_path, open_file,
                };
                if !is_library_uri(&game.location) {
                    (None, PathBuf::from(&game.location))
                } else if registry
                    .supports_file_tree(&candidate.plugin_id)
                    .map_err(|e| e.to_string())?
                {
                    let doc = document(&game.location)
                        .map_err(|e| format!("SHINKI_EMU_SAF_DOCUMENT: {e}"))?;
                    let data = platform_data_dir()?
                        .join("media-saves")
                        .join(sha256_id(&candidate.plugin_id))
                        .join(sha256_id(&game.game_id));
                    let grant = if doc.directory {
                        shinki_emu_core_host::NativeFileTree::directory(doc.uri, SafSource, &data)
                    } else {
                        let (file, _) =
                            open_file(&doc.uri).map_err(|e| format!("SHINKI_EMU_SAF_READ: {e}"))?;
                        shinki_emu_core_host::NativeFileTree::single(doc.name, file, &data)
                    }
                    .map_err(|e| format!("SHINKI_EMU_SAF_SEEK: {e}"))?;
                    (Some(grant), PathBuf::new())
                } else {
                    // Legacy path-only providers may use a real, currently accessible path.
                    let path =
                        local_path(&game.location)?.ok_or("SHINKI_EMU_FILE_TREE_UNSUPPORTED")?;
                    (None, path)
                }
            };
            #[cfg(not(target_os = "android"))]
            let (tree, local) = (
                None::<Box<shinki_emu_core_host::NativeFileTree>>,
                PathBuf::from(&game.location),
            );
            let game_path = match &tree {
                Some(grant) => grant.name().to_owned(),
                None => fs::canonicalize(local)
                    .map_err(|_| "SHINKI_EMU_GAME_DIRECTORY_INVALID")?
                    .to_str()
                    .ok_or("SHINKI_EMU_GAME_PATH_UTF8")?
                    .to_owned(),
            };
            registry
                .open_selected_source(
                    candidate,
                    NativeOpenRequest {
                        null_audio: false,
                        game_path,
                        configuration,
                        session_epoch: epoch,
                        initial_window,
                        host,
                        text_async: services
                            .text
                            .as_ref()
                            .map(TextReplacementBridge::async_sink),
                        caption: Some(mailbox.caption_service()),
                        view: Some(mailbox.view_service()),
                        gpu_scene: mailbox.gpu_service(),
                        cancellation: services.cancellation,
                        render_extent,
                    },
                    tree,
                )
                .map_err(|error| error.to_string())
        })();
        let session = match opened {
            Ok(session) => session,
            Err(error) => {
                if let Some(text) = &services.text {
                    let _ = text.close();
                }
                if let Some(window) = &services.window {
                    window.close();
                }
                if let Some(modal) = &services.modal {
                    modal.cancel_pending();
                }
                let _ = mailbox.clear(epoch);
                return Err(error);
            }
        };
        if let Some(text)=&services.text {
            text.bind_callbacks(session.callback_queue());
        }
        let surface = session.surface();
        let mut active = Self {
            surface,
            session_epoch: epoch,
            plugin_id: candidate.plugin_id.clone(),
            session: Some(session),
            text: services.text,
            modal: services.modal,
            window: services.window,
            mailbox,
            status: FamilyStatus::Running,
            next_poll: Instant::now(),
            render_support: candidate
                .render
                .clone()
                .filter(|_| adaptive_extent),
            last_requested_extent: render_extent,
            idle_polls: 0,
            suspended: initial_window.suspended,
            observed_gpu_frame: None,
            failure: None,
        };
        if let Err(error) = active.mailbox.commit_gpu_open(epoch).and_then(|()| active.poll()) {
            let cleanup = active.close();
            return Err(cleanup
                .err()
                .map_or(error.clone(), |e| format!("{error}; {e}")));
        }
        Ok(active)
    }
    pub(super) fn epoch(&self) -> u64 {
        self.session_epoch
    }
    pub(super) fn wake_deadline(&self) -> Instant {
        self.next_poll
    }
    pub(super) fn presentation(&mut self, update: owner::PresentationUpdate) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        if let Some((received, mut hint)) = update.pacing {
            let elapsed = u64::try_from(received.elapsed().as_nanos()).unwrap_or(u64::MAX);
            hint.next_refresh_in_ns = hint.next_refresh_in_ns.saturating_sub(elapsed);
            if let Err(error) = session.update_frame_pacing(hint) {
                tracing::debug!(%error, "Core frame pacing hint was rejected");
            }
        }
        if let Some(viewport) = update.viewport
            && let Ok(Some(extent)) = render_extent::resolve_render_extent(
                self.render_support.as_ref(),
                &shinki_emu_manager_core::RenderPreference::Adaptive,
                viewport,
                Some((self.surface.logical_width, self.surface.logical_height)),
            )
            && self.last_requested_extent != Some(extent)
        {
            match session.request_render_extent(extent.0, extent.1) {
                Ok(()) => self.last_requested_extent = Some(extent),
                Err(error) => tracing::debug!(%error, "Core render extent request was rejected"),
            }
        }
    }

    pub(super) fn take_back_fallback(&mut self) -> bool {
        self.session
            .as_mut()
            .is_some_and(NativeSession::take_back_fallback)
    }
    pub(super) fn input(&mut self, events: &[FamilyEvent]) -> Result<(), String> {
        // Keep the native failure visible while the UI is still sending input.
        let events = if self.failure.is_some() {
            let Some(retry) = events.iter().find(|event| matches!(
                event,
                FamilyEvent::Control { command } if *command == shinki_emu_abi::CONTROL_RETRY
            )) else {
                return Ok(());
            };
            std::slice::from_ref(retry)
        } else {
            events
        };
        for event in events {
            match event {
                FamilyEvent::Control { command } if *command == shinki_emu_abi::CONTROL_RETRY => {
                    self.failure = None;
                }
                FamilyEvent::WindowSuspended { suspended } => {
                    self.suspended = *suspended;
                }
                _ => {}
            }
        }
        self.idle_polls = 0;
        self.next_poll = Instant::now();
        let displayed = self.mailbox.displayed_identity()?;
        let session = self.session.as_mut().ok_or("SHINKI_EMU_CORE_CLOSED")?;
        let result = session.input(events, displayed);
        self.unless_finished("input", result)
    }
    pub(super) fn control(&mut self, control: u32) -> Result<(), String> {
        self.idle_polls = 0;
        self.next_poll = Instant::now();
        let session = self.session.as_mut().ok_or("SHINKI_EMU_CORE_CLOSED")?;
        let result = session.control(control);
        self.unless_finished("control", result)
    }
    /// A core may finish between the host's last poll and a queued input or
    /// control; it then rejects the call. The rejected batch belongs to a game
    /// that has already ended, so it is dropped and the session closes as
    /// finished instead of failing.
    fn unless_finished(
        &mut self,
        operation: &'static str,
        result: shinki_emu_manager_core::model::FamilyResult<()>,
    ) -> Result<(), String> {
        let Err(error) = result else {
            return Ok(());
        };
        let session = self.session.as_mut().ok_or("SHINKI_EMU_CORE_CLOSED")?;
        if !session.poisoned()
            && session
                .state()
                .is_ok_and(|state| state.state == shinki_emu_abi::SESSION_FINISHED)
        {
            tracing::info!(event = "shinki.emu.native.finished_input_dropped", operation, diagnostic_code = %error.code());
            self.status = FamilyStatus::Finished;
            return Ok(());
        }
        Err(error.to_string())
    }
    pub(super) fn poisoned(&self) -> bool {
        self.session.as_ref().is_some_and(NativeSession::poisoned)
    }
    /// Host cadence only controls observation; native producer owns all game time.
    pub(super) fn poll(&mut self) -> Result<bool, String> {
        if let Some(text)=self.text.as_ref()
            && let Some((context,sequence,source))=self.mailbox.pending_caption(){
            text.caption(self.mailbox.clone(),context,sequence,source,None);
        }
        if let Some(text)=self.text.as_ref(){
            for (epoch,history,line) in self.mailbox.pending_lines(){
                text.caption(self.mailbox.clone(),epoch,0,line.text.clone(),Some((history,line)));
            }
        }
        let session = self.session.as_mut().ok_or("SHINKI_EMU_CORE_CLOSED")?;
        let state = session.state().map_err(|e| e.to_string())?;
        let failure_changed = if state.state == shinki_emu_abi::SESSION_FAILED {
            let can_retry = state.flags & shinki_emu_abi::SESSION_CAN_RETRY != 0;
            let code = String::from_utf8_lossy(&state.error.code[..state.error.code_len as usize]);
            let message =
                String::from_utf8_lossy(&state.error.message[..state.error.message_len as usize]);
            let changed = self.failure.as_ref().is_none_or(|failure| {
                failure.can_retry != can_retry
                    || failure
                        .message
                        .strip_prefix(code.as_ref())
                        .and_then(|suffix| suffix.strip_prefix(": "))
                        != Some(message.as_ref())
            });
            if changed {
                tracing::error!(event = "shinki.emu.native.session_failed", operation = "state", diagnostic_code = %code, message = %message, can_retry);
                self.failure = Some(NativeFailure {
                    message: format!("{code}: {message}"),
                    can_retry,
                });
            }
            self.next_poll = Instant::now() + Duration::from_millis(250);
            return Ok(changed);
        } else {
            self.failure.take().is_some()
        };
        self.status = match state.state {
            shinki_emu_abi::SESSION_RUNNING => FamilyStatus::Running,
            shinki_emu_abi::SESSION_PAUSED | shinki_emu_abi::SESSION_WAITING => {
                FamilyStatus::Waiting
            }
            shinki_emu_abi::SESSION_FINISHED => FamilyStatus::Finished,
            _ => return Err("SHINKI_EMU_CORE_STATE".into()),
        };
        if let Some(identity) = self.mailbox.scene_identity()? {
            let ready = self.observed_gpu_frame.replace(identity) != Some(identity);
            self.schedule_next_poll(ready, true);
            return Ok(ready || failure_changed);
        }
        let after = self.mailbox.identity()?;
        let polled = session.acquire_frame(after).map_err(|e| e.to_string())?;
        let ready = matches!(&polled, FramePoll::Ready(_));
        if let FramePoll::Ready(frame) = polled {
            let identity = frame.identity;
            let info = frame.info;
            self.mailbox.publish(frame).map_err(|e| e.to_string())?;
            if after.is_none() {
                tracing::info!(
                    event = "shinki.emu.native.first_cpu_frame",
                    plugin_id = %self.plugin_id,
                    session_epoch = identity.session_epoch,
                    output_epoch = identity.output_epoch,
                    generation = identity.generation,
                    width = info.width,
                    height = info.height,
                    logical_width = info.logical_width,
                    logical_height = info.logical_height,
                );
            }
        }
        self.schedule_next_poll(ready, false);
        Ok(ready || failure_changed)
    }

    /// Adaptive observation cadence: stays responsive during active animation or
    /// input, and backs off on static VN frames, waiting states, or backgrounding.
    fn schedule_next_poll(&mut self, frame_ready: bool, gpu_scene_pushed: bool) {
        if frame_ready {
            self.idle_polls = 0;
        } else {
            self.idle_polls = self.idle_polls.saturating_add(1);
        }
        let delay = if self.suspended {
            Duration::from_millis(500)
        } else if gpu_scene_pushed {
            // GPU/scene frames wake the host directly from FrameMailbox; owner
            // polling only observes session state transitions.
            match (self.status, self.idle_polls) {
                (FamilyStatus::Waiting, _) => Duration::from_millis(100),
                (_, 0..=4) => Duration::from_millis(16),
                (_, 5..=16) => Duration::from_millis(33),
                _ => Duration::from_millis(66),
            }
        } else if self.status == FamilyStatus::Waiting {
            match self.idle_polls {
                0..=2 => Duration::from_millis(16),
                3..=8 => Duration::from_millis(50),
                _ => Duration::from_millis(100),
            }
        } else {
            match self.idle_polls {
                0..=8 => Duration::from_millis(4),
                9..=20 => Duration::from_millis(16),
                21..=40 => Duration::from_millis(33),
                _ => Duration::from_millis(66),
            }
        };
        self.next_poll = Instant::now() + delay;
    }
    pub(super) fn close(&mut self) -> Result<(), String> {
        // Native cancellation is independent of ordinary controls and wakes all
        // synchronous services before worker joins. CPU leases outlive close.
        if let Some(session) = &self.session {
            session.cancel();
        }
        let text_result = self
            .text
            .as_ref()
            .map_or(Ok(()), |text| text.close().map_err(|e| e.to_string()));
        if let Some(window) = &self.window {
            window.close();
        }
        if let Some(modal) = &self.modal {
            modal.cancel_pending();
        }
        let frame_result = self.mailbox.clear(self.session_epoch);
        let core_result = self.session.take().map_or(Ok(()), |mut session| {
            session.close().map_err(|e| e.to_string())
        });
        self.text.take();
        self.window.take();
        self.modal.take();
        let errors: Vec<_> = [text_result, frame_result, core_result]
            .into_iter()
            .filter_map(Result::err)
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors.join("; "))
        }
    }
}
impl Drop for ActiveFamilySession {
    fn drop(&mut self) {
        if let Err(error) = self.close() {
            tracing::error!(event = "shinki.emu.session.cleanup_failed", error);
        }
    }
}
