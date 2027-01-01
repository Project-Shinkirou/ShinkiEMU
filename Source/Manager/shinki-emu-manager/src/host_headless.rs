//! Windowless live Manager runner: drives the real `ManagerController`,
//! real offscreen WGPU stage + WGSL filter chain, and real Slint UI on
//! `MinimalSoftwareWindow` via a declarative JSON script, outputting lossless
//! PNG screenshots or piping 60fps RGB24 frames directly to `ffmpeg`.
use super::*;
use serde::{Deserialize, Serialize};
use shinki_emu_manager_ui_slint::{Browser, Patch};
use slint::{
    LogicalPosition, SharedString,
    platform::{
        EventLoopProxy, Platform, PointerEventButton, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{
    cell::RefCell,
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

static HEADLESS_LIVE_ACTIVE: AtomicBool = AtomicBool::new(false);

pub(super) fn is_active() -> bool {
    HEADLESS_LIVE_ACTIVE.load(Ordering::Relaxed)
}

struct ActiveGuard;
impl Drop for ActiveGuard {
    fn drop(&mut self) {
        HEADLESS_LIVE_ACTIVE.store(false, Ordering::Relaxed);
    }
}

type UiJob = Box<dyn FnOnce() + Send>;
static UI_JOBS: Mutex<Vec<UiJob>> = Mutex::new(Vec::new());

struct SoftwareProxy;
impl EventLoopProxy for SoftwareProxy {
    fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(&self, event: UiJob) -> Result<(), slint::EventLoopError> {
        UI_JOBS.lock().expect("headless-live ui jobs").push(event);
        Ok(())
    }
}

fn drain_ui_jobs() {
    for _ in 0..8 {
        let jobs = std::mem::take(&mut *UI_JOBS.lock().expect("headless-live ui jobs"));
        if jobs.is_empty() {
            break;
        }
        for job in jobs {
            job();
        }
    }
}

struct SoftwarePlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(SoftwareProxy))
    }
}

