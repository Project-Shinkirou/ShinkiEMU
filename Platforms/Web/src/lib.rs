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
    l.on_cancel_prepare(|| shinki("cancel-scan", ""));
    l.on_select(|id| {
        navigate(|c| {
            c.select(&id);
            Ok(())
        })
    });
    l.on_launch(|id| shinki("play", &id));
    l.on_remove(|id| shinki("remove", &id));
    l.on_search(|q| navigate(|c| c.search(&q)));
    l.on_set_sort(|q| navigate(|c| c.set_library_sort(&q)));
    l.on_set_engine_filter(|v| navigate(|c| c.set_engine_filter(&v)));
    l.on_set_play_status_filter(|v| navigate(|c| c.set_play_status_filter(&v)));
    l.on_set_compat_filter(|v| navigate(|c| c.set_compatibility_filter(&v)));
    l.on_set_metadata_filter(|v| navigate(|c| c.set_metadata_filter(&v)));
    l.on_set_playability_filter(|v| navigate(|c| c.set_playability_filter(&v)));
    l.on_reset_filters(|| navigate(LibraryController::reset_library_filters));
    l.on_open_game_settings(|id| shinki("options", &id));
    let c = window.global::<Cores>();
    c.set_online_downloads(true);
    c.on_refresh_sources(|| shinki("refresh", ""));
    c.on_install_online(|id, origin| {
        shinki(
            "install",
            &serde_json::json!([id.as_str(), origin.as_str()]).to_string(),
        )
    });
    c.on_uninstall(|id| shinki("uninstall", &id));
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
    serde_json::to_string(&entries.into_values().collect::<Vec<_>>())
        .map_err(|e| e.to_string().into())
}
#[wasm_bindgen]
pub fn source_url(url: &str, existing: &str) -> Result<String, JsValue> {
    let sources: Vec<String> = serde_json::from_str(existing).map_err(|e| e.to_string())?;
    Ok(cores::admit_source(url, sources.iter().map(String::as_str))?.to_string())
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
) -> Result<Option<String>, JsValue> {
    let rows: Vec<RuntimeRelease> = serde_json::from_str(available).map_err(|e| e.to_string())?;
    let entry =
        cores::downloadable(&rows, TARGET, plugin).ok_or("SHINKI_EMU_CORE_NOT_AVAILABLE")?;
    entry.validate().map_err(|e| e.to_string())?;
    if let Some(installed) = release(&serde_json::from_str(current).map_err(|e| e.to_string())?) {
        if !cores::newer_release(entry, &installed.version, installed.identity.as_ref()) {
            return Ok(None);
        }
    }
    Ok(Some(
        serde_json::to_string(entry).map_err(|e| e.to_string())?,
    ))
}
fn candidate(hits: &[EngineDetection], installed: &[RuntimeRelease]) -> Option<Candidate> {
    choices(
        installed
            .iter()
            .flat_map(|e| e.runtime.implementations.iter().map(|i| (&e.runtime, i))),
        hits,
    )
    .into_iter()
    .next()
}
#[wasm_bindgen]
pub fn resolve_core(hits: &str, entries: &str) -> Option<String> {
    let hits = serde_json::from_str::<Vec<EngineDetection>>(hits).ok()?;
    let installed = serde_json::from_str::<Vec<Value>>(entries)
        .ok()?
        .iter()
        .filter_map(release)
        .collect::<Vec<_>>();
    let selected = candidate(&hits, &installed)?;
    installed
        .iter()
        .find(|e| {
            e.runtime
                .implementations
                .iter()
                .any(|i| i.plugin_id == selected.plugin_id)
        })
        .map(|e| e.plugin_id.clone())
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
        let installed = v["installed"]
            .as_array()
            .ok_or("invalid inventory")?
            .iter()
            .filter_map(release)
            .collect::<Vec<_>>();
        let library = &mut model.library;
        if let Some(scan) = v.get("scan").filter(|s| s.is_object()) {
            let directories = scan["checked"].as_u64().unwrap_or_default();
            let games = scan["found"].as_u64().unwrap_or_default();
            library.prepare_state = "importing".into();
            library.can_cancel_prepare = true;
            library.prepare_detail = import_progress(directories as usize, games as usize);
        }
        library.last_scan = string(&v, "lastScan");
        let nav = NAV.with_borrow(Clone::clone);
        library.sort = nav.library_sort.clone();
        library.query = nav.search_query.clone();
        library.selected_id = nav.selected_case_id.clone().unwrap_or_default();
        let terms = parse_search_terms(&library.query);
        let filters = nav.filters();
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
            let selected = candidate(&hits, &installed);
            let family = selected
                .as_ref()
                .map(|c| c.family_id.as_str())
                .or_else(|| hits.first().map(|h| h.family_id.as_str()))
                .unwrap_or_default();
            let engine = engine_families::label(family).unwrap_or_default();
            let plugin = selected.as_ref().map(|c| c.plugin_id.as_str());
            let id = string(game, "id");
            let title = string(game, "name");
            let mut record = GameRecord::scanned(
                id.clone(),
                title.clone(),
                string(game, "relative"),
                game["added"].as_i64().unwrap_or_default(),
            );
            record.family_id = (!family.is_empty()).then(|| family.into());
            let ready = selected.is_some();
            if !family.is_empty() && !library.engine_choices.iter().any(|e| e.id == family) {
                library.engine_choices.push(ChoiceViewModel {
                    id: family.into(),
                    label: engine.into(),
                });
            }
            let duration = game["duration"].as_i64().unwrap_or_default();
            let last = game["time"].as_i64();
            let stats = PlayStats {
                total_duration_ms: duration,
                last_played_unix_ms: last,
                session_count: game["sessions"].as_u64().unwrap_or_default() as u32,
            };
            let row = library_row(
                &record,
                &stats,
                v["now"].as_i64().unwrap_or_default(),
                ready,
                GameCardViewModel {
                    subtitle: engine.into(),
                    ..Default::default()
                },
            );
            if library.selected_id == id {
                model.selection.game = SelectedGameViewModel {
                    id: id.clone(),
                    title: title.clone(),
                    folder_name: title.clone(),
                    engine: engine.into(),
                    engine_id: family.into(),
                    emulator: plugin.unwrap_or_default().into(),
                    emulator_id: plugin.unwrap_or_default().into(),
                    play_time: row.0.play_time.clone(),
                    last_played: row.0.last_played.clone(),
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
                    game: &record,
                    title: &title,
                    folder_name: &title,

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
            rows.push(row);
        }
        sort_library(&mut rows, &library.sort);
        library.games = rows.into_iter().map(|r| r.0).collect();
        let cores = &mut model.cores;
        cores.online_downloads = true;
        for s in v["sources"].as_array().ok_or("invalid sources")? {
            let id = string(s, "id");
            let official = s["official"] == true;
            let enabled = s["enabled"] == true;
            let available: Vec<_> = s["entries"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(release)
                .collect();
            cores.sources.push(CoreSourceViewModel {
                id: id.clone(),
                url: string(s, "url"),
                name: string(s, "name"),
                official,
                enabled,
                status: string(s, "status"),
                error: string(s, "error"),
                core_count: available.len() as i32,
                ..Default::default()
            });
            let ids = available
                .iter()
                .chain(
                    installed
                        .iter()
                        .filter(|r| v["origins"][&r.plugin_id] == id),
                )
                .map(|r| r.plugin_id.as_str())
                .collect::<std::collections::BTreeSet<_>>();
            for plugin in ids {
                let current = installed.iter().find(|r| r.plugin_id == plugin);
                let active = current.filter(|_| v["origins"][plugin] == id);
                let next = available.iter().find(|r| enabled && r.plugin_id == plugin);
                let Some(row) = active.or(next) else { continue };
                let update = next.filter(|n| {
                    active.is_some() && cores::newer_release(n, &row.version, row.identity.as_ref())
                });
                cores.updates_available += i32::from(update.is_some());
                let mut card = CoreViewModel {
                    id: row.plugin_id.clone(),
                    version: core_card_version(&row.version, row.identity.as_ref()),
                    state: if active.is_some() {
                        "installed"
                    } else {
                        "available"
                    }
                    .into(),
                    origin_id: id.clone(),
                    origin_label: string(s, "name"),
                    origin_kind: if official { "official" } else { "third-party" }.into(),
                    removable: active.is_some(),
                    replace_action: active.is_none() && current.is_some(),
                    update_version: update.map(|n| n.version.clone()).unwrap_or_default(),
                    download: CoreDownloadViewModel {
                        phase: if s["loading"] == plugin {
                            "downloading".into()
                        } else {
                            String::new()
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                };
                cores::apply_runtime(&mut card, &row.runtime);
                cores::apply_upstream(&mut card, row.identity.as_ref());
                cores.items.push(card);
            }
        }
        cores.update_all_count = cores.updates_available;
        if model.selection.game.id.is_empty() {
            NAV.with_borrow_mut(|n| n.select(""));
            w.global::<Library>().set_detail_open(false)
        }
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
