//! Browser services for the shared Manager. Secret data never enters the
//! library snapshot, a game worker, an error report, or the settings document.
use super::*;
use commands::ProviderAction;
use serde::{Deserialize, Serialize};
use serde_json::json;
use shinki_emu_translation::{self as api, TranslationRequest};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
};
use translation::{ProviderBook, ProviderSecrets};
use wasm_bindgen_futures::spawn_local;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_name=shinkiUnlock)]
    async fn unlock() -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=shinkiCommitVault)]
    async fn seal(value: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch,js_name=shinkiService)]
    async fn http(plan: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_name=shinkiProduct)]
    fn product() -> String;
    #[wasm_bindgen(js_name=shinkiUpdateSettings)]
    fn update_settings() -> String;
    #[wasm_bindgen(js_name=shinkiUtc)]
    fn utc() -> String;
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Vault {
    book: ProviderBook,
    enabled: bool,
    keys: Keys,
    bangumi: Option<String>,
}
#[derive(Default, Clone, Serialize, Deserialize)]
struct Keys(RefCell<BTreeMap<String, String>>);
impl ProviderSecrets for Keys {
    fn store(&self, k: &str, v: &str) -> Result<(), String> {
        self.0.borrow_mut().insert(k.to_owned(), v.to_owned());
        Ok(())
    }
    fn resolve(&self, k: &str) -> Result<String, String> {
        self.0
            .borrow()
            .get(k)
            .cloned()
            .ok_or_else(|| "SHINKI_EMU_TRANSLATION_SECRET_REQUIRED".into())
    }
    fn delete(&self, k: &str) -> Result<(), String> {
        self.0.borrow_mut().remove(k);
        Ok(())
    }
}
#[derive(Default)]
struct Status {
    saved: u32,
    status: String,
    models: Vec<String>,
    test_for: String,
    collection: String,
}
thread_local! {
 static VAULT:RefCell<Option<Vault>>=const{RefCell::new(None)};
 static STATUS:RefCell<Status>=Default::default();
 static BUSY:Cell<bool>=const{Cell::new(false)};
 static GENERATION:Cell<u32>=const{Cell::new(0)};
 static UPDATE:RefCell<updates::ReleaseState>=RefCell::new(updates::ReleaseState::new(&product(),serde_json::from_str(&update_settings()).unwrap_or_default()).expect("build version"));
}
fn render_status() {
    shinki("draw", "")
}
fn exception(e: JsValue) -> String {
    e.as_string()
        .unwrap_or_else(|| "SHINKI_EMU_METADATA_NETWORK".into())
}
#[wasm_bindgen]
pub fn lock_vault() {
    GENERATION.set(GENERATION.get().wrapping_add(1));
    VAULT.set(None);
    STATUS.set(Status::default());
    render_status()
}
#[wasm_bindgen]
pub fn unlock_vault(data: &str) -> Result<(), JsValue> {
    let next = serde_json::from_str(data).map_err(|_| "Invalid vault")?;
    VAULT.set(Some(next));
    render_status();
    Ok(())
}
async fn current() -> Result<Vault, String> {
    if let Some(vault) = VAULT.with_borrow(Clone::clone) {
        return Ok(vault);
    }
    let data = unlock()
        .await
        .map_err(exception)?
        .as_string()
        .ok_or("Vault locked")?;
    serde_json::from_str(&data).map_err(|_| "Invalid vault".into())
}
async fn request(call: api::HttpCall, timeout: u64) -> Result<Value, String> {
    let headers = call
        .headers
        .into_iter()
        .map(|(name, value)| {
            Ok((
                name.as_str().to_owned(),
                value.to_str().map_err(|_| "Invalid header")?.to_owned(),
            ))
        })
        .collect::<Result<BTreeMap<_, _>, String>>()?;
    let plan = json!({"url":call.url.as_str(),"headers":headers,"body":call.body,"timeout":timeout,"limit":api::MAX_RESPONSE_BYTES});
    let raw = http(&plan.to_string())
        .await
        .map_err(exception)?
        .as_string()
        .ok_or("Invalid response")?;
    serde_json::from_str(&raw).map_err(|_| "Invalid provider response".into())
}
async fn apply(action: ProviderAction, epoch: u32) -> Result<(), String> {
    use ProviderAction::*;
    let mut v = current().await?;
    if epoch != GENERATION.get() {
        return Ok(());
    }
    let sample = matches!(&action, TestSample(..));
    let mut saved = false;
    match action {
        Save(id, name, preset, form, key) => {
            let book = std::mem::take(&mut v.book);
            book.save(
                &v.keys,
                &id,
                &name,
                &preset,
                &translation::translation_form(&form),
                &key,
                |updated| {
                    v.book = updated.clone();
                    Ok(())
                },
            )?;
            saved = true;
        }
        Activate(id) => {
            v.book.activate(&id)?;
        }
        Duplicate(id) => {
            std::mem::take(&mut v.book).duplicate(&v.keys, &id, |updated| {
                v.book = updated.clone();
                Ok(())
            })?;
        }
        Delete(id) => {
            std::mem::take(&mut v.book).remove(&v.keys, &id, |updated| {
                v.book = updated.clone();
                Ok(())
            })?;
        }
        Enabled(enabled) => {
            if enabled && v.book.active().is_none() {
                return Err("SHINKI_EMU_TRANSLATION_PROFILE_REQUIRED".into());
            }
            v.enabled = enabled;
        }
        Token(value) => {
            let token = works::bangumi_token(&value)?;
            v.bangumi = Some(token.into());
        }
        ClearToken => v.bangumi = None,
        Test(id, form, key) | TestSample(id, form, key) => {
            STATUS.with_borrow_mut(|s| s.test_for = id.to_string());
            let form = translation::translation_form(&form);
            let profile = if sample {
                translation::sample_test_profile(&v.book, &id, &form, key.is_empty())?
            } else {
                translation::test_profile(&v.book, &id, &form, key.is_empty())?
            };
            let token = if key.is_empty() {
                v.keys.resolve(&profile.secret_reference)?
            } else {
                key.to_string()
            };
            if sample {
                STATUS.with_borrow_mut(|s| s.status = tr!("正在测试翻译…").into());
                render_status();
                // Match the native connection test. Never send game text or
                // persist an unsaved profile/key while testing the editor.
                let started = js_sys::Date::now();
                let input = TranslationRequest::plain("おはよう、今日もいい天気だね。", []);
                let call = api::translation_call(&profile, &token, &input)
                    .map_err(|e| translation::sample_translation_failure(&e))?;
                let response = request(call, profile.timeout_ms).await?;
                if epoch != GENERATION.get() {
                    return Ok(());
                }
                let text = api::parse_translation(&profile, &response)
                    .map_err(|e| translation::sample_translation_failure(&e))?;
                let latency = (js_sys::Date::now() - started) as u64;
                STATUS.with_borrow_mut(|s| {
                    s.status = tr!("翻译测试成功（{latency} ms）：{text}", latency = latency, text = text);
                });
                return Ok(());
            }
            let call = api::models_call(&profile, &token)
                .map_err(|e| translation::connection_failure(&e))?;
            STATUS.with_borrow_mut(|s| {
                s.models.clear();
                s.status = tr!("正在获取模型列表…").into()
            });
            render_status();
            let response = request(call, profile.timeout_ms).await?;
            let models = api::parse_models(profile.provider, &response)
                .map_err(|e| translation::connection_failure(&e))?;
            if epoch != GENERATION.get() {
                return Ok(());
            }
            STATUS.with_borrow_mut(|s| {
                s.status = format!("{} · {}", profile.provider.as_str(), models.len());
                s.models = models
            });
            return Ok(());
        }
    }
    if epoch != GENERATION.get() {
        return Err("Vault locked".into());
    }
    seal(&serde_json::to_string(&v).map_err(|_| "Invalid vault")?)
        .await
        .map_err(exception)?;
    if epoch == GENERATION.get() {
        VAULT.set(Some(v));
        STATUS.with_borrow_mut(|s| {
            if saved {
                s.saved = s.saved.wrapping_add(1)
            }
            s.status.clear();
        });
    }
    Ok(())
}
fn provider(action: ProviderAction) {
    if BUSY.replace(true) {
        return;
    }
    let epoch = GENERATION.get();
    let sample = matches!(&action, ProviderAction::TestSample(..));
    spawn_local(async move {
        let result = apply(action, epoch).await;
        BUSY.set(false);
        if epoch == GENERATION.get()
            && let Err(error) = result
        {
            STATUS.with_borrow_mut(|s| {
                s.status = if sample {
                    tr!("翻译测试失败：{error}", error = host::message(&error))
                } else {
                    host::message(&error)
                }
            });
            shinki("error", &error)
        }
        render_status();
    });
}

