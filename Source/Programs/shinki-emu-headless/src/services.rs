//! Session-owned host tables. Keep callbacks alive until native close returns.
use super::*;
use serde_json::{Value, json};
use shinki_emu_manager_core::extensions::{ExtensionStore, LocalExtension};
use shinki_emu_render::FrameMailbox;
use shinki_emu_session_services::TextReplacementBridge;
use shinki_emu_translation::{SecretResolver, TranslationError, TranslationProfile};

#[derive(Debug, Clone, Args, Default)]
pub struct ServiceOptions {
    /// Trusted data root containing Manager's extensions/ records.
    #[arg(long)]
    pub extension_data: Option<PathBuf>,
    /// TranslationProfile JSON. Reads only SHINKI_HEADLESS_TRANSLATION_KEY.
    #[arg(long)]
    pub translation_profile: Option<PathBuf>,
}

struct HeadlessSecrets;
impl SecretResolver for HeadlessSecrets {
    fn resolve(&self, _: &str) -> std::result::Result<String, TranslationError> {
        std::env::var("SHINKI_HEADLESS_TRANSLATION_KEY")
            .map_err(|_| TranslationError::SecretUnavailable)
    }
}

pub struct ServiceConfig {
    pub extensions: Vec<LocalExtension>,
    pub profile: Option<TranslationProfile>,
    pub secrets: Arc<dyn SecretResolver>,
}
impl ServiceOptions {
    pub fn load(&self) -> Result<ServiceConfig> {
        let extensions = match &self.extension_data {
            Some(root) => ExtensionStore::new(&root.canonicalize()?)
                .list()
                .map_err(Error::Run)?,
            None => vec![],
        };
        let profile = self
            .translation_profile
            .as_ref()
            .map(|file| -> Result<_> { Ok(serde_json::from_reader(std::fs::File::open(file)?)?) })
            .transpose()?;
        Ok(ServiceConfig {
            extensions,
            profile,
            secrets: Arc::new(HeadlessSecrets),
        })
    }
}

pub(super) struct Services {
    epoch: u64,
    menu: Vec<u32>,
    gamepad: bool,
    pause: bool,
    mailbox: FrameMailbox,
    text: Option<TextReplacementBridge>,
    bound: bool,
    pub summary: Value,
    pub caption: String,
}

impl Services {
    pub fn new(epoch: u64, config: ServiceConfig) -> Result<Self> {
        let mailbox = FrameMailbox::new();
        mailbox.activate(epoch)?;
        let enabled: Vec<_> = config
            .extensions
            .iter()
            .filter(|e| e.enabled)
            .map(|e| e.id.clone())
            .collect();
        let mut providers = std::collections::BTreeMap::new();
        for entry in config.extensions.iter().filter(|entry| entry.enabled) {
            for name in entry
                .provides
                .keys()
                .filter(|name| shinki_emu_manager_core::InputMapping::action_label(name).is_some())
            {
                *providers.entry(name.clone()).or_insert(0usize) += 1;
            }
        }
        let actions: Vec<_> = providers
            .into_iter()
            .filter_map(|(name, n)| (n == 1).then_some(name))
            .collect();
        let translation = config.profile.is_some();
        let text = if translation || !enabled.is_empty() {
            Some(TextReplacementBridge::new(
                epoch,
                config.profile,
                config.secrets,
                config.extensions,
            )?)
        } else {
            None
        };
        let summary = json!({"extensions":enabled, "actions":actions, "translation":translation, "text":text.is_some(),
            "text_async":text.is_some(), "caption_versions":[1,2]});
        Ok(Self {
            epoch,
            mailbox,
            text,
            bound: false,
            summary,
            caption: String::new(),
            menu: vec![],
            gamepad: false,
            pause: false,
        })
    }

