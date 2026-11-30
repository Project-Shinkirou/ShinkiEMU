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
        if self.identity.is_some() {
            let slug = self.plugin_id.to_ascii_lowercase().replace(['.', '_'], "-");
            if slug.len() > 32 || self.release_tag != format!("core-{slug}-{}", self.version) {
                return Err(MetadataError::SchemaMismatch("core.release_tag_identity"));
            }
        }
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
        "shinki.emu.lucifen" => "shinki-emu-lucifen",
        "shinki.emu.musica" => "shinki-emu-musica",
        "whitealbum2-Android" => "shinki-leaf",
        "art3m1s-core" | "cmvs-rs" | "ethornell-rs" | "impacto" | "kirikiroid2-web" | "krkr2"
        | "ReMinori" | "renpy" | "rfvp" | "sena-rs" | "siglus_rs" => plugin_id,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(version: &str) -> CoreCatalogEntry {
        CoreCatalogEntry {
            plugin_id: "shinki.emu.musica".into(),
            display_name: "Shinki Musica".into(),
            family_name: "Musica".into(),
            version: version.into(),
            abi: "shinki.emu.native.c.v3".into(),
            platform: "windows-x86_64".into(),
            url: format!(
                "{LEGACY_CORE_RELEASE_URL_PREFIX}emu-v{version}/shinki-emu-core-shinki_emu_musica-{version}-windows-x86_64.zip"
            ),
            sha256: "b".repeat(64),
            size: 1024,
            license: "MIT OR Apache-2.0".into(),
            release_tag: format!("emu-v{version}"),
            identity: None,
        }
    }

    fn catalog(entries: Vec<CoreCatalogEntry>) -> CoreCatalog {
        CoreCatalog {
            schema: CORE_CATALOG_SCHEMA_VERSION.into(),
            entries,
        }
    }

    #[test]
    fn latest_picks_highest_semver_for_platform_and_abi() {
        let catalog = catalog(vec![
            entry("0.2.0"),
            entry("0.10.0+public.1"),
            entry("0.9.1"),
        ]);
        let parsed = parse_core_catalog(&serde_json::to_vec(&catalog).unwrap()).unwrap();
        let latest = parsed
            .latest(
                "shinki.emu.musica",
                "windows-x86_64",
                "shinki.emu.native.c.v3",
            )
            .unwrap();
        assert_eq!(latest.version, "0.10.0+public.1");
        assert!(
            parsed
                .latest(
                    "shinki.emu.musica",
                    "windows-x86_64",
                    "shinki.emu.native.c.v2"
                )
                .is_none()
        );
    }

    #[test]
    fn preserves_case_sensitive_emulator_identity() {
        let mut reminori = entry("0.2.0");
        reminori.plugin_id = "ReMinori".into();
        let parsed =
            parse_core_catalog(&serde_json::to_vec(&catalog(vec![reminori])).unwrap()).unwrap();
        assert_eq!(
            parsed
                .latest("ReMinori", "windows-x86_64", "shinki.emu.native.c.v3")
                .unwrap()
                .plugin_id,
            "ReMinori"
        );
        assert!(
            parsed
                .latest("reminori", "windows-x86_64", "shinki.emu.native.c.v3")
                .is_none()
        );
    }

    #[test]
    fn parsed_catalog_binds_separate_release_urls_to_their_designated_cores() {
        for (id, repo) in [
            ("shinki.emu.adv32", "shinki-emu-adv32"),
            ("shinki.emu.cmvs", "shinki-emu-cmvs"),
            ("shinki.emu.lucifen", "shinki-emu-lucifen"),
            ("shinki.emu.musica", "shinki-emu-musica"),
            ("whitealbum2-Android", "shinki-leaf"),
            ("art3m1s-core", "art3m1s-core"),
            ("cmvs-rs", "cmvs-rs"),
            ("ethornell-rs", "ethornell-rs"),
            ("impacto", "impacto"),
            ("kirikiroid2-web", "kirikiroid2-web"),
            ("krkr2", "krkr2"),
            ("ReMinori", "ReMinori"),
            ("renpy", "renpy"),
            ("rfvp", "rfvp"),
            ("sena-rs", "sena-rs"),
            ("siglus_rs", "siglus_rs"),
        ] {
            let mut legacy = entry("0.2.0");
            legacy.plugin_id = id.into();
            let mut separate = legacy.clone();
            separate.version = "0.3.0".into();
            separate.release_tag = "core-v0.3.0".into();
            separate.url = format!(
                "https://github.com/Project-Shinkirou/{repo}/releases/download/core-v0.3.0/core.zip"
            );
            let mixed = catalog(vec![legacy, separate.clone()]);
            let parsed = parse_core_catalog(&serde_json::to_vec(&mixed).unwrap()).unwrap();
            assert_eq!(
                parsed.latest(id, "windows-x86_64", "shinki.emu.native.c.v3"),
                Some(&separate)
            );
            for schema in [
                LEGACY_CORE_CATALOG_SCHEMA_VERSION,
                CORE_CATALOG_V2_SCHEMA_VERSION,
            ] {
                assert_core_url_error(&CoreCatalog {
                    schema: schema.into(),
                    entries: vec![separate.clone()],
                });
            }
        }
    }

    #[test]
    fn parsed_catalog_rejects_spoofed_or_malformed_asset_urls() {
        let mut candidate = entry("0.2.0");
        let base = "https://github.com/Project-Shinkirou/shinki-emu-musica/releases/download";
        let tail = "emu-v0.2.0/core.zip";
        for url in [
            format!("{base}/emu-v0.2.0/../core.zip"),
            format!("{base}/emu-v0.2.0/%2e%2e"),
            format!("{base}/emu-v0.2.0/.."),
            format!("{base}/emu-v0.2.0/nested/core.zip"),
            format!("{base}/emu-v0.2.0/"),
            format!("{base}/emu-v0.2.0//core.zip"),
            format!("{base}/emu-v0.2.0/{}", "a".repeat(257)),
            format!("{base}/{tail}?x=1"),
            format!("{base}/{tail}#x"),
            format!("{base}/{tail}\n"),
            format!("{base}/{tail}\\extra"),
            format!(
                "{}/{tail}",
                base.replace("shinki-emu-musica", "shinki-emu-cmvs")
            ),
            format!("{}/{tail}", base.replace("shinki-emu-musica", "unknown")),
            format!(
                "{}/{tail}",
                base.replace("Project-Shinkirou", "another-org")
            ),
            format!("{}/{tail}", base.replace("https://", "http://")),
            format!(
                "{}/{tail}",
                base.replace("github.com", "github.com.evil.example")
            ),
            format!("{}/{tail}", base.replace("github.com", "other@github.com")),
            format!("{}/{tail}", base.replace("github.com", "github.com:443")),
        ] {
            candidate.url = url;
            assert_core_url_error(&catalog(vec![candidate.clone()]));
        }
        candidate.plugin_id = "unknown".into();
        candidate.url = format!("{base}/{tail}");
        assert_core_url_error(&catalog(vec![candidate]));
    }

    fn assert_core_url_error(catalog: &CoreCatalog) {
        assert!(
            matches!(
                parse_core_catalog(&serde_json::to_vec(catalog).unwrap()),
                Err(MetadataError::SchemaMismatch("core.url"))
            ),
            "{catalog:?}"
        );
    }

    #[test]
    fn parsed_catalog_rejects_unsafe_core_ids() {
        let mut core = entry("0.2.0");
        core.plugin_id = "example.".into();
        assert!(matches!(
            parse_core_catalog(&serde_json::to_vec(&catalog(vec![core])).unwrap()),
            Err(MetadataError::SchemaMismatch("core.plugin_id"))
        ));
    }

    #[test]
    fn rejects_unsafe_legacy_urls_duplicates_and_bad_versions() {
        for url in [
            "https://example.com/core.zip",
            "https://github.com/Project-Shinkirou/ShinkiEMU/releases/download/emu-v0.2.0/../x.zip",
        ] {
            let mut invalid = entry("0.2.0");
            invalid.url = url.into();
            assert_core_url_error(&catalog(vec![invalid]));
        }
        let mut mismatched_tag = entry("0.2.0");
        mismatched_tag.release_tag = "emu-v0.3.0".into();
        assert!(matches!(
            catalog(vec![mismatched_tag]).validate(),
            Err(MetadataError::SchemaMismatch("core.url"))
        ));
        assert!(matches!(
            catalog(vec![entry("0.2.0"), entry("0.2.0")]).validate(),
            Err(MetadataError::Duplicate(_))
        ));
        let mut bad_version = entry("0.2.0");
        bad_version.version = "latest".into();
        assert!(catalog(vec![bad_version]).validate().is_err());
        let mut oversized = entry("0.2.0");
        oversized.size = MAX_CORE_PACKAGE_BYTES + 1;
        assert!(catalog(vec![oversized]).validate().is_err());
    }

    fn external(
        kind: crate::UpstreamRefKind,
        reference: &str,
        sequence: u64,
        adapter: char,
    ) -> CoreCatalogEntry {
        let identity = crate::CoreIdentity {
            upstream: crate::UpstreamIdentity {
                repo: "https://github.com/example/engine".into(),
                ref_kind: kind,
                ref_name: reference.into(),
                commit: "a".repeat(40),
            },
            adapter: crate::AdapterIdentity {
                repo: "https://github.com/Project-Shinkirou/engine".into(),
                branch: "shinki/integration".into(),
                commit: adapter.to_string().repeat(40),
            },
            release_sequence: sequence,
        };
        let mut result = entry("1.0.0");
        result.plugin_id = "engine".into();
        result.version = identity.version();
        result.release_tag = format!("core-engine-{}", result.version);
        result.url = format!(
            "{LEGACY_CORE_RELEASE_URL_PREFIX}{}/engine.zip",
            result.release_tag
        );
        result.identity = Some(identity);
        result
    }

    #[test]
    fn parsed_catalog_requires_the_registered_adapter_for_typed_releases() {
        let mut release = external(crate::UpstreamRefKind::Branch, "main", 1, 'b');
        release.plugin_id = "ReMinori".into();
        let set_origin = |release: &mut CoreCatalogEntry, adapter: &str, asset_repo: &str| {
            let identity = release.identity.as_mut().unwrap();
            identity.adapter.repo = format!("https://github.com/Project-Shinkirou/{adapter}");
            release.version = identity.version();
            release.release_tag = format!("core-reminori-{}", release.version);
            release.url = format!(
                "https://github.com/Project-Shinkirou/{asset_repo}/releases/download/{}/core.zip",
                release.release_tag
            );
        };
        set_origin(&mut release, "ReMinori", "ReMinori");
        parse_core_catalog(&serde_json::to_vec(&catalog(vec![release.clone()])).unwrap()).unwrap();
        for (adapter, asset_repo) in [
            ("ReMinori", "reminori"),
            ("ReMinori", "rfvp"),
            ("rfvp", "ReMinori"),
            ("rfvp", "rfvp"),
            ("unknown", "unknown"),
        ] {
            set_origin(&mut release, adapter, asset_repo);
            assert_core_url_error(&catalog(vec![release.clone()]));
        }
    }

    #[test]
    fn tagged_and_slash_branch_consumers_use_provenance_not_semver_or_hash_order() {
        use crate::UpstreamRefKind::{Branch, Tag};
        let tagged = external(Tag, "v1.2.3", 1, 'f');
        let branch = external(Branch, "release/next", 2, '1');
        let revision = external(Tag, "v1.2.3", 3, '2');
        assert!(semver::Version::parse(&branch.version).is_err());
        assert!(!branch.version.contains('/'));
        assert_ne!(tagged.version, revision.version);
        let same_slug = external(Branch, "release-next", 2, '1');
        assert_ne!(same_slug.version, branch.version);
        assert_eq!(branch.identity.as_ref().unwrap().version(), branch.version);
        for entries in [
            vec![tagged.clone(), revision.clone(), branch.clone()],
            vec![branch.clone(), tagged.clone(), revision.clone()],
        ] {
            let parsed =
                parse_core_catalog(&serde_json::to_vec(&catalog(entries)).unwrap()).unwrap();
            assert_eq!(
                parsed.latest("engine", "windows-x86_64", "shinki.emu.native.c.v3"),
                Some(&revision)
            );
        }
        assert!(revision.is_update_for(&tagged.version, tagged.identity.as_ref()));
        assert!(!tagged.is_update_for(&revision.version, revision.identity.as_ref()));
        assert_eq!(
            branch.display_version(),
            "release/next@aaaaaaaaaaaa (adapter 111111111111)"
        );
    }

    #[test]
    fn legacy_published_entries_survive_and_new_identity_wins_without_relabeling() {
        let mut old = entry("0.1.0-beta.3");
        old.plugin_id = "engine".into();
        let legacy = CoreCatalog {
            schema: LEGACY_CORE_CATALOG_SCHEMA_VERSION.into(),
            entries: vec![old.clone()],
        };
        assert_eq!(
            parse_core_catalog(&serde_json::to_vec(&legacy).unwrap())
                .unwrap()
                .entries,
            vec![old.clone()]
        );
        let new = external(crate::UpstreamRefKind::Branch, "main", 1, '1');
        let parsed = catalog(vec![new.clone(), old.clone()]);
        parsed.validate().unwrap();
        assert_eq!(
            parsed.latest("engine", "windows-x86_64", "shinki.emu.native.c.v3"),
            Some(&new)
        );
        assert!(new.is_update_for(&old.version, None));
        assert_eq!(parsed.entries[1], old);
    }

    #[test]
    fn rejects_forged_versions_traversal_provenance_and_ambiguous_sequence() {
        let valid = external(crate::UpstreamRefKind::Branch, "feature/next", 1, 'b');
        for bad_ref in [
            "../next",
            "main/../../other",
            "/main",
            "main.lock",
            "main\\\\next",
            "main@{1}",
            "main\\nnext",
        ] {
            let bad = external(crate::UpstreamRefKind::Branch, bad_ref, 1, 'b');
            assert!(bad.validate().is_err(), "{bad_ref}");
        }
        let mut forged = valid.clone();
        forged.version = "0.1.0-beta.9".into();
        assert!(forged.validate().is_err());
        let mut reused = external(crate::UpstreamRefKind::Tag, "v1.0", 1, 'c');
        reused.platform = "linux-x86_64".into();
        assert!(catalog(vec![valid.clone(), reused]).validate().is_err());
        for repository in [
            "https://github.com/project-shinkirou/engine",
            "https://github.com/./engine",
            "https://github.com/example/..",
            "https://github.com/example/engine.git",
            "https://github.com/example/engine.GIT",
        ] {
            let mut wrong_upstream = valid.clone();
            wrong_upstream.identity.as_mut().unwrap().upstream.repo = repository.into();
            wrong_upstream.version = wrong_upstream.identity.as_ref().unwrap().version();
            wrong_upstream.release_tag = format!("core-engine-{}", wrong_upstream.version);
            wrong_upstream.url = format!(
                "{LEGACY_CORE_RELEASE_URL_PREFIX}{}/engine.zip",
                wrong_upstream.release_tag
            );
            assert!(wrong_upstream.validate().is_err(), "{repository}");
        }
        let boundary = external(crate::UpstreamRefKind::Branch, &"x".repeat(256), 2, 'b');
        boundary.validate().unwrap();
        assert!(boundary.version.len() <= 88);
        assert!(
            external(crate::UpstreamRefKind::Branch, &"x".repeat(257), 2, 'b')
                .validate()
                .is_err()
        );
    }
}
