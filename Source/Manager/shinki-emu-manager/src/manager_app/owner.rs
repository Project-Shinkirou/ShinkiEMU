use super::*;
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use parking_lot::Mutex;
use shinki_emu_probe::family::SessionMenuEntry;
use shinki_emu_manager_core::model::{
    ConfigEntry, ConfigField, FamilyPointerRequest, FamilyWindowIcon,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::thread::JoinHandle;

const COMMAND_CAPACITY: usize = 8;

pub(super) struct PatchTransformRequest {
    pub plugin_id: Arc<str>,
    pub operation: String,
    pub input: Vec<u8>,
    pub parameters: std::borrow::Cow<'static, [u8]>,
    pub cancelled: Arc<AtomicBool>,
    pub reply: Sender<Result<Vec<u8>, shinki_emu_patch::PatchError>>,
}

pub(super) struct PatchDispatch(Sender<Command>);

impl PatchDispatch {
    pub(super) fn transform(
        &self,
        plugin_id: &Arc<str>,
        operation: &str,
        input: &[u8],
        parameters: std::borrow::Cow<'static, [u8]>,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<Vec<u8>, shinki_emu_patch::PatchError> {
        use shinki_emu_patch::{PatchError, PatchErrorKind};

        let check_cancelled = || {
            if cancelled.load(Ordering::Acquire) {
                Err(PatchError::new(
                    PatchErrorKind::Cancelled,
                    "conversion cancelled",
                ))
            } else {
                Ok(())
            }
        };
        check_cancelled()?;
        // The queued call may outlive the Lua borrow when cancellation wins.
        let mut owned_input = Vec::new();
        owned_input
            .try_reserve_exact(input.len())
            .map_err(|error| {
                PatchError::with_source(
                    PatchErrorKind::Memory,
                    "cannot dispatch transform input",
                    error,
                )
            })?;
        owned_input.extend_from_slice(input);
        check_cancelled()?;
        let (reply, result) = bounded(1);
        let request = PatchTransformRequest {
            plugin_id: plugin_id.clone(),
            operation: operation.to_owned(),
            input: owned_input,
            parameters,
            cancelled: cancelled.clone(),
            reply,
        };
        self.0
            .try_send(Command::PatchTransform(request))
            .map_err(|error| {
                let message = if error.is_full() {
                    "native core owner queue is full"
                } else {
                    "native core owner disconnected"
                };
                PatchError::new(PatchErrorKind::TransformFailed, message)
            })?;
        loop {
            check_cancelled()?;
            match result.recv_timeout(Duration::from_millis(25)) {
                Ok(result) => return result,
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                    return Err(PatchError::new(
                        PatchErrorKind::TransformFailed,
                        "native core owner disconnected during transform",
                    ));
                }
            }
        }
    }
}

#[derive(Clone)]
pub(super) struct CoreMetadata {
    pub(super) descriptor: FamilyPluginDescriptor,
    pub(super) configuration: Vec<ConfigField>,
    pub(super) input: shinki_emu_input::Profile,
    pub(super) menu: Vec<SessionMenuEntry>,
    pub(super) config_paths: BTreeMap<String, shinki_emu_core_host::ConfigPathOptions>,
    pub(super) extensions: Vec<shinki_emu_probe::family::FamilyExtension>,
}

pub(super) type Metadata = BTreeMap<String, CoreMetadata>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PrepareProgress {
    Scan { directories: usize, games: usize },
}

pub(super) enum BackgroundEvent {
    Ready(Result<(recognition::RuntimeInventory, BTreeMap<String, String>), String>),
    Activated {
        plugin_id: String,
        result: Result<CoreMetadata, String>,
    },
    Progress(PrepareProgress),
    Scanned(
        super::probe_worker::ScanKind,
        Result<super::probe_worker::ScanReport, String>,
    ),
    Exited(String),
}

