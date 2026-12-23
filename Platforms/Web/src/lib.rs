#![cfg(target_arch = "wasm32")]
use serde_json::Value;
mod host;
mod platform;
mod services;
mod tree;
use shinki_emu_manager_domain::*;
use shinki_emu_metadata::{RuntimeRelease, parse_catalog_for, parse_metadata_index};
use shinki_emu_probe::detection::EngineDetection;
use slint::ComponentHandle;
const TARGET: &str = "wasm32-unknown-unknown";
use ui::*;
use wasm_bindgen::prelude::*;
thread_local! {static NAV:std::cell::RefCell<LibraryController>=Default::default();}
fn navigate(action: impl FnOnce(&mut LibraryController) -> Result<(), String>) {
    match NAV.with_borrow_mut(action) {
        Ok(()) => shinki("draw", ""),
        Err(e) => shinki("error", &e),
    }
}
thread_local! {static WINDOW: std::cell::OnceCell<SlintManagerAdapter> = const { std::cell::OnceCell::new() };}
#[wasm_bindgen]
extern "C" {
    fn shinki(action: &str, arg: &str);
}
#[wasm_bindgen]
pub fn boot(
    language: &str,
    theme: &str,
    dark: bool,
    appearance: &str,
    mapping: &str,
) -> Result<(), JsValue> {
    let adapter = SlintManagerAdapter::new().map_err(|e| JsValue::from_str(&e.to_string()))?;
    let window = adapter.window().clone_strong();
    let app = window.global::<App>();
    app.set_web(true);
    app.set_version("Web".into());
    app.set_system_dark(dark);
    host::settings(&window, language, theme, appearance, mapping);
    platform::wire(&window);
    services::wire(&adapter);
    commands::bind_launch(&window, |id| shinki("play", &id));
    let c = window.global::<Cores>();
    c.set_online_downloads(true);
    WINDOW.with(|w| {
        let _ = w.set(adapter);
    });
    window.run().map_err(|e| JsValue::from_str(&e.to_string()))
}
#[wasm_bindgen]
pub fn repository_index(bytes: &[u8]) -> Result<String, JsValue> {
    let index = parse_metadata_index(bytes).map_err(|e| e.to_string())?;
    serde_json::to_string(index.file("cores.json").ok_or("missing cores.json")?)
        .map_err(|e| e.to_string().into())
}
#[wasm_bindgen]
pub fn repository_profiles(bytes: &[u8]) -> Result<String, JsValue> {
    let (catalog, portable) =
        shinki_emu_metadata::parse_portable_catalog(bytes, TARGET).map_err(|e| e.to_string())?;
    let entries = latest_releases(&catalog.entries, TARGET);
    serde_json::to_string(&(entries.into_values().collect::<Vec<_>>(), portable))
        .map_err(|e| e.to_string().into())
}
#[wasm_bindgen]
pub fn repository_entry(bytes: &[u8]) -> Result<String, JsValue> {
    let catalog = parse_catalog_for(bytes, TARGET).map_err(|e| e.to_string())?;
    let entries = latest_releases(&catalog.entries, TARGET);
    serde_json::to_string(&entries.into_values().collect::<Vec<_>>())
        .map_err(|e| e.to_string().into())
}
#[wasm_bindgen]
pub fn subscription(
    action: &str,
    id: &str,
    local: &str,
    rows: &str,
    origins: &str,
) -> Result<String, JsValue> {
    let rows: Vec<Value> = serde_json::from_str(rows).map_err(|e| e.to_string())?;
    let origins: Vec<String> = serde_json::from_str(origins).map_err(|e| e.to_string())?;
    Ok(cores::subscription(action, id, local, &rows, &origins)?.to_string())
}
fn release(v: &Value) -> Option<RuntimeRelease> {
    let row: RuntimeRelease = serde_json::from_value(v.clone()).ok()?;
    row.validate().ok()?;
    matches_target(&row, TARGET).then_some(row)
}
#[wasm_bindgen]
pub fn download_entry(
    plugin: &str,
    available: &str,
    current: &str,
    same_source: bool,
) -> Result<Option<String>, JsValue> {
    let rows: Vec<RuntimeRelease> = serde_json::from_str(available).map_err(|e| e.to_string())?;
    let entry =
        cores::downloadable(&rows, TARGET, plugin).ok_or("SHINKI_EMU_CORE_NOT_AVAILABLE")?;
    entry.validate().map_err(|e| e.to_string())?;
    let installed = release(&serde_json::from_str(current).map_err(|e| e.to_string())?);
    let replace = installed.as_ref().is_some_and(|old| {
        cores::requires_confirmation(same_source, false, old.sha256 == entry.sha256)
    });
    if let Some(installed) = installed.filter(|_| !replace) {
        if !cores::newer_release(entry, &installed.version, installed.identity.as_ref()) {
            return Ok(None);
        }
    }
    Ok(Some(
        serde_json::json!({"entry":entry,"replace":replace}).to_string(),
    ))
}
#[wasm_bindgen]
pub fn render(json: &str) -> Result<(), JsValue> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    WINDOW.with(|slot| {
        let adapter = slot.get().ok_or("Manager not ready")?;
        let w = adapter.window();
        let a = w.global::<App>().get_appearance();
        let mut model = ManagerViewModel::default();
        model.app.version = "Web".into();
        model.app.appearance = lifecycle::appearance_view(&lifecycle::appearance_settings(&a));
        host::input_view(&mut model.settings);
        let nav = NAV.with_borrow(Clone::clone);
        platform::apply(w, &v, &nav, &mut model)?;
        let cores = &mut model.cores;
        cores.update_all_count = host::set_updates(&cores.items);
        if model.selection.game.id.is_empty() {
            NAV.with_borrow_mut(|n| n.select(""));
            w.global::<Library>().set_detail_open(false)
        }
        services::project(&v, &mut model);
        adapter.apply(&model);
        // Worker replies arrive outside winit's event dispatch. Wake it even if
        // the user never moves the mouse after closing the folder picker.
        w.as_weak()
            .upgrade_in_event_loop(|window| window.window().request_redraw())
            .map_err(|e| e.to_string())?;
        Ok(())
    })
}

