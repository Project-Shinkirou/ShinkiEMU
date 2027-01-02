//! One session per stdio server. Only the owner thread touches native objects.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::ImageEncoder;
use rmcp::{
    ServerHandler, ServiceExt,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig},
    service::{RequestContext, RoleServer},
    tool, tool_handler, tool_router,
};
use roukaku_headless_protocol::{
    ButtonState, InputMessage, PhysicalInput as Input, PointerButton, USER_INPUT_SEQUENCE_SCHEMA,
};
use shinki_emu_core_host::FamilyProviderRegistry;
use std::{path::Path, sync::mpsc};
use tokio::sync::oneshot;

/// Config snippets for clients launching the installed Manager over stdio.
pub fn client_config(executable: &str) -> (String, String) {
    let command = serde_json::json!(executable);
    let toml = format!("[mcp_servers.shinkiemu]\ncommand = {command}\nargs = [\"mcp\"]");
    let json = serde_json::json!({
        "mcpServers": { "shinkiemu": { "command": command, "args": ["mcp"] } }
    });
    (toml, format!("{json:#}"))
}

pub struct Launch {
    pub services: services::ServiceConfig,
    pub directory: PathBuf,
    pub plugin: String,
    pub configuration: Vec<ConfigEntry>,
}
pub fn standalone(
    core: PathBuf,
) -> impl Fn(&str, &mut FamilyProviderRegistry, &Path) -> Result<Launch> {
    standalone_with_services(core, Default::default())
}
pub fn standalone_with_services(
    core: PathBuf,
    options: services::ServiceOptions,
) -> impl Fn(&str, &mut FamilyProviderRegistry, &Path) -> Result<Launch> {
    move |game, registry, temp| {
        let directory = std::fs::canonicalize(game)?;
        let library = files::library(&core, &temp.join("core"))?;
        let p = LoadedFamilyPlugin::load_for_game(library, &directory).map_err(err)?;
        let plugin = p.manager_descriptor().plugin_id.clone();
        registry.register_provider(p).map_err(err)?;
        Ok(Launch {
            services: options.load()?,
            directory,
            plugin,
            configuration: vec![],
        })
    }
}
pub fn manager(
    resolve: impl Fn(&str, &mut FamilyProviderRegistry) -> std::result::Result<Launch, String>
        + Send
        + 'static,
) -> ExitCode {
    manager_with_diagnostics(resolve, DiagnosticsOptions::default())
}
pub fn manager_with_diagnostics(
    resolve: impl Fn(&str, &mut FamilyProviderRegistry) -> std::result::Result<Launch, String>
        + Send
        + 'static,
    options: DiagnosticsOptions,
) -> ExitCode {
    serve_with_diagnostics(
        move |game, registry, _| resolve(game, registry).map_err(Error::Run),
        options,
    )
}
fn err(e: impl std::fmt::Display) -> Error {
    Error::Run(e.to_string())
}
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
struct Open {
    /// Select nullaudiodevice for clocked silent playback. Omit for normal playback.
    audio_device: Option<String>,
    /// Manager library ID or exact title. For standalone use an absolute game directory.
    game: String,
    /// Opt in to the regular Manager GPU Scene service on an offscreen target.
    #[serde(default)]
    gpu_scene: bool,
    /// Negotiate native GPU resource sharing. Requires gpu_scene.
    #[serde(default)]
    gpu_interop: bool,
    core_fps_limit: Option<u32>,
    /// Internal resolution at open, e.g. 1280x720.
    initial_render_extent: Option<String>,
    /// Requested dynamic resolution, e.g. 960x540.
    core_render_extent: Option<String>,
    #[serde(default)]
    ack_single_button_modals: bool,
    /// Record physical inputs for CLI replay. game_close returns the JSON script.
    #[serde(default)]
    record: bool,
}
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
struct Computer {
    /// Ordered actions on the current game only. Use screenshot to observe without input.
    actions: Vec<Action>,
    /// Optional checkpoint name for the returned frame in a recorded script.
    checkpoint: Option<String>,
    /// Optional exact token from the most recent full screenshot. Strict
    /// mode stops dispatching when the owner's accepted frame changes, even
    /// at identical geometry. Omit for existing physical-input behavior.
    expected_frame: Option<ExpectedFrame>,
}
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Screenshot,
    /// Dispatch an advertised session service. Unavailable while recording.
    Service {
        command: ServiceAction,
    },
    Move {
        x: u32,
        y: u32,
    },
    Click {
        x: u32,
        y: u32,
        button: Option<Mouse>,
    },
    Keypress {
        key: String,
    },
    Scroll {
        delta_x: i32,
        delta_y: i32,
    },
    Wait {
        duration_ms: u32,
    },
}
#[derive(serde::Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
#[serde(rename_all = "lowercase")]
enum Mouse {
    Left,
    Right,
    Middle,
}
mod diagnostics;
pub use diagnostics::Options as DiagnosticsOptions;
mod media;
use media::{Clip, Listen};
enum Op {
    Listen(Listen),
    Watch(Clip, bool),
    Open(Open),
    Act(Computer),
    Close,
}
type Reply = oneshot::Sender<CallToolResult>;
type Command = (Op, Reply);
#[derive(Clone)]
struct Bridge {
    tx: mpsc::SyncSender<Command>,
    owner_wake: mpsc::SyncSender<()>,
    observation: ObservationMailbox,
    tool_router: ToolRouter<Self>,
}
impl Bridge {
    async fn request(&self, op: Op) -> CallToolResult {
        let (tx, rx) = oneshot::channel();
        if self.tx.try_send((op, tx)).is_err() {
            return failure("game owner busy or unavailable");
        }
        FrameWake::signal(&self.owner_wake);
        rx.await.unwrap_or_else(|_| failure("game owner stopped"))
    }
}
fn failure(reason: impl ToString) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(reason.to_string())])
}
#[tool_router]
impl Bridge {
    #[tool(
        description = "Open one game and see the first screen. Saves behave like normal play. Close before switching games."
    )]
    async fn game_open(&self, Parameters(o): Parameters<Open>) -> CallToolResult {
        self.request(Op::Open(o)).await
    }
    #[tool(
        description = "Operate the game with pixel coordinates from the last screenshot (origin top left), then see the new screen. Optional expected_frame is scoped to this live connection and stops stale dispatch against the accepted host frame; partial dispatch is not consumption. Use physical keys such as Space, Enter, ArrowDown. Wait briefly during transitions."
    )]
    async fn game_computer(
        &self,
        Parameters(a): Parameters<Computer>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        // Drop this request's receiver on cancellation. The owner releases any
        // down event before accepting the next command, without closing the game.
        tokio::select! {
            _ = context.ct.cancelled() => failure("cancelled"),
            response = self.request(Op::Act(a)) => response,
        }
    }
    #[tool(
        description = "Passively report the last ordinarily sampled native session state, sample age and host-accepted frame metadata without pixels. This is not a screenshot, a gameplay wait/choice query, or input readiness."
    )]
    async fn game_status(&self) -> CallToolResult {
        status(&self.observation)
    }
    #[tool(
        description = "Return recent played host audio as 48 kHz stereo PCM WAV, up to 5000 ms."
    )]
    async fn game_listen(&self, Parameters(a): Parameters<Listen>) -> CallToolResult {
        self.request(Op::Listen(a)).await
    }
    #[tool(
        description = "Sample upcoming game screens as ordered PNG thumbnails with timing metadata."
    )]
    async fn game_watch(
        &self,
        Parameters(a): Parameters<Clip>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        tokio::select! { _=context.ct.cancelled()=>failure("cancelled"), r=self.request(Op::Watch(a,false))=>r }
    }
    #[tool(
        description = "Sample upcoming screens, session state and matching played WAV audio when available."
    )]
    async fn game_observe(
        &self,
        Parameters(a): Parameters<Clip>,
        context: RequestContext<RoleServer>,
    ) -> CallToolResult {
        tokio::select! { _=context.ct.cancelled()=>failure("cancelled"), r=self.request(Op::Watch(a,true))=>r }
    }
    #[tool(
        description = "Close the game. If recording, returns a JSON array for headless run --script."
    )]
    async fn game_close(&self) -> CallToolResult {
        self.request(Op::Close).await
    }
}
#[tool_handler(router=self.tool_router)]
impl ServerHandler for Bridge {
    fn get_info(&self) -> ServerConfig {
        let mut info = ServerConfig::default();
        info.capabilities = ServerCapabilities::builder().enable_tools().build();
        info
    }
}