pub(super) enum Command {
    Scan(super::probe_worker::ScanRequest),
    Activate(String),
    PatchTransform(PatchTransformRequest),
    ValidateConfigPath {
        plugin_id: String,
        field_id: String,
        path: PathBuf,
        game: Option<PathBuf>,
        game_relative: bool,
        reply: tokio::sync::oneshot::Sender<Result<String, String>>,
    },
    Open(Box<OpenSession>),
    Presentation,
    Events,
    Action {
        epoch: u64,
        control: u32,
    },
    Close {
        epoch: u64,
        events: Vec<FamilyEvent>,
    },
    Shutdown,
}

impl Command {
    fn kind(&self) -> &'static str {
        match self {
            Self::Scan(_) => "scan",
            Self::Activate(_) => "activate",
            Self::PatchTransform(_) => "patch",
            Self::ValidateConfigPath { .. } => "config_path",
            Self::Open(_) => "open",
            Self::Presentation => "presentation",
            Self::Events => "events",
            Self::Action { .. } => "action",
            Self::Close { .. } => "close",
            Self::Shutdown => "shutdown",
        }
    }
}

/// Input waiting for the owner thread. The queue slot, not the command channel,
/// carries the events, so a busy owner never loses input to a full channel.
#[derive(Default)]
pub(super) struct EventSlot {
    pub(super) epoch: u64,
    pub(super) events: Vec<FamilyEvent>,
}

pub(super) struct OpenSession {
    pub(super) epoch: u64,
    pub(super) game: GameRecord,
    #[cfg(any(
        windows,
        target_os = "macos",
        all(target_os = "linux", not(target_env = "ohos"))
    ))]
    pub(super) optical: Option<OpticalVolume>,
    pub(super) candidate: Candidate,
    pub(super) configuration: Vec<ConfigEntry>,
    pub(super) window: WindowState,
    pub(super) render_extent: Option<(u32, u32)>,
    pub(super) adaptive_extent: bool,
    pub(super) text: Option<TextReplacementBridge>,
    pub(super) wake: HostWake,
    pub(super) modal: Option<ModalBridge>,
    pub(super) window_service: Option<shinki_emu_manager::window_service::WindowBridge>,
    pub(super) cancellation: shinki_emu_manager_core::NativeCancellation,
}

pub(super) struct PresentationUpdate {
    pub(super) epoch: u64,
    pub(super) pacing: Option<(Instant, shinki_emu_abi::FramePacingHint)>,
    pub(super) viewport: Option<(u32, u32)>,
}

/// UI metadata only. Native sessions, providers and GPU owners never leave the worker.
pub(super) struct ActiveSessionView {
    pub(super) epoch: u64,
    pub(super) game_id: String,
    pub(super) frame_pacing: bool,
    pub(super) input: shinki_emu_input::Profile,
    pub(super) direct_pad: bool,
    pub(super) adaptive_extent: bool,
    pub(super) last_viewport: Option<(u32, u32)>,
    pub(super) opened: bool,
    pub(super) closing: Option<PlaySessionEndReason>,
    pub(super) fullscreen: bool,
    pub(super) title: Option<String>,
    pub(super) pending_icon: Option<FamilyWindowIcon>,
    pub(super) pending_pointer: Option<FamilyPointerRequest>,
    pub(super) failure: Option<super::session::NativeFailure>,
}

impl ActiveSessionView {
    pub(super) fn opening(epoch: u64, game_id: String) -> Self {
        Self {
            epoch,
            game_id,
            frame_pacing: false,
            input: Default::default(),
            direct_pad: false,
            adaptive_extent: false,
            last_viewport: None,
            opened: false,
            closing: None,
            fullscreen: false,
            title: None,
            pending_icon: None,
            pending_pointer: None,
            failure: None,
        }
    }
}