#[wasm_bindgen]
pub async fn translate_segment(
    text: &str,
    context: &str,
    automatic: bool,
    speaker:Option<String>,
    structured:bool,
) -> Result<String, JsValue> {
    let epoch = GENERATION.get();
    let v = if automatic {
        VAULT.with_borrow(Clone::clone).ok_or("Vault locked")?
    } else {
        current().await?
    };
    if automatic && !v.enabled {
        return Ok(String::new());
    }
    let profile = &v
        .book
        .active()
        .ok_or("SHINKI_EMU_TRANSLATION_PROFILE_REQUIRED")?
        .profile;
    let recent: Vec<String> = serde_json::from_str(context).map_err(|_| "Invalid context")?;
    let mut req = TranslationRequest::plain(text, recent);
    req.current.speaker=speaker;
    req.structured=structured;
    let secret = v.keys.resolve(&profile.secret_reference)?;
    let call = api::translation_call(profile, &secret, &req).map_err(|e| e.to_string())?;
    let response = request(call, profile.timeout_ms).await?;
    if epoch != GENERATION.get() {
        return Err("Vault locked".into());
    }
    let translated=api::parse_translation(profile,&response).map_err(|e|e.to_string())?;
    if structured{
        Ok(api::batch::decode_batch(text,&translated).map_err(|e|e.to_string())?.to_string())
    }else{Ok(translated)}
}
#[wasm_bindgen]
pub async fn collection(
    subject: u32,
    status: &str,
    rating: i32,
    note: &str,
) -> Result<(), JsValue> {
    let update = works::bangumi_update(subject, status, rating, note)?;
    let token = current()
        .await?
        .bangumi
        .ok_or("SHINKI_EMU_BANGUMI_TOKEN_REQUIRED")?;
    let body = update.collection_body().map_err(|e| e.to_string())?;
    let epoch = GENERATION.get();
    let plan = json!({"url":format!("https://api.bgm.tv/v0/users/-/collections/{subject}"),"headers":{"Authorization":format!("Bearer {token}")},"body":body,"timeout":15000});
    http(&plan.to_string()).await.map_err(exception)?;
    if epoch != GENERATION.get() {
        return Ok(());
    }
    STATUS.with_borrow_mut(|s| s.collection = format!("Bangumi · {subject} ✓"));
    render_status();
    Ok(())
}