#[derive(Debug, Clone)]
pub struct HeadlessLiveConfig {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub page: Option<String>,
    pub settings_category: Option<String>,
    pub theme: Option<String>,
    pub language: Option<String>,
    pub settle_frames: u32,
    pub output: PathBuf,
    pub video_out: Option<PathBuf>,
    pub save_frames: bool,
    pub record_all: bool,
    pub actions: Vec<LiveAction>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum LiveAction {
    Wait {
        #[serde(default)]
        frames: Option<u32>,
        #[serde(default)]
        ms: Option<u64>,
    },
    Page {
        page: String,
    },
    SettingsCategory {
        category: String,
    },
    Search {
        query: String,
    },
    SelectGame {
        query: String,
    },
    LaunchGame {
        query: String,
    },
    LeaveGame,
    OpenBrowser {
        query: String,
    },
    BrowserToggleFolder {
        path: String,
    },
    BrowserTreeFile {
        path: String,
    },
    BrowserGo {
        path: String,
    },
    SelectPatchGame {
        query: String,
    },
    FilterPreset {
        preset: String,
    },
    FilterPerf {
        visible: bool,
    },
    GameMenu {
        open: bool,
        #[serde(default)]
        page: Option<String>,
    },
    VirtualKeys {
        visible: bool,
        #[serde(default)]
        editing: bool,
    },
    Click {
        x: f32,
        y: f32,
        #[serde(default = "default_hold_frames")]
        hold_frames: u32,
    },
    Drag {
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        #[serde(default = "default_drag_frames")]
        frames: u32,
    },
    Scroll {
        x: f32,
        y: f32,
        #[serde(default)]
        dx: f32,
        dy: f32,
        #[serde(default = "default_scroll_frames")]
        frames: u32,
    },
    Key {
        text: String,
        #[serde(default = "default_hold_frames")]
        hold_frames: u32,
    },
    GameInput {
        control: String,
        #[serde(default = "default_hold_frames")]
        hold_frames: u32,
    },
    Screenshot {
        id: String,
    },
    RecordStart,
    RecordStop,
}

fn default_hold_frames() -> u32 {
    2
}
fn default_drag_frames() -> u32 {
    24
}
fn default_scroll_frames() -> u32 {
    24
}

#[derive(Debug, Serialize)]
pub struct HeadlessLiveReport {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub total_frames: u64,
    pub recorded_frames: u64,
    pub screenshots: Vec<String>,
    pub video_out: Option<String>,
    pub games_loaded: usize,
}

struct VideoRecorder {
    child: Child,
}

impl VideoRecorder {
    fn spawn(path: &Path, width: u32, height: u32, fps: u32) -> Result<Self, HostError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| HostError::Renderer(format!("failed to create video dir: {e}")))?;
        }
        let child = Command::new("ffmpeg")
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "rawvideo",
                "-pixel_format",
                "rgb24",
                "-video_size",
                &format!("{width}x{height}"),
                "-framerate",
                &fps.to_string(),
                "-i",
                "-",
                "-c:v",
                "libx264",
                "-preset",
                "fast",
                "-crf",
                "14",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| {
                HostError::Renderer(format!(
                    "failed to spawn ffmpeg for {}: {e}",
                    path.display()
                ))
            })?;
        Ok(Self { child })
    }

    fn write_frame(&mut self, rgb: &[u8]) -> Result<(), HostError> {
        let stdin = self
            .child
            .stdin
            .as_mut()
            .ok_or_else(|| HostError::Renderer("ffmpeg stdin unavailable".into()))?;
        stdin
            .write_all(rgb)
            .map_err(|e| HostError::Renderer(format!("ffmpeg write failed: {e}")))
    }

    fn finish(mut self) -> Result<(), HostError> {
        drop(self.child.stdin.take());
        let status = self
            .child
            .wait()
            .map_err(|e| HostError::Renderer(format!("ffmpeg wait failed: {e}")))?;
        if !status.success() {
            return Err(HostError::Renderer(format!(
                "ffmpeg exited with status {status}"
            )));
        }
        Ok(())
    }
}

fn pixels_as_rgb_bytes(pixels: &[slint::Rgb8Pixel]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(pixels.len() * 3);
    for p in pixels {
        rgb.push(p.r);
        rgb.push(p.g);
        rgb.push(p.b);
    }
    rgb
}

fn save_rgb_png(path: &Path, rgb: &[u8], width: u32, height: u32) -> Result<(), HostError> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| HostError::Renderer(format!("failed to create screenshot dir: {e}")))?;
    }
    image::save_buffer_with_format(
        path,
        rgb,
        width,
        height,
        image::ColorType::Rgb8,
        image::ImageFormat::Png,
    )
    .map_err(|e| HostError::Renderer(format!("failed to save PNG {}: {e}", path.display())))
}

fn find_game_id<C: ManagerController>(
    controller: &Rc<RefCell<C>>,
    query: &str,
) -> Result<String, HostError> {
    let model = controller
        .borrow_mut()
        .model()
        .map_err(HostError::Renderer)?;
    let needle = query.trim().to_lowercase();
    if let Some(exact) = model
        .library
        .games
        .iter()
        .find(|g| g.id.eq_ignore_ascii_case(query.trim()))
    {
        return Ok(exact.id.clone());
    }
    if let Some(matched) = model.library.games.iter().find(|g| {
        g.title.to_lowercase().contains(&needle) || g.subtitle.to_lowercase().contains(&needle)
    }) {
        return Ok(matched.id.clone());
    }
    let sample: Vec<_> = model
        .library
        .games
        .iter()
        .take(10)
        .map(|g| format!("{} ({})", g.title, g.id))
        .collect();
    Err(HostError::Renderer(format!(
        "no game matching '{query}' in library (loaded {} games, sample: {:?})",
        model.library.games.len(),
        sample
    )))
}