#[derive(Default)]
pub(super) struct Update {
    pub(super) epoch: u64,
    pub(super) dirty: bool,
    pub(super) opened: bool,
    pub(super) surface: Option<shinki_emu_manager_core::SurfaceRecord>,
    pub(super) closed: bool,
    /// The core reported SESSION_FINISHED before the owner closed it.
    pub(super) finished: bool,
    pub(super) error: Option<String>,
    pub(super) failure: Option<super::session::NativeFailure>,
    pub(super) back_fallback: bool,
    pub(super) action_error: Option<String>,
}

pub(super) struct FamilyOwner {
    commands: Sender<Command>,
    presentation: Arc<Mutex<Option<PresentationUpdate>>>,
    events: Arc<Mutex<EventSlot>>,
    updates: Arc<Mutex<Update>>,
    worker: Option<JoinHandle<Result<(), String>>>,
    background: Receiver<BackgroundEvent>,
    deferred: Option<(PathBuf, FrameMailbox, Commands, Sender<BackgroundEvent>)>,
    wake: Arc<Mutex<Option<HostWake>>>,
    cancelled: Arc<AtomicBool>,
    ready: bool,
    exit_reported: bool,
    metadata: Metadata,
    modal: Mutex<Option<ModalBridge>>,
    installed: recognition::RuntimeInventory,
    window_service: Mutex<Option<shinki_emu_manager::window_service::WindowBridge>>,
    text: Mutex<Option<TextReplacementBridge>>,
    cancellation: Mutex<Option<shinki_emu_manager_core::NativeCancellation>>,
}

impl FamilyOwner {
    /// Read package manifests; native code remains on the deferred owner thread.
    pub(super) fn new(data_dir: PathBuf, mailbox: FrameMailbox) -> Self {
        let (commands, receiver) = bounded(COMMAND_CAPACITY);
        let (results, background) = unbounded();
        let installed = recognition::directories(&data_dir)
            .and_then(|directories| recognition::installed(&directories))
            .unwrap_or_else(|error| {
                tracing::warn!(%error, "initial core inventory unavailable");
                recognition::RuntimeInventory::default()
            });
        Self {
            commands,
            presentation: Arc::new(Mutex::new(None)),
            events: Arc::new(Mutex::new(EventSlot::default())),
            updates: Arc::new(Mutex::new(Update::default())),
            worker: None,
            background,
            deferred: Some((data_dir, mailbox, receiver, results)),
            wake: Arc::new(Mutex::new(None)),
            cancelled: Arc::new(AtomicBool::new(false)),
            ready: false,
            exit_reported: false,
            metadata: BTreeMap::new(),
            installed,
            modal: Mutex::new(None),
            window_service: Mutex::new(None),
            text: Mutex::new(None),
            cancellation: Mutex::new(None),
        }
    }

