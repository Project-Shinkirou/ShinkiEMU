//! Bind Manager decisions to the browser event loop and object store.
use super::*;
use serde_json::json;
use std::cell::RefCell;
thread_local! {
    static MAPPING:RefCell<InputMapping>=Default::default();
    static PAD:RefCell<Option<pad::StandardPad>>=const{RefCell::new(None)};
}
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=shinkiLocalTime)]
    pub fn local_time(ms: f64) -> String;
}

pub fn settings(
    window: &ManagerWindow,
    language: &str,
    theme: &str,
    appearance: &str,
    mapping: &str,
) {
    let app = window.global::<App>();
    let saved = serde_json::from_str::<AppearanceSettings>(appearance)
        .ok()
        .filter(|a| a.validate().is_ok())
        .unwrap_or_else(|| AppearanceSettings {
            theme_mode: match theme {
                "light" | "dark" => theme,
                _ => "system",
            }
            .into(),
            language: match language {
                "zh-CN" | "ja" | "en" => language,
                _ => "en",
            }
            .into(),
            ..Default::default()
        });
    i18n::apply(&saved.language);
    app.set_appearance(Appearance {
        language: saved.language.into(),
        theme_mode: saved.theme_mode.into(),
        density: saved.density.into(),
        cover_size: saved.cover_size.into(),
        view_mode: saved.view_mode.into(),
        reduce_motion: saved.reduce_motion,
        cover_badges: saved.cover_badges,
    });
    let weak = window.as_weak();
    commands::bind_appearance(window, move |settings, v| {
        if let Err(e) = settings.validate() {
            shinki("error", &e);
            return;
        }
        shinki("appearance", &json!(settings).to_string());
        i18n::apply(&v.language);
        weak.unwrap().global::<App>().set_appearance(v);
        shinki("draw", "");
    });
    MAPPING.set(
        serde_json::from_str::<InputMapping>(mapping)
            .ok()
            .filter(|m| m.validate().is_ok())
            .unwrap_or_default(),
    );
    window.global::<Settings>().on_extension_setting(|name,raw,reset|{
        shinki("extension-setting",&json!([name.as_str(),raw.as_str(),reset]).to_string());
    });
    pad::bind_overlay(window,MAPPING.with_borrow(Clone::clone),|portrait,keys|{
        let mut next=MAPPING.with_borrow(Clone::clone);
        if portrait {next.portrait_overlay=Some(keys)}else{next.overlay=keys;}
        if next.validate().is_ok(){
            shinki("mapping",&json!(next).to_string());
            MAPPING.set(next);
        }
    });
}