thread_local! {
 static UPDATING:Cell<bool>=const{Cell::new(false)};
 static UNDO:RefCell<Option<(String,SnackbarViewModel)>>=const{RefCell::new(None)};
 static SERIAL:Cell<u32>=const{Cell::new(0)};
}
fn check_updates(manual: bool) {
    if UPDATING.replace(true) {
        return;
    }
    UPDATE.with_borrow_mut(|s| {
        s.manual = manual;
        s.status = "checking";
        s.failure.clear()
    });
    render_status();
    spawn_local(async move {
        let check = async {
            let mut latest = None;
            for page in 1..=updates::MAX_PAGES {
                let url = format!(
                    "{}?per_page={}&page={page}",
                    updates::RELEASES_API,
                    updates::PAGE_SIZE
                );
                let body = http(
                    &json!({"url":url,"timeout":20000,"limit":updates::MAX_RESPONSE_BYTES})
                        .to_string(),
                )
                .await
                .map_err(exception)?;
                let entries: Vec<Value> =
                    serde_json::from_str(&body.as_string().unwrap_or_default())
                        .map_err(|_| "Invalid release data".to_owned())?;
                let done = entries.len() < updates::PAGE_SIZE;
                UPDATE.with_borrow(|s| s.page(entries, &mut latest));
                if done {
                    return Ok(latest);
                }
            }
            Err("Too many release pages".to_owned())
        }
        .await;
        UPDATE.with_borrow_mut(|s| {
            s.accept(
                check.map_err(|reason| updates::CheckError {
                    reason,
                    retry_at: None,
                }),
                utc(),
            )
        });
        UPDATING.set(false);
        render_status()
    });
}
fn update(action: SelfUpdateAction) {
    use SelfUpdateAction::*;
    if UPDATING.get() && !matches!(action, DismissUntilLater) {
        return;
    }
    match action {
        CheckNow => return check_updates(true),
        SetIncludePrerelease(b) => UPDATE.with_borrow_mut(|s| s.set_prerelease(b)),
        OpenDownload => {
            if let Some(url) =
                UPDATE.with_borrow(|s| s.latest.as_ref().map(|r| r.download_url.clone()))
            {
                shinki("release-url", &url)
            }
            return;
        }
        IgnoreVersion => UPDATE.with_borrow_mut(|s| s.ignore()),
        DismissUntilLater => UPDATE.with_borrow_mut(|s| s.dismissed = true),
    }
    let settings = UPDATE.with_borrow(|s| json!(s.settings).to_string());
    shinki("update-settings", &settings);
    if matches!(action, SetIncludePrerelease(_)) {
        check_updates(true)
    } else {
        render_status()
    }
}
#[wasm_bindgen]
pub fn remember_removed(id: &str, title: &str) {
    if id.is_empty() {
        UNDO.set(None);
        return;
    }
    let serial = SERIAL.get().wrapping_add(1);
    SERIAL.set(serial);
    UNDO.set(Some((
        id.into(),
        SnackbarViewModel {
            serial,
            text: tr!("已从资料库移除《{title}》", title = title).into(),
            action: tr!("撤销").into(),
        },
    )))
}
pub fn wire(adapter: &SlintManagerAdapter) {
    let w = adapter.window();
    use commands::*;
    bind_providers(w, provider);
    bind_collection(w, |CollectionAction::Sync(p)| {
        if let Some(id) = NAV.with_borrow(|nav| nav.selected_case_id.clone()) {
            shinki(
                "collection",
                &json!([id, p.status.as_str(), p.rating, p.note.as_str()]).to_string(),
            )
        }
    });
    adapter.set_on_self_update_action(update);
    let weak = w.as_weak();
    bind_licenses(w, move |action| {
        let Some(window) = weak.upgrade() else { return };
        match action {
            LicenseAction::List => {
                let files = LICENSES
                    .iter()
                    .map(|v| slint::SharedString::from(*v))
                    .collect::<Vec<_>>();
                window
                    .global::<App>()
                    .set_about_license_files(slint::ModelRc::new(slint::VecModel::from(files)))
            }
            LicenseAction::Read(index) => {
                if let Some(path) = LICENSES.get(index as usize) {
                    shinki("license", path)
                }
            }
        }
    });
    bind_log_export(w, || shinki("export-logs", ""));
    bind_folder(w, |id| shinki("folder-view", &id));
    bind_snackbar(w, || {
        if let Some((id, _)) = UNDO.take() {
            shinki("restore", &id)
        }
    });
    bind_graphics(w, |id| {
        if matches!(id.as_str(), "auto" | "direct") {
            shinki("preference", &json!(["backend", id.as_str()]).to_string())
        }
    });
    let weak = w.as_weak();
    bind_close_settings(w, move || {
        if let Some(win) = weak.upgrade() {
            win.global::<GameSettings>().invoke_cancel_capture()
        }
    });
    bind_prepare_configuration(w, || {
        if let Some(id) = NAV.with_borrow(|nav| nav.selected_case_id.clone()) {
            shinki("prepare-config", &id)
        }
    });
    let weak = w.as_weak();
    bind_default_path(w, move |key| {
        if let Some(win) = weak.upgrade() {
            let id = win.global::<Cores>().get_default_plugin();
            shinki(
                "default-path",
                &json!([id.as_str(), key.as_str()]).to_string(),
            )
        }
    });
    bind_retry(w, || shinki("retry-game", ""));
    bind_dialog_submit(w, |button, text| {
        shinki("modal", &json!([button, text.as_str()]).to_string())
    });
    bind_dialog_cancel(w, || shinki("modal", "null"));
    bind_input(w, |control, pressed, value| {
        shinki(
            "game-input",
            &json!([control.as_str(), pressed, value]).to_string(),
        )
    });
    bind_engine_action(w, |id| shinki("engine-action", &id.to_string()));
    let weak = w.as_weak();
    bind_pointer(w, move || {
        if let Some(win) = weak.upgrade() {
            let session = win.global::<Session>();
            if !session.get_active() {
                shinki(
                    "pointer-region",
                    &json!([
                        session.get_pointer_x(),
                        session.get_pointer_y(),
                        session.get_pointer_width(),
                        session.get_pointer_height()
                    ])
                    .to_string(),
                )
            }
        }
    });
}
const LICENSES: &[&str] = &[
    "THIRD_PARTY_NOTICES.md",
    "LICENSE-GPL-3.0",
    "OFL-NotoSansJP.txt",
    "OFL-NotoSansSC.txt",
    "LICENSE-repugnant-pickle.txt",
];
#[wasm_bindgen]
pub fn license_text(text: &str) {
    WINDOW.with(|cell| {
        if let Some(a) = cell.get() {
            a.window()
                .global::<App>()
                .set_about_license_text(text.into());
            a.window().window().request_redraw()
        }
    });
}
#[wasm_bindgen]
pub fn game_modal(
    caption: &str,
    text: &str,
    buttons: &str,
    initial: Option<String>,
) -> Result<(), JsValue> {
    let buttons: Vec<String> = serde_json::from_str(buttons).map_err(|e| e.to_string())?;
    WINDOW.with(|cell| {
        if let Some(a) = cell.get() {
            let win = a.window();
            let dlg = win.global::<Dialogs>();
            dlg.set_modal_caption(caption.into());
            dlg.set_modal_message(text.into());
            dlg.set_modal_has_input(initial.is_some());
            dlg.set_modal_text(initial.unwrap_or_default().into());
            dlg.set_modal_active(!buttons.is_empty());
            dlg.set_modal_buttons(slint::ModelRc::new(slint::VecModel::from(
                buttons
                    .into_iter()
                    .map(slint::SharedString::from)
                    .collect::<Vec<_>>(),
            )));
            win.window().request_redraw()
        }
    });
    Ok(())
}
#[wasm_bindgen]
pub fn game_failure(error: &str) {
    WINDOW.with(|cell| {
        if let Some(a) = cell.get() {
            let win = a.window();
            let dlg = win.global::<Dialogs>();
            let notice = describe_error(error);
            dlg.set_fatal_title(notice.title.into());
            dlg.set_fatal_detail(notice.detail.into());
            dlg.set_fatal_code(notice.code.into());
            dlg.set_fatal_retryable(true);
            dlg.set_fatal_active(!error.is_empty());
            win.window().request_redraw()
        }
    });
}
thread_local! {
    static PATCH:RefCell<PatchStateViewModel>=Default::default();
}
#[wasm_bindgen]
pub fn patch_progress(event: &str) -> Result<(), JsValue> {
    if event.is_empty() {
        PATCH.set(Default::default());
        return Ok(());
    }
    let update: patches::PatchProgress =
        serde_json::from_str(event).map_err(|_| "Invalid patch event")?;
    PATCH.with_borrow_mut(|state| patches::progress(state, update, false));
    Ok(())
}