    pub fn configure(
        &mut self,
        req: &mut NativeOpenRequest,
        stage: Option<&OffscreenStage>,
        interop: bool,
    ) {
        if let Some(text) = &self.text {
            req.host.text = text.sink();
            req.text_async = Some(text.async_sink());
        }
        req.caption = Some(self.mailbox.caption_service());
        req.view = Some(self.mailbox.view_service());
        req.gpu_scene = stage.and_then(|s| {
            if interop {
                s.native_services()
            } else {
                s.service()
            }
        });
        let gpu = req.gpu_scene.as_ref();
        self.summary["gpu"] = json!({"scene":gpu.is_some(), "interop_requested":interop,
            "interop":gpu.is_some_and(|g|g.interop.is_some()),
            "d3d12":gpu.is_some_and(|g|g.interop_d3d12.is_some()),
            "shared_texture":gpu.is_some_and(|g|g.shared_texture.is_some()),
            "asset_upscale":gpu.is_some_and(|g|g.upscale.is_some()),
            "presentation":gpu.is_some_and(|g|g.feedback.is_some()),
            "sprite_sampling":gpu.is_some_and(|g|g.sprite_sampling)});
    }

    pub fn describe(
        &mut self,
        extensions: &[FamilyExtension],
        menu: &[shinki_emu_probe::family::SessionMenuEntry],
    ) {
        self.gamepad = extensions.contains(&FamilyExtension::Gamepad);
        self.pause = extensions.contains(&FamilyExtension::SessionPause);
        self.menu = menu.iter().map(|m| m.control).collect();
        self.summary["core_extensions"] = json!(extensions);
        self.summary["session_menu"] = Value::Array(
            menu.iter()
                .map(|item| {
                    json!({
                        "control":item.control,"label":item.label,"icon":item.icon
                    })
                })
                .collect(),
        );
    }

    pub fn bind(&mut self, session: &NativeSession) -> ServiceGuard {
        let callbacks = session.callback_queue();
        self.summary["callbacks"] = json!(callbacks.is_some());
        if let Some(text) = &self.text {
            text.bind_callbacks(callbacks);
        }
        self.bound = true;
        ServiceGuard(self.text.clone())
    }

    pub fn poll(&mut self) {
        if let Some(text) = &self.text {
            text.pump_captions(&self.mailbox);
        }
        if let Some(caption) = self.mailbox.take_caption() {
            self.caption = caption;
        }
    }

    pub fn dispatch(
        &self,
        session: &mut NativeSession,
        id: FrameIdentity,
        action: &ServiceAction,
    ) -> Result<()> {
        match action {
            ServiceAction::Extension { name } => self.action(name)?,
            ServiceAction::Menu { control } if self.menu.contains(control) => {
                session.control(*control)?
            }
            ServiceAction::Pause { paused } if self.pause => session.control(if *paused {
                abi::CONTROL_PAUSE
            } else {
                abi::CONTROL_RESUME
            })?,
            ServiceAction::Gamepad { control, value }
                if self.gamepad && *control < 20 && (-1.0..=1.0).contains(value) =>
            {
                session.input(
                    &[FamilyEvent::Gamepad {
                        control: *control,
                        value: *value,
                    }],
                    Some(id),
                )?;
            }
            _ => {
                return Err(Error::Run(
                    "unsupported service action or invalid parameters".into(),
                ));
            }
        }
        Ok(())
    }

    fn action(&self, name: &str) -> Result<()> {
        self.text
            .as_ref()
            .ok_or_else(|| Error::Run("no extensions enabled".into()))?
            .action(self.epoch, name)
            .map_err(Error::Run)
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        if !self.bound
            && let Some(text) = &self.text
        {
            let _ = text.close();
        }
        let _ = self.mailbox.clear(self.epoch);
    }
}

// Declared after the native session, so early returns cancel outstanding jobs
// before the core joins its workers. Services keeps the ABI contexts alive.
pub(super) struct ServiceGuard(Option<TextReplacementBridge>);
impl ServiceGuard {
    pub fn close(mut self) -> Result<()> {
        if let Some(text) = self.0.take() {
            text.close()?;
        }
        Ok(())
    }
}
impl Drop for ServiceGuard {
    fn drop(&mut self) {
        if let Some(text) = &self.0 {
            let _ = text.close();
        }
    }
}