pub(super) fn change(update: impl FnOnce(&mut InputMapping) -> Result<(), String>) {
    let mut next = MAPPING.with_borrow(Clone::clone);
    if let Err(e) = update(&mut next).and_then(|_| next.validate()) {
        shinki("error", &e);
        return;
    }
    shinki("mapping", &json!(next).to_string());
    MAPPING.set(next);
    PAD.set(None);
    shinki("draw", "");
}
pub fn input_view(model: &mut SettingsViewModel) {
    MAPPING.with_borrow(|mapping| {
        model.gamepad_enabled = mapping.gamepad_enabled;
        model.deadzone = mapping.deadzone.as_str().into();
        model.bindings = lifecycle::binding_views(mapping);
    });
}
#[wasm_bindgen]
pub fn capture_key(key: &str) -> bool {
    WINDOW.with(|slot| {
        let Some(adapter) = slot.get() else {
            return false;
        };
        let game = adapter.window().global::<GameSettings>();
        let button = game.get_capture_button();
        if !button.is_empty() {
            if !key.is_empty() && input_key_code(key).is_none() {
                game.set_capture_hint(tr!("这个键不能用于映射").into());
                return true;
            }
            game.set_capture_button("".into());
            game.set_capture_hint("".into());
            change_game(json!(["bind", button.as_str(), key]));
            return true;
        }
        let settings = adapter.window().global::<Settings>();
        let button = settings.get_capture_button();
        if button.is_empty() {
            return false;
        }
        if !key.is_empty() && input_key_code(key).is_none() {
            settings.set_capture_hint(tr!("这个键不能用于映射").into());
            return true;
        }
        settings.set_capture_button("".into());
        settings.set_capture_hint("".into());
        change(|m| lifecycle::bind(m, &button, key));
        true
    })
}
#[wasm_bindgen]
pub fn sample_pad(buttons: u32, x: f32, y: f32, direct:bool) -> Option<String> {
    PAD.with_borrow_mut(|p| {
        let pad = p.get_or_insert_with(|| pad::StandardPad::new(MAPPING.with_borrow(Clone::clone)));
        let events = pad.sample(buttons, x, y);
        if direct && pad.direct_pad(){
            let raw=events.iter().filter_map(|e|Some((e.button?.port_index()?,e.pressed))).collect::<Vec<_>>();
            return Some(json!({"raw":raw}).to_string());
        }
        (!events.is_empty()).then(||json!(events.iter().filter(|e|!e.control.is_empty()).map(|e|(&e.control,e.pressed,e.button.map(|b|b.as_str()))).collect::<Vec<_>>()).to_string())
    })
}
fn parse(data: &str) -> Result<Value, JsValue> {
    serde_json::from_str(data).map_err(|e| e.to_string().into())
}
#[wasm_bindgen]
pub fn launch_plan(game: &str, entries: &str, defaults: Option<String>) -> Result<String, JsValue> {
    let game = parse(game)?;
    let installed = parse(entries)?
        .as_array()
        .ok_or("invalid inventory")?
        .iter()
        .filter_map(release)
        .collect::<Vec<_>>();
    let hits =
        serde_json::from_value::<Vec<EngineDetection>>(game["hits"].clone()).unwrap_or_default();
    let mut plan = persistence::prepare_launch(&game, &hits, &installed)?;
    let table = defaults
        .as_deref()
        .map(parse)
        .transpose()?
        .unwrap_or_default();
    let plugin = plan["plugin"].as_str().unwrap_or_default().to_owned();
    documents::configure_launch(&game, &mut plan, &table[&plugin])?;
    Ok(plan.to_string())
}
#[wasm_bindgen]
pub fn check_ready(active: bool, busy: bool, patching: bool) -> Result<(), JsValue> {
    lifecycle::ready(
        patching,
        || {
            if active {
                Err("SHINKI_EMU_FAMILY_SESSION_ALREADY_ACTIVE".into())
            } else {
                Ok(())
            }
        },
        busy,
    )
    .map_err(Into::into)
}
#[wasm_bindgen]
pub fn session_change(
    data: &str,
    id: &str,
    now: f64,
    event: &str,
    launch: &str,
) -> Result<String, JsValue> {
    Ok(
        persistence::session_change(&parse(data)?, id, now as i64, event, &parse(launch)?)?
            .to_string(),
    )
}

pub(super) fn change_game(change: Value) {
    if let Some(id) = NAV.with_borrow(|c| c.selected_case_id.clone()) {
        shinki("game-edit", &json!([id, change]).to_string())
    }
}
#[wasm_bindgen]
pub fn game_edit(game: &str, change: &str, entries: &str) -> Result<String, JsValue> {
    let game = parse(game)?;
    let change = parse(change)?;
    let mut patch = MAPPING.with_borrow(|m| persistence::setting_change(&game, &change, m))?;
    if change[0] == "plugin" {
        let installed = parse(entries)?
            .as_array()
            .ok_or("invalid inventory")?
            .iter()
            .filter_map(release)
            .collect::<Vec<_>>();
        let hits = serde_json::from_value::<Vec<EngineDetection>>(game["hits"].clone())
            .unwrap_or_default();
        let selected = lifecycle::installed_choices(&hits, &installed)
            .into_iter()
            .find(|c| change[1] == c.plugin_id)
            .ok_or("SHINKI_EMU_EMULATOR_SELECTION_INVALID")?;
        patch["family"] = json!(selected.family_id);
    }
    if change[0] == "render"
        && let Some(pref) = persistence::work_settings(&patch)?.render
    {
        render::validate_for(Some(&CANVAS), &pref)?;
    }
    Ok(patch.to_string())
}
#[wasm_bindgen]
pub fn activate_input(game: &str, extent: Option<String>) -> Result<(), JsValue> {
    let work = persistence::work_settings(&parse(game)?)?;
    let pref = extent
        .as_deref()
        .and_then(|data| serde_json::from_str(data).ok())
        .or(work.render)
        .unwrap_or(RenderPreference::Default);
    render::validate_for(Some(&CANVAS), &pref)?;
    RENDER.set(pref);
    PAD.set(Some(pad::StandardPad::new(
        work.input_mapping
            .unwrap_or_else(|| MAPPING.with_borrow(Clone::clone)),
    )));
    Ok(())
}

