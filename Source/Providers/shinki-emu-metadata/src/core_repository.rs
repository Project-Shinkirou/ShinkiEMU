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
pub const OFFICIAL_CORE_REPOSITORY: &str = "https://project-shinkirou.github.io/data/shinkiemu/v3/";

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
        self.validate_for("shinki.emu.native.c.v4")
    }

    fn validate_for(&self, abi: &str) -> Result<(), MetadataError> {
        self.runtime.validate()?;
        validate_core_version(&self.version, self.identity.as_ref())?;
        if !is_core_id(&self.plugin_id)
            || self.abi != abi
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
        target_platform(&self.runtime.target) == Some("web-wasm32")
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
        self.check_publisher(assigned_repo)
    }

    /// For the frozen native repository generator only. Installers use validate_official.
    pub fn validate_archived_native(&self, repo: &str) -> Result<(), MetadataError> {
        if self.platform == "web-wasm32" {
            return Err(MetadataError::SchemaMismatch("archived_platform"));
        }
        self.validate_for("shinki.emu.native.c.v3")?;
        self.check_publisher(repo)
    }

    fn check_publisher(&self, assigned_repo: &str) -> Result<(), MetadataError> {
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
        self.validate_rows(RuntimeRelease::validate)
    }

    /// Retain historical metadata without widening client ABI eligibility.
    pub fn validate_archived_native(&self) -> Result<(), MetadataError> {
        self.validate_rows(|row| {
            row.validate_archived_native(row.repo.as_deref().unwrap_or_default())
        })
    }

    fn validate_rows(
        &self,
        validate: impl Fn(&RuntimeRelease) -> Result<(), MetadataError>,
    ) -> Result<(), MetadataError> {
        if self.schema != CORE_REPOSITORY_SCHEMA || self.entries.len() > MAX_ENTRIES {
            return Err(MetadataError::SchemaMismatch("core_repository"));
        }
        let mut slots = BTreeSet::new();
        let mut sequences = std::collections::BTreeMap::new();
        for row in &self.entries {
            validate(row)?;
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

/// Select before decoding the package ABI. Foreign runtimes can evolve independently.
pub fn parse_catalog_for(bytes: &[u8], target: &str) -> Result<CoreRepository, MetadataError> {
    select_catalog(bytes, target, None)
}

/// Only the portable Web host opts in. Preserve the release wire format.
pub fn parse_portable_catalog(
    bytes: &[u8],
    target: &str,
) -> Result<(CoreRepository, Vec<String>), MetadataError> {
    let mut digests = Vec::new();
    let catalog = select_catalog(bytes, target, Some(&mut digests))?;
    Ok((catalog, digests))
}

fn select_catalog(
    bytes: &[u8],
    target: &str,
    mut portable: Option<&mut Vec<String>>,
) -> Result<CoreRepository, MetadataError> {
    if bytes.len() as u64 > MAX_METADATA_FILE_BYTES {
        return Err(MetadataError::ResponseBounds("core_repository"));
    }
    let bad = || MetadataError::SchemaMismatch("core_repository.v3");
    let doc = parse_unique_json(bytes).map_err(|_| bad())?;
    if doc["schema"] == CORE_REPOSITORY_SCHEMA {
        return parse_core_repository(bytes);
    }
    if doc["schema"] != "shinki.emu.core_repository.v3"
        || doc.as_object().ok_or_else(bad)?.len() != 2
    {
        return Err(bad());
    }
    let rows = doc["entries"].as_array().ok_or_else(bad)?;
    if rows.len() > MAX_ENTRIES {
        return Err(bad());
    }
    let key = target_platform(target).ok_or_else(bad)?;
    let (os, arch) = key.split_once('-').ok_or_else(bad)?;
    let variant = match os {
        "web" => "browser",
        "android" => "device",
        _ => "desktop",
    };
    let mut entries = Vec::new();
    for r in rows {
        let extended = os == "web" && portable.is_some() && r["variant"] == "browser-portable-v1";
        if r["platform"] != os
            || r["architecture"] != arch
            || (!extended && r["variant"] != variant)
        {
            continue;
        }
        let triple = r["target"].as_str().ok_or_else(bad)?;
        if triple != target && !(os == "web" && target_platform(triple) == Some(key)) {
            return Err(bad());
        }
        let release: RuntimeRelease =
            serde_json::from_value(r["release"].clone()).map_err(|_| bad())?;
        if release.runtime.target != triple
            || release.platform != key
            || (os == "web" && r["abi_layout"] != "53484b4900040002")
            || (os != "web" && !r["abi_layout"].is_null())
            || r.as_object().ok_or_else(bad)?.len() != 6
        {
            return Err(bad());
        }
        if !release.preview_url() {
            release.validate_official(release.repo.as_deref().ok_or_else(bad)?)?;
        } else if !release
            .asset_url()?
            .path()
            .ends_with(&format!("/assets/{}.zip", release.sha256))
        {
            return Err(bad());
        }
        if extended {
            portable
                .as_mut()
                .ok_or_else(bad)?
                .push(release.sha256.clone());
        }
        entries.push(release);
    }
    let selected = CoreRepository {
        schema: CORE_REPOSITORY_SCHEMA.into(),
        entries,
    };
    selected.validate()?;
    Ok(selected)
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

    #[test]
    fn v3_selects_before_decoding_and_rejects_selected_mismatches() {
        use serde_json::json;
        let row = |platform: &str, arch: &str, target: &str, variant: &str| {
            json!({
                "platform":platform,"architecture":arch,"target":target,"variant":variant,
                "abi_layout":(platform=="web").then_some("53484b4900040002"),
                "release":{"plugin_id":"example","version":"1.0.0","abi":"shinki.emu.native.c.v4",
                    "platform":format!("{platform}-{arch}"),"license":"MIT","release_tag":"1.0.0",
                    "repo":"https://github.com/Project-Shinkirou/example",
                    "url":format!("https://github.com/Project-Shinkirou/example/releases/download/1.0.0/{platform}.zip"),
                    "size":64,"sha256":"a".repeat(64),"runtime":{"display_name":"Example","target":target,
                        "android_context":"optional","implementations":[{"plugin_id":"example","family_id":"example"}]}}
            })
        };
        let windows = "x86_64-pc-windows-msvc";
        let web = "wasm32-unknown-unknown";
        let native = row("windows", "x86_64", windows, "desktop");
        let browser = row("web", "wasm32", "wasm32-unknown-emscripten", "browser");
        let doc = json!({"schema":"shinki.emu.core_repository.v3","entries":[native,browser]});
        let parse = |v: &serde_json::Value, t: &str| parse_catalog_for(v.to_string().as_bytes(), t);
        assert_eq!(
            parse(&doc, web).unwrap().entries[0].runtime.target,
            "wasm32-unknown-emscripten"
        );
        assert_eq!(
            parse(&doc, windows).unwrap().entries[0].platform,
            "windows-x86_64"
        );
        let mut mixed = doc.clone();
        let mut next = mixed["entries"][1].clone();
        next["variant"] = json!("browser-portable-v1");
        next["release"]["version"] = json!("1.1.0");
        next["release"]["release_tag"] = json!("1.1.0");
        next["release"]["url"] =
            json!("https://github.com/Project-Shinkirou/example/releases/download/1.1.0/web.zip");
        next["release"]["sha256"] = json!("b".repeat(64));
        mixed["entries"].as_array_mut().unwrap().push(next);
        assert_eq!(parse(&mixed, web).unwrap().entries.len(), 1);
        let portable = |doc: &serde_json::Value| {
            parse_portable_catalog(&serde_json::to_vec(doc).unwrap(), web)
        };
        let (both, digests) = portable(&mixed).unwrap();
        assert_eq!(both.entries.len(), 2);
        assert_eq!(digests, ["b".repeat(64)]);
        mixed["entries"].as_array_mut().unwrap().last_mut().unwrap()["abi_layout"] = json!("bad");
        assert!(portable(&mixed).is_err());
        assert!(parse(&mixed, web).is_ok());
        for path in [
            "/abi_layout",
            "/target",
            "/release/abi",
            "/release/url",
            "/release/runtime/target",
            "/release/sha256",
        ] {
            let mut invalid = doc.clone();
            *invalid["entries"][1].pointer_mut(path).unwrap() = json!("bad");
            assert!(parse(&invalid, web).is_err(), "{path}");
            assert!(parse(&invalid, windows).is_ok(), "{path}");
        }
    }
}
