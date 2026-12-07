//! Wire contract for the core roster sealed by the platform application signature.
use serde::{Deserialize, Serialize};
use shinki_emu_metadata::{RuntimeDescriptor, is_core_id};
use std::collections::BTreeSet;

#[allow(dead_code, reason = "OHOS resolves the rawfile in the ArkTS bridge")]
pub const FILE: &str = "bundle-cores.json";
pub const MAX_BYTES: u64 = 1024 * 1024;
const SCHEMA: &str = "shinki.emu.signed_core_bundle.v1";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Selection {
    #[default]
    Configured,
    None,
}

impl Selection {
    pub fn includes_cores(self) -> bool {
        self == Self::Configured
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    schema: String,
    pub target: String,
    pub version: String,
    pub source_commit: String,
    pub bundled_cores: Selection,
    pub cores: Vec<Core>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Core {
    pub package_id: String,
    pub library: String,
    pub sha256: String,
    pub manifest_sha256: String,
}

impl Receipt {
    #[allow(dead_code, reason = "constructed by xtask, read by Manager")]
    pub fn new(
        target: &str,
        version: &str,
        commit: &str,
        selection: Selection,
        cores: Vec<Core>,
    ) -> Self {
        Self {
            schema: SCHEMA.into(),
            target: target.into(),
            version: version.into(),
            source_commit: commit.into(),
            bundled_cores: selection,
            cores,
        }
    }

    pub fn validate(&self, target: &str, version: &str, commit: &str) -> Result<(), String> {
        if self.schema != SCHEMA
            || self.target != target
            || self.version != version
            || self.source_commit != commit
            || !lower_hex(commit, 40)
            || self.bundled_cores.includes_cores() == self.cores.is_empty()
        {
            return Err("invalid signed bundle receipt or Manager provenance".into());
        }
        let mut ids = BTreeSet::new();
        let mut libraries = BTreeSet::new();
        for core in &self.cores {
            if !safe_id(&core.package_id)
                || !ids.insert(core.package_id.to_ascii_lowercase())
                || !libraries.insert(core.library.to_ascii_lowercase())
                || !lower_hex(&core.sha256, 64)
                || !lower_hex(&core.manifest_sha256, 64)
            {
                return Err(format!(
                    "invalid or duplicate signed bundle entry: {}",
                    core.package_id
                ));
            }
        }
        Ok(())
    }
}

impl Core {
    #[allow(dead_code, reason = "used by Manager runtime and shinki-pack")]
    pub fn manifest(&self) -> String {
        format!("cores/{}/core.json", self.package_id)
    }

    #[allow(dead_code, reason = "used by Manager runtime and shinki-pack")]
    pub fn check_runtime(&self, runtime: &RuntimeDescriptor, target: &str) -> Result<(), String> {
        runtime.validate().map_err(|error| error.to_string())?;
        if runtime.target != target {
            return Err(format!(
                "signed core package target mismatch: {}",
                self.package_id
            ));
        }
        Ok(())
    }
}

fn lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn safe_id(value: &str) -> bool {
    is_core_id(value) && value.as_bytes()[0].is_ascii_alphanumeric()
}