// Presentation surface only. The core owns its logical frame dimensions.
pub(super) const CANVAS: RenderSupport = RenderSupport {
    min: (1, 1),
    max: (4096, 4096),
    default: None,
    preserve_aspect: false,
};
thread_local! { static RENDER:std::cell::Cell<RenderPreference>=const{std::cell::Cell::new(RenderPreference::Default)}; }
#[wasm_bindgen]
pub fn backing_size(width: u32, height: u32) -> Result<Vec<u32>, JsValue> {
    let extent =
        render::resolve_render_extent(Some(&CANVAS), &RENDER.get(), (width, height), None)?
            .unwrap_or((width, height));
    Ok(vec![extent.0, extent.1])
}

thread_local! { static UPDATES:RefCell<Vec<(String,String)>>=const{RefCell::new(Vec::new())}; }
pub fn set_updates(items: &[CoreViewModel]) -> i32 {
    let targets = items
        .iter()
        .filter(|item| cores::batch_target(item, !item.download.phase.is_empty()))
        .map(|item| (item.id.clone(), item.origin_id.clone()))
        .collect::<Vec<_>>();
    let count = targets.len();
    UPDATES.set(targets);
    count as i32
}
pub fn updates() {
    let targets = UPDATES.with_borrow(|items| json!(items).to_string());
    shinki("update", &targets);
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace=crypto,js_name=randomUUID)]
    fn random_id() -> String;
}
#[wasm_bindgen]
pub fn import_rows(root: &str, now: f64, items: &str) -> Result<String, JsValue> {
    let items = serde_json::from_str(items).map_err(|e| e.to_string())?;
    Ok(json!(persistence::import_rows(root, now as i64, items, random_id)).to_string())
}

#[wasm_bindgen]
pub fn identify_archive(sources: &str, size: u32, digest: &str) -> Result<String, JsValue> {
    let sources: Vec<Value> = serde_json::from_str(sources).map_err(|e| e.to_string())?;
    Ok(json!(cores::identify_archive(
        &sources,
        TARGET,
        u64::from(size),
        digest
    )?)
    .to_string())
}

#[wasm_bindgen]
pub fn validate_save_path(path: &str) -> Result<(), JsValue> {
    persistence::validate_save_path(path).map_err(Into::into)
}
#[wasm_bindgen]
pub fn needs_save_write(
    base: Option<String>,
    current: Option<String>,
    desired: Option<String>,
) -> Result<bool, JsValue> {
    persistence::needs_save_write(base.as_deref(), current.as_deref(), desired.as_deref())
        .map_err(Into::into)
}
#[wasm_bindgen]
pub fn message(raw: &str) -> String {
    let notice = describe_error(raw);
    if notice.detail.is_empty() {
        notice.title
    } else {
        format!("{}\n{}", notice.title, notice.detail)
    }
}

