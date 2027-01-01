//! Translation service providers. The user keeps several provider cards and
//! enables one of them; the enabled card's profile is what a game session
//! uses. Cards live in the `translation.providers` app state; each card's API
//! key lives in the platform secret store under its own reference.
//!
//! A Manager that only knew the single `translation_profile` row migrates it
//! into the first card, keeping its secret reference.

use super::*;
use shinki_emu_manager_ui_slint::tr;
use shinki_emu_manager_ui_slint::{TranslationFormViewModel, TranslationProviderViewModel};
use shinki_emu_translation::TranslationError;
use std::sync::Arc;

pub(super) const TRANSLATION_PROVIDERS_KEY: &str = "translation.providers";
pub(super) use shinki_emu_manager_domain::translation::{
    ProviderBook, ProviderSecrets, StoredProvider, connection_failure,
};

impl ProviderSecrets for ManagerSecretStore {
    fn store(&self, reference: &str, secret: &str) -> Result<(), String> {
        ManagerSecretStore::store(self, reference, secret).map_err(|error| error.to_string())
    }

    fn resolve(&self, reference: &str) -> Result<String, String> {
        SecretResolver::resolve(self, reference).map_err(|error| error.to_string())
    }

    fn delete(&self, reference: &str) -> Result<(), String> {
        ManagerSecretStore::delete(self, reference).map_err(|error| error.to_string())
    }
}

fn platform_secrets() -> Result<ManagerSecretStore, String> {
    ManagerSecretStore::open().map_err(|error| error.to_string())
}

/// Card name and preset for a profile saved before cards existed.
fn migrated_identity(profile: &TranslationProfile) -> (String, String) {
    let official = profile.base_url == profile.provider.default_base_url();
    let (preset, name) = match profile.provider {
        TranslationProvider::OpenAi => ("openai", "OpenAI"),
        TranslationProvider::Anthropic => ("anthropic", "Anthropic"),
        TranslationProvider::Google => ("google", "Google Gemini"),
    };
    if official {
        return (name.into(), preset.into());
    }
    let host = reqwest::Url::parse(&profile.base_url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| name.to_owned());
    (host, "custom".into())
}

/// Turn a pre-card profile into the first, enabled card. Runs once: a book
/// that already exists is never rebuilt from the old row.
pub(super) fn migrate_provider_book(library: &mut Library) -> Result<(), String> {
    if library
        .app_state::<ProviderBook>(TRANSLATION_PROVIDERS_KEY)
        .map_err(|error| error.to_string())?
        .is_some()
    {
        return Ok(());
    }
    let Some(profile) = library
        .translation_profile()
        .map_err(|error| error.to_string())?
    else {
        return Ok(());
    };
    let (name, preset) = migrated_identity(&profile);
    let id = ProviderBook::default().next_id();
    let book = ProviderBook {
        active: Some(id.clone()),
        providers: vec![StoredProvider {
            id,
            name,
            preset,
            profile,
        }],
    };
    library
        .set_app_state(TRANSLATION_PROVIDERS_KEY, &book)
        .map_err(|error| error.to_string())?;
    tracing::info!(event = "shinki.emu.manager.translation_providers_migrated");
    Ok(())
}

/// Localized reason for a failed model list request.
struct FormSecret(String);

impl SecretResolver for FormSecret {
    fn resolve(&self, _reference: &str) -> Result<String, TranslationError> {
        Ok(self.0.clone())
    }
}

impl ShinkiEmuManagerController {
    pub(super) fn provider_book(&self) -> Result<ProviderBook, String> {
        Ok(self
            .library
            .app_state::<ProviderBook>(TRANSLATION_PROVIDERS_KEY)
            .map_err(|error| error.to_string())?
            .unwrap_or_default())
    }

    fn write_provider_book(&mut self, book: &ProviderBook) -> Result<(), String> {
        self.library
            .set_app_state(TRANSLATION_PROVIDERS_KEY, book)
            .map_err(|error| error.to_string())
    }