pub fn project(v: &Value, model: &mut ManagerViewModel) {
    if model.patch.state.step >= 4 {
        PATCH.with_borrow(|state| {
            model.patch.state.downloads.clone_from(&state.downloads);
            model.patch.state.checks.clone_from(&state.checks);
        });
    }
    model.self_update = UPDATE.with_borrow(|s| s.view());
    model.app.version = format!("{} · Web", product());
    VAULT.with_borrow(|vault| {
        if let Some(vault) = vault {
            model.settings.translation_providers = vault.book.views();
            model.settings.translation_enabled = vault.enabled;
            model.settings.bangumi_token_saved = vault.bangumi.is_some();
        }
    });
    STATUS.with_borrow(|s| {
        model.settings.translation_saved = s.saved;
        model.settings.models = s.models.clone();
        model.settings.translation_status = s.status.clone();
        model.settings.translation_test_for = s.test_for.clone();
        model.selection.bangumi_summary = s.collection.clone();
    });
    if let Some((_, snack)) = UNDO.with_borrow(Clone::clone) {
        model.notices.snackbar = snack
    }
    ACTIONS.with_borrow(|actions| model.session.actions = actions.clone());
    let default = &model.cores.default_plugin;
    if !default.is_empty() && model.cores.default_configuration_state == "ready" {
        let name = v["options"]["fonts"][default].as_str().unwrap_or_default();
        model.cores.default_fields.push(ConfigFieldViewModel {
            key: "host.font".into(),
            kind: "file".into(),
            label: tr!("选择字体").into(),
            display_value: name.into(),
            value: name.into(),
            overridden: !name.is_empty(),
            ..Default::default()
        });
    }
    WINDOW.with(|slot| {
        if let Some(a) = slot.get() {
            a.window().global::<Settings>().set_graphics_backend_choice(
                v["options"]["backend"].as_str().unwrap_or("auto").into(),
            )
        }
    });
}