thread_local! {
    static MENU_PAD: RefCell<pad::StandardPad>=RefCell::new(pad::StandardPad::new(InputMapping::default()));
    static HELD:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};
}
#[wasm_bindgen]
pub fn menu_pad(buttons: u32) {
    let events = MENU_PAD.with_borrow_mut(|pad| pad.sample(buttons, 0., 0.));
    if events.is_empty() {
        return;
    }
    WINDOW.with(|slot| {
        let Some(adapter) = slot.get() else { return };
        let w = adapter.window();
        let settings = w.global::<Settings>();
        if !settings.get_gamepad_enabled() {
            return;
        }
        HELD.with_borrow_mut(|held| {
            if pad::update_pad_state(held, &events) {
                adapter.set_pad_state(held)
            }
        });
        if settings.get_capture_button().is_empty()
            && w.global::<GameSettings>().get_capture_button().is_empty()
        {
            let keys = events
                .iter()
                .filter_map(|e| Some((pad::menu_key(e.button?)?, e.pressed)))
                .collect::<Vec<_>>();
            pad::dispatch_menu_keys(w, &keys);
        }
        w.window().request_redraw();
    })
}

/// The player canvas is a separate DOM layer. Keep edits in the common
/// Manager model while forwarding each contact independently.
#[wasm_bindgen]
pub fn overlay_edit(index:i32,operation:&str,x:f32,y:f32)->String {
    use slint::Model;
    WINDOW.with(|cell|{
        let Some(adapter)=cell.get() else{return "[]".into()};
        let session=adapter.window().global::<Session>();
        if !operation.is_empty(){session.invoke_edit_key(index,operation.into(),x,y);}
        let keys:Vec<_>=session.get_virtual_keys().iter().map(|key|json!({
            "command":key.command.as_str(),"label":key.label.as_str(),"x":key.x,"y":key.y,
            "size":key.size,"opacity":key.opacity
        })).collect();
        json!(keys).to_string()
    })
}

thread_local! {static HOLDS:RefCell<pad::KeyHolds<String,u32>>=Default::default();}
#[wasm_bindgen]
pub fn virtual_edge(source:String,code:u32,pressed:bool)->u32{
    HOLDS.with_borrow_mut(|keys|keys.transition(source,code,pressed).unwrap_or(0))
}
#[wasm_bindgen]
pub fn reset_virtual_keys()->Vec<u32>{
    HOLDS.with_borrow_mut(|keys|{let released=keys.targets();keys.clear();released})
}

#[wasm_bindgen]
pub fn plugin_fields(data:&str,key:&str,value:&str,reset:bool)->Result<String,JsValue>{
    let mut entries:Vec<plugin_settings::LocalExtension>=serde_json::from_str(data).map_err(|e|e.to_string())?;
    let result=if key.is_empty(){String::new()}else{
        let i=plugin_settings::change(&mut entries,key,(!reset).then_some(value))?;
        entries[i].configuration.to_string()
    };
    WINDOW.with(|cell|if let Some(adapter)=cell.get(){plugin_settings::present(adapter.window(),&entries)});
    Ok(result)
}

thread_local! { static CONTACTS: RefCell<pad::ContactRouter> = RefCell::default(); }

#[wasm_bindgen]
pub fn overlay_contact(index:usize, finger:i32, phase:u8, x:f32, y:f32)->Option<String>{
    use slint::Model;
    let phase=match phase{0=>pad::Phase::Down,1=>pad::Phase::Move,2=>pad::Phase::Up,_=>pad::Phase::Cancel};
    WINDOW.with(|cell|{
        let key=cell.get()?.window().global::<Session>().get_virtual_keys().row_data(index)?;
        let event=CONTACTS.with_borrow_mut(|router|router.route((index,finger),phase,key.command.as_str(),x,y,key.size))?;
        Some(match event{
            pad::TouchOutput::Stick(x,y)=>json!(["axis",x,y]),
            pad::TouchOutput::Menu=>json!(["menu"]),
            pad::TouchOutput::Key(_,pressed)=>json!(["key",key.command.as_str(),pressed]),
        }.to_string())
    })
}

#[wasm_bindgen]
pub fn clear_contacts(){
    CONTACTS.with_borrow_mut(|router|{router.reset();});
}

#[wasm_bindgen]
pub fn input_rule(source:&str)->Option<String>{
    PAD.with_borrow(|pad|pad.as_ref()?.mapping().remap.get(source).cloned())
}