    pub(super) fn start(&mut self) -> Result<(), String> {
        let Some((data_dir, mailbox, receiver, results)) = self.deferred.take() else {
            return Err("SHINKI_EMU_OWNER_ALREADY_STARTED".into());
        };
        let shared = self.updates.clone();
        let presentation = self.presentation.clone();
        let events = self.events.clone();
        let wake = self.wake.clone();
        let cancelled = self.cancelled.clone();
        self.worker = Some(
            std::thread::Builder::new()
                .name("shinki-family-owner".into())
                .stack_size(super::super::FAMILY_OWNER_STACK_BYTES)
                .spawn(move || {
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        super::owner_worker::run(
                            data_dir,
                            mailbox,
                            receiver,
                            shared.clone(),
                            presentation,
                            events,
                            results.clone(),
                            wake.clone(),
                            cancelled,
                        )
                    }))
                    .unwrap_or_else(|_| Err("SHINKI_EMU_OWNER_PANICKED".into()));
                    let diagnostic = result
                        .as_ref()
                        .err()
                        .cloned()
                        .unwrap_or_else(|| "SHINKI_EMU_OWNER_EXITED".into());
                    if let Err(error) = &result {
                        let mut update = shared.lock();
                        if update.epoch != 0 && !update.closed {
                            update.closed = true;
                            update.error = Some(error.clone());
                            update.dirty = true;
                        }
                    }
                    let _ = results.send(BackgroundEvent::Exited(diagnostic));
                    let callback = wake.lock().clone();
                    if let Some(wake) = callback {
                        wake();
                    }
                    result
                })
                .map_err(|error| format!("SHINKI_EMU_OWNER_START: {error}"))?,
        );
        Ok(())
    }

    pub(super) fn take_background(&mut self) -> Option<BackgroundEvent> {
        if let Ok(event) = self.background.try_recv() {
            if let BackgroundEvent::Ready(result) = &event {
                self.ready = result.is_ok();
                if let Ok((installed, _)) = result {
                    self.installed.clone_from(installed);
                }
            }
            if let BackgroundEvent::Activated {
                plugin_id,
                result: Ok(metadata),
            } = &event
            {
                self.metadata.insert(plugin_id.clone(), metadata.clone());
            }
            if matches!(&event, BackgroundEvent::Exited(_)) {
                self.ready = false;
                self.exit_reported = true;
            }
            return Some(event);
        }
        if !self.exit_reported && self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
            self.exit_reported = true;
            self.ready = false;
            return Some(BackgroundEvent::Exited("SHINKI_EMU_OWNER_EXITED".into()));
        }
        None
    }

    pub(super) fn is_ready(&self) -> bool {
        self.ready
    }

    pub(super) fn scan(&self, request: super::probe_worker::ScanRequest) -> Result<(), String> {
        self.ensure_idle()?;
        self.send(Command::Scan(request))
    }

    fn ensure_idle(&self) -> Result<(), String> {
        if !self.ready {
            return Err("SHINKI_EMU_FAMILY_INITIALIZING".into());
        }
        let update = self.updates.lock();
        if update.epoch != 0 && !update.closed {
            return Err("SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE".into());
        }
        Ok(())
    }

    pub(super) fn descriptor(&self, id: &str) -> Option<&FamilyPluginDescriptor> {
        self.metadata.get(id).map(|meta| &meta.descriptor)
    }

    pub(super) fn extensions(&self, id: &str) -> &[shinki_emu_probe::family::FamilyExtension] {
        self.metadata
            .get(id)
            .map(|meta| meta.extensions.as_slice())
            .unwrap_or(&[])
    }

    pub(super) fn core_metadata(&self) -> impl Iterator<Item = &CoreMetadata> {
        self.metadata.values()
    }
    #[cfg(test)]
    pub(super) fn set_test_inventory(&mut self, installed: recognition::RuntimeInventory) {
        self.installed = installed;
    }

    #[cfg(test)]
    pub(super) fn set_test_metadata(&mut self, metadata: CoreMetadata) {
        self.metadata
            .insert(metadata.descriptor.plugin_id.clone(), metadata);
    }

    #[cfg(test)]
    pub(super) fn test_commands(&mut self) -> Commands {
        self.ready = true;
        self.deferred.as_ref().unwrap().2.clone()
    }

    pub(super) fn installed(&self) -> &recognition::RuntimeInventory {
        &self.installed
    }

    pub(super) fn activate(&self, plugin_id: &str) -> Result<(), String> {
        self.ensure_idle()?;
        self.send(Command::Activate(plugin_id.into()))
    }

    pub(super) fn patch_dispatch(&self) -> Result<PatchDispatch, String> {
        self.ensure_idle()?;
        Ok(PatchDispatch(self.commands.clone()))
    }

    pub(super) fn configuration(&self, id: &str) -> Result<Vec<ConfigField>, String> {
        self.metadata
            .get(id)
            .map(|meta| meta.configuration.clone())
            .ok_or_else(|| "SHINKI_EMU_FAMILY_PROVIDER_MISSING".into())
    }

    pub(super) fn config_path_options(
        &self,
        plugin_id: &str,
        field_id: &str,
    ) -> Option<&shinki_emu_core_host::ConfigPathOptions> {
        self.metadata.get(plugin_id)?.config_paths.get(field_id)
    }

    pub(super) fn validate_config_path(
        &self,
        plugin_id: &str,
        field_id: &str,
        path: &Path,
        game: Option<&Path>,
        game_relative: bool,
    ) -> Result<tokio::sync::oneshot::Receiver<Result<String, String>>, String> {
        self.ensure_idle()?;
        let (reply, result) = tokio::sync::oneshot::channel();
        self.send(Command::ValidateConfigPath {
            plugin_id: plugin_id.into(),
            field_id: field_id.into(),
            path: path.into(),
            game: game.map(Path::to_path_buf),
            game_relative,
            reply,
        })?;
        Ok(result)
    }

    pub(super) fn open(&self, mut request: OpenSession) -> Result<(), String> {
        self.ensure_idle()?;
        *self.wake.lock() = Some(request.wake.clone());
        let epoch = request.epoch;
        let mut shared = self.updates.lock();
        if shared.epoch != 0 && !shared.closed {
            return Err("SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE".into());
        }
        let modal =
            ModalBridge::new(epoch, request.wake.clone()).map_err(|error| error.to_string())?;
        request.modal = Some(modal.clone());
        *self.modal.lock() = Some(modal.clone());
        let window_service = shinki_emu_manager::window_service::WindowBridge::new(
            epoch,
            modal.clone(),
            request.wake.clone(),
        );
        request.window_service = Some(window_service.clone());
        *self.window_service.lock() = Some(window_service);
        *self.text.lock() = request.text.clone();
        *self.cancellation.lock() = Some(request.cancellation.clone());
        *self.events.lock() = EventSlot::default();
        *self.presentation.lock() = None;
        if let Err(error) = self.send(Command::Open(Box::new(request))) {
            modal.cancel_pending();
            self.modal.lock().take();
            return Err(error);
        }
        *shared = Update {
            epoch,
            ..Update::default()
        };
        Ok(())
    }

    pub(super) fn presentation(&self, mut update: PresentationUpdate) -> Result<(), String> {
        let mut pending = self.presentation.lock();
        if let Some(previous) = pending
            .as_ref()
            .filter(|previous| previous.epoch == update.epoch)
        {
            update.viewport = update.viewport.or(previous.viewport);
            update.pacing = update.pacing.or(previous.pacing);
        }
        // The slot keeps the newest update; losing the wake-up only defers it.
        let signal = pending.is_none();
        *pending = Some(update);
        drop(pending);
        if signal {
            let _ = self.send(Command::Presentation);
        }
        Ok(())
    }

    pub(super) fn events(&self, epoch: u64, events: Vec<FamilyEvent>) -> Result<(), String> {
        if events.len() > shinki_emu_manager_core::model::MAX_INPUT_EVENTS {
            return Err("SHINKI_EMU_INPUT_QUEUE_FULL".into());
        }
        if events.is_empty() {
            return Ok(());
        }
        let mut slot = self.events.lock();
        if slot.epoch != epoch {
            slot.epoch = epoch;
            slot.events.clear();
        }
        // One wake-up per drained batch, not per call: a burst of input must not
        // fill the command channel and starve action or close.
        let signal = slot.events.is_empty();
        let room =
            shinki_emu_manager_core::model::MAX_INPUT_EVENTS.saturating_sub(slot.events.len());
        if events.len() > room {
            tracing::warn!(
                event = "shinki.emu.host.input_dropped",
                diagnostic_code = "SHINKI_EMU_INPUT_QUEUE_FULL",
                dropped = events.len() - room
            );
        }
        slot.events.extend(events.into_iter().take(room));
        drop(slot);
        if signal {
            // The slot owns the payload; this command only wakes the owner thread.
            let _ = self.send(Command::Events);
        }
        Ok(())
    }

    pub(super) fn extension_action(&self,epoch:u64,name:&str)->Result<(),String>{
        let bridge=self.text.lock().clone().ok_or("SHINKI_EMU_ENGINE_ACTION_UNAVAILABLE")?;
        bridge.action(epoch,name)
    }
    pub(super) fn action(&self, epoch: u64, control: u32) -> Result<(), String> {
        self.send(Command::Action { epoch, control })
    }

    pub(super) fn close(&self, epoch: u64, events: Vec<FamilyEvent>) -> Result<(), String> {
        // Queued input still belongs to this session: the click that closed the
        // game is often the last event, so it must reach the core with the close.
        let mut events = events;
        let mut slot = self.events.lock();
        let queued = if slot.epoch == epoch {
            std::mem::take(&mut slot.events)
        } else {
            Vec::new()
        };
        *slot = EventSlot::default();
        drop(slot);
        if !queued.is_empty() {
            let mut merged = queued;
            merged.extend(events);
            if merged.len() > shinki_emu_manager_core::model::MAX_INPUT_EVENTS {
                let excess = merged.len() - shinki_emu_manager_core::model::MAX_INPUT_EVENTS;
                merged.drain(..excess);
            }
            events = merged;
        }
        *self.presentation.lock() = None;
        // A native waiter must see cancellation before its service wakes it.
        if let Some(cancellation) = self.cancellation.lock().as_ref() {
            cancellation.cancel();
        }
        if let Some(window) = self.window_service.lock().as_ref() {
            window.close();
        }
        if let Some(text) = self.text.lock().as_ref() {
            text.cancel();
        }
        let modal = self
            .modal
            .lock()
            .as_ref()
            .filter(|modal| modal.epoch() == epoch)
            .cloned();
        if let Some(modal) = modal {
            modal.cancel_pending();
        }
        self.send_blocking(Command::Close { epoch, events })
    }

    pub(super) fn set_wake(&self, wake: HostWake) {
        *self.wake.lock() = Some(wake);
    }

    pub(super) fn take_update(&self, epoch: u64) -> Option<Update> {
        let mut shared = self.updates.lock();
        if self.worker.as_ref().is_some_and(JoinHandle::is_finished) && !shared.closed {
            shared.closed = true;
            shared.error = Some("SHINKI_EMU_OWNER_EXITED".into());
            shared.dirty = true;
        }
        if !shared.dirty || shared.epoch != epoch {
            return None;
        }
        shared.dirty = false;
        Some(Update {
            epoch,
            dirty: false,
            opened: shared.opened,
            surface: shared.surface,
            closed: shared.closed,
            finished: shared.finished,
            error: shared.error.take(),
            failure: shared.failure.clone(),
            back_fallback: std::mem::take(&mut shared.back_fallback),
            action_error: shared.action_error.take(),
        })
    }

    pub(super) fn take_modal_update(
        &self,
    ) -> Option<shinki_emu_manager::modal_service::ModalUiUpdate> {
        self.modal
            .lock()
            .as_ref()
            .and_then(ModalBridge::take_ui_update)
    }

    pub(super) fn respond_modal(
        &self,
        id: shinki_emu_manager::modal_service::ModalId,
        response: shinki_emu_manager_core::model::ModalResponse,
    ) -> Result<(), String> {
        self.modal
            .lock()
            .as_ref()
            .ok_or_else(|| "SHINKI_EMU_MODAL_STALE_RESPONSE".to_owned())?
            .respond(id, response)
            .map_err(|error| error.to_string())
    }
    pub(super) fn take_window_request(
        &self,
    ) -> Option<shinki_emu_manager::window_service::WindowPresentation> {
        self.window_service
            .lock()
            .as_ref()
            .and_then(|service| service.take())
    }
    pub(super) fn respond_window(
        &self,
        request: &shinki_emu_manager::window_service::WindowPresentation,
        result: Result<shinki_emu_manager::window_service::WindowOutcome, String>,
    ) -> Result<(), String> {
        self.window_service
            .lock()
            .as_ref()
            .ok_or("SHINKI_EMU_WINDOW_CLOSED")?
            .respond(request, result)
    }

    fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .try_send(command)
            .map_err(|error| match error {
                crossbeam_channel::TrySendError::Full(command) => {
                    tracing::warn!(
                        event = "shinki.emu.owner.command_rejected",
                        diagnostic_code = "SHINKI_EMU_OWNER_QUEUE_FULL",
                        command = command.kind()
                    );
                    "SHINKI_EMU_OWNER_QUEUE_FULL".into()
                }
                crossbeam_channel::TrySendError::Disconnected(_) => {
                    "SHINKI_EMU_OWNER_DISCONNECTED".into()
                }
            })
    }

    /// Closing must reach the owner even while a burst of commands is queued.
    fn send_blocking(&self, command: Command) -> Result<(), String> {
        match self
            .commands
            .send_timeout(command, Duration::from_millis(500))
        {
            Ok(()) => Ok(()),
            Err(crossbeam_channel::SendTimeoutError::Timeout(command)) => {
                tracing::warn!(
                    event = "shinki.emu.owner.command_rejected",
                    diagnostic_code = "SHINKI_EMU_OWNER_QUEUE_FULL",
                    command = command.kind()
                );
                Err("SHINKI_EMU_OWNER_QUEUE_FULL".into())
            }
            Err(crossbeam_channel::SendTimeoutError::Disconnected(_)) => {
                Err("SHINKI_EMU_OWNER_DISCONNECTED".into())
            }
        }
    }

    pub(super) fn shutdown(&mut self) -> Result<(), String> {
        if let Some(cancellation) = self.cancellation.lock().as_ref() {
            cancellation.cancel();
        }
        self.cancelled.store(true, Ordering::Release);
        self.deferred.take();
        if let Some(window) = self.window_service.lock().as_ref() {
            window.close();
        }
        if let Some(text) = self.text.lock().as_ref() {
            text.cancel();
        }
        let modal = self.modal.lock().as_ref().cloned();
        if let Some(modal) = modal {
            modal.cancel_pending();
        }
        let Some(worker) = self.worker.take() else {
            return Ok(());
        };
        // Final process teardown: ordered close, then join. Ordinary UI close is asynchronous.
        let _ = self.commands.try_send(Command::Shutdown);
        worker
            .join()
            .map_err(|_| "SHINKI_EMU_OWNER_PANICKED".to_owned())?
    }
}

impl Drop for FamilyOwner {
    fn drop(&mut self) {
        if let Err(error) = self.shutdown() {
            tracing::error!(event = "shinki.emu.owner.shutdown_failed", diagnostic_code = %error);
        }
    }
}

pub(super) fn collect_metadata(
    registry: &FamilyProviderRegistry,
    plugin_id: &str,
) -> Result<CoreMetadata, String> {
    let descriptor = registry
        .descriptor(plugin_id)
        .ok_or("SHINKI_EMU_CORE_MISSING")?;
    Ok(CoreMetadata {
        descriptor: descriptor.clone(),
        configuration: registry
            .configuration(plugin_id)
            .map_err(|error| error.to_string())?,
        input: registry.input_profile(plugin_id),
        menu: registry.session_menu(plugin_id).to_vec(),
        config_paths: registry.config_path_options(plugin_id),
        extensions: registry.extensions(plugin_id).to_vec(),
    })
}

pub(super) type BackgroundSender = Sender<BackgroundEvent>;
pub(super) type Commands = Receiver<Command>;

#[cfg(test)]
#[path = "owner/tests.rs"]
mod tests;