#[wasm_bindgen]
pub struct Package {
    files: std::collections::BTreeMap<String, Vec<u8>>,
}
#[wasm_bindgen]
impl Package {
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8], entry: &str) -> Result<Package, JsValue> {
        let entry: RuntimeRelease = serde_json::from_str(entry).map_err(|e| e.to_string())?;
        let files = shinki_emu_core_distribution::core_package::web_package(bytes, &entry)?;
        Ok(Self { files })
    }
    pub fn take(&mut self, name: &str) -> Result<Vec<u8>, JsValue> {
        self.files
            .remove(name)
            .ok_or_else(|| JsValue::from_str("missing package payload"))
    }
}

/// Commit selection only after the provider confirms its storage transaction.
#[wasm_bindgen]
pub fn finish_import(
    records: &str,
    found: usize,
    skipped: usize,
    errors: usize,
    limited: bool,
) -> Result<String, JsValue> {
    let rows: Vec<(String, bool)> = serde_json::from_str(records).map_err(|e| e.to_string())?;
    let mut batch = ImportBatch::default();
    for (id, new) in rows {
        batch.record([id], new)
    }
    NAV.with_borrow_mut(|c| c.select_import(&batch));
    let summary = ScanSummary {
        found,
        added: batch.added,
        skipped,
        io_errors: errors,
        limited,
        warnings: 0,
    };
    if found == 0 && !summary.incomplete() {
        return Ok(tr!("所选目录中未识别到游戏引擎，请选择原生游戏目录。").into());
    }
    Ok(summary.summary())
}
