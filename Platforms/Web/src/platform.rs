//! Slint signals and asynchronous host storage. Domain decisions stay in Manager.
use super::*;
use serde_json::json;
use std::cell::RefCell;
thread_local! {
    static BATCH:RefCell<Option<cores::CoreBatch>>=const{RefCell::new(None)};
    static CATALOG:RefCell<Option<documents::Catalog>>=const{RefCell::new(None)};
    static POSTERS:RefCell<std::collections::BTreeMap<String,Vec<String>>>=Default::default();
}
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_name=shinkiImage)]
    async fn read_image(key: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=shinkiFetchWork)]
    async fn request_work(request: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name=shinkiPoster)]
    fn poster(
        id: &str,
        kind: &str,
        src: &str,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        top: f32,
        bottom: f32,
        revision: i32,
    );
}
fn selected(op: &str, value: &str) {
    if let Some(id) = NAV.with_borrow(|nav| nav.selected_case_id.clone()) {
        shinki("metadata", &json!([id, op, value]).to_string());
    }
}
fn option(key: &str, value: Value) {
    shinki("preference", &json!([key, value]).to_string());
}
pub fn wire(w: &ManagerWindow) {
    let edit = |cmd: Value| shinki("effect", &cmd.to_string());
    use commands::*;
    bind_menu(w, |open| {
        shinki("session", if open { "pause" } else { "resume" })
    });
    bind_leave(w, || shinki("session", "leave"));
    bind_fullscreen(w, |full| {
        shinki("session", if full { "fullscreen" } else { "windowed" })
    });
    let weak = w.as_weak();
    bind_performance(w, move |show| {
        weak.unwrap().global::<Performance>().set_visible(show);
        option("performance", json!(show))
    });
    let wizard_window = w.as_weak();
    commands::bind_library(w, move |action| match action {
        LibraryAction::Prepare => shinki("rescan", ""),
        LibraryAction::CancelPrepare => shinki("cancel-scan", ""),
        LibraryAction::AddDirectory => shinki("add", ""),
        LibraryAction::Search(q) => navigate(|c| c.search(&q)),
        LibraryAction::SetSort(q) => navigate(|c| c.set_library_sort(&q)),
        LibraryAction::SetCompatFilter(v) => navigate(|c| c.set_compatibility_filter(&v)),
        LibraryAction::SetEngineFilter(v) => navigate(|c| c.set_engine_filter(&v)),
        LibraryAction::SetPlayabilityFilter(v) => navigate(|c| c.set_playability_filter(&v)),
        LibraryAction::SetMetadataFilter(v) => navigate(|c| c.set_metadata_filter(&v)),
        LibraryAction::SetPlayStatusFilter(v) => navigate(|c| c.set_play_status_filter(&v)),
        LibraryAction::ResetFilters => navigate(LibraryController::reset_library_filters),
        LibraryAction::Select(id) => navigate(|c| {
            c.select(&id);
            Ok(())
        }),
        LibraryAction::OpenGameSettings(id) => navigate(|c| {
            c.select(&id);
            Ok(())
        }),
        LibraryAction::Remove(id) => shinki("remove", &id),
    });
    commands::bind_selection(w, move |action| match action {
        SelectionAction::ChooseEmulator(plugin) => {
            let selected = NAV.with_borrow(|c| c.selected_case_id.clone());
            if let Some(id) = selected {
                shinki(
                    "binding",
                    &serde_json::json!([id, plugin.as_str()]).to_string(),
                )
            }
        }
        SelectionAction::PinRelease(id) => selected("pin", &id),
        SelectionAction::FetchReleases => selected("releases", ""),
        SelectionAction::SearchMetadata(q) => selected("search", &q),
        SelectionAction::AcceptMatch(id) => selected("accept", &id),
        SelectionAction::RefreshMetadata => selected("refresh", ""),
        SelectionAction::UnlinkMetadata => selected("unlink", ""),
    });
    commands::bind_game_settings(w, move |action| match action {
        GameSettingsAction::SetEmulator(plugin) => {
            host::change_game(json!(["plugin", plugin.as_str()]))
        }
        GameSettingsAction::SetRender(mode, width, height) => {
            host::change_game(json!(["render", mode.as_str(), width, height]))
        }
        GameSettingsAction::FieldChanged(key, value) => {
            host::change_game(json!(["field", key.as_str(), value.as_str()]))
        }
        GameSettingsAction::ResetField(key) => host::change_game(json!(["reset", key.as_str()])),
        GameSettingsAction::PickPath(key) => {
            if let Some(id) = NAV.with_borrow(|c| c.selected_case_id.clone()) {
                shinki(&key, &id)
            }
        }
        GameSettingsAction::ApplyRecommended => selected("preset", ""),
        GameSettingsAction::SetInputOverride(enabled) => {
            host::change_game(json!(["override", enabled]))
        }
    });
    commands::bind_settings(w, move |action| match action {
        SettingsAction::SetSensitiveCovers(b) => option("sensitive", json!(b)),
        SettingsAction::SetMetadataProvider(s) => option("provider", json!(s.as_str())),
        SettingsAction::SetGamepadEnabled(enabled) => host::change(|m| {
            m.gamepad_enabled = enabled;
            Ok(())
        }),
        SettingsAction::SetDeadzone(v) => host::change(|m| lifecycle::set_deadzone(m, &v)),
        SettingsAction::ResetBindings => host::change(lifecycle::reset_bindings),
        SettingsAction::AddRoot => shinki("add", ""),
        SettingsAction::RemoveRoot(id) => shinki("remove-root", &id),
        SettingsAction::RestoreGame(id) => shinki("restore", &id),
        SettingsAction::DeleteExcludedGame(id) => shinki("forget-game", &id),
    });
    commands::bind_cores(w, move |action| match action {
        CoresAction::InstallLocal => shinki("package", ""),
        CoresAction::InstallOnline(id, origin) => shinki(
            "install",
            &serde_json::json!([id.as_str(), origin.as_str()]).to_string(),
        ),
        CoresAction::AddSource(s) => shinki("source", &s),
        CoresAction::ToggleSource(s, b) => shinki(if b { "enable" } else { "disable" }, &s),
        CoresAction::RemoveSource(s) => shinki("forget", &s),
        CoresAction::RefreshSources => shinki("refresh", ""),
        CoresAction::ConfirmReplacement => shinki("confirm-replace", ""),
        CoresAction::CancelReplacement => shinki("cancel-replace", ""),
        CoresAction::UpdateAll => host::updates(),
        CoresAction::RetryFailed => shinki("retry-batch", ""),
        CoresAction::CancelDownload(_) => shinki("cancel", ""),
        CoresAction::CancelAll => shinki("cancel-batch", ""),
        CoresAction::DismissBatch => shinki("dismiss-batch", ""),
        CoresAction::Uninstall(id) => shinki("uninstall", &id),
        CoresAction::Diagnose(key) => shinki("diagnose", &key),
        CoresAction::SelectDefaults(id) => shinki("defaults", &id),
        CoresAction::DefaultFieldChanged(key, value) => shinki(
            "default-field",
            &json!([key.as_str(), value.as_str()]).to_string(),
        ),
        CoresAction::ResetDefaultField(key) => {
            shinki("default-field", &json!([key.as_str(), null]).to_string())
        }
        CoresAction::SetDefaultRender(mode, x, y) => {
            shinki("default-render", &json!([mode.as_str(), x, y]).to_string())
        }
    });
    commands::bind_onboarding(w, move |action| match action {
        OnboardingAction::AddRoot => shinki("add", ""),
        OnboardingAction::RemoveRoot(id) => shinki("remove-root", &id),
        OnboardingAction::Finish => wizard_window
            .unwrap()
            .global::<App>()
            .set_page("library".into()),
    });
    commands::bind_network(w, move |action| match action {
        NetworkAction::SyncNow => shinki("sync", ""),
    });
    commands::bind_filters(w, move |action| match action {
        FiltersAction::SetPreset(id) => edit(json!(["preset", id.as_str()])),
        FiltersAction::Restore => edit(json!(["restore"])),
        FiltersAction::SelectStage(i) => edit(json!(["select", i])),
        FiltersAction::AddStage(id) => edit(json!(["add", id.as_str()])),
        FiltersAction::RemoveStage(i) => edit(json!(["remove", i])),
        FiltersAction::MoveStage(i, j) => edit(json!(["move", i, j])),
        FiltersAction::FieldChanged(id, v) => edit(json!(["field", id.as_str(), v.as_str()])),
        FiltersAction::ResetParameters => edit(json!(["reset"])),
    });
    let l = w.global::<Library>();
    l.set_cover_loading(true);
    ui::set_cover_reader(|key| async move {
        let result = read_image(&key).await.ok()?;
        if result.is_null() || result.is_undefined() {
            return None;
        }
        let bytes = js_sys::Uint8Array::new(&result);
        (bytes.length() <= 8 * 1024 * 1024).then(|| bytes.to_vec())
    });
    l.on_present_poster(|id, kind, x, y, width, height, top, bottom, revision| {
        POSTERS.with_borrow(|urls| {
            let links = urls
                .get(id.as_str())
                .map(|entries| json!(entries).to_string())
                .unwrap_or_default();
            poster(
                &id, &kind, &links, x, y, width, height, top, bottom, revision,
            )
        })
    });
    l.on_hide_posters(|| shinki("hide-posters", ""));
    let settings = w.global::<Settings>();
    settings.set_log_level_configurable(true);
    bind_preferences(w, |pref| match pref {
        Preference::Depth(depth) => option("depth", json!(depth)),
        Preference::Output(s) => option("scaling", json!(s.as_str())),
        Preference::Log(s) => option("level", json!(s.as_str())),
        Preference::Presentation(s) => option("fps", json!(s.as_str())),
    });
    bind_logs(w, |key| shinki("logs", &key));
    bind_location(w, |key| shinki("open-path", &key));
    bind_restart(w, || shinki("reload", ""));
}
#[wasm_bindgen]
pub fn log_view(text: &str, count: i32) {
    WINDOW.with(|cell| {
        if let Some(a) = cell.get() {
            let logs = a.window().global::<Logs>();
            logs.set_text(text.into());
            logs.set_count(count);
            a.window().window().request_redraw();
        }
    })
}
pub fn apply(
    w: &ManagerWindow,
    v: &Value,
    nav: &LibraryController,
    model: &mut ManagerViewModel,
) -> Result<(), JsValue> {
    let posters = CATALOG.with_borrow(|db| {
        documents::project(v, nav, model, &host::CANVAS, TARGET, db.as_ref(), |ms| {
            host::local_time(ms as f64)
        })
    })?;
    POSTERS.set(posters);
    if let Some(view) = BATCH.with_borrow(|b| b.as_ref().map(|b| b.view(|_, _| 0.0))) {
        model.cores.batch = view
    }
    let opts = &v["options"];
    w.global::<Performance>()
        .set_visible(opts["performance"] == true);
    if w.global::<Session>().get_active() {
        model.session.phase = "running".into()
    }
    let supported = if v["gpu"] == true { WGSL } else { &[] };
    let note = if supported.is_empty() {
        "WebGPU unavailable"
    } else {
        "WebGPU · WGSL"
    };
    model.filters = effects::Chain::read(&opts["effects"]).view(supported, note)?;
    let s = w.global::<Settings>();
    s.set_scan_depth(
        opts["depth"]
            .as_u64()
            .unwrap_or(shinki_emu_probe::scan::DEFAULT_SCAN_DEPTH as u64)
            .to_string()
            .into(),
    );
    s.set_log_level(opts["level"].as_str().unwrap_or("info").into());
    s.set_output_scaling_gpu(v["gpu"] == true);
    s.set_output_scaling(opts["scaling"].as_str().unwrap_or("bilinear").into());
    s.set_presentation_limit(opts["fps"].as_str().unwrap_or("refresh-rate").into());
    let l = w.global::<Library>();
    l.set_poster_revision(l.get_poster_revision().wrapping_add(1));
    shinki("posters", &l.get_poster_revision().to_string());
    Ok(())
}
#[wasm_bindgen]
pub fn catalog(index: &[u8]) -> Result<String, JsValue> {
    let index = parse_metadata_index(index).map_err(|e| e.to_string())?;
    Ok(json!([
        index
            .file("compatibility-v5.json")
            .ok_or("missing compatibility")?,
        index.file("presets.json").ok_or("missing presets")?
    ])
    .to_string())
}
#[wasm_bindgen]
pub fn load_catalog(compat: &[u8], presets: &[u8]) -> Result<(), JsValue> {
    CATALOG.set(Some(documents::Catalog::parse(compat, presets)?));
    Ok(())
}
#[wasm_bindgen]
pub fn work_plan(data: &str, op: &str, value: &str, preferred: &str) -> Result<String, JsValue> {
    let game: Value = serde_json::from_str(data).map_err(|e| e.to_string())?;
    let work = works::Work::read(&game);
    let value = if op == "auto" {
        game["name"].as_str().unwrap_or_default()
    } else {
        value
    };
    Ok(work.plan(op, value, preferred)?.to_string())
}
#[wasm_bindgen]
pub async fn work_response(data: &str, request: &str) -> Result<String, JsValue> {
    let doc = serde_json::from_str(data).map_err(|e| e.to_string())?;
    let work = works::Work::read(&doc);
    let mut request: Value = serde_json::from_str(request).map_err(|e| e.to_string())?;
    async fn send(plan: Value) -> Result<Vec<u8>, String> {
        let raw = request_work(&plan.to_string()).await.map_err(|e| {
            e.as_string()
                .unwrap_or_else(|| "SHINKI_EMU_METADATA_NETWORK".into())
        })?;
        Ok(js_sys::Uint8Array::new(&raw).to_vec())
    }
    if request["op"] != "fetch" {
        let bytes = send(request.clone()).await?;
        request = work.clone().response(&request, &bytes)?;
        if request["op"] != "fetch" {
            return Ok(request.to_string());
        }
    }
    Ok(work.resolve(&request, send).await?.to_string())
}