    /// The enabled card's profile.
    pub(super) fn profile(&self) -> Result<Option<TranslationProfile>, String> {
        Ok(self
            .provider_book()?
            .active()
            .map(|provider| provider.profile.clone()))
    }

    pub(super) fn translation_provider_views(
        &self,
    ) -> Result<Vec<TranslationProviderViewModel>, String> {
        let book = self.provider_book()?;
        Ok(book.views())
    }

    fn require_no_session(&self) -> Result<(), String> {
        if self.session_running() {
            return Err("SHINKI_EMU_TRANSLATION_CLOSE_GAME_BEFORE_CONFIGURATION".into());
        }
        Ok(())
    }

    /// Fetch the model list of the form's endpoint. An empty `secret` uses
    /// the key stored for card `provider_id`.
    pub(super) fn test_translation_connection(
        &mut self,
        provider_id: &str,
        form: &TranslationFormViewModel,
        secret: &str,
    ) -> Result<ManagerViewModel, String> {
        self.connection_test.take();
        let profile = shinki_emu_manager_domain::translation::test_profile(
            &self.provider_book()?,
            provider_id,
            form,
            secret.is_empty(),
        )?;
        let secrets: Arc<dyn SecretResolver> = if secret.is_empty() {
            Arc::new(platform_secrets()?)
        } else {
            Arc::new(FormSecret(secret.to_owned()))
        };
        let wake = self
            .host_wake
            .clone()
            .ok_or("SHINKI_EMU_HOST_WAKE_REQUIRED")?;
        self.connection_test = Some(connection_test::ConnectionTest::start(
            profile, secrets, wake,
        )?);
        self.translation_test_for = provider_id.into();
        self.translation_models.clear();
        self.translation_status = tr!("正在获取模型列表…").into();
        self.model()
    }

    pub(super) fn test_translation_sample(
        &mut self,
        provider_id: &str,
        form: &TranslationFormViewModel,
        secret: &str,
    ) -> Result<ManagerViewModel, String> {
        self.connection_test.take();
        let profile = shinki_emu_manager_domain::translation::sample_test_profile(
            &self.provider_book()?,
            provider_id,
            form,
            secret.is_empty(),
        )?;
        let secrets: Arc<dyn SecretResolver> = if secret.is_empty() {
            Arc::new(platform_secrets()?)
        } else {
            Arc::new(FormSecret(secret.to_owned()))
        };
        let wake = self
            .host_wake
            .clone()
            .ok_or("SHINKI_EMU_HOST_WAKE_REQUIRED")?;
        self.connection_test = Some(connection_test::ConnectionTest::start_sample(
            profile, secrets, wake,
        )?);
        self.translation_test_for = provider_id.into();
        self.translation_status = tr!("正在测试翻译…").into();
        self.model()
    }

    pub(super) fn poll_connection_test(&mut self) -> bool {
        let Some((kind, result)) = self
            .connection_test
            .as_ref()
            .and_then(|test| test.poll().map(|r| (test.kind(), r)))
        else {
            return false;
        };
        self.connection_test.take();
        match result {
            Ok(connection_test::TestOutcome::Models(result)) => {
                self.translation_status = tr!(
                    "连接成功（{latency} ms，{models} 个可用模型）",
                    latency = result.latency_ms,
                    models = result.models.len()
                );
                self.translation_models = result.models;
            }
            Ok(connection_test::TestOutcome::Sample(result)) => {
                self.translation_status = tr!(
                    "翻译测试成功（{latency} ms）：{text}",
                    latency = result.latency_ms,
                    text = result.translated
                );
            }
            Err(error) => {
                let reason = match &error {
                    connection_test::TestFailure::Provider(error) => match kind {
                        connection_test::TestKind::Models => connection_failure(error),
                        connection_test::TestKind::Sample => {
                            shinki_emu_manager_domain::translation::sample_translation_failure(
                                error,
                            )
                        }
                    },
                    connection_test::TestFailure::Stopped => tr!("测试中断，请重试").into(),
                };
                self.translation_status = match kind {
                    connection_test::TestKind::Models => tr!("连接失败：{error}", error = reason),
                    connection_test::TestKind::Sample => {
                        tr!("翻译测试失败：{error}", error = reason)
                    }
                };
            }
        }
        true
    }