// GPU presentation may wake the existing owner before the next observation
// sample. Commands retain priority and only a deadline advances the host tick.
fn next_owner_event(
    timeline: &mut Timeline<'_>,
    rx: &mpsc::Receiver<Command>,
) -> Result<std::result::Result<Command, mpsc::RecvTimeoutError>> {
    let Some(wake) = timeline.render_wake else {
        return Ok(rx.recv_timeout(timeline.due.saturating_duration_since(Instant::now())));
    };
    wait_owner_event(rx, timeline.due, wake, || timeline.poll())
}

fn wait_owner_event<T>(
    rx: &mpsc::Receiver<T>,
    due: Instant,
    wake: &FrameWake,
    mut poll: impl FnMut() -> Result<()>,
) -> Result<std::result::Result<T, mpsc::RecvTimeoutError>> {
    loop {
        match rx.try_recv() {
            Ok(command) => return Ok(Ok(command)),
            Err(mpsc::TryRecvError::Disconnected) => {
                return Ok(Err(mpsc::RecvTimeoutError::Disconnected));
            }
            Err(mpsc::TryRecvError::Empty) => (),
        }
        if Instant::now() >= due {
            return Ok(Err(mpsc::RecvTimeoutError::Timeout));
        }
        poll()?;
        let remaining = due.saturating_duration_since(Instant::now());
        if !remaining.is_zero() {
            wake.wait(remaining);
        }
    }
}

fn play(
    resolve: &impl Fn(&str, &mut FamilyProviderRegistry, &Path) -> Result<Launch>,
    args: Open,
    rx: &mpsc::Receiver<Command>,
    wake: &FrameWake,
    initial: &mut Option<Reply>,
    mailbox: &ObservationMailbox,
    diagnostics_enabled: bool,
) -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut registry = FamilyProviderRegistry::new();
    let mut launch = resolve(&args.game, &mut registry, temp.path())?;
    let path = launch
        .directory
        .canonicalize()?
        .to_str()
        .ok_or_else(|| err("game path must be UTF-8"))?
        .to_owned();
    let chosen = registry
        .descriptor(&launch.plugin)
        .cloned()
        .ok_or_else(|| err("selected core is unavailable"))?;
    let null = args.audio_device.is_some();
    if let Some(device) = args.audio_device {
        if device != "nullaudiodevice" {
            return Err(err("expected nullaudiodevice"));
        }
        if !registry
            .extensions(&launch.plugin)
            .contains(&shinki_emu_probe::family::FamilyExtension::AudioOutput)
        {
            if !registry
                .configuration(&launch.plugin)
                .map_err(err)?
                .iter()
                .any(|f| {
                    f.id == "headless_audio_device"
                        && matches!(&f.kind,ConfigKind::Enum{choices} if choices.contains(&device))
                })
            {
                return Err(err("core does not support nullaudiodevice"));
            }
            launch
                .configuration
                .retain(|f| f.id != "headless_audio_device");
            launch.configuration.push(ConfigEntry {
                id: "headless_audio_device".into(),
                value: ConfigValue::Enum(device),
            });
        }
    }
    if args.gpu_interop && !args.gpu_scene {
        return Err(err("gpu_interop requires gpu_scene"));
    }
    let initial_extent = args
        .initial_render_extent
        .as_deref()
        .map(parse_render_extent)
        .transpose()
        .map_err(err)?;
    let extent = args
        .core_render_extent
        .as_deref()
        .map(parse_render_extent)
        .transpose()
        .map_err(err)?;
    validate_controls(
        registry.extensions(&launch.plugin),
        &chosen,
        args.core_fps_limit,
        initial_extent,
        extent,
    )?;
    let epoch = allocate_session_epoch()?;
    let mut diagnostic_scope = diagnostics::SessionScope::new(diagnostics_enabled, epoch);
    let (mut stage, unavailable_reason) = offscreen(args.gpu_scene, epoch);
    let mut window = files::HeadlessWindow::new(epoch);
    window.ack_single_button_modals = args.ack_single_button_modals;
    let mut services = Services::new(epoch, launch.services)?;
    let mut request = open_request(&window, epoch, path, launch.configuration, null);
    request.render_extent = initial_extent;
    services.configure(&mut request, stage.as_ref(), args.gpu_interop);
    services.describe(
        registry.extensions(&launch.plugin),
        registry.session_menu(&launch.plugin),
    );
    let mut session = registry.open_selected(&chosen, request).map_err(err)?;
    diagnostic_scope.opened();
    let guard = services.bind(&session);
    apply_controls(&mut session, args.core_fps_limit, extent)?;
    let _ = session.capture_audio(0);
    let mut timeline = Timeline::start(&mut session, &mut services, stage.as_mut(), 30000, wake)?;
    let mut log = args.record.then(Vec::new);
    let pointer_cancel_supported = registry
        .extensions(&launch.plugin)
        .contains(&FamilyExtension::InputPointerCancel);
    let mut tick = 1;
    let mut observation = LastScreen {
        frame: timeline.displayed()?,
        gpu_requested: args.gpu_scene,
        gpu_unavailable_reason: unavailable_reason.as_deref(),
    };
    let shown = screen(&timeline, &observation, None)?;
    observation.frame = shown.frame;
    if initial.take().unwrap().send(shown.reply).is_err() {
        return Ok(());
    }
    timeline.observation_mailbox = Some(mailbox.clone());
    timeline.publish_observation(false);
    let closing = loop {
        match next_owner_event(&mut timeline, rx)? {
            Ok((_, reply)) if reply.is_closed() => continue,
            Ok((Op::Open(_), reply)) => {
                let _ = reply.send(failure("game already open"));
            }
            Ok((Op::Close, reply)) => break Some(reply),
            Ok((Op::Listen(a), reply)) => {
                let _ = reply.send(media::listen(&timeline, a).unwrap_or_else(failure));
            }
            Ok((Op::Watch(a, audio), reply)) => {
                let result = media::watch(&mut timeline, a, audio, &mut tick, &reply);
                let _ = reply.send(result.unwrap_or_else(failure));
            }
            Ok((Op::Act(action), reply)) => {
                let mut guard = action.expected_frame.map(FrameGuard::new);
                let result = perform(
                    &mut timeline,
                    action,
                    &mut log,
                    &mut tick,
                    &reply,
                    &observation,
                    &mut guard,
                    pointer_cancel_supported,
                );
                match result {
                    Ok(shown) => {
                        if reply.send(shown.reply).is_ok() {
                            observation.frame = shown.frame;
                        }
                    }
                    Err(error) => {
                        let _ = reply.send(match &guard {
                            Some(guard) => guard.failure(error),
                            None => failure(error),
                        });
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break None,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                timeline.advance()?;
                tick += 1;
            }
        }
    };
    drop(timeline);
    session.cancel();
    let services_closed = guard.close();
    let native_closed = session.close().map_err(Error::from);
    let services_ok = services_closed.is_ok();
    let native_ok = native_closed.is_ok();
    let result = services_closed.and(native_closed);
    drop(session);
    drop(services);
    drop(stage);
    let shutdown = registry.shutdown().map_err(err);
    diagnostic_scope.cleaned(services_ok, native_ok, shutdown.is_ok());
    if let Some(reply) = closing {
        let response = result.and(shutdown).and_then(|_| match log {
            Some(mut events) => {
                if events.last().is_none_or(|m| m.tick < tick) {
                    push(&mut events, tick, Input::AdvanceTicks { count: 1 })?
                }
                Ok(serde_json::to_string(&events)?)
            }
            None => Ok("closed".into()),
        });
        let _ = reply.send(
            response
                .map(|v| CallToolResult::success(vec![ContentBlock::text(v)]))
                .unwrap_or_else(failure),
        );
    }
    Ok(())
}

pub fn serve(
    resolve: impl Fn(&str, &mut FamilyProviderRegistry, &Path) -> Result<Launch> + Send + 'static,
) -> ExitCode {
    serve_with_diagnostics(resolve, DiagnosticsOptions::default())
}

pub fn serve_with_diagnostics(
    resolve: impl Fn(&str, &mut FamilyProviderRegistry, &Path) -> Result<Launch> + Send + 'static,
    options: DiagnosticsOptions,
) -> ExitCode {
    // Install before the owner resolves or opens a native library.
    // Keep the file guard alive through the existing owner.join().
    let _diagnostics = match options.install() {
        Ok(log) => log,
        Err(code) => {
            eprintln!("{code}");
            return ExitCode::FAILURE;
        }
    };
    let diagnostics_enabled = _diagnostics.is_some();
    let (tx, rx) = mpsc::sync_channel::<Command>(1);
    let wake = FrameWake::new();
    let owner_wake = wake.sender.clone();
    let observation = ObservationMailbox::default();
    let owner_observation = observation.clone();
    let owner = std::thread::Builder::new()
        .name("shinki-mcp-owner".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            while let Ok((op, reply)) = rx.recv() {
                if reply.is_closed() {
                    continue;
                }
                let Op::Open(args) = op else {
                    let _ = reply.send(failure("open a game first"));
                    continue;
                };
                let mut initial = Some(reply);
                let r = play(
                    &resolve,
                    args,
                    &rx,
                    &wake,
                    &mut initial,
                    &owner_observation,
                    diagnostics_enabled,
                );
                if let Err(error) = r {
                    if diagnostics_enabled {
                        tracing::error!(
                            event = "shinki.emu.mcp.owner_failed",
                            diagnostic_code = "SHINKI_EMU_MCP_OWNER_FAILED",
                        );
                    }
                    if let Some(reply) = initial {
                        let _ = reply.send(failure(error));
                    } else {
                        eprintln!("{error}");
                    }
                }
            }
        });
    let Ok(owner) = owner else {
        return ExitCode::FAILURE;
    };
    let run = || -> std::result::Result<(), Box<dyn std::error::Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let service = Bridge {
            tx,
            owner_wake,
            observation,
            tool_router: Bridge::tool_router(),
        };
        runtime.block_on(async move {
            service
                .serve(rmcp::transport::stdio())
                .await?
                .waiting()
                .await?;
            Ok::<_, Box<dyn std::error::Error>>(())
        })?;
        runtime.shutdown_background();
        Ok(())
    };
    let result = run();
    if let Err(e) = &result {
        eprintln!("MCP: {e}");
    }
    if owner.join().is_err() || result.is_err() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

