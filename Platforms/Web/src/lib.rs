#![cfg(target_arch = "wasm32")]
use serde_json::Value;
use slint::{ComponentHandle, ModelRc, SharedString};
use ui::*;
use wasm_bindgen::prelude::*;
thread_local! {static WINDOW: std::cell::OnceCell<ManagerWindow> = const { std::cell::OnceCell::new() };}
#[wasm_bindgen]
extern "C" {
    fn shinki(action: &str, arg: &str);
}
#[wasm_bindgen]
pub fn boot(language: &str, theme: &str, dark: bool) -> Result<(), JsValue> {
    let window = ManagerWindow::new().map_err(|e| JsValue::from_str(&e.to_string()))?;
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
    l.on_open_game_settings(|id| shinki("options", &id));
    let c = window.global::<Cores>();
    c.set_online_downloads(true);
    c.on_matches_terms(|s, q| {
        q.to_lowercase()
            .split_whitespace()
            .all(|t| s.to_lowercase().contains(t))
    });
    c.on_package_supports_engine(|_, e| e == "ethornell");
    c.on_refresh_sources(|| shinki("refresh", ""));
    c.on_install_online(|_, origin| shinki("install", &origin));
    c.on_uninstall(|_| shinki("uninstall", ""));
    c.on_add_source(|s| shinki("source", &s));
    c.on_remove_source(|s| shinki("forget", &s));
    c.on_toggle_source(|s, b| shinki(if b { "enable" } else { "disable" }, &s));
    c.on_update_all(|| shinki("update", ""));
    c.on_cancel_download(|_| shinki("cancel", ""));
    WINDOW.with(|w| {
        let _ = w.set(window.clone_strong());
    });
    window.run().map_err(|e| JsValue::from_str(&e.to_string()))
}
fn string(v: &Value, k: &str) -> SharedString {
    v[k].as_str().unwrap_or_default().into()
}
#[wasm_bindgen]
pub fn render(json: &str) {
    let Ok(v) = serde_json::from_str::<Value>(json) else {
        return;
    };
    WINDOW.with(|w| {
        let w = w.get().unwrap();
        let l = w.global::<Library>();
        let c = w.global::<Cores>();
        let ready = v["ready"] == true;
        let games = v["games"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| GameCard {
                id: string(g, "id"),
                title: string(g, "name"),
                subtitle: "BGI / Ethornell".into(),
                ready,
                missing_core: !ready,
                ..Default::default()
            })
            .collect::<Vec<_>>();
        l.set_total_count(games.len() as i32);
        l.set_games(ModelRc::from(games.as_slice()));
        l.set_query(string(&v, "query"));
        l.set_sort(string(&v, "sort"));
        let g = &v["selected"];
        l.set_selected_id(string(g, "id"));
        w.global::<Selection>().set_game(SelectedGame {
            id: string(g, "id"),
            title: string(g, "name"),
            folder_name: string(g, "name"),
            engine: "BGI / Ethornell".into(),
            engine_id: "ethornell".into(),
            emulator: "ethornell-rs".into(),
            emulator_id: "ethornell-rs".into(),
            launchable: ready,
            missing_core: !ready,
            ..Default::default()
        });
        if g.is_null() {
            l.set_detail_open(false)
        }
        let mut sources = Vec::new();
        let mut items = Vec::new();
        for s in v["sources"].as_array().unwrap() {
            let official = s["official"] == true;
            sources.push(CoreSource {
                id: string(s, "id"),
                url: string(s, "url"),
                name: string(s, "name"),
                official,
                enabled: s["enabled"] == true,
                status: string(s, "status"),
                error: string(s, "error"),
                core_count: i32::from(!s["version"].is_null()),
                ..Default::default()
            });
            if s["version"].is_null() {
                continue;
            }
            let installed = s["installed"] == true;
            items.push(CoreInfo {
                id: "ethornell-rs".into(),
                name: "BGI / Ethornell".into(),
                engine: "BGI".into(),
                engine_id: "ethornell".into(),
                version: string(s, "version"),
                state: if installed { "installed" } else { "available" }.into(),
                origin_id: string(s, "id"),
                origin_label: string(s, "name"),
                origin_kind: if official { "official" } else { "third-party" }.into(),
                removable: installed,
                replace_action: ready && !installed,
                update_version: string(s, "update"),
                download_phase: string(s, "phase"),
                download_progress: -1.,
                ..Default::default()
            });
        }
        c.set_sources(ModelRc::from(sources.as_slice()));
        c.set_items(ModelRc::from(items.as_slice()));
    });
}