    pub(super) fn save_translation_provider(
        &mut self,
        provider_id: &str,
        name: &str,
        preset: &str,
        form: &TranslationFormViewModel,
        secret: &str,
    ) -> Result<ManagerViewModel, String> {
        self.save_translation_provider_with(
            &platform_secrets()?,
            provider_id,
            name,
            preset,
            form,
            secret,
        )?;
        self.show_snackbar(tr!("服务商已保存"), None);
        self.model()
    }

    /// Create (empty `provider_id`) or update a card. A new key is stored
    /// under a fresh reference before the cards are written; the replaced key
    /// is deleted afterwards. The first card is enabled automatically.
    pub(super) fn save_translation_provider_with(
        &mut self,
        secrets: &dyn ProviderSecrets,
        provider_id: &str,
        name: &str,
        preset: &str,
        form: &TranslationFormViewModel,
        secret: &str,
    ) -> Result<String, String> {
        self.require_no_session()?;
        self.connection_test.take();
        let id = self.provider_book()?.save(
            secrets,
            provider_id,
            name,
            preset,
            form,
            secret,
            |book| self.write_provider_book(book),
        )?;
        self.translation_saved = self.translation_saved.wrapping_add(1);
        tracing::info!(event = "shinki.emu.manager.translation_provider_saved", provider = %id);
        Ok(id)
    }

    /// Make card `provider_id` the one game sessions use.
    pub(super) fn activate_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String> {
        self.require_no_session()?;
        let mut book = self.provider_book()?;
        let name = book.activate(provider_id)?;
        self.write_provider_book(&book)?;
        tracing::info!(event = "shinki.emu.manager.translation_provider_activated", provider = %provider_id);
        self.show_snackbar(tr!("已切换到 {name}", name = name), None);
        self.model()
    }

    pub(super) fn duplicate_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String> {
        self.duplicate_translation_provider_with(&platform_secrets()?, provider_id)?;
        self.model()
    }

    /// Copy a card and its key; the copy starts disabled.
    pub(super) fn duplicate_translation_provider_with(
        &mut self,
        secrets: &dyn ProviderSecrets,
        provider_id: &str,
    ) -> Result<String, String> {
        self.require_no_session()?;
        self.provider_book()?
            .duplicate(secrets, provider_id, |book| self.write_provider_book(book))
    }

    pub(super) fn delete_translation_provider(
        &mut self,
        provider_id: &str,
    ) -> Result<ManagerViewModel, String> {
        self.delete_translation_provider_with(&platform_secrets()?, provider_id)?;
        self.show_snackbar(tr!("服务商已删除"), None);
        self.model()
    }

    /// Remove a disabled card and its key. The enabled card cannot be
    /// deleted; enable another one first.
    pub(super) fn delete_translation_provider_with(
        &mut self,
        secrets: &dyn ProviderSecrets,
        provider_id: &str,
    ) -> Result<(), String> {
        self.require_no_session()?;
        self.provider_book()?
            .remove(secrets, provider_id, |book| self.write_provider_book(book))
    }

    pub(super) fn set_translation_enabled(
        &mut self,
        enabled: bool,
    ) -> Result<ManagerViewModel, String> {
        if enabled {
            self.profile()?
                .ok_or("SHINKI_EMU_TRANSLATION_PROFILE_REQUIRED")?;
        }
        self.library
            .set_app_state(TRANSLATION_ENABLED_KEY, &enabled)
            .map_err(|error| error.to_string())?;
        self.translation_enabled = enabled;
        self.model()
    }

    /// The live translation profile for a new session, or `None` when the
    /// translation switch or an enabled card is missing.
    pub(super) fn launch_translation_profile(&self) -> Result<Option<TranslationProfile>, String> {
        if !self.translation_enabled {
            return Ok(None);
        }
        self.profile()
    }
}