#[derive(Debug, Clone, serde::Deserialize)]
#[cfg_attr(
    feature = "mcp",
    derive(rmcp::schemars::JsonSchema),
    schemars(crate = "rmcp::schemars")
)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ServiceAction {
    Extension { name: String },
    Menu { control: u32 },
    Pause { paused: bool },
    Gamepad { control: u32, value: f32 },
}

pub(super) fn parse_action(value: &str) -> std::result::Result<(u64, ServiceAction), String> {
    let (tick, cmd) = value.split_once(':').ok_or("expected TICK:JSON")?;
    let action = serde_json::from_str(cmd).map_err(|e| e.to_string())?;
    Ok((tick.parse().map_err(|_| "invalid tick")?, action))
}

#[cfg(test)]
mod tests {
    use super::*;
    use shinki_emu_manager_core::extensions::TEXT_SERVICE;

    #[test]
    fn cpu_session_exposes_both_caption_versions_without_a_provider() {
        let mut host = Services::new(17, ServiceOptions::default().load().unwrap()).unwrap();
        let window = files::HeadlessWindow::new(17);
        let mut req = open_request(&window, 17, "fixture".into(), vec![], true);
        host.configure(&mut req, None, true);
        assert!(req.gpu_scene.is_none() && req.text_async.is_none());
        assert_eq!(host.summary["gpu"]["shared_texture"], false);
        let caption = req.caption.unwrap();
        let view = req.view.unwrap();
        unsafe {
            caption.publish.unwrap()(
                caption.context,
                17,
                1,
                1,
                abi::Bytes::from_static(b"line"),
                abi::Bytes::EMPTY,
            );
        }
        host.poll();
        assert_eq!(host.caption, "line");
        let payload = abi::Bytes::from_static(br#"{"lines":[{"id":"1","text":"next"}]}"#);
        unsafe {
            view.publish.unwrap()(view.context, 17, 1, 2, payload, abi::Bytes::EMPTY);
        }
        host.poll();
        assert_eq!(host.caption, "next");
        unsafe {
            caption.publish.unwrap()(
                caption.context,
                16,
                1,
                3,
                abi::Bytes::from_static(b"stale"),
                abi::Bytes::EMPTY,
            );
        }
        host.poll();
        assert_eq!(host.caption, "next");
    }

    #[test]
    fn installed_extension_translates_a_native_caption() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("extensions");
        std::fs::create_dir(&dir).unwrap();
        let record = json!({"id":"demo","enabled":true,"configuration":{},"provides":{(TEXT_SERVICE):"replace"},
            "source":r#"return {replace=function(batch,cfg) return {[batch.items[1].id]="translated"} end}"#});
        std::fs::write(dir.join("demo.json"), record.to_string()).unwrap();
        let config = ServiceOptions {
            extension_data: Some(root.path().into()),
            ..Default::default()
        }
        .load()
        .unwrap();
        let mut host = Services::new(33, config).unwrap();
        let window = files::HeadlessWindow::new(33);
        let mut req = open_request(&window, 33, "fixture".into(), vec![], true);
        host.configure(&mut req, None, false);
        assert!(req.text_async.is_some());
        assert_eq!(host.summary["extensions"], json!(["demo"]));
        let caption = req.caption.unwrap();
        unsafe {
            caption.publish.unwrap()(
                caption.context,
                33,
                1,
                1,
                abi::Bytes::from_static(b"source"),
                abi::Bytes::EMPTY,
            );
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            host.poll();
            if host.caption == "source\ntranslated" {
                break;
            }
            assert!(Instant::now() < deadline, "missing translated caption");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn service_commands_have_strict_arguments() {
        assert!(matches!(
            parse_action(r#"10:{"type":"pause","paused":true}"#),
            Ok((10, ServiceAction::Pause { paused: true }))
        ));
        assert!(parse_action(r#"0:{"type":"menu","control":42,"unexpected":0}"#).is_err());
    }
}
