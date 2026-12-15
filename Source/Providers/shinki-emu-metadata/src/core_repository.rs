use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{
    CoreIdentity, MAX_CORE_PACKAGE_BYTES, MAX_METADATA_FILE_BYTES, MetadataError,
    RuntimeDescriptor,
    cores::is_release_tag,
    fields::{MAX_ENTRIES, is_bounded_text, is_core_id, is_sha256_hex},
    parse_unique_json, target_platform, validate_core_version,
};

pub const CORE_REPOSITORY_SCHEMA: &str = "shinki.emu.core_repository.v2";
pub const OFFICIAL_CORE_REPOSITORY: &str = "https://project-shinkirou.github.io/data/shinkiemu/v2/";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoreRepository {
    pub schema: String,
    pub entries: Vec<RuntimeRelease>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimeRelease {
    pub plugin_id: String,
    pub version: String,
    pub abi: String,
    pub platform: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub license: String,
    pub release_tag: String,
    pub runtime: RuntimeDescriptor,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<CoreIdentity>,
    /// Publisher attribution in the official feed, not authority to use its download policy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

impl RuntimeRelease {
    pub fn validate(&self) -> Result<(), MetadataError> {
        self.runtime.validate()?;
        validate_core_version(&self.version, self.identity.as_ref())?;
        if !is_core_id(&self.plugin_id)
            || !matches!(self.abi.as_str(),"shinki.emu.native.c.v3"|"shinki.emu.native.c.v4")
            || target_platform(&self.runtime.target) != Some(&self.platform)
            || self.runtime.target.contains("-ios")
            || self.runtime.target.ends_with("-ohos")
            || self.version == "0.0.0-local"
            || !is_release_tag(&self.release_tag)
            || !is_bounded_text(&self.license, 1, 128)
            || !is_sha256_hex(&self.sha256)
            || !(1..=MAX_CORE_PACKAGE_BYTES).contains(&self.size)
        {
            return Err(MetadataError::SchemaMismatch("runtime_release"));
        }
        self.asset_url()?;
        Ok(())
    }

    fn preview_url(&self) -> bool {
        self.runtime.target == "wasm32-unknown-unknown"
            && self.url.starts_with("http://127.0.0.1:")
            && Url::parse(&self.url).is_ok_and(|u| {
                u.host_str() == Some("127.0.0.1")
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.fragment().is_none()
            })
    }

    pub fn asset_url(&self) -> Result<Url, MetadataError> {
        let invalid = || MetadataError::SchemaMismatch("runtime_release.url");
        if self.url.len() > 4096
            || !(self.url.starts_with("https://") || self.preview_url())
            || self
                .url
                .bytes()
                .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control() || byte == b'\\')
        {
            return Err(invalid());
        }
        Url::parse(&self.url)
            .ok()
            .filter(|url| is_https_asset(url) || self.preview_url())
            .ok_or_else(invalid)
    }

    pub fn validate_official(&self, assigned_repo: &str) -> Result<(), MetadataError> {
        self.validate()?;
        let invalid = || MetadataError::SchemaMismatch("runtime_release.repo");
        let repo = official_repo_name(assigned_repo).ok_or_else(invalid)?;
        if self.repo.as_deref() != Some(assigned_repo)
            || self
                .identity
                .as_ref()
                .is_some_and(|id| id.adapter.repo != assigned_repo)
        {
            return Err(invalid());
        }
        let prefix = format!(
            "https://github.com/Project-Shinkirou/{repo}/releases/download/{}/",
            self.release_tag
        );
        let asset = self.url.strip_prefix(&prefix).ok_or_else(invalid)?;
        if !asset.ends_with(".zip")
            || asset.len() > 256
            || !asset.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+')
            })
        {
            return Err(invalid());
        }
        Ok(())
    }
}

pub fn official_repo_name(url: &str) -> Option<&str> {
    let slug = url.strip_prefix("https://github.com/Project-Shinkirou/")?;
    ((1..=100).contains(&slug.len())
        && slug != "."
        && slug != ".."
        && !slug.to_ascii_lowercase().ends_with(".git")
        && slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-')))
    .then_some(slug)
}

pub fn is_https_asset(url: &Url) -> bool {
    url.scheme() == "https"
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}

pub fn same_https_origin(source: &Url, url: &Url) -> bool {
    is_https_asset(source) && is_https_asset(url) && source.origin() == url.origin()
}

pub fn canonical_core_source(raw: &str) -> Result<Url, MetadataError> {
    let invalid = || MetadataError::InvalidRequest("core_repository_url");
    if !raw.starts_with("https://")
        || raw
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control() || byte == b'\\')
    {
        return Err(invalid());
    }
    let mut url = Url::parse(raw)
        .ok()
        .filter(is_https_asset)
        .ok_or_else(invalid)?;
    if url.query().is_some() || raw.len() > 2048 {
        return Err(invalid());
    }
    if !url.path().ends_with('/') {
        url.path_segments_mut().map_err(|_| invalid())?.push("");
    }
    Ok(url)
}

impl CoreRepository {
    pub fn validate(&self) -> Result<(), MetadataError> {
        if self.schema != CORE_REPOSITORY_SCHEMA || self.entries.len() > MAX_ENTRIES {
            return Err(MetadataError::SchemaMismatch("core_repository"));
        }
        let mut slots = BTreeSet::new();
        let mut sequences = std::collections::BTreeMap::new();
        for row in &self.entries {
            row.validate()?;
            if !slots.insert((&row.plugin_id, &row.platform, &row.version)) {
                return Err(MetadataError::Duplicate(row.plugin_id.clone()));
            }
            if let Some(id) = &row.identity
                && sequences
                    .insert((&row.plugin_id, id.release_sequence), &row.version)
                    .is_some_and(|version| version != &row.version)
            {
                return Err(MetadataError::Duplicate(row.plugin_id.clone()));
            }
        }
        Ok(())
    }
}

pub fn parse_core_repository(bytes: &[u8]) -> Result<CoreRepository, MetadataError> {
    if bytes.len() as u64 > MAX_METADATA_FILE_BYTES {
        return Err(MetadataError::ResponseBounds("core_repository"));
    }
    let invalid = || MetadataError::SchemaMismatch("core_repository.json");
    let repo: CoreRepository =
        serde_json::from_value(parse_unique_json(bytes).map_err(|_| invalid())?)
            .map_err(|_| invalid())?;
    repo.validate()?;
    Ok(repo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_origin_and_subscription_identity_are_distinct() {
        let a = canonical_core_source("https://EXAMPLE.com:443/repo/a").unwrap();
        let b = canonical_core_source("https://example.com/repo/b/").unwrap();
        assert_eq!(a.as_str(), "https://example.com/repo/a/");
        assert_ne!(a, b);
        assert!(same_https_origin(&a, &b));
        for url in [
            "https://example.com:444/archive.zip",
            "https://elsewhere.example/archive.zip",
            "http://example.com/archive.zip",
            "https://secret@example.com/archive.zip",
        ] {
            assert!(!same_https_origin(&a, &Url::parse(url).unwrap()));
        }
        assert!(canonical_core_source("https://example.com/?secret=value").is_err());
    }

    #[test]
    fn empty_repository_is_valid_but_legacy_schema_is_not() {
        assert!(
            parse_core_repository(br#"{"schema":"shinki.emu.core_repository.v2","entries":[]}"#)
                .is_ok()
        );
        assert!(
            parse_core_repository(br#"{"schema":"shinki.emu.cores.v2","entries":[]}"#).is_err()
        );
    }
}