// Geometry belongs to the last successfully returned full-size screenshot,
// not an asynchronously advanced VM/frame or a Watch thumbnail.
struct LastScreen<'a> {
    frame: (FrameIdentity, FrameInfo),
    gpu_requested: bool,
    gpu_unavailable_reason: Option<&'a str>,
}

/// A token identifies exactly the accepted full-size host frame, not a Core
/// interaction revision, acknowledgement of input consumption, or permission
/// to operate a game. A newer generation at identical size is still stale.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Deserialize,
    serde::Serialize,
    rmcp::schemars::JsonSchema,
)]
#[schemars(crate = "rmcp::schemars")]
#[serde(deny_unknown_fields)]
struct ExpectedFrame {
    session_epoch: u64,
    output_epoch: u64,
    generation: u64,
    output_size: [u32; 2],
    logical_size: [u32; 2],
}

impl ExpectedFrame {
    fn from_frame((id, info): (FrameIdentity, FrameInfo)) -> Self {
        Self {
            session_epoch: id.session_epoch,
            output_epoch: id.output_epoch,
            generation: id.generation,
            output_size: [info.width, info.height],
            logical_size: [info.logical_width, info.logical_height],
        }
    }
}

struct FrameGuard {
    expected: ExpectedFrame,
    stale: bool,
    attempted: usize,
    returned_ok: usize,
    cleanup: Option<(&'static str, bool)>,
    last_pair: Option<PairDispatch>,
}

struct PairDispatch {
    down: &'static str,
    up: &'static str,
}

// A non-OK host callback does not establish absence of side effects.
fn pair_step(
    guard: &mut Option<FrameGuard>,
    down: bool,
    send: impl FnOnce(&mut Option<FrameGuard>) -> Result<()>,
) -> Result<()> {
    if down {
        if let Some(guard) = guard.as_mut() {
            guard.last_pair = Some(PairDispatch {
                down: "not_attempted",
                up: "not_attempted",
            });
            guard.cleanup = None;
        }
    }
    let before = guard.as_ref().map(|guard| guard.attempted);
    let result = send(guard);
    if let Some(guard) = guard.as_mut() {
        let status = if result.is_ok() {
            "returned_ok"
        } else if before != Some(guard.attempted) {
            "attempted_non_ok"
        } else {
            "not_attempted"
        };
        if let Some(pair) = guard.last_pair.as_mut() {
            if down {
                pair.down = status;
            } else {
                pair.up = status;
            }
        }
    }
    result
}

impl FrameGuard {
    fn new(expected: ExpectedFrame) -> Self {
        Self {
            expected,
            stale: false,
            attempted: 0,
            returned_ok: 0,
            cleanup: None,
            last_pair: None,
        }
    }

    fn check(&mut self, frame: (FrameIdentity, FrameInfo)) -> Result<()> {
        if self.stale || self.expected != ExpectedFrame::from_frame(frame) {
            self.stale = true;
            return Err(err("expected_frame is stale; observe again"));
        }
        Ok(())
    }

    fn begin(
        &mut self,
        observed: (FrameIdentity, FrameInfo),
        current: (FrameIdentity, FrameInfo),
        recording: bool,
    ) -> Result<()> {
        // Replay v1 has no frame guard, stale result, or PointerCancel event.
        // Do not silently produce a different recording for an opt-in request.
        if recording {
            return Err(err("expected_frame with record=true is not yet supported"));
        }
        self.check(observed)?;
        self.check(current)
    }

    // Run the check and the dispatch in the same owner turn, passing exactly
    // the checked identity to the callback, never a replacement frame.
    fn dispatch(
        &mut self,
        frame: (FrameIdentity, FrameInfo),
        send: impl FnOnce((FrameIdentity, FrameInfo)) -> Result<()>,
    ) -> Result<()> {
        self.check(frame)?;
        self.attempted += 1;
        let result = send(frame);
        if result.is_ok() {
            self.returned_ok += 1;
        }
        result
    }

    // Cleanup is the existing physical release/cancellation contract, not a
    // retried game action. It may itself fail; retain that separate fact.
    fn cleanup(&mut self, kind: &'static str, release: impl FnOnce() -> Result<()>) -> Result<()> {
        let result = release();
        self.cleanup = Some((kind, result.is_ok()));
        result
    }

    fn receipt(&self, complete: bool) -> serde_json::Value {
        let outcome = if self.attempted == 0 {
            "not_dispatched"
        } else if complete {
            "dispatched"
        } else {
            "partial_dispatch"
        };
        serde_json::json!({
            "outcome": outcome,
            "stale_expected_frame": self.stale,
            "host_dispatch_calls_attempted": self.attempted,
            "host_dispatch_calls_returned_ok": self.returned_ok,
            "last_generated_pair": self.last_pair.as_ref().map(|pair| {
                let release_returned_ok = pair.up == "returned_ok"
                    || self.cleanup.is_some_and(|(_, ok)| ok);
                serde_json::json!({
                    "down": pair.down,
                    "up": pair.up,
                    "release_status": if release_returned_ok {
                        "host_returned_ok"
                    } else if pair.down == "not_attempted" {
                        "not_needed"
                    } else {
                        "hold_state_unknown"
                    }
                })
            }),
            "cleanup": self.cleanup.map(|(kind, ok)| serde_json::json!({"kind": kind, "host_call_returned_ok": ok})),
            "game_consumption": "not_observed",
        })
    }

