use std::collections::BTreeSet;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::MetadataError;
use crate::fields::{MAX_ENTRIES, is_bounded_text, is_core_id, is_sha256_hex};

pub const CORE_CATALOG_SCHEMA_VERSION: &str = "shinki.emu.cores.v3";
pub const CORE_CATALOG_V2_SCHEMA_VERSION: &str = "shinki.emu.cores.v2";
pub const LEGACY_CORE_CATALOG_SCHEMA_VERSION: &str = "shinki.emu.cores.v1";
pub const LEGACY_CORE_RELEASE_URL_PREFIX: &str =
    "https://github.com/Project-Shinkirou/ShinkiEMU/releases/download/";
pub const MAX_CORE_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
const CORE_REPOSITORY_URL_PREFIX: &str = "https://github.com/Project-Shinkirou/";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoreCatalog {
    #[schemars(regex(pattern = r"^shinki\.emu\.cores\.v3$"))]
    pub schema: String,
    pub entries: Vec<CoreCatalogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoreCatalogEntry {
    #[schemars(regex(pattern = r"^[A-Za-z0-9._-]{1,128}$"))]
    pub plugin_id: String,
    #[schemars(length(min = 1, max = 64))]
    pub display_name: String,
    #[schemars(length(min = 1, max = 64))]
    pub family_name: String,
    #[schemars(length(min = 1, max = 88))]
    pub version: String,
    #[schemars(length(min = 1, max = 128))]
    pub abi: String,
    #[schemars(regex(pattern = r"^[a-z0-9_]{1,32}-[a-z0-9_]{1,32}$"))]
    pub platform: String,
    #[schemars(regex(
        pattern = r"^https://github\.com/Project-Shinkirou/[A-Za-z0-9._-]{1,100}/releases/download/(?!\.{1,2}/)[A-Za-z0-9._+-]{1,128}/(?!\.{1,2}$)[A-Za-z0-9._+-]{1,256}$"
    ))]
    pub url: String,
    #[schemars(regex(pattern = r"^[0-9a-f]{64}$"))]
    pub sha256: String,
    #[schemars(range(min = 1, max = 536870912))]
    pub size: u64,
    #[schemars(length(min = 1, max = 128))]
    pub license: String,
    #[schemars(regex(pattern = r"^[A-Za-z0-9._+-]{1,128}$"))]
    pub release_tag: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<crate::CoreIdentity>,
}

impl CoreCatalogEntry {
    pub fn validate(&self) -> Result<(), MetadataError> {
        if !is_core_id(&self.plugin_id) {
            return Err(MetadataError::SchemaMismatch("core.plugin_id"));
        }
        if !is_bounded_text(&self.display_name, 1, 64) {
            return Err(MetadataError::ResponseBounds("core.display_name"));
        }
        if !is_bounded_text(&self.family_name, 1, 64) {
            return Err(MetadataError::ResponseBounds("core.family_name"));
        }
        crate::validate_core_version(&self.version, self.identity.as_ref())?;
        if !is_bounded_text(&self.abi, 1, 128) {
            return Err(MetadataError::SchemaMismatch("core.abi"));
        }
        if !is_platform_triple(&self.platform) {
            return Err(MetadataError::SchemaMismatch("core.platform"));
        }
        self.validate_release_url()?;
        if !is_sha256_hex(&self.sha256) {
            return Err(MetadataError::SchemaMismatch("core.sha256"));
        }
        if self.size == 0 || self.size > MAX_CORE_PACKAGE_BYTES {
            return Err(MetadataError::ResponseBounds("core.size"));
        }
        if !is_bounded_text(&self.license, 1, 128) {
            return Err(MetadataError::ResponseBounds("core.license"));
        }
        Ok(())
    }

    /// Check the original URL before an HTTP client can normalize its path.
    pub fn validate_release_url(&self) -> Result<(), MetadataError> {
        if !is_release_tag(&self.release_tag) {
            return Err(MetadataError::SchemaMismatch("core.release_tag"));
        }
        let path = self
            .url
            .strip_prefix(LEGACY_CORE_RELEASE_URL_PREFIX)
            .or_else(|| self.designated_release_path());
        if path
            .and_then(|path| path.split_once('/'))
            .is_some_and(|(tag, asset)| {
                tag == self.release_tag
                    && (1..=256).contains(&asset.len())
                    && asset != "."
                    && asset != ".."
                    && asset.bytes().all(is_asset_byte)
            })
        {
            Ok(())
        } else {
            Err(MetadataError::SchemaMismatch("core.url"))
        }
    }

    fn designated_release_path(&self) -> Option<&str> {
        let (repo, path) = self
            .url
            .strip_prefix(CORE_REPOSITORY_URL_PREFIX)?
            .split_once('/')?;
        if designated_release_repo(&self.plugin_id) != Some(repo)
            || self.identity.as_ref().is_some_and(|identity| {
                identity
                    .adapter
                    .repo
                    .strip_prefix(CORE_REPOSITORY_URL_PREFIX)
                    != Some(repo)
            })
        {
            return None;
        }
        path.strip_prefix("releases/download/")
    }

    pub fn display_version(&self) -> String {
        self.identity.as_ref().map_or_else(
            || self.version.clone(),
            crate::CoreIdentity::display_version,
        )
    }

