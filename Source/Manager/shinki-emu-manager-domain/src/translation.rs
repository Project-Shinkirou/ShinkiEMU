//! Provider cards and credential transactions. The host supplies the secret store
//! and commits the updated book. A failed commit leaves the old key usable.
use serde::{Deserialize, Serialize};
use shinki_emu_manager_ui_slint::{TranslationFormViewModel, TranslationProviderViewModel, tr};
use shinki_emu_translation::{
    OpenAiApi, TranslationError, TranslationProfile, TranslationProvider, normalize_api_key,
};
pub const TEST_SECRET_REFERENCE: &str = "translation.test";
/// Model name used to validate a profile whose model is still empty while
/// its model list is fetched; the list request does not send it.
pub const MODEL_LIST_PLACEHOLDER: &str = "model-list";

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderBook {
    pub active: Option<String>,
    pub providers: Vec<StoredProvider>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredProvider {
    pub id: String,
    pub name: String,
    /// Preset the card was created from, `custom` otherwise.
    pub preset: String,
    pub profile: TranslationProfile,
}

impl ProviderBook {
    pub fn get(&self, id: &str) -> Option<&StoredProvider> {
        self.providers.iter().find(|provider| provider.id == id)
    }

    pub fn active(&self) -> Option<&StoredProvider> {
        self.active.as_deref().and_then(|id| self.get(id))
    }

    pub fn next_id(&self) -> String {
        let next = self
            .providers
            .iter()
            .filter_map(|provider| provider.id.strip_prefix("provider-")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0)
            + 1;
        format!("provider-{next}")
    }
}

/// API keys of provider cards; the platform store in the Manager.
pub trait ProviderSecrets {
    fn store(&self, reference: &str, secret: &str) -> Result<(), String>;
    fn resolve(&self, reference: &str) -> Result<String, String>;
    fn delete(&self, reference: &str) -> Result<(), String>;
}

/// A fresh secret reference for card `id`, distinct from `previous` so a new
/// key is stored before the old one is deleted.
fn next_secret_reference(id: &str, previous: Option<&str>) -> String {
    let side = if previous.is_some_and(|reference| reference.ends_with(".a")) {
        "b"
    } else {
        "a"
    };
    format!("translation.{id}.{side}")
}

pub fn connection_failure(error: &TranslationError) -> String {
    match error {
        TranslationError::HttpStatus(code @ (401 | 403)) => tr!(
            "API Key 无效或没有权限（HTTP {code}），请检查密钥",
            code = code
        ),
        TranslationError::HttpStatus(code @ (404 | 405)) => tr!(
            "找不到模型列表接口（HTTP {code}），请检查 Base URL 和接口类型",
            code = code
        ),
        TranslationError::HttpStatus(code) => {
            tr!("服务返回 HTTP {code}，请稍后再试", code = code)
        }
        TranslationError::Protocol(_) => {
            tr!("返回内容不是模型列表，请检查 Base URL 和接口类型").into()
        }
        TranslationError::Timeout => tr!("连接超时，请检查网络或调大超时时间").into(),
        TranslationError::Transport => tr!("无法连接到服务，请检查网络和 Base URL").into(),
        TranslationError::SecretUnavailable => tr!("读取 API Key 失败，请重新填写").into(),
        TranslationError::InvalidApiKey => {
            tr!("API Key 格式无效，请检查密钥中是否包含空格或换行").into()
        }
        other => other.to_string(),
    }
}

pub fn sample_translation_failure(error: &TranslationError) -> String {
    match error {
        TranslationError::HttpStatus(code @ (401 | 403)) => tr!(
            "API Key 无效或没有权限（HTTP {code}），请检查密钥",
            code = code
        ),
        TranslationError::HttpStatus(code @ (400 | 404 | 405)) => tr!(
            "接口拒绝请求（HTTP {code}），请检查模型名称与接口协议（Chat Completions / Responses）",
            code = code
        ),
        TranslationError::HttpStatus(code) => {
            tr!("服务返回 HTTP {code}，请稍后再试", code = code)
        }
        TranslationError::Protocol(_) => {
            tr!("返回格式无法解析，请检查接口协议与模型名称").into()
        }
        TranslationError::Timeout => tr!("请求超时，请检查网络或调大超时时间").into(),
        TranslationError::Transport => tr!("无法连接到服务，请检查网络和 Base URL").into(),
        TranslationError::SecretUnavailable => tr!("读取 API Key 失败，请重新填写").into(),
        TranslationError::InvalidApiKey => {
            tr!("API Key 格式无效，请检查密钥中是否包含空格或换行").into()
        }
        other => other.to_string(),
    }
}

pub fn profile_from_form(form: &TranslationFormViewModel) -> Result<TranslationProfile, String> {
    let provider = match form.provider.as_str() {
        "openai" => TranslationProvider::OpenAi,
        "anthropic" => TranslationProvider::Anthropic,
        "google" => TranslationProvider::Google,
        _ => return Err("SHINKI_EMU_TRANSLATION_PROVIDER_INVALID".into()),
    };
    let openai_api = match form.openai_api.as_str() {
        "responses" => OpenAiApi::Responses,
        "chat_completions" => OpenAiApi::ChatCompletions,
        _ => return Err("SHINKI_EMU_TRANSLATION_PROTOCOL_INVALID".into()),
    };
    let profile = TranslationProfile {
        profile_id: "translation.default".into(),
        provider,
        base_url: form.base_url.trim().trim_end_matches('/').into(),
        openai_api,
        model: form.model.trim().into(),
        target_language: form.language.trim().into(),
        timeout_ms: u64::try_from(form.timeout_s)
            .ok()
            .and_then(|seconds| seconds.checked_mul(1000))
            .ok_or("SHINKI_EMU_TRANSLATION_TIMEOUT_INVALID")?,
        secret_reference: "translation.default".into(),
        custom_prompt: form.custom_prompt.clone(),
        context_segments: u32::try_from(form.context_segments)
            .map_err(|_| "SHINKI_EMU_TRANSLATION_CONTEXT_INVALID")?,
        context_chars: u32::try_from(form.context_chars)
            .map_err(|_| "SHINKI_EMU_TRANSLATION_CONTEXT_INVALID")?,
    };
    profile.validate().map_err(|error| error.to_string())?;
    Ok(profile)
}

pub fn profile_form(profile: Option<&TranslationProfile>) -> TranslationFormViewModel {
    let defaults = TranslationProfile::default();
    let profile = profile.unwrap_or(&defaults);
    TranslationFormViewModel {
        provider: profile.provider.as_str().into(),
        base_url: profile.base_url.clone(),
        openai_api: match profile.openai_api {
            OpenAiApi::Responses => "responses".into(),
            OpenAiApi::ChatCompletions => "chat_completions".into(),
        },
        model: profile.model.clone(),
        language: profile.target_language.clone(),
        timeout_s: i32::try_from(profile.timeout_ms / 1000).unwrap_or(i32::MAX),
        custom_prompt: profile.custom_prompt.clone(),
        context_segments: i32::try_from(profile.context_segments).unwrap_or(i32::MAX),
        context_chars: i32::try_from(profile.context_chars).unwrap_or(i32::MAX),
    }
}

pub fn translation_form(
    form: &shinki_emu_manager_ui_slint::TranslationForm,
) -> shinki_emu_manager_ui_slint::TranslationFormViewModel {
    shinki_emu_manager_ui_slint::TranslationFormViewModel {
        provider: form.provider.to_string(),
        base_url: form.base_url.to_string(),
        openai_api: form.openai_api.to_string(),
        model: form.model.to_string(),
        language: form.language.to_string(),
        timeout_s: form.timeout_s,
        custom_prompt: form.custom_prompt.to_string(),
        context_segments: form.context_segments,
        context_chars: form.context_chars,
    }
}

impl ProviderBook {
    pub fn views(&self) -> Vec<TranslationProviderViewModel> {
        let book = self;
        book.providers
            .iter()
            .map(|provider| TranslationProviderViewModel {
                id: provider.id.clone(),
                name: provider.name.clone(),
                preset: provider.preset.clone(),
                active: book.active.as_deref() == Some(provider.id.as_str()),
                form: profile_form(Some(&provider.profile)),
            })
            .collect()
    }
    pub fn activate(&mut self, provider_id: &str) -> Result<String, String> {
        let book = self;
        let name = book
            .get(provider_id)
            .ok_or("SHINKI_EMU_TRANSLATION_PROVIDER_UNKNOWN")?
            .name
            .clone();
        book.active = Some(provider_id.into());

        Ok(name)
    }
    pub fn save(
        self,
        secrets: &dyn ProviderSecrets,
        provider_id: &str,
        name: &str,
        preset: &str,
        form: &TranslationFormViewModel,
        secret: &str,
        commit: impl FnOnce(&Self) -> Result<(), String>,
    ) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 64 {
            return Err("SHINKI_EMU_TRANSLATION_PROVIDER_NAME".into());
        }

        let mut book = self;
        let mut profile = profile_from_form(form)?;
        let existing = book.providers.iter().position(|p| p.id == provider_id);
        let id = match existing {
            Some(index) => book.providers[index].id.clone(),
            None if provider_id.is_empty() => book.next_id(),
            None => return Err("SHINKI_EMU_TRANSLATION_PROVIDER_UNKNOWN".into()),
        };
        let previous = existing.map(|index| book.providers[index].profile.clone());
        profile.profile_id = previous
            .as_ref()
            .map_or_else(|| format!("translation.{id}"), |old| old.profile_id.clone());
        let replaced_secret = if secret.is_empty() {
            let old = previous
                .as_ref()
                .ok_or("SHINKI_EMU_TRANSLATION_SECRET_REQUIRED")?;
            if old.provider != profile.provider || old.base_url != profile.base_url {
                return Err("SHINKI_EMU_TRANSLATION_SECRET_REQUIRED".into());
            }
            secrets
                .resolve(&old.secret_reference)
                .map_err(|_| "SHINKI_EMU_TRANSLATION_SECRET_REQUIRED".to_owned())?;
            profile.secret_reference = old.secret_reference.clone();
            None
        } else {
            profile.secret_reference = next_secret_reference(
                &id,
                previous.as_ref().map(|old| old.secret_reference.as_str()),
            );
            profile.validate().map_err(|error| error.to_string())?;
            let key = normalize_api_key(secret).map_err(|error| connection_failure(&error))?;
            secrets.store(&profile.secret_reference, key)?;
            previous.map(|old| old.secret_reference)
        };
        let stored = StoredProvider {
            id: id.clone(),
            name: name.into(),
            preset: preset.into(),
            profile,
        };
        match existing {
            Some(index) => book.providers[index] = stored.clone(),
            None => book.providers.push(stored.clone()),
        }
        if book.active().is_none() {
            book.active = Some(id.clone());
        }
        if let Err(error) = commit(&book) {
            if !secret.is_empty() {
                secrets
                    .delete(&stored.profile.secret_reference)
                    .map_err(|cleanup| format!("{error}; {cleanup}"))?;
            }
            return Err(error);
        }
        if let Some(old) = replaced_secret
            && secrets.delete(&old).is_err()
        {
            tracing::warn!(event = "shinki.emu.manager.translation_old_secret_cleanup_failed");
        }

        Ok(id)
    }
    pub fn duplicate(
        self,
        secrets: &dyn ProviderSecrets,
        provider_id: &str,
        commit: impl FnOnce(&Self) -> Result<(), String>,
    ) -> Result<String, String> {
        let mut book = self;
        let source = book
            .get(provider_id)
            .ok_or("SHINKI_EMU_TRANSLATION_PROVIDER_UNKNOWN")?
            .clone();
        let id = book.next_id();
        let key = secrets
            .resolve(&source.profile.secret_reference)
            .map_err(|_| "SHINKI_EMU_TRANSLATION_SECRET_REQUIRED".to_owned())?;
        let mut profile = source.profile;
        profile.profile_id = format!("translation.{id}");
        profile.secret_reference = next_secret_reference(&id, None);
        secrets.store(&profile.secret_reference, &key)?;
        let name: String = tr!("{name} 副本", name = source.name)
            .chars()
            .take(64)
            .collect();
        book.providers.push(StoredProvider {
            id: id.clone(),
            name,
            preset: source.preset,
            profile,
        });
        if let Err(error) = commit(&book) {
            let reference = format!("translation.{id}.a");
            secrets
                .delete(&reference)
                .map_err(|cleanup| format!("{error}; {cleanup}"))?;
            return Err(error);
        }
        Ok(id)
    }
    pub fn remove(
        self,
        secrets: &dyn ProviderSecrets,
        provider_id: &str,
        commit: impl FnOnce(&Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut book = self;
        if book.active.as_deref() == Some(provider_id) {
            return Err("SHINKI_EMU_TRANSLATION_PROVIDER_ACTIVE".into());
        }
        let index = book
            .providers
            .iter()
            .position(|provider| provider.id == provider_id)
            .ok_or("SHINKI_EMU_TRANSLATION_PROVIDER_UNKNOWN")?;
        let removed = book.providers.remove(index);
        commit(&book)?;
        if secrets.resolve(&removed.profile.secret_reference).is_ok() {
            secrets.delete(&removed.profile.secret_reference)?;
        }
        Ok(())
    }
}

/// A stored key may only be reused for the endpoint to which the player assigned it.
pub fn test_profile(
    book: &ProviderBook,
    id: &str,
    form: &TranslationFormViewModel,
    use_saved: bool,
) -> Result<TranslationProfile, String> {
    let mut form = form.clone();
    if form.model.trim().is_empty() {
        form.model = MODEL_LIST_PLACEHOLDER.into()
    }
    let mut profile = profile_from_form(&form)?;
    if use_saved {
        let old = &book
            .get(id)
            .ok_or("SHINKI_EMU_TRANSLATION_SECRET_REQUIRED")?
            .profile;
        if old.base_url != profile.base_url || old.provider != profile.provider {
            return Err("SHINKI_EMU_TRANSLATION_SECRET_REQUIRED".into());
        }
        profile.secret_reference = old.secret_reference.clone();
    } else {
        profile.secret_reference = TEST_SECRET_REFERENCE.into()
    }
    Ok(profile)
}

/// Like `test_profile`, but requires an actual model name so a sample
/// translation request validates endpoint, protocol, and model end-to-end.
pub fn sample_test_profile(
    book: &ProviderBook,
    id: &str,
    form: &TranslationFormViewModel,
    use_saved: bool,
) -> Result<TranslationProfile, String> {
    if form.model.trim().is_empty() {
        return Err("SHINKI_EMU_TRANSLATION_MODEL_REQUIRED".into());
    }
    test_profile(book, id, form, use_saved)
}
