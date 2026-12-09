//! Capture the real Manager Slint component with its software renderer, without
//! loading Manager storage, account services, native cores, or an OS window.
use crate::{Error, Result};
use clap::{Args, ValueEnum};
use serde::Deserialize;
use shinki_emu_manager_ui_slint as ui;
use slint::{
    ComponentHandle,
    platform::{
        EventLoopProxy, Platform, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{
    path::PathBuf,
    rc::Rc,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Page {
    Library,
    Cores,
    Patches,
    Settings,
}
impl Page {
    fn id(self) -> &'static str {
        match self {
            Self::Library => "library",
            Self::Cores => "cores",
            Self::Patches => "patches",
            Self::Settings => "settings",
        }
    }
    fn ui_page(self) -> &'static str {
        if matches!(self, Self::Patches) {
            "patch"
        } else {
            self.id()
        }
    }
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Theme {
    Dark,
    Light,
}
#[derive(Debug, Clone, Args)]
pub struct Arguments {
    #[arg(long, value_enum)]
    pub page: Page,
    #[arg(long, default_value = "zh-CN", value_parser = ["zh-CN", "zh-cn", "en", "ja"])]
    pub language: String,
    #[arg(long, value_enum, default_value = "dark")]
    pub theme: Theme,
    #[arg(long, default_value_t = 1600)]
    pub width: u32,
    #[arg(long, default_value_t = 1000)]
    pub height: u32,
    #[arg(long)]
    pub output: PathBuf,
    /// Optional synthetic dataset JSON. No Manager database is opened.
    #[arg(long)]
    pub demo_data: Option<PathBuf>,
    #[arg(long, default_value = "appearance", value_parser = ["appearance", "system", "library-roots", "network", "translation", "input", "updates", "about"])]
    pub settings_category: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemoData {
    games: Vec<DemoGame>,
    #[serde(default)]
    roots: Vec<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    build: Option<String>,
    #[serde(default)]
    cores: Option<Vec<DemoCore>>,
    #[serde(default)]
    engines: Vec<DemoChoice>,
    #[serde(default)]
    updates_available: i32,
    #[serde(default)]
    update_all_count: i32,
    #[serde(default)]
    patch_game_index: Option<usize>,
    #[serde(default)]
    patch_step: Option<i32>,
    #[serde(default)]
    patch_recipes: Vec<DemoRecipe>,
    #[serde(default)]
    metadata_provider: Option<String>,
    #[serde(default)]
    effective_metadata_provider: Option<String>,
    #[serde(default)]
    compat_summary: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemoGame {
    title: String,
    description: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    cover_uri: String,
    #[serde(default)]
    ready: Option<bool>,
    #[serde(default)]
    problem: Option<String>,
    #[serde(default)]
    play_time: String,
    #[serde(default)]
    last_played: String,
    #[serde(default)]
    compat: String,
    #[serde(default)]
    linked: bool,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemoCore {
    id: String,
    name: String,
    #[serde(default)]
    engine_id: String,
    engine: String,
    #[serde(default)]
    version: String,
    #[serde(default = "default_available")]
    state: String,
    #[serde(default = "default_online")]
    source: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    extensions: Vec<String>,
    #[serde(default)]
    update_version: String,
    #[serde(default)]
    removable: bool,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemoChoice {
    id: String,
    label: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DemoRecipe {
    id: String,
    title: String,
    #[serde(default)]
    recommended: bool,
}
fn default_available() -> String {
    "available".into()
}
fn default_online() -> String {
    "online".into()
}
impl Default for DemoData {
    fn default() -> Self {
        Self {
            games: vec![
                DemoGame {
                    title: "ShinkiEMU UI Sample".into(),
                    description: "Synthetic interface example · no game assets".into(),
                    version: String::new(),
                    cover_uri: String::new(),
                    ready: None,
                    problem: None,
                    play_time: String::new(),
                    last_played: String::new(),
                    compat: String::new(),
                    linked: false,
                },
                DemoGame {
                    title: "The Paper Observatory".into(),
                    description: "Self-authored demo entry · no game executable".into(),
                    version: String::new(),
                    cover_uri: String::new(),
                    ready: None,
                    problem: None,
                    play_time: String::new(),
                    last_played: String::new(),
                    compat: String::new(),
                    linked: false,
                },
                DemoGame {
                    title: "A Quiet Afternoon".into(),
                    description: "Self-authored demo entry · no game executable".into(),
                    version: String::new(),
                    cover_uri: String::new(),
                    ready: None,
                    problem: None,
                    play_time: String::new(),
                    last_played: String::new(),
                    compat: String::new(),
                    linked: false,
                },
            ],
            roots: vec!["C:/ShinkiEMU/Demo".into()],
            version: None,
            build: None,
            cores: None,
            engines: Vec::new(),
            updates_available: 0,
            update_all_count: 0,
            patch_game_index: None,
            patch_step: None,
            patch_recipes: Vec::new(),
            metadata_provider: None,
            effective_metadata_provider: None,
            compat_summary: None,
        }
    }
}

type UiJob = Box<dyn FnOnce() + Send>;
static UI_JOBS: Mutex<Vec<UiJob>> = Mutex::new(Vec::new());

struct SoftwareProxy;
impl EventLoopProxy for SoftwareProxy {
    fn quit_event_loop(&self) -> std::result::Result<(), slint::EventLoopError> {
        Ok(())
    }
    fn invoke_from_event_loop(
        &self,
        event: UiJob,
    ) -> std::result::Result<(), slint::EventLoopError> {
        UI_JOBS.lock().expect("ui job queue").push(event);
        Ok(())
    }
}
fn drain_ui_jobs() {
    let jobs = std::mem::take(&mut *UI_JOBS.lock().expect("ui job queue"));
    for job in jobs {
        job();
    }
}

struct SoftwarePlatform {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}
impl Platform for SoftwarePlatform {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(SoftwareProxy))
    }
}

pub fn run_cli(args: Arguments) -> std::process::ExitCode {
    match run(args) {
        Ok(capture) => {
            println!(
                "{}",
                serde_json::to_string(&capture).expect("serializable capture")
            );
            std::process::ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::ExitCode::from(error.exit_code())
        }
    }
}

pub fn run(args: Arguments) -> Result<crate::capture::Capture> {
    if !(360..=8192).contains(&args.width) || !(360..=8192).contains(&args.height) {
        return Err(Error::Run(
            "UI dimensions must be in 360..=8192 at DPR 1".into(),
        ));
    }
    let data = args
        .demo_data
        .as_ref()
        .map(|path| -> Result<DemoData> { Ok(serde_json::from_slice(&std::fs::read(path)?)?) })
        .transpose()?
        .unwrap_or_default();
    let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(SoftwarePlatform {
        window: software.clone(),
        start: Instant::now(),
    }))
    .map_err(|error| Error::Run(error.to_string()))?;
    let adapter = ui::SlintManagerAdapter::new().map_err(|error| Error::Run(error.to_string()))?;
    let language = if args.language == "zh-cn" {
        "zh-CN"
    } else {
        &args.language
    };
    ui::i18n::apply(language);
    let mut model = ui::ManagerViewModel::default();
    model.app.version = data
        .version
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").into());
    model.app.build = data
        .build
        .unwrap_or_else(|| "Headless UI demo · synthetic data".into());
    model.app.appearance.language = language.into();
    model.app.appearance.theme_mode = match args.theme {
        Theme::Dark => "dark",
        Theme::Light => "light",
    }
    .into();
    model.app.appearance.reduce_motion = true;
    model.library.prepare_state = "ready".into();
    model.library.can_refresh = true;
    model.settings.roots = data.roots;
    if let Some(provider) = data.metadata_provider {
        model.settings.metadata_provider = provider;
    }
    if let Some(effective) = data.effective_metadata_provider {
        model.settings.effective_metadata_provider = effective;
    } else {
        model.settings.effective_metadata_provider = if language == "zh-CN" {
            "nextmoe".into()
        } else {
            "vndb".into()
        };
    }
    if let Some(summary) = data.compat_summary {
        model.settings.compat_summary = summary;
    }
    let has_covers = data.games.iter().any(|g| !g.cover_uri.is_empty());
    for (index, game) in data.games.into_iter().enumerate() {
        let id = format!("demo-{index}");
        let ready = game.ready.unwrap_or(false);
        let problem = game.problem.unwrap_or_else(|| {
            if ready {
                String::new()
            } else {
                "UI demo".into()
            }
        });
        model.library.games.push(ui::GameCardViewModel {
            id: id.clone(),
            title: game.title.clone(),
            subtitle: game.description.clone(),
            version: game.version,
            cover_uri: game.cover_uri.clone(),
            ready,
            problem,
            play_time: game.play_time,
            last_played: game.last_played,
            compat: game.compat,
            ..Default::default()
        });
        model.patch.games.push(ui::PatchGameViewModel {
            id,
            title: game.title,
            subtitle: game.description,
            cover_uri: game.cover_uri,
            linked: game.linked,
        });
    }
    if let Some(idx) = data.patch_game_index
        && let Some(pg) = model.patch.games.get(idx).cloned()
    {
        model.patch.game = pg;
    }
    if let Some(step) = data.patch_step {
        model.patch.state.step = step;
    }
    model.patch.recipes = data
        .patch_recipes
        .into_iter()
        .map(|r| ui::RecipeViewModel {
            id: r.id,
            title: r.title,
            recommended: r.recommended,
        })
        .collect();
    if let Some(cores) = data.cores {
        model.cores.items = cores
            .into_iter()
            .map(|c| ui::CoreViewModel {
                engines: vec![ui::CoreEngineViewModel {
                    family_id: c.engine_id.clone(),
                    name: c.engine.clone(),
                    implementations: vec![ui::CoreImplementationViewModel {
                        id: c.id.clone(),
                        confirmed: true,
                        capabilities: c.capabilities,
                        extensions: c.extensions,
                    }],
                }],
                id: c.id,
                name: c.name,
                engine_id: c.engine_id,
                engine: c.engine,
                version: c.version,
                state: c.state,
                source: c.source,
                message: c.message,
                update_version: c.update_version,
                removable: c.removable,
                ..Default::default()
            })
            .collect();
    } else {
        for (id, name, engine) in [
            ("rfvp", "RFVP", "FVP"),
            ("siglus_rs", "Siglus", "SiglusEngine"),
            ("shinki.emu.musica", "Musica", "Musica"),
            ("shinki.emu.cmvs", "CMVS", "CMVS"),
        ] {
            model.cores.items.push(ui::CoreViewModel {
                id: id.into(),
                name: name.into(),
                engine: engine.into(),
                state: "available".into(),
                source: "online".into(),
                message: "Synthetic catalog preview".into(),
                ..Default::default()
            });
        }
    }
    model.cores.engines = data
        .engines
        .into_iter()
        .map(|e| ui::ChoiceViewModel {
            id: e.id,
            label: e.label,
        })
        .collect();
    model.cores.updates_available = data.updates_available;
    model.cores.update_all_count = data.update_all_count;
    // Online core catalog preview; independent of Manager build features.
    model.cores.online_downloads = true;
    adapter
        .window()
        .global::<ui::App>()
        .set_page(args.page.ui_page().into());
    adapter
        .window()
        .global::<ui::App>()
        .set_settings_category(args.settings_category.into());
    adapter
        .window()
        .global::<ui::Library>()
        .set_cover_loading(has_covers);
    adapter.apply(&model);
    let size = slint::PhysicalSize::new(args.width, args.height);
    software.set_size(size);
    software.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: 1.0 });
    software.dispatch_event(WindowEvent::Resized {
        size: slint::LogicalSize::new(args.width as f32, args.height as f32),
    });
    adapter
        .window()
        .show()
        .map_err(|error| Error::Run(error.to_string()))?;
    let mut pixels =
        vec![slint::Rgb8Pixel { r: 0, g: 0, b: 0 }; args.width as usize * args.height as usize];
    // Instantiate lazy page components, drain async cover decode completions, and settle bindings.
    let max_frames = if has_covers { 180 } else { 4 };
    let mut idle_streak = 0_u32;
    for frame in 0..max_frames {
        drain_ui_jobs();
        slint::platform::update_timers_and_animations();
        software.request_redraw();
        software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, args.width as usize);
        });
        if has_covers {
            let idle = UI_JOBS.lock().expect("ui job queue").is_empty();
            if frame >= 30 && idle && !software.window().has_active_animations() {
                idle_streak += 1;
                if idle_streak >= 8 {
                    break;
                }
            } else {
                idle_streak = 0;
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    }
    let mut rgba = Vec::with_capacity(pixels.len() * 4);
    for pixel in pixels {
        rgba.extend_from_slice(&[pixel.r, pixel.g, pixel.b, 255]);
    }
    let id = format!("{}-{}", args.page.id(), language);
    let capture = crate::capture::save_rgba(&rgba, args.width, args.height, &id, 0, &args.output)?;
    std::fs::write(
        args.output.join(format!("{id}.source.json")),
        serde_json::to_vec_pretty(&serde_json::json!({
            "component":"shinki-emu-manager-ui-slint::ManagerWindow", "renderer":"Slint software", "dpr":1,
            "language":language,"theme":model.app.appearance.theme_mode,
            "data":if args.demo_data.is_some() { "Caller-supplied display-only dataset; no image paths, account or user library" } else { "Self-authored synthetic UI entries; no commercial assets, account or user library" },
            "license":if args.demo_data.is_some() { "Caller-supplied; not asserted by the runner" } else { "MIT OR Apache-2.0" },
        }))?,
    )?;
    adapter
        .window()
        .hide()
        .map_err(|error| Error::Run(error.to_string()))?;
    Ok(capture)
}