    fn failure(&self, error: Error) -> CallToolResult {
        CallToolResult::error(vec![ContentBlock::text(
            serde_json::json!({"error": error.to_string(), "input_dispatch": self.receipt(false)})
                .to_string(),
        )])
    }
}

fn check_pointer_geometry(
    observed: (FrameIdentity, FrameInfo),
    current: (FrameIdentity, FrameInfo),
) -> Result<()> {
    let (old_id, old) = observed;
    let (new_id, new) = current;
    if old_id.session_epoch != new_id.session_epoch
        || old_id.output_epoch != new_id.output_epoch
        || (old.width, old.height, old.logical_width, old.logical_height)
            != (new.width, new.height, new.logical_width, new.logical_height)
    {
        return Err(err("display geometry changed; observe again"));
    }
    Ok(())
}

impl LastScreen<'_> {
    fn metadata(
        &self,
        (identity, info): (FrameIdentity, FrameInfo),
        offered: bool,
        origin: Option<(u64, u64)>,
        native_scene: bool,
        counts: OutputFrames,
    ) -> Option<serde_json::Value> {
        if !self.gpu_requested {
            return None;
        }
        let route = match origin {
            Some((u64::MAX, _)) => "native_texture",
            Some(_) if native_scene => "gpu_scene",
            Some(_) => "native_raster",
            None => "cpu_lease",
        };
        Some(serde_json::json!({
            "presentation": if origin.is_some() { "offscreen" } else { "cpu_lease" },
            "gpu_scene_requested": true,
            "gpu_scene_offered": offered,
            "gpu_scene_unavailable_reason": self.gpu_unavailable_reason,
            "route": route, "session_epoch": identity.session_epoch,
            "output_epoch": identity.output_epoch, "generation": identity.generation,
            "target": origin.map(|v|v.0), "sequence": origin.map(|v|v.1),
            "logical_size": [info.logical_width, info.logical_height],
            "output_size": [info.width, info.height], "observed_frames": counts,
        }))
    }
}

/// An accepted frame belongs to the owner's publication history, not the
/// current native UI state. Do not capture or update LastScreen here.
fn accepted_frame_metadata(
    displayed: Option<(FrameIdentity, FrameInfo)>,
    output_epoch: Option<u64>,
    displayed_origin: Option<DisplayedOrigin>,
) -> serde_json::Value {
    let Some((identity, info)) = displayed else {
        return serde_json::Value::Null;
    };
    let (route, origin) = match displayed_origin {
        Some(DisplayedOrigin::CpuLease) => ("cpu_lease", None),
        Some(DisplayedOrigin::Offscreen {
            origin: Some((u64::MAX, sequence)),
            ..
        }) => ("native_texture", Some((u64::MAX, sequence))),
        Some(DisplayedOrigin::Offscreen {
            origin: Some(origin),
            native_scene,
        }) => (
            if native_scene {
                "gpu_scene"
            } else {
                "native_raster"
            },
            Some(origin),
        ),
        _ => ("unknown", None),
    };
    serde_json::json!({
        "session_epoch": identity.session_epoch,
        "output_epoch": identity.output_epoch,
        "generation": identity.generation,
        "matches_sampled_output_epoch": output_epoch.map(|epoch| identity.output_epoch == epoch),
        "route": route,
        "target": origin.map(|v| v.0),
        "sequence": origin.map(|v| v.1),
        "logical_size": [info.logical_width, info.logical_height],
        "output_size": [info.width, info.height],
    })
}

fn status_result(
    sample: Option<SessionObservation>,
    now: Instant,
    frame: serde_json::Value,
    counts: OutputFrames,
    poll_failed: bool,
) -> CallToolResult {
    let error_kind = match sample {
        None => Some("session_state_unavailable"),
        Some(sample) if sample.state == abi::SESSION_FAILED => Some("native_session_failed"),
        _ if poll_failed => Some("owner_poll_failed"),
        _ => None,
    };
    let metadata = serde_json::json!({
        "sampled_session_state": sample.map(|s| s.state),
        "sampled_session_output_epoch": sample.map(|s| s.output_epoch),
        "sample_age_ms": sample.map(|s| now.saturating_duration_since(s.sampled)
            .as_millis().min(u64::MAX as u128) as u64),
        "last_accepted_frame": frame,
        "observed_frames": counts,
        "error_kind": error_kind,
    });
    let content = vec![ContentBlock::text(metadata.to_string())];
    if error_kind.is_some() {
        CallToolResult::error(content)
    } else {
        CallToolResult::success(content)
    }
}

fn status(mailbox: &ObservationMailbox) -> CallToolResult {
    // No command, wake, native session handle, capture or extra owner poll.
    // Copy the ordinary owner's most recent recorded observations; even a
    // matching output epoch does not establish native interaction readiness.
    let snapshot = mailbox.read();
    let sample = snapshot.and_then(|s| s.sample);
    let frame = accepted_frame_metadata(
        snapshot.and_then(|s| s.displayed),
        sample.map(|s| s.output_epoch),
        snapshot.and_then(|s| s.displayed_origin),
    );
    status_result(
        sample,
        Instant::now(),
        frame,
        snapshot.map_or_else(OutputFrames::default, |s| s.counts),
        snapshot.is_some_and(|s| s.poll_failed),
    )
}

struct ScreenResponse {
    reply: CallToolResult,
    frame: (FrameIdentity, FrameInfo),
}
fn screen(
    t: &Timeline<'_>,
    observation: &LastScreen<'_>,
    guard: Option<&FrameGuard>,
) -> Result<ScreenResponse> {
    let f = t.frame()?;
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(
        &capture::canonical(&f)?,
        f.info.width,
        f.info.height,
        image::ExtendedColorType::Rgba8,
    )?;
    let mut blocks = vec![ContentBlock::image(STANDARD.encode(png), "image/png")];
    let stage = t.stage.as_deref();
    if let Some(metadata) = observation.metadata(
        (f.identity, f.info),
        stage.is_some(),
        stage.and_then(|s| s.accepted_scene_origin(f.identity)),
        stage.is_some_and(OffscreenStage::native_scene),
        t.counts,
    ) {
        blocks.push(ContentBlock::text(metadata.to_string()));
    }
    blocks.push(ContentBlock::text(
        serde_json::json!({
            "services": t.services.summary, "caption": t.services.caption,
            "expected_frame": ExpectedFrame::from_frame((f.identity, f.info)),
        })
        .to_string(),
    ));
    if let Some(guard) = guard {
        blocks.push(ContentBlock::text(
            serde_json::json!({"input_dispatch": guard.receipt(true)}).to_string(),
        ));
    }
    Ok(ScreenResponse {
        reply: CallToolResult::success(blocks),
        frame: (f.identity, f.info),
    })
}
fn push(events: &mut Vec<InputMessage>, tick: u64, event: Input) -> Result<()> {
    let m = InputMessage {
        schema: USER_INPUT_SEQUENCE_SCHEMA.into(),
        session: "game".into(),
        sequence: events.len() as u64 + 1,
        tick,
        event,
    };
    m.validate().map_err(err)?;
    events.push(m);
    Ok(())
}
fn coord(value: u32, limit: u32) -> Result<u16> {
    if value >= limit {
        return Err(err("coordinate outside game frame"));
    }
    Ok((value as f64 * 65535. / limit.saturating_sub(1).max(1) as f64).round() as u16)
}
fn send_input(
    t: &mut Timeline<'_>,
    event: Input,
    tick: u64,
    log: &mut Option<Vec<InputMessage>>,
    guard: &mut Option<FrameGuard>,
) -> Result<()> {
    let message = InputMessage {
        schema: USER_INPUT_SEQUENCE_SCHEMA.into(),
        session: "game".into(),
        sequence: log.as_ref().map_or(1, |l| l.len() as u64 + 1),
        tick,
        event,
    };
    message.validate().map_err(err)?;
    if let Some(guard) = guard {
        let frame = t.displayed()?;
        let events = script::events(&message.event, frame.0, frame.1)?;
        guard.dispatch(frame, |(identity, _)| {
            t.session.input(&events, Some(identity))?;
            Ok(())
        })?;
    } else {
        t.send(&message.event)?;
    }
    if let Some(log) = log.as_mut() {
        log.push(message);
    }
    Ok(())
}