thread_local! {
 static ACTIONS:RefCell<Vec<EngineActionViewModel>>=const{RefCell::new(Vec::new())};
}
#[wasm_bindgen]
pub fn session_actions(data: &str) -> Result<(), JsValue> {
    let items: Vec<Value> = serde_json::from_str(data).map_err(|e| e.to_string())?;
    let mut seen = std::collections::BTreeSet::new();
    let actions = items
        .iter()
        .take(32)
        .filter_map(|item| {
            let control = u32::try_from(item["control"].as_u64()?).ok()?;
            let label = item["label"].as_str()?;
            if label.trim().is_empty() || label.len() > 256 || !seen.insert(control) {
                return None;
            }
            Some(lifecycle::engine_action(
                control,
                label,
                item["icon"].as_u64().unwrap_or_default() as u32,
            ))
        })
        .collect();
    ACTIONS.set(actions);
    render_status();
    Ok(())
}
#[wasm_bindgen]
pub fn pointer_bounds(left: f32, top: f32, width: f32, height: f32) {
    WINDOW.with(|cell| {
        if let Some(adapter) = cell.get() {
            let session = adapter.window().global::<Session>();
            if !session.get_active() {
                session.set_pointer_x(left);
                session.set_pointer_y(top);
                session.set_pointer_width(width);
                session.set_pointer_height(height);
                session.invoke_pointer_state_changed();
            }
        }
    })
}
#[wasm_bindgen]
pub fn pointer_input(control: &str, x: f32, y: f32, pressed: bool, value: f32) {
    if !x.is_finite() || !y.is_finite() || !value.is_finite() {
        return;
    }
    WINDOW.with(|cell| {
        if let Some(adapter) = cell.get() {
            let session = adapter.window().global::<Session>();
            session.invoke_input("pointer.x".into(), true, x);
            session.invoke_input("pointer.y".into(), true, y);
            if !control.is_empty() {
                session.invoke_input(control.into(), pressed, value)
            }
        }
    })
}