const WGSL: &[&str] = &[
    "lanczos3",
    "scale2x",
    "xbrz2x",
    "xbrz3x",
    "xbrz4x",
    "fsr1",
    "deband",
    "sharp_bilinear",
];
#[wasm_bindgen]
pub fn effect_edit(current: &str, command: &str, gpu: bool) -> Result<String, JsValue> {
    let mut chain =
        effects::Chain::read(&serde_json::from_str(current).map_err(|e| e.to_string())?);
    chain.apply(
        &serde_json::from_str(command).map_err(|e| e.to_string())?,
        if gpu { WGSL } else { &[] },
    )?;
    Ok(json!(chain).to_string())
}
#[wasm_bindgen]
pub fn display_plan(options: &str) -> Result<String, JsValue> {
    let opts: Value = serde_json::from_str(options).map_err(|e| e.to_string())?;
    let passes = effects::Chain::read(&opts["effects"]).passes()?;
    let period = effects::presentation_interval_ns(opts["fps"].as_str().unwrap_or_default(), 0)
        as f64
        / 1_000_000.;
    Ok(json!({"passes":passes,"period":period,"scaling":opts["scaling"].as_str().unwrap_or("bilinear")}).to_string())
}

#[wasm_bindgen]
pub fn batch_event(event: &str, id: &str) -> Result<String, JsValue> {
    BATCH.with_borrow_mut(|slot| {
        match event {
            "start" => {
                *slot = Some(cores::CoreBatch::new(
                    serde_json::from_str(id).map_err(|e| e.to_string())?,
                ))
            }
            "dismiss" => *slot = None,
            "retry" => {
                return Ok(json!(
                    slot.as_ref()
                        .filter(|b| b.finished())
                        .map(|b| b.retry())
                        .unwrap_or_default()
                )
                .to_string());
            }
            _ => {
                if let Some(batch) = slot {
                    batch.record(id, event)
                }
            }
        }
        Ok(String::new())
    })
}
#[wasm_bindgen]
pub fn recommended(game: &str, plugin: &str, spec: &str) -> Result<String, JsValue> {
    let game = serde_json::from_str(game).map_err(|e| e.to_string())?;
    let spec = serde_json::from_str(spec).map_err(|e| e.to_string())?;
    CATALOG.with_borrow(|db| {
        Ok(db
            .as_ref()
            .ok_or("SHINKI_EMU_METADATA_NOT_FOUND")?
            .recommend(&game, plugin, &spec)?
            .to_string())
    })
}