fn normalize_page(page: &str) -> &str {
    match page {
        "patches" => "patch",
        other => other,
    }
}

pub fn run_manager_headless<C: ManagerController, R: ShinkiUnderlayRenderer>(
    mut controller: C,
    renderer: R,
    config: HeadlessLiveConfig,
) -> Result<HeadlessLiveReport, HostError> {
    if !(360..=8192).contains(&config.width) || !(360..=8192).contains(&config.height) {
        return Err(HostError::Renderer(
            "headless-live dimensions must be in 360..=8192".into(),
        ));
    }
    if !(1..=120).contains(&config.fps) {
        return Err(HostError::Renderer(
            "headless-live fps must be in 1..=120".into(),
        ));
    }
    std::fs::create_dir_all(&config.output)
        .map_err(|e| HostError::Renderer(format!("failed to create output dir: {e}")))?;

    HEADLESS_LIVE_ACTIVE.store(true, Ordering::Relaxed);
    let _guard = ActiveGuard;

    let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(SoftwarePlatform {
        window: software.clone(),
        start: Instant::now(),
    }))
    .map_err(|error| HostError::Renderer(error.to_string()))?;

    let adapter = Rc::new(SlintManagerAdapter::new()?);
    let language = config
        .language
        .clone()
        .unwrap_or_else(|| controller.language());
    let language = if language == "zh-cn" {
        "zh-CN".to_string()
    } else {
        language
    };
    shinki_emu_manager_ui_slint::i18n::apply(&language);

    let mut initial_model = controller.model().map_err(HostError::Renderer)?;
    if let Some(theme) = &config.theme {
        initial_model.app.appearance.theme_mode = theme.clone();
    }
    initial_model.app.appearance.language = language;
    adapter.apply(&initial_model);

    if let Some(page) = &config.page {
        adapter
            .window()
            .global::<App>()
            .set_page(normalize_page(page).into());
    }
    if let Some(cat) = &config.settings_category {
        adapter
            .window()
            .global::<App>()
            .set_settings_category(cat.clone().into());
    }
    adapter.set_session_active(false);
    adapter.window().global::<Library>().set_cover_loading(true);

    let controller = Rc::new(RefCell::new(controller));
    let renderer = Rc::new(RefCell::new(renderer));
    let gamepad = Rc::new(RefCell::new(
        GameInputPump::new(controller.borrow().input_mapping()).map_err(HostError::Renderer)?,
    ));

    let async_events_pending = Arc::new(AtomicBool::new(true));
    let async_for_wake = async_events_pending.clone();
    let wake_window = adapter.window().as_weak();
    let host_wake: HostWake = Arc::new(move || {
        async_for_wake.store(true, Ordering::Release);
        let weak = wake_window.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(window) = weak.upgrade() {
                window.window().request_redraw();
            }
        });
    });
    controller.borrow_mut().set_host_wake(host_wake.clone());
    let _ = gamepad.borrow_mut().set_wake(host_wake);

    let runtime_schedule: HostCallbackSlot = Rc::new(RefCell::new(None));
    let wiring = Wiring::new(&adapter, &controller, &gamepad);
    let restart: Rc<dyn Fn()> = Rc::new(|| {});
    game_callbacks::install(&wiring, &renderer, &runtime_schedule);
    filter_perf::install(adapter.window(), &renderer);
    settings_callbacks::install(&wiring, &restart);
    library_callbacks::install(&wiring);
    browser::install(&wiring);
    store_callbacks::install(&wiring);
    let modal_ui = modals::install(&adapter, &controller);

    // Configure initial filter chain on the offscreen renderer.
    let initial_filters = controller.borrow().filter_settings();
    if let Err(error) = renderer.borrow_mut().configure_filter(&initial_filters) {
        report_error(adapter.window(), &error);
    }

    let size = slint::PhysicalSize::new(config.width, config.height);
    software.set_size(size);
    software.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    software.dispatch_event(WindowEvent::Resized {
        size: slint::LogicalSize::new(config.width as f32, config.height as f32),
    });
    adapter.window().show()?;

    let mut stage_pixels = software_frame::SlintFrameBuffer::default();
    let mut ui_pixels = vec![
        slint::Rgb8Pixel { r: 0, g: 0, b: 0 };
        config.width as usize * config.height as usize
    ];
    let frame_interval = Duration::from_secs_f64(1.0 / f64::from(config.fps));
    let overlay_epoch = Cell::new(None);
    let weak_adapter = Rc::downgrade(&adapter);

    let mut video = match &config.video_out {
        Some(path) => Some(VideoRecorder::spawn(
            path,
            config.width,
            config.height,
            config.fps,
        )?),
        None => None,
    };

    let mut recording = config.record_all;
    let mut total_frames: u64 = 0;
    let mut recorded_frames: u64 = 0;
    let mut screenshots = Vec::new();

    let mut step_frame = |should_record: bool, screenshot_path: Option<&Path>| -> Result<(), HostError> {
        let tick_start = Instant::now();
        drain_ui_jobs();
        slint::platform::update_timers_and_animations();
        drain_ui_jobs();

        let window = adapter.window();
        modals::service(window, &controller, &modal_ui);

        if async_events_pending.swap(false, Ordering::Acquire)
            || controller.borrow().is_game_active()
            || controller.borrow().has_pending_game_launch()
        {
            if let Some(text) = controller.borrow().take_caption() {
                window.global::<Session>().set_caption(text.into());
            }
            let poll_result = controller.borrow_mut().poll_platform();
            match poll_result {
                Ok(model) => {
                    let epoch = controller.borrow().input_session_epoch();
                    if overlay_epoch.replace(epoch) != epoch {
                        game_callbacks::bind_overlay(window, &controller);
                    }
                    let visible = game_window_active(&*controller.borrow());
                    apply_session_progress(window, &weak_adapter, model, visible);
                    let session = window.global::<Session>();
                    if session.get_active() != visible {
                        session.set_active(visible);
                    }
                }
                Err(error) => terminate_game(&controller, &weak_adapter, window, error),
            }
            let adv_result = controller.borrow_mut().advance_runtime();
            match adv_result {
                Ok(model) => {
                    let epoch = controller.borrow().input_session_epoch();
                    if overlay_epoch.replace(epoch) != epoch {
                        game_callbacks::bind_overlay(window, &controller);
                    }
                    let visible = game_window_active(&*controller.borrow());
                    apply_session_progress(window, &weak_adapter, model, visible);
                    let session = window.global::<Session>();
                    if session.get_active() != visible {
                        session.set_active(visible);
                    }
                }
                Err(error) => terminate_game(&controller, &weak_adapter, window, error),
            }
            let _ = controller.borrow_mut().take_game_icon();
            let _ = controller.borrow_mut().take_game_pointer();
            loop {
                let Some(request) = controller.borrow_mut().take_window_request() else {
                    break;
                };
                if let crate::window_service::WindowCommand::Title(title) = &request.command {
                    window.global::<Session>().set_title(title.as_str().into());
                }
                if !matches!(
                    request.command,
                    crate::window_service::WindowCommand::Pointer(_)
                ) {
                    let outcome = crate::window_service::WindowOutcome {
                        valid_fields: shinki_emu_abi::WINDOW_RESULT_SIZE
                            | shinki_emu_abi::WINDOW_RESULT_MODE
                            | shinki_emu_abi::WINDOW_RESULT_POSITION
                            | shinki_emu_abi::WINDOW_RESULT_VISIBILITY
                            | shinki_emu_abi::WINDOW_RESULT_MINIMIZED,
                        fullscreen: shinki_emu_abi::FULLSCREEN_WINDOWED,
                        width: config.width,
                        height: config.height,
                        x: 0,
                        y: 0,
                        visible: 1,
                        minimized: 0,
                    };
                    let _ = controller.borrow_mut().respond_window(&request, Ok(outcome));
                }
            }
        }

        if window.global::<App>().get_page().as_str() == "browser" {
            window.global::<Browser>().invoke_poll();
        }

        let (update, filter_event) = {
            let mut r = renderer.borrow_mut();
            let u = r
                .take_stage_image_update(&mut stage_pixels)
                .map_err(HostError::Renderer)?;
            let ev = r.take_filter_event();
            (u, ev)
        };
        if let Some(update) = update {
            apply_stage_image(
                window,
                stage_pixels.present(update.has_pixels),
                (update.logical_width, update.logical_height),
                (update.raster_width, update.raster_height),
                update.content,
            );
        }
        if let Some(event) = filter_event {
            filters::finish_activation(&controller, &weak_adapter, event);
        }

        drain_ui_jobs();
        slint::platform::update_timers_and_animations();
        software.request_redraw();
        software.draw_if_needed(|r| {
            r.render(&mut ui_pixels, config.width as usize);
        });
        total_frames += 1;

        if should_record || screenshot_path.is_some() {
            let rgb = pixels_as_rgb_bytes(&ui_pixels);
            if let Some(path) = screenshot_path {
                save_rgb_png(path, &rgb, config.width, config.height)?;
            }
            if should_record {
                recorded_frames += 1;
                if let Some(recorder) = video.as_mut() {
                    recorder.write_frame(&rgb)?;
                }
                if config.save_frames || video.is_none() {
                    let path = config
                        .output
                        .join(format!("frame-{recorded_frames:06}.png"));
                    save_rgb_png(&path, &rgb, config.width, config.height)?;
                }
            }
        }

        // Pace wall-clock sleep so real background workers, cores, and timers progress smoothly.
        let elapsed = tick_start.elapsed();
        if let Some(remaining) = frame_interval.checked_sub(elapsed) {
            std::thread::sleep(remaining);
        }
        Ok(())
    };

    // Initial settle frames so the real SQLite library, cover images, and cores finish loading.
    for _ in 0..config.settle_frames {
        step_frame(false, None)?;
    }

    if config.actions.is_empty() {
        let name = "capture.png".to_string();
        step_frame(false, Some(&config.output.join(&name)))?;
        screenshots.push(name);
    } else {
        for action in &config.actions {
            match action {
                LiveAction::Wait { frames, ms } => {
                    let count = frames.unwrap_or_else(|| {
                        let ms = ms.unwrap_or(500);
                        ((ms as f64 / 1000.0) * f64::from(config.fps)).ceil().max(1.0) as u32
                    });
                    for _ in 0..count {
                        step_frame(recording, None)?;
                    }
                }
                LiveAction::Page { page } => {
                    adapter
                        .window()
                        .global::<App>()
                        .set_page(normalize_page(page).into());
                    step_frame(recording, None)?;
                }
                LiveAction::SettingsCategory { category } => {
                    let app = adapter.window().global::<App>();
                    app.set_page("settings".into());
                    app.set_settings_category(category.clone().into());
                    step_frame(recording, None)?;
                }
                LiveAction::Search { query } => {
                    let model = controller
                        .borrow_mut()
                        .search(query)
                        .map_err(HostError::Renderer)?;
                    adapter.apply(&model);
                    step_frame(recording, None)?;
                }
                LiveAction::SelectGame { query } => {
                    let id = find_game_id(&controller, query)?;
                    let model = controller
                        .borrow_mut()
                        .select_case(&id)
                        .map_err(HostError::Renderer)?;
                    adapter.apply(&model);
                    step_frame(recording, None)?;
                }
                LiveAction::LaunchGame { query } => {
                    let id = find_game_id(&controller, query)?;
                    let window = adapter.window();
                    let state = window_events::current_window_state(window.window())
                        .map_err(HostError::Renderer)?;
                    window_events::sync_game_window(window, &mut *controller.borrow_mut(), state)
                        .map_err(HostError::Renderer)?;
                    let model = controller
                        .borrow_mut()
                        .launch(&id)
                        .map_err(HostError::Renderer)?;
                    let mapping = controller.borrow().input_mapping();
                    let _ = gamepad.borrow_mut().set_mapping(mapping);
                    adapter.apply(&model);
                    let session = window.global::<Session>();
                    session.set_active(true);
                    session.set_title("".into());
                    step_frame(recording, None)?;
                }
                LiveAction::LeaveGame => {
                    let result = controller.borrow_mut().leave_game();
                    finish_leave(adapter.window(), &weak_adapter, result);
                    step_frame(recording, None)?;
                }
                LiveAction::OpenBrowser { query } => {
                    let id = find_game_id(&controller, query)?;
                    let window = adapter.window();
                    window.global::<App>().set_page("browser".into());
                    let b = window.global::<Browser>();
                    b.set_game_id(id.into());
                    b.invoke_start();
                    step_frame(recording, None)?;
                }
                LiveAction::BrowserToggleFolder { path } => {
                    adapter
                        .window()
                        .global::<Browser>()
                        .invoke_toggle_folder(path.clone().into());
                    step_frame(recording, None)?;
                }
                LiveAction::BrowserTreeFile { path } => {
                    adapter
                        .window()
                        .global::<Browser>()
                        .invoke_tree_file(path.clone().into());
                    step_frame(recording, None)?;
                }
                LiveAction::BrowserGo { path } => {
                    adapter
                        .window()
                        .global::<Browser>()
                        .invoke_go(path.clone().into());
                    step_frame(recording, None)?;
                }
                LiveAction::SelectPatchGame { query } => {
                    let id = find_game_id(&controller, query)?;
                    let window = adapter.window();
                    window.global::<App>().set_page("patch".into());
                    let model = controller
                        .borrow_mut()
                        .select_patch_game(&id)
                        .map_err(HostError::Renderer)?;
                    adapter.apply(&model);
                    window.global::<Patch>().set_step(2);
                    step_frame(recording, None)?;
                }
                LiveAction::FilterPreset { preset } => {
                    let mut renderer_ref = renderer.borrow_mut();
                    let model = controller
                        .borrow_mut()
                        .set_filter_preset(preset, &mut |settings| {
                            renderer_ref.configure_filter(settings)
                        })
                        .map_err(HostError::Renderer)?;
                    drop(renderer_ref);
                    adapter.apply(&model);
                    step_frame(recording, None)?;
                }
                LiveAction::FilterPerf { visible } => {
                    adapter
                        .window()
                        .global::<Performance>()
                        .invoke_set_visible(*visible);
                    step_frame(recording, None)?;
                }
                LiveAction::GameMenu { open, page } => {
                    let session = adapter.window().global::<Session>();
                    if let Some(p) = page {
                        session.set_menu_page(p.clone().into());
                    }
                    session.set_menu_open(*open);
                    let _ = controller.borrow_mut().set_menu_suspended(*open);
                    step_frame(recording, None)?;
                }
                LiveAction::VirtualKeys { visible, editing } => {
                    let session = adapter.window().global::<Session>();
                    session.set_prefer_touch(true);
                    session.set_toggle_pad(*visible);
                    session.set_editing_controls(*editing);
                    step_frame(recording, None)?;
                }
                LiveAction::Click { x, y, hold_frames } => {
                    let pos = LogicalPosition::new(*x, *y);
                    software.dispatch_event(WindowEvent::PointerMoved { position: pos });
                    software.dispatch_event(WindowEvent::PointerPressed {
                        position: pos,
                        button: PointerEventButton::Left,
                    });
                    for _ in 0..(*hold_frames).max(1) {
                        step_frame(recording, None)?;
                    }
                    software.dispatch_event(WindowEvent::PointerReleased {
                        position: pos,
                        button: PointerEventButton::Left,
                    });
                    step_frame(recording, None)?;
                }
                LiveAction::Drag {
                    from_x,
                    from_y,
                    to_x,
                    to_y,
                    frames,
                } => {
                    let steps = (*frames).max(2);
                    let start = LogicalPosition::new(*from_x, *from_y);
                    software.dispatch_event(WindowEvent::PointerMoved { position: start });
                    software.dispatch_event(WindowEvent::PointerPressed {
                        position: start,
                        button: PointerEventButton::Left,
                    });
                    step_frame(recording, None)?;
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        let pos = LogicalPosition::new(
                            from_x + (to_x - from_x) * t,
                            from_y + (to_y - from_y) * t,
                        );
                        software.dispatch_event(WindowEvent::PointerMoved { position: pos });
                        step_frame(recording, None)?;
                    }
                    let end = LogicalPosition::new(*to_x, *to_y);
                    software.dispatch_event(WindowEvent::PointerReleased {
                        position: end,
                        button: PointerEventButton::Left,
                    });
                    step_frame(recording, None)?;
                }
                LiveAction::Scroll {
                    x,
                    y,
                    dx,
                    dy,
                    frames,
                } => {
                    let steps = (*frames).max(1);
                    let pos = LogicalPosition::new(*x, *y);
                    software.dispatch_event(WindowEvent::PointerMoved { position: pos });
                    for _ in 0..steps {
                        software.dispatch_event(WindowEvent::PointerScrolled {
                            position: pos,
                            delta_x: *dx,
                            delta_y: *dy,
                        });
                        step_frame(recording, None)?;
                    }
                }
                LiveAction::Key { text, hold_frames } => {
                    let key = SharedString::from(text.as_str());
                    software.dispatch_event(WindowEvent::KeyPressed { text: key.clone() });
                    for _ in 0..(*hold_frames).max(1) {
                        step_frame(recording, None)?;
                    }
                    software.dispatch_event(WindowEvent::KeyReleased { text: key });
                    step_frame(recording, None)?;
                }
                LiveAction::GameInput {
                    control,
                    hold_frames,
                } => {
                    controller
                        .borrow_mut()
                        .game_input(control, true, 1.0)
                        .map_err(HostError::Renderer)?;
                    controller
                        .borrow_mut()
                        .flush_game_input()
                        .map_err(HostError::Renderer)?;
                    for _ in 0..(*hold_frames).max(1) {
                        step_frame(recording, None)?;
                    }
                    controller
                        .borrow_mut()
                        .game_input(control, false, 0.0)
                        .map_err(HostError::Renderer)?;
                    controller
                        .borrow_mut()
                        .flush_game_input()
                        .map_err(HostError::Renderer)?;
                    step_frame(recording, None)?;
                }
                LiveAction::Screenshot { id } => {
                    let filename = format!("{id}.png");
                    step_frame(recording, Some(&config.output.join(&filename)))?;
                    screenshots.push(filename);
                }
                LiveAction::RecordStart => {
                    recording = true;
                }
                LiveAction::RecordStop => {
                    recording = false;
                }
            }
        }
    }

    let games_loaded = controller
        .borrow_mut()
        .model()
        .map(|m| m.library.games.len())
        .unwrap_or(0);

    // Clean shutdown
    let _ = controller.borrow_mut().leave_game();
    let _ = renderer.borrow_mut().teardown();
    let _ = adapter.window().hide();

    if let Some(recorder) = video {
        recorder.finish()?;
    }

    let report = HeadlessLiveReport {
        width: config.width,
        height: config.height,
        fps: config.fps,
        total_frames,
        recorded_frames,
        screenshots,
        video_out: config
            .video_out
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned()),
        games_loaded,
    };
    let _ = std::fs::write(
        config.output.join("report.json"),
        serde_json::to_vec_pretty(&report).unwrap_or_default(),
    );
    Ok(report)
}