// Use the same negotiated cancellation and legacy release path as the GUI.
// This is a best-effort cleanup of an already dispatched down, not another
// click against a new frame. The legacy release may have game effects.
fn cleanup_event(
    release: &Input,
    frame: (FrameIdentity, FrameInfo),
    pointer_cancel_supported: bool,
) -> Result<(&'static str, Vec<FamilyEvent>)> {
    let events = script::events(release, frame.0, frame.1)?;
    match events.as_slice() {
        [
            FamilyEvent::PointerButton {
                button,
                state: KeyState::Released,
                ..
            },
        ] => Ok((
            if pointer_cancel_supported {
                "pointer_cancel"
            } else {
                "legacy_pointer_release"
            },
            vec![FamilyEvent::PointerCancel {
                button: *button,
                legacy_position: None,
                displayed: Some(frame.0),
            }],
        )),
        [
            FamilyEvent::Key {
                state: KeyState::Released,
                ..
            },
        ] => Ok(("key_release", events)),
        _ => Err(err("expected a held input release")),
    }
}

fn perform(
    t: &mut Timeline<'_>,
    a: Computer,
    log: &mut Option<Vec<InputMessage>>,
    tick: &mut u64,
    reply: &Reply,
    observation: &LastScreen<'_>,
    guard: &mut Option<FrameGuard>,
    pointer_cancel_supported: bool,
) -> Result<ScreenResponse> {
    if let Some(guard) = guard {
        guard.begin(observation.frame, t.displayed()?, log.is_some())?;
    }
    if log.is_some()
        && a.actions
            .iter()
            .any(|action| matches!(action, Action::Service { .. }))
    {
        return Err(err(
            "service actions cannot be recorded in physical input scripts",
        ));
    }
    if a.actions.len() > 64 {
        return Err(err("at most 64 actions"));
    }
    if let Some(id) = &a.checkpoint {
        let events = log
            .as_ref()
            .ok_or_else(|| err("open with record=true for checkpoints"))?;
        if id.is_empty()
            || id.starts_with("frame-")
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            || events
                .iter()
                .any(|e| matches!(&e.event,Input::Checkpoint{id:v} if v==id))
        {
            return Err(err("invalid or duplicate checkpoint"));
        }
    }
    let (displayed, _) = t.displayed()?;
    for action in a.actions {
        if reply.is_closed() {
            return Err(err("cancelled"));
        }
        let wait =
            |t: &mut Timeline<'_>, tick: &mut u64, ticks: u64, cancellable: bool| -> Result<()> {
                for _ in 0..ticks {
                    if cancellable && reply.is_closed() {
                        return Err(err("cancelled"));
                    }
                    t.advance()?;
                    *tick += 1;
                }
                Ok(())
            };
        let frame = t.displayed()?;
        let (_, info) = frame;
        // Reject a changed frame before interpreting coordinates on its new
        // raster size. The dispatch check still owns the actual send.
        if let Some(guard) = guard.as_mut()
            && matches!(&action, Action::Move { .. } | Action::Click { .. })
        {
            guard.check(frame)?;
        }
        if frame.0.output_epoch != displayed.output_epoch {
            if let Some(guard) = guard.as_mut() {
                guard.check(frame)?;
            }
            return Err(err("display changed; observe again"));
        }

        let pointer = |x, y| {
            Ok::<_, Error>(Input::PointerMove {
                x: coord(x, info.width)?,
                y: coord(y, info.height)?,
            })
        };
        let pair = match action {
            Action::Screenshot => None,
            Action::Service { command } => {
                if let Some(guard) = guard {
                    guard.dispatch(t.displayed()?, |(identity, _)| {
                        t.services.dispatch(t.session, identity, &command)
                    })?;
                } else {
                    t.service_action(&command)?;
                }
                None
            }
            Action::Wait { duration_ms } => {
                if duration_ms > 30000 {
                    return Err(err("wait limited to 30 seconds"));
                }
                wait(t, tick, ms_ticks(duration_ms as u64)?, true)?;
                None
            }
            Action::Move { x, y } => {
                if guard.is_none() {
                    check_pointer_geometry(observation.frame, t.displayed()?)?;
                }
                send_input(t, pointer(x, y)?, *tick, log, guard)?;
                None
            }
            Action::Scroll { delta_x, delta_y } => {
                send_input(t, Input::Wheel { delta_x, delta_y }, *tick, log, guard)?;
                None
            }
            Action::Click { x, y, button } => {
                if guard.is_none() {
                    check_pointer_geometry(observation.frame, t.displayed()?)?;
                }
                send_input(t, pointer(x, y)?, *tick, log, guard)?;
                wait(t, tick, 3, true)?;
                if guard.is_none() {
                    check_pointer_geometry(observation.frame, t.displayed()?)?;
                }
                let button = match button.unwrap_or(Mouse::Left) {
                    Mouse::Left => PointerButton::Primary,
                    Mouse::Right => PointerButton::Secondary,
                    Mouse::Middle => PointerButton::Middle,
                };
                Some(
                    [ButtonState::Pressed, ButtonState::Released]
                        .map(|state| Input::PointerButton { button, state }),
                )
            }
            Action::Keypress { key } => Some([ButtonState::Pressed, ButtonState::Released].map(
                |state| Input::Keyboard {
                    physical_key: key.clone(),
                    logical_key: None,
                    state,
                    repeat: false,
                },
            )),
        };
        if let Some([down, up]) = pair {
            if guard.is_some() && reply.is_closed() {
                return Err(err("cancelled"));
            }
            pair_step(guard, true, |guard| send_input(t, down, *tick, log, guard))?;
            let r = wait(t, tick, 3, false);
            if let Some(guard) = guard.as_mut() {
                let frame = t.displayed()?;
                let freshness = guard.check(frame);
                if r.is_err() || freshness.is_err() || reply.is_closed() {
                    let (kind, events) = cleanup_event(&up, frame, pointer_cancel_supported)?;
                    guard.cleanup(kind, || {
                        t.session.input(&events, Some(frame.0))?;
                        Ok(())
                    })?;
                    r?;
                    freshness?;
                    return Err(err("cancelled"));
                }
            }
            pair_step(guard, false, |guard| send_input(t, up, *tick, log, guard))?;
            r?;
        }
        wait(t, tick, 2, true)?;
    }
    t.poll()?;
    if let (Some(events), Some(id)) = (log, a.checkpoint) {
        push(events, *tick, Input::Checkpoint { id })?
    }
    screen(t, observation, guard.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passive_status_has_only_real_accepted_frame_metadata() {
        let identity = FrameIdentity {
            session_epoch: 17,
            output_epoch: 3,
            generation: 5,
        };
        let info = FrameInfo {
            width: 4,
            height: 2,
            logical_width: 4,
            logical_height: 2,
            stride: 16,
            format: FrameFormat::Rgba8Srgb {
                alpha: FrameAlpha::Opaque,
            },
            rows: FrameRowOrder::TopToBottom,
        };
        let displayed = Some((identity, info));
        let current = accepted_frame_metadata(
            displayed,
            Some(3),
            Some(DisplayedOrigin::Offscreen {
                origin: Some((7, 9)),
                native_scene: true,
            }),
        );
        assert_eq!(current["session_epoch"], 17);
        assert_eq!(current["output_epoch"], 3);
        assert_eq!(current["generation"], 5);
        assert_eq!(current["matches_sampled_output_epoch"], true);
        assert_eq!(current["route"], "gpu_scene");
        assert_eq!(current["target"], 7);
        assert_eq!(current["sequence"], 9);
        let stale = accepted_frame_metadata(displayed, Some(4), None);
        assert_eq!(stale["matches_sampled_output_epoch"], false);
        assert_eq!(stale["route"], "unknown");
        assert!(stale["target"].is_null());
        assert!(stale["sequence"].is_null());
        let cpu = accepted_frame_metadata(displayed, Some(3), Some(DisplayedOrigin::CpuLease));
        assert_eq!(cpu["route"], "cpu_lease");
        assert!(accepted_frame_metadata(None, Some(3), None).is_null());
        assert!(
            accepted_frame_metadata(displayed, None, None)["matches_sampled_output_epoch"]
                .is_null()
        );
        let sampled = Instant::now();
        let sample = SessionObservation {
            state: abi::SESSION_RUNNING,
            output_epoch: 3,
            sampled,
        };
        let response = serde_json::to_value(status_result(
            Some(sample),
            sampled + Duration::from_millis(125),
            current,
            OutputFrames::default(),
            false,
        ))
        .unwrap();
        let content = response["content"].as_array().unwrap();
        assert_eq!(content.len(), 1);
        assert_eq!(content[0]["type"], "text");
        let payload: serde_json::Value =
            serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(payload["sampled_session_state"], abi::SESSION_RUNNING);
        assert_eq!(payload["sample_age_ms"], 125);
        assert_eq!(payload["last_accepted_frame"]["generation"], 5);
        let failed = serde_json::to_value(status_result(
            Some(SessionObservation {
                state: abi::SESSION_FAILED,
                ..sample
            }),
            sampled,
            serde_json::Value::Null,
            OutputFrames::default(),
            true,
        ))
        .unwrap();
        assert_eq!(failed["isError"], true);
        let payload: serde_json::Value =
            serde_json::from_str(failed["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(payload["error_kind"], "native_session_failed");
        assert!(!payload.as_object().unwrap().contains_key("error_message"));
        assert!(!payload.as_object().unwrap().contains_key("core_error"));
        let unavailable = serde_json::to_value(status_result(
            None,
            sampled,
            serde_json::Value::Null,
            OutputFrames::default(),
            false,
        ))
        .unwrap();
        assert_eq!(unavailable["isError"], true);
        let payload: serde_json::Value =
            serde_json::from_str(unavailable["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(payload["error_kind"], "session_state_unavailable");
        assert!(payload["sample_age_ms"].is_null());
        let poll_failed = serde_json::to_value(status_result(
            Some(sample),
            sampled,
            serde_json::Value::Null,
            OutputFrames::default(),
            true,
        ))
        .unwrap();
        assert_eq!(poll_failed["isError"], true);
        let payload: serde_json::Value =
            serde_json::from_str(poll_failed["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(payload["error_kind"], "owner_poll_failed");
    }

    #[test]
    fn passive_status_never_queues_or_wakes_owner() {
        // No native core or game is open. Publish the small value an ordinary
        // owner poll would record, and exercise the real MCP handler.
        let (commands, rx) = mpsc::sync_channel(1);
        let wake = FrameWake::new();
        let mailbox = ObservationMailbox::default();
        let bridge = Bridge {
            tx: commands,
            owner_wake: wake.sender.clone(),
            observation: mailbox.clone(),
            tool_router: Bridge::tool_router(),
        };
        let sampled = Instant::now();
        mailbox.publish(Some(PassiveObservation {
            sample: Some(SessionObservation {
                state: abi::SESSION_RUNNING,
                output_epoch: 3,
                sampled,
            }),
            displayed: None,
            displayed_origin: None,
            counts: OutputFrames::default(),
            poll_failed: false,
        }));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        for _ in 0..16 {
            let response = serde_json::to_value(runtime.block_on(bridge.game_status())).unwrap();
            let payload: serde_json::Value =
                serde_json::from_str(response["content"][0]["text"].as_str().unwrap()).unwrap();
            assert_eq!(payload["sampled_session_state"], abi::SESSION_RUNNING);
            assert!(payload["last_accepted_frame"].is_null());
            assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
            assert!(matches!(
                wake.receiver.try_recv(),
                Err(mpsc::TryRecvError::Empty)
            ));
        }
        mailbox.publish(None);
        let after_close = serde_json::to_value(runtime.block_on(bridge.game_status())).unwrap();
        assert_eq!(after_close["isError"], true);
        assert!(matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)));
        assert!(matches!(
            wake.receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));
    }

    #[test]
    #[ignore = "requires a native hardware GPU; no game files"]
    fn idle_owner_wakes_for_one_committed_offscreen_scene() {
        use std::ptr;
        let epoch = 17;
        let mut stage = OffscreenStage::new(epoch).unwrap();
        let wake = FrameWake::new();
        let render_wake = wake.sender.clone();
        stage.set_wake(Arc::new(move || FrameWake::signal(&render_wake)));
        let tables = stage.service().unwrap();
        let service = tables.scene.base;
        let feedback = tables.feedback.unwrap();
        let mut target = 0;
        assert_eq!(
            unsafe {
                service.create.unwrap()(service.context, epoch, &mut target, ptr::null_mut())
            },
            abi::OK
        );
        stage.commit_open().unwrap();
        assert!(matches!(
            wake.receiver.try_recv(),
            Err(mpsc::TryRecvError::Empty)
        ));

        let (commands, rx) = mpsc::sync_channel(1);
        let (idle, idle_rx) = mpsc::sync_channel(1);
        let (receipt_ready, receipt_rx) = mpsc::sync_channel(1);
        let (again, again_rx) = mpsc::sync_channel(1);
        let command_wake = wake.sender.clone();
        // The scoped producer borrows a live host context, just as a native
        // worker does. It calls submit once; the owner retains the stage until
        // the producer joins and the target is destroyed.
        let context = service.context as usize;
        let submit = service.submit.unwrap();
        let mut observed = None;
        let mut distinct = 0;
        let mut idle_signaled = false;
        let (command, produced) = std::thread::scope(|scope| {
            let producer = scope.spawn(move || {
                let ready = idle_rx.recv_timeout(Duration::from_secs(5)).is_ok();
                let status = if ready {
                    let extent = abi::Extent {
                        width: 4,
                        height: 2,
                    };
                    let frame = abi::GpuSceneFrameV1 {
                        header: abi::Header::of::<abi::GpuSceneFrameV1>(),
                        sequence: 1,
                        logical: extent,
                        raster: extent,
                        clear_rgba: [255, 0, 255, 255],
                        commands: ptr::null(),
                        command_count: 0,
                    };
                    Some(unsafe { submit(context as *mut _, target, &frame, ptr::null_mut()) })
                } else {
                    None
                };
                // No command or additional submission can wake the owner before
                // it reports the physical receipt (or this bounded failure).
                let received = receipt_rx.recv_timeout(Duration::from_secs(5)).is_ok();
                let repeated = if received {
                    FrameWake::signal(&command_wake);
                    FrameWake::signal(&command_wake);
                    again_rx.recv_timeout(Duration::from_secs(5)).is_ok()
                } else {
                    false
                };
                let _ = commands.try_send(());
                FrameWake::signal(&command_wake);
                (status, received, repeated)
            });
            let command =
                wait_owner_event(&rx, Instant::now() + Duration::from_secs(20), &wake, || {
                    if let Some((id, _)) = stage.poll().map_err(Error::Run)? {
                        assert_eq!(stage.accepted_scene_origin(id), Some((target, 1)));
                        if let Some(previous) = observed {
                            assert_eq!(id, previous);
                            let _ = again.try_send(());
                        } else {
                            observed = Some(id);
                            distinct += 1;
                            let mut receipt = abi::GpuPresentationInfoV1::default();
                            let exact: abi::FrameIdentity = id.into();
                            assert_eq!(
                                unsafe {
                                    feedback.query.unwrap()(
                                        feedback.context,
                                        epoch,
                                        &exact,
                                        &mut receipt,
                                    )
                                },
                                abi::OK
                            );
                            assert_eq!(
                                (receipt.identity, receipt.target, receipt.sequence),
                                (exact, target, 1)
                            );
                            assert_eq!(
                                stage.capture(id).map_err(Error::Run)?.pixels().unwrap(),
                                [255, 0, 255, 255].repeat(8)
                            );
                            let _ = receipt_ready.try_send(());
                        }
                    } else if !idle_signaled {
                        idle_signaled = true;
                        let _ = idle.try_send(());
                    }
                    Ok(())
                });
            (command, producer.join().unwrap())
        });
        unsafe { service.destroy.unwrap()(service.context, target) };
        command.unwrap().unwrap();
        assert_eq!(produced, (Some(abi::OK), true, true));
        assert_eq!(distinct, 1);
    }

    #[test]
    fn game_open_cannot_enable_local_diagnostics() {
        assert!(serde_json::from_value::<Open>(serde_json::json!({"game": "fixture"})).is_ok());
        assert!(serde_json::from_value::<Open>(serde_json::json!({
            "game": "fixture", "diagnostics_dir": "reports"
        })).is_err());
    }

    #[test]
    fn client_configs_preserve_paths_and_stdio_argument() {
        let path = r"C:\Program Files\蜃気楼\Manager.exe";
        let (toml, json) = client_config(path);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        let server = &value["mcpServers"]["shinkiemu"];
        assert_eq!(server["command"], path);
        assert_eq!(server["args"], serde_json::json!(["mcp"]));
        assert_eq!(
            toml.lines().collect::<Vec<_>>(),
            vec![
                "[mcp_servers.shinkiemu]",
                r#"command = "C:\\Program Files\\蜃気楼\\Manager.exe""#,
                r#"args = ["mcp"]"#,
            ]
        );
    }

    fn observed_frame() -> (FrameIdentity, FrameInfo) {
        (
            FrameIdentity {
                session_epoch: 1,
                output_epoch: 1,
                generation: 1,
            },
            FrameInfo {
                width: 1280,
                height: 720,
                logical_width: 960,
                logical_height: 540,
                stride: 5120,
                rows: FrameRowOrder::TopToBottom,
                format: FrameFormat::Rgba8Srgb {
                    alpha: FrameAlpha::Opaque,
                },
            },
        )
    }

    #[test]
    fn gpu_coordinates_reject_changed_geometry_even_in_same_output_epoch() {
        let observed = observed_frame();
        let mut current = observed;
        current.0.generation += 1;
        assert!(check_pointer_geometry(observed, current).is_ok());
        current.1.width *= 2;
        assert!(check_pointer_geometry(observed, current).is_err());
        current.1 = observed.1;
        current.1.logical_height += 1;
        assert!(check_pointer_geometry(observed, current).is_err());
        current.1 = observed.1;
        current.0.output_epoch += 1;
        assert!(check_pointer_geometry(observed, current).is_err());
        current.0 = observed.0;
        current.0.session_epoch += 1;
        assert!(check_pointer_geometry(observed, current).is_err());
    }

    #[test]
    fn expected_frame_is_optional_and_matches_exact_screenshot_identity() {
        let legacy: Computer =
            serde_json::from_value(serde_json::json!({"actions":[{"type":"click", "x":1, "y":2}]}))
                .unwrap();
        assert!(legacy.expected_frame.is_none());
        let observed = observed_frame();
        let token = ExpectedFrame::from_frame(observed);
        let guarded: Computer = serde_json::from_value(serde_json::json!({
            "expected_frame": token,
            "actions":[{"type":"click", "x":1, "y":2}]
        }))
        .unwrap();
        assert_eq!(guarded.expected_frame, Some(token));
        for stale in [
            (
                FrameIdentity {
                    generation: 2,
                    ..observed.0
                },
                observed.1,
            ),
            (
                FrameIdentity {
                    session_epoch: 2,
                    ..observed.0
                },
                observed.1,
            ),
            (
                FrameIdentity {
                    output_epoch: 2,
                    ..observed.0
                },
                observed.1,
            ),
            (
                observed.0,
                FrameInfo {
                    logical_width: 900,
                    ..observed.1
                },
            ),
            (
                observed.0,
                FrameInfo {
                    width: 1200,
                    ..observed.1
                },
            ),
        ] {
            let mut guard = FrameGuard::new(token);
            assert!(guard.begin(observed, stale, false).is_err());
            assert!(
                guard
                    .dispatch(stale, |_| panic!("must not dispatch stale frame"))
                    .is_err()
            );
            assert_eq!(guard.receipt(false)["outcome"], "not_dispatched");
            assert_eq!(guard.receipt(false)["stale_expected_frame"], true);
        }
        let mut guard = FrameGuard::new(token);
        assert!(guard.begin(observed, observed, true).is_err());
        assert_eq!(guard.receipt(false)["host_dispatch_calls_attempted"], 0);

        // A token for the owner's current frame but not the returned
        // screenshot also cannot authorize a pointer operation.
        let newer = (
            FrameIdentity {
                generation: 2,
                ..observed.0
            },
            observed.1,
        );
        let mut guard = FrameGuard::new(ExpectedFrame::from_frame(newer));
        assert!(guard.begin(observed, newer, false).is_err());
    }

    #[test]
    fn expected_frame_partial_dispatch_and_cleanup_are_not_consumption() {
        let old = observed_frame();
        let newer = (
            FrameIdentity {
                generation: 2,
                ..old.0
            },
            old.1,
        );
        let mut guard = FrameGuard::new(ExpectedFrame::from_frame(old));
        guard.begin(old, old, false).unwrap();
        guard.dispatch(old, |(identity, info)| {
            let events = script::events(&Input::PointerButton { button: PointerButton::Primary, state: ButtonState::Pressed }, identity, info)?;
            assert!(matches!(events.as_slice(), [FamilyEvent::PointerButton { state: KeyState::Pressed, displayed: Some(id), .. }] if *id == old.0));
            Ok(())
        }).unwrap();
        let up = Input::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Released,
        };
        assert!(
            guard
                .dispatch(newer, |_| panic!("must not rebind down/up to newer frame"))
                .is_err()
        );
        assert!(
            guard
                .dispatch(old, |_| panic!("must not retry stale request"))
                .is_err()
        );
        let (kind, events) = cleanup_event(&up, newer, true).unwrap();
        assert_eq!(kind, "pointer_cancel");
        assert!(
            matches!(events.as_slice(), [FamilyEvent::PointerCancel { displayed: Some(id), legacy_position: None, .. }] if *id == newer.0)
        );
        assert_eq!(
            cleanup_event(&up, newer, false).unwrap().0,
            "legacy_pointer_release"
        );
        guard.cleanup(kind, || Ok(())).unwrap();
        let receipt = guard.receipt(false);
        assert_eq!(receipt["outcome"], "partial_dispatch");
        assert_eq!(receipt["host_dispatch_calls_attempted"], 1);
        assert_eq!(receipt["host_dispatch_calls_returned_ok"], 1);
        assert_eq!(receipt["cleanup"]["host_call_returned_ok"], true);
        assert_eq!(receipt["game_consumption"], "not_observed");
    }

    #[test]
    fn expected_frame_host_dispatch_and_cleanup_errors_are_explicit() {
        let frame = observed_frame();
        let mut guard = FrameGuard::new(ExpectedFrame::from_frame(frame));
        guard.dispatch(frame, |_| Ok(())).unwrap();
        assert_eq!(guard.receipt(true)["outcome"], "dispatched");
        assert_eq!(guard.receipt(true)["game_consumption"], "not_observed");
        assert!(guard.dispatch(frame, |_| Err(err("native error"))).is_err());
        assert_eq!(guard.receipt(false)["host_dispatch_calls_attempted"], 2);
        assert_eq!(guard.receipt(false)["host_dispatch_calls_returned_ok"], 1);

        let key_up = Input::Keyboard {
            physical_key: "Space".into(),
            logical_key: None,
            state: ButtonState::Released,
            repeat: false,
        };
        let (kind, events) = cleanup_event(&key_up, frame, true).unwrap();
        assert_eq!(kind, "key_release");
        assert!(matches!(
            events.as_slice(),
            [FamilyEvent::Key {
                state: KeyState::Released,
                ..
            }]
        ));
        assert!(guard.cleanup(kind, || Err(err("cleanup failed"))).is_err());
        assert_eq!(
            guard.receipt(false)["cleanup"]["host_call_returned_ok"],
            false
        );
    }

    #[test]
    fn expected_frame_generated_pair_non_ok_is_not_a_rollback() {
        let frame = observed_frame();
        let mut guard = Some(FrameGuard::new(ExpectedFrame::from_frame(frame)));
        assert!(
            pair_step(&mut guard, true, |guard| {
                guard
                    .as_mut()
                    .unwrap()
                    .dispatch(frame, |_| Err(err("down ABI failed")))
            })
            .is_err()
        );
        let receipt = guard.as_ref().unwrap().receipt(false);
        assert_eq!(receipt["last_generated_pair"]["down"], "attempted_non_ok");
        assert_eq!(receipt["last_generated_pair"]["up"], "not_attempted");
        assert_eq!(
            receipt["last_generated_pair"]["release_status"],
            "hold_state_unknown"
        );
        assert_eq!(receipt["host_dispatch_calls_attempted"], 1);
        assert!(receipt["cleanup"].is_null());

        let mut guard = Some(FrameGuard::new(ExpectedFrame::from_frame(frame)));
        pair_step(&mut guard, true, |guard| {
            guard.as_mut().unwrap().dispatch(frame, |_| Ok(()))
        })
        .unwrap();
        assert!(
            pair_step(&mut guard, false, |guard| {
                guard
                    .as_mut()
                    .unwrap()
                    .dispatch(frame, |_| Err(err("up ABI failed")))
            })
            .is_err()
        );
        let receipt = guard.as_ref().unwrap().receipt(false);
        assert_eq!(receipt["outcome"], "partial_dispatch");
        assert_eq!(receipt["last_generated_pair"]["down"], "returned_ok");
        assert_eq!(receipt["last_generated_pair"]["up"], "attempted_non_ok");
        assert_eq!(
            receipt["last_generated_pair"]["release_status"],
            "hold_state_unknown"
        );
        assert_eq!(receipt["host_dispatch_calls_attempted"], 2);
        assert!(receipt["cleanup"].is_null());
        assert_eq!(receipt["game_consumption"], "not_observed");

        let mut guard = Some(FrameGuard::new(ExpectedFrame::from_frame(frame)));
        pair_step(&mut guard, true, |guard| {
            guard.as_mut().unwrap().dispatch(frame, |_| Ok(()))
        })
        .unwrap();
        let guard = guard.as_mut().unwrap();
        assert!(
            guard
                .cleanup("key_release", || Err(err("cleanup ABI failed")))
                .is_err()
        );
        let receipt = guard.receipt(false);
        assert_eq!(receipt["last_generated_pair"]["up"], "not_attempted");
        assert_eq!(
            receipt["last_generated_pair"]["release_status"],
            "hold_state_unknown"
        );
        assert_eq!(receipt["cleanup"]["host_call_returned_ok"], false);
    }

    #[test]
    fn expected_frame_pair_step_preserves_legacy_dispatch_and_cleanup_receipts() {
        let mut legacy = None;
        let mut calls = 0;
        for down in [true, false] {
            pair_step(&mut legacy, down, |guard| {
                assert!(guard.is_none());
                calls += 1;
                Ok(())
            })
            .unwrap();
        }
        assert_eq!(calls, 2);
        assert!(legacy.is_none());

        let frame = observed_frame();
        let mut guard = Some(FrameGuard::new(ExpectedFrame::from_frame(frame)));
        pair_step(&mut guard, true, |guard| {
            guard.as_mut().unwrap().dispatch(frame, |_| Ok(()))
        })
        .unwrap();
        let guard = guard.as_mut().unwrap();
        guard.cleanup("pointer_cancel", || Ok(())).unwrap();
        let receipt = guard.receipt(false);
        assert_eq!(receipt["last_generated_pair"]["down"], "returned_ok");
        assert_eq!(receipt["last_generated_pair"]["up"], "not_attempted");
        assert_eq!(
            receipt["last_generated_pair"]["release_status"],
            "host_returned_ok"
        );
        assert_eq!(receipt["game_consumption"], "not_observed");
    }

    #[test]
    fn expected_frame_does_not_cancel_caller_held_service_state() {
        // Explicit service holds may span requests. The guard must stop a
        // stale follow-up without inventing a release of the caller's hold.
        let frame = observed_frame();
        let later = (
            FrameIdentity {
                generation: 2,
                ..frame.0
            },
            frame.1,
        );
        let mut guard = FrameGuard::new(ExpectedFrame::from_frame(frame));
        let mut held = false;
        guard
            .dispatch(frame, |_| {
                held = true;
                Ok(())
            })
            .unwrap();
        assert!(
            guard
                .dispatch(later, |_| {
                    held = false;
                    Ok(())
                })
                .is_err()
        );
        assert!(held);
        assert_eq!(guard.receipt(false)["outcome"], "partial_dispatch");
        assert!(guard.receipt(false)["cleanup"].is_null());
        assert!(guard.receipt(false)["last_generated_pair"].is_null());
    }

    #[test]
    fn explicit_gpu_request_reports_unavailable_service_and_actual_fallback_route() {
        let frame = observed_frame();
        let mut screen = LastScreen {
            frame,
            gpu_requested: false,
            gpu_unavailable_reason: None,
        };
        let counts = OutputFrames::default();
        assert!(screen.metadata(frame, false, None, false, counts).is_none());
        screen.gpu_requested = true;
        screen.gpu_unavailable_reason = Some("no adapter");
        let data = screen.metadata(frame, false, None, false, counts).unwrap();
        assert_eq!(data["gpu_scene_requested"], true);
        assert_eq!(data["gpu_scene_offered"], false);
        assert_eq!(data["gpu_scene_unavailable_reason"], "no adapter");
        assert_eq!(data["route"], "cpu_lease");
        screen.gpu_unavailable_reason = None;
        let data = screen
            .metadata(frame, true, Some((3, 9)), false, counts)
            .unwrap();
        assert_eq!(data["route"], "native_raster");
        let data = screen
            .metadata(frame, true, Some((3, 9)), true, counts)
            .unwrap();
        assert_eq!(data["route"], "gpu_scene");
        assert_eq!(data["target"], 3);
        assert_eq!(data["sequence"], 9);
        let data = screen
            .metadata(frame, true, Some((u64::MAX, 10)), true, counts)
            .unwrap();
        assert_eq!(data["route"], "native_texture");
        assert_eq!(data["target"], u64::MAX);
        assert_eq!(data["sequence"], 10);
    }

    #[test]
    fn coordinates_reach_both_edges_and_reject_outside() {
        assert_eq!(coord(0, 1).unwrap(), 0);
        assert_eq!(coord(1279, 1280).unwrap(), u16::MAX);
        assert!(coord(1280, 1280).is_err());
    }
    #[test]
    fn recorded_events_are_consumed_by_the_existing_parser() {
        let mut log = Vec::new();
        push(
            &mut log,
            1,
            Input::Checkpoint {
                id: "initial".into(),
            },
        )
        .unwrap();
        push(&mut log, 7, Input::PointerMove { x: 7, y: 8 }).unwrap();
        push(&mut log, 9, Input::AdvanceTicks { count: 1 }).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.json");
        std::fs::write(&path, serde_json::to_vec(&log).unwrap()).unwrap();
        assert_eq!(script::load(Some(&path)).unwrap(), log);
    }
}
