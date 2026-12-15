#![cfg(target_arch = "wasm32")]
use serde_json::Value;
mod tree;
use shinki_emu_manager_domain::*;
use shinki_emu_metadata::{RuntimeRelease, parse_core_repository, parse_metadata_index};
use shinki_emu_probe::{detection::EngineDetection, engine_families};
use slint::ComponentHandle;
const TARGET: &str = "wasm32-unknown-unknown";
use ui::*;
use wasm_bindgen::prelude::*;
thread_local! {static WINDOW: std::cell::OnceCell<SlintManagerAdapter> = const { std::cell::OnceCell::new() };}
#[wasm_bindgen]
extern "C" {
    fn shinki(action: &str, arg: &str);
}
#[wasm_bindgen]
pub fn boot(language: &str, theme: &str, dark: bool) -> Result<(), JsValue> {
    let adapter = SlintManagerAdapter::new().map_err(|e| JsValue::from_str(&e.to_string()))?;
    let window = adapter.window().clone_strong();
    let app = window.global::<App>();
    app.set_web(true);
    app.set_version("Web • Experimental".into());
    app.set_system_dark(dark);
    i18n::apply(language);
    app.set_appearance(Appearance {
        language: language.into(),
        theme_mode: theme.into(),
        ..app.get_appearance()
    });
    let weak = window.as_weak();
    app.on_appearance_changed(move |v| {
        i18n::apply(&v.language);
        shinki("theme", &v.theme_mode);
        shinki("language", &v.language);
        weak.unwrap().global::<App>().set_appearance(v)
    });
    let l = window.global::<Library>();
    l.on_add_directory(|| shinki("add", ""));
    l.on_prepare(|| shinki("add", ""));
    l.on_select(|id| shinki("select", &id));
    l.on_launch(|id| shinki("play", &id));
    l.on_remove(|id| shinki("remove", &id));
    l.on_search(|q| shinki("search", &q));
    l.on_set_sort(|q| shinki("sort", &q));
    l.on_set_engine_filter(|id| shinki("filter:engine", &id));
    l.on_set_play_status_filter(|id| shinki("filter:play_status", &id));
    l.on_set_compat_filter(|id| shinki("filter:compat", &id));
    l.on_set_metadata_filter(|id| shinki("filter:metadata", &id));
    l.on_set_playability_filter(|id| shinki("filter:playability", &id));
    l.on_reset_filters(|| shinki("reset", ""));
    l.on_open_game_settings(|id| shinki("options", &id));
    let c = window.global::<Cores>();
    c.set_online_downloads(true);
    c.on_refresh_sources(|| shinki("refresh", ""));
    c.on_install_online(|_, origin| shinki("install", &origin));
    c.on_uninstall(|_| shinki("uninstall", ""));
    c.on_add_source(|s| shinki("source", &s));
    c.on_remove_source(|s| shinki("forget", &s));
    c.on_toggle_source(|s, b| shinki(if b { "enable" } else { "disable" }, &s));
    c.on_update_all(|| shinki("update", ""));
    c.on_cancel_download(|_| shinki("cancel", ""));
    WINDOW.with(|w| {
        let _ = w.set(adapter);
    });
    window.run().map_err(|e| JsValue::from_str(&e.to_string()))
}
fn string(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or_default().to_owned()
}
#[wasm_bindgen]
pub fn repository_index(bytes: &[u8]) -> Result<String, JsValue> {
    let index = parse_metadata_index(bytes).map_err(|e| e.to_string())?;
    serde_json::to_string(index.file("cores.json").ok_or("missing cores.json")?)
        .map_err(|e| e.to_string().into())
}
#[wasm_bindgen]
pub fn repository_entry(bytes: &[u8]) -> Result<String, JsValue> {
    let catalog = parse_core_repository(bytes).map_err(|e| e.to_string())?;
    let entries = latest_releases(&catalog.entries, TARGET);
    serde_json::to_string(&entries.get("ethornell-rs")).map_err(|e| e.to_string().into())
}
#[wasm_bindgen]
pub fn source_url(url: &str) -> Result<String, JsValue> {
    shinki_emu_metadata::canonical_core_source(url)
        .map(|v| v.to_string())
        .map_err(|e| e.to_string().into())
}
fn release(v: &Value) -> Option<RuntimeRelease> {
    let row: RuntimeRelease = serde_json::from_value(v.clone()).ok()?;
    row.validate().ok()?;
    matches_target(&row, TARGET).then_some(row)
}
#[wasm_bindgen]
pub fn newer(left: &str, right: &str) -> Result<bool, JsValue> {
    let parse = |s: &str| serde_json::from_str::<RuntimeRelease>(s).map_err(|e| e.to_string());
    let (a, b) = (parse(left)?, parse(right)?);
    Ok(release_order(
        (&a.version, a.identity.as_ref()),
        (&b.version, b.identity.as_ref()),
    )
    .is_gt())
}
fn candidate(hits: &[EngineDetection], core: Option<&RuntimeRelease>) -> Option<Candidate> {
    let runtime = &core?.runtime;
    choices(runtime.implementations.iter().map(|i| (runtime, i)), hits)
        .into_iter()
        .next()
}
#[wasm_bindgen]
pub fn runnable(hits: &str, entry: &str) -> bool {
    let Ok(hits) = serde_json::from_str::<Vec<EngineDetection>>(hits) else {
        return false;
    };
    let Ok(entry) = serde_json::from_str::<Value>(entry) else {
        return false;
    };
    candidate(&hits, release(&entry).as_ref()).is_some()
}
#[wasm_bindgen]
pub fn render(json: &str) -> Result<(), JsValue> {
    let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    WINDOW.with(|slot| {
        let adapter = slot.get().ok_or("Manager not ready")?;
        let w = adapter.window();
        let a = w.global::<App>().get_appearance();
        let mut model = ManagerViewModel::default();
        model.app.version = "Web • Experimental".into();
        model.app.appearance = AppearanceViewModel {
            theme_mode: a.theme_mode.into(),
            language: a.language.into(),
            density: a.density.into(),
            cover_size: a.cover_size.into(),
            view_mode: a.view_mode.into(),
            reduce_motion: a.reduce_motion,
            cover_badges: a.cover_badges,
        };
        let installed = release(&v["installed"]);
        let library = &mut model.library;
        library.sort = string(&v, "sort");
        library.query = string(&v, "query");
        library.selected_id = string(&v, "selected");
        let terms = parse_search_terms(&library.query);
        let f = &v["filters"];
        let get = |name: &str| f[name].as_str().unwrap_or("all");
        let filters = shinki_emu_manager_domain::Filters {
            engine: f["engine"].as_str().unwrap_or_default(),
            compatibility: get("compat"),
            play_status: get("play_status"),
            metadata: get("metadata"),
            playability: get("playability"),
        };
        library.active_filter_count = filters.count();
        library.compat_filter = filters.compatibility.into();
        library.engine_filter = filters.engine.into();
        library.metadata_filter = filters.metadata.into();
        library.play_status_filter = filters.play_status.into();
        library.playability_filter = filters.playability.into();
        let mut rows = Vec::new();
        for game in v["games"].as_array().ok_or("invalid library")? {
            library.total_count += 1;
            let hits = serde_json::from_value::<Vec<EngineDetection>>(game["hits"].clone())
                .unwrap_or_default();
            let selected = candidate(&hits, installed.as_ref());
            let family = selected
                .as_ref()
                .map(|c| c.family_id.as_str())
                .or_else(|| hits.first().map(|h| h.family_id.as_str()))
                .unwrap_or_default();
            let engine = engine_families::label(family).unwrap_or_default();
            let plugin = selected.as_ref().map(|c| c.plugin_id.as_str());
            let id = string(game, "id");
            let title = string(game, "name");
            let ready = selected.is_some();
            if !family.is_empty() && !library.engine_choices.iter().any(|e| e.id == family) {
                library.engine_choices.push(ChoiceViewModel {
                    id: family.into(),
                    label: engine.into(),
                });
            }
            let duration = game["duration"].as_i64().unwrap_or_default();
            let last = game["time"].as_i64();
            let play_time = human_duration(duration);
            let last_played = last
                .map(|t| human_relative(t, v["now"].as_i64().unwrap_or(t)))
                .unwrap_or_default();
            if library.selected_id == id {
                model.selection.game = SelectedGameViewModel {
                    id: id.clone(),
                    title: title.clone(),
                    folder_name: title.clone(),
                    engine: engine.into(),
                    engine_id: family.into(),
                    emulator: plugin.unwrap_or_default().into(),
                    emulator_id: plugin.unwrap_or_default().into(),
                    play_time: play_time.clone(),
                    last_played: last_played.clone(),
                    launchable: ready,
                    missing_core: !ready,
                    ..Default::default()
                };
            }
            if !filters.includes(
                (!family.is_empty()).then_some(family),
                &hits,
                false,
                duration,
                last,
                "",
            ) || !filters.playable(&hits, ready, ready)
            {
                continue;
            }
            if !matches_game_query(
                &GameSearchContext {
                    game_id: &id,
                    original_title: &title,
                    title: &title,
                    folder_name: &title,
                    family_id: Some(family),
                    detections: &hits,
                    engine_label: engine,
                    emulator: plugin,
                    emulator_label: plugin.unwrap_or_default(),
                    candidate_labels: &[],
                    records: &[],
                    linked: &[],
                    pinned: None,
                },
                &terms,
            ) {
                continue;
            }
            rows.push((
                GameCardViewModel {
                    id,
                    title,
                    play_time,
                    last_played,
                    subtitle: engine.into(),
                    missing_core: !ready,
                    ready,
                    ..Default::default()
                },
                duration,
                last,
            ));
        }
        sort_library(&mut rows, &library.sort);
        library.games = rows.into_iter().map(|r| r.0).collect();
        let cores = &mut model.cores;
        cores.online_downloads = true;
        for s in v["sources"].as_array().ok_or("invalid sources")? {
            let id = string(s, "id");
            let official = s["official"] == true;
            let enabled = s["enabled"] == true;
            let available = release(&s["entry"]);
            cores.sources.push(CoreSourceViewModel {
                id: id.clone(),
                url: string(s, "url"),
                name: string(s, "name"),
                official,
                enabled,
                status: string(s, "status"),
                error: string(s, "error"),
                core_count: i32::from(available.is_some()),
                ..Default::default()
            });
            let active = installed.as_ref().filter(|_| v["origin"] == id);
            let next = available.as_ref().filter(|_| enabled);
            let Some(row) = active.or(next) else { continue };
            let Some(implementation) = row.runtime.implementations.first() else {
                continue;
            };
            let family = &implementation.family_id;
            let update = next.filter(|n| active.is_some() && order_releases(n, row).is_gt());
            cores.updates_available += i32::from(update.is_some());
            cores.items.push(CoreViewModel {
                id: row.plugin_id.clone(),
                name: row.runtime.display_name.clone(),
                engine: engine_families::label(family).unwrap_or_default().into(),
                engine_id: family.clone(),
                engine_ids: vec![family.clone()],
                version: core_card_version(&row.version, row.identity.as_ref()),
                state: if active.is_some() {
                    "installed"
                } else {
                    "available"
                }
                .into(),
                origin_id: id,
                origin_label: string(s, "name"),
                origin_kind: if official { "official" } else { "third-party" }.into(),
                removable: active.is_some(),
                replace_action: active.is_none() && installed.is_some(),
                update_version: update.map(|n| n.version.clone()).unwrap_or_default(),
                download: CoreDownloadViewModel {
                    phase: string(s, "phase"),
                    ..Default::default()
                },
                ..Default::default()
            });
        }
        cores.update_all_count = cores.updates_available;
        if library.selected_id.is_empty() {
            w.global::<Library>().set_detail_open(false)
        }
        adapter.apply(&model);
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
