//! Data exchanged by Manager and the patch executor. This crate has no
//! filesystem, networking, VM or UI dependencies.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// Patch receipt schema flags, independent of CoreKit capability bits.
pub const PROFILE_NATIVE_SCRIPT_IDENTITY: u64 = 64;
pub const PROFILE_CONFIGURED_FONT_PRIORITY: u64 = 128;
pub const PROFILE_NATIVE_EMBEDDED_TEXT: u64 = 256;
pub const PROFILE_NATIVE_NAME_RESOURCES: u64 = 512;
pub const PROFILE_AUTHORED_GALLERY_CLIP: u64 = 1024;
pub const PROFILE_CAPABILITIES: u64 = PROFILE_NATIVE_SCRIPT_IDENTITY
    | PROFILE_CONFIGURED_FONT_PRIORITY
    | PROFILE_NATIVE_EMBEDDED_TEXT
    | PROFILE_NATIVE_NAME_RESOURCES
    | PROFILE_AUTHORED_GALLERY_CLIP;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutputProfile {
    pub plugin_id: String,
    pub configuration: BTreeMap<String, String>,
    /// Semantic capabilities required from the loaded core's native descriptor.
    #[serde(
        default,
        skip_serializing_if = "no_required_capabilities",
        deserialize_with = "required_capabilities"
    )]
    pub required_capabilities: u64,
}

fn no_required_capabilities(required: &u64) -> bool {
    *required == 0
}

fn required_capabilities<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<u64, D::Error> {
    let required = u64::deserialize(deserializer)?;
    if required & !PROFILE_CAPABILITIES != 0 {
        return Err(serde::de::Error::custom("unknown required core capability"));
    }
    Ok(required)
}

impl OutputProfile {
    pub fn supported_by(&self, plugin_id: &str, supported: u64) -> bool {
        self.required_capabilities == 0
            || (self.plugin_id == plugin_id && self.required_capabilities & !supported == 0)
    }
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatchVerification {
    Pending,
    Ok,
    Failed,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub enum PatchActivity {
    #[default]
    Phase,
    Download {
        name: String,
        sha256: String,
        verification: PatchVerification,
    },
    Check {
        label: String,
        passed: Option<bool>,
        detail: String,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PatchProgress {
    pub phase: String,
    pub completed: u64,
    pub total: Option<u64>,
    pub activity: PatchActivity,
}
impl PatchProgress {
    pub fn download(
        name: String,
        sha256: String,
        verification: PatchVerification,
        completed: u64,
        total: Option<u64>,
    ) -> Self {
        Self {
            phase: format!("Downloading {name}"),
            completed,
            total,
            activity: PatchActivity::Download {
                name,
                sha256,
                verification,
            },
        }
    }
    pub fn check(label: String, passed: Option<bool>, detail: String) -> Self {
        Self {
            phase: label.clone(),
            completed: u64::from(passed.is_some()),
            total: Some(1),
            activity: PatchActivity::Check {
                label,
                passed,
                detail,
            },
        }
    }
}