/// Web Crypto's digest API requires a single contiguous buffer. Stream
/// large File objects through the same SHA-256 as the receipt verifier.
#[wasm_bindgen]
pub struct FileDigest(sha2::Sha256);
#[wasm_bindgen]
impl FileDigest {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self(Default::default())
    }
    pub fn push(&mut self, chunk: &[u8]) {
        use sha2::Digest;
        self.0.update(chunk)
    }
    pub fn finish(self) -> String {
        use sha2::Digest;
        hex::encode(self.0.finalize())
    }
}

thread_local! {static CAPTIONS:RefCell<captions::Captions>=Default::default();}
#[wasm_bindgen]
pub fn caption_view(epoch:u64,seq:u64,stable:bool,data:&str)->Option<String>{
    CAPTIONS.with_borrow_mut(|book|{
        if !book.present(epoch,seq,stable,data){return None}
        let work=book.take_work();
        Some(json!({"text":book.render(),"work":work.iter().map(|(_,history,line)|json!({"history":history,"line":line})).collect::<Vec<_>>()}).to_string())
    })
}
#[wasm_bindgen]
pub fn caption_result(epoch:u64,line:&str,text:Option<String>)->Option<String>{
    let line=serde_json::from_str(line).ok()?;
    CAPTIONS.with_borrow_mut(|book|book.complete(epoch,&line,text).then(||book.render()))
}
#[wasm_bindgen]
pub fn caption_reset(){CAPTIONS.set(Default::default())}