#[wasm_bindgen]
pub fn session_menu(open: bool, title: &str, fullscreen: bool) {
    WINDOW.with(|cell| {
        if let Some(adapter) = cell.get() {
            let w = adapter.window();
            let s = w.global::<Session>();
            s.set_title(title.into());
            s.set_phase("running".into());
            s.set_active(open);
            s.set_fullscreen(fullscreen);
            s.set_menu_page("main".into());
            s.set_menu_open(open);
            if !open {
                s.set_frame(slint::Image::default())
            }
            w.window().request_redraw();
        }
    })
}
#[wasm_bindgen]
pub fn session_snapshot(width: u32, height: u32, rgba: &[u8]) {
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) * 4 != rgba.len() as u64 {
        return;
    }
    WINDOW.with(|cell| {
        if let Some(adapter) = cell.get() {
            let w = adapter.window();
            let s = w.global::<Session>();
            if !s.get_menu_open() {
                return;
            }
            s.set_output_aspect(width as f32 / height as f32);
            let data = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(
                rgba, width, height,
            );
            s.set_frame(slint::Image::from_rgba8(data));
            w.window().request_redraw();
        }
    })
}
#[wasm_bindgen]
pub fn presentation_stats(width: u32, height: u32, fps: u32, displayed: u32, fullscreen: bool) {
    WINDOW.with(|cell| {
        if let Some(adapter) = cell.get() {
            let w = adapter.window();
            w.global::<Session>().set_fullscreen(fullscreen);
            w.global::<Performance>().set_stats(PerformanceStats {
                display_resolution: format!("{width} × {height}").into(),
                game_fps: format!("{fps} FPS").into(),
                filter_fps: format!("{displayed} FPS").into(),
                ..Default::default()
            });
        }
    })
}