    pub fn release_cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (&self.identity, &other.identity) {
            (Some(a), Some(b)) => a.release_sequence.cmp(&b.release_sequence),
            (Some(_), None) => std::cmp::Ordering::Greater,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (None, None) => semver::Version::parse(&self.version)
                .ok()
                .cmp(&semver::Version::parse(&other.version).ok()),
        }
    }

    /// Compare installation identity, never the plugin's independent crate version.
    pub fn is_update_for(&self, version: &str, identity: Option<&crate::CoreIdentity>) -> bool {
        if self.version == version {
            return false;
        }
        match (&self.identity, identity) {
            (Some(candidate), Some(installed)) => {
                candidate.release_sequence > installed.release_sequence
            }
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => match (
                semver::Version::parse(&self.version),
                semver::Version::parse(version),
            ) {
                (Ok(candidate), Ok(installed)) => candidate > installed,
                _ => false,
            },
        }
    }
}

impl CoreCatalog {
    pub fn validate(&self) -> Result<(), MetadataError> {
        if !matches!(
            self.schema.as_str(),
            CORE_CATALOG_SCHEMA_VERSION
                | CORE_CATALOG_V2_SCHEMA_VERSION
                | LEGACY_CORE_CATALOG_SCHEMA_VERSION
        ) {
            return Err(MetadataError::SchemaMismatch("cores.schema"));
        }
        if self.entries.len() > MAX_ENTRIES {
            return Err(MetadataError::ResponseBounds("cores.entries"));
        }
        let mut keys = BTreeSet::new();
        let mut sequences = std::collections::BTreeMap::new();
        for entry in &self.entries {
            entry.validate()?;
            if self.schema != CORE_CATALOG_SCHEMA_VERSION
                && !entry.url.starts_with(LEGACY_CORE_RELEASE_URL_PREFIX)
            {
                return Err(MetadataError::SchemaMismatch("core.url"));
            }
            if self.schema == LEGACY_CORE_CATALOG_SCHEMA_VERSION && entry.identity.is_some() {
                return Err(MetadataError::SchemaMismatch("cores.legacy_identity"));
            }
            if let Some(identity) = &entry.identity {
                let key = (&entry.plugin_id, identity.release_sequence);
                if sequences
                    .insert(key, &entry.version)
                    .is_some_and(|old| old != &entry.version)
                {
                    return Err(MetadataError::SchemaMismatch("cores.release_sequence"));
                }
            }
            if !keys.insert((
                entry.plugin_id.as_str(),
                entry.platform.as_str(),
                entry.version.as_str(),
            )) {
                return Err(MetadataError::Duplicate(format!(
                    "{}/{}/{}",
                    entry.plugin_id, entry.platform, entry.version
                )));
            }
        }
        Ok(())
    }

    pub fn latest(&self, plugin_id: &str, platform: &str, abi: &str) -> Option<&CoreCatalogEntry> {
        self.entries
            .iter()
            .filter(|entry| {
                entry.plugin_id == plugin_id && entry.platform == platform && entry.abi == abi
            })
            .max_by(|left, right| left.release_cmp(right))
    }
}

pub fn parse_core_catalog(bytes: &[u8]) -> Result<CoreCatalog, MetadataError> {
    let catalog: CoreCatalog = serde_json::from_value(
        crate::parse_unique_json(bytes).map_err(|_| MetadataError::SchemaMismatch("cores.json"))?,
    )
    .map_err(|_| MetadataError::SchemaMismatch("cores.json"))?;
    catalog.validate()?;
    Ok(catalog)
}

fn is_platform_triple(value: &str) -> bool {
    let segment = |part: &str| {
        (1..=32).contains(&part.len())
            && part
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    };
    value
        .split_once('-')
        .is_some_and(|(os, arch)| segment(os) && segment(arch))
}

pub(crate) fn is_release_tag(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value != "."
        && value != ".."
        && value.bytes().all(is_asset_byte)
}

fn is_asset_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+')
}

// Catalog provenance does not authorize a new repository for an existing plugin ID.
fn designated_release_repo(plugin_id: &str) -> Option<&str> {
    Some(match plugin_id {
        "shinki.emu.adv32" => "shinki-emu-adv32",
        "shinki.emu.cmvs" => "shinki-emu-cmvs",
        "shinki.emu.flyingshine-dsf" => "shinki-emu-flyingshine-dsf",
        "shinki.emu.lucifen" => "shinki-emu-lucifen",
        "shinki.emu.musica" => "shinki-emu-musica",
        "whitealbum2-Android" => "shinki-leaf",
        "art3m1s-core" | "cmvs-rs" | "CrySirror" | "ethornell-rs" | "impacto"
        | "kirikiroid2-web" | "krkr2" | "ReMinori" | "renpy" | "rfvp" | "sena-rs" | "siglus_rs" => {
            plugin_id
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_core_catalog;

    fn catalog(repo: &str) -> Vec<u8> {
        format!(
            r#"{{"schema":"shinki.emu.cores.v3","entries":[{{
                "plugin_id":"shinki.emu.flyingshine-dsf",
                "display_name":"FlyingShine DSF",
                "family_name":"FlyingShine DSF",
                "version":"0.1.0",
                "abi":"shinki.emu.native.c.v4",
                "platform":"windows-x86_64",
                "url":"https://github.com/Project-Shinkirou/{repo}/releases/download/0.1.0/pkg.zip",
                "sha256":"{}","size":1,"license":"GPL-3.0-only","release_tag":"0.1.0"
            }}]}}"#,
            "a".repeat(64)
        )
        .into_bytes()
    }

    #[test]
    fn flying_shine_release_must_use_its_designated_repository() {
        let valid = parse_core_catalog(&catalog("shinki-emu-flyingshine-dsf"));
        assert!(valid.is_ok(), "{valid:?}");
        assert!(parse_core_catalog(&catalog("shinki-emu-musica")).is_err());
        assert!(parse_core_catalog(&catalog("shinki-emu-flyingshine-dsf-old")).is_err());
    }
}
