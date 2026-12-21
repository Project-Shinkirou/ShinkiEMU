use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    MetadataError,
    fields::{is_bounded_text, is_core_id},
};

pub const CORE_PACKAGE_V2_SCHEMA: &str = "shinki.emu.core_package.v2";
pub const MAX_CORE_IMPLEMENTATIONS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AndroidContext {
    Optional,
    Required,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoreImplementation {
    pub plugin_id: String,
    pub family_id: String,
}

/// Data-only description of a packaged library, shared with its release entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimeDescriptor {
    pub display_name: String,
    pub target: String,
    pub android_context: AndroidContext,
    pub implementations: Vec<CoreImplementation>,
}

impl RuntimeDescriptor {
    /// Validates the wire format. Engine membership is a separate host capability check.
    pub fn validate(&self) -> Result<(), MetadataError> {
        let invalid = MetadataError::SchemaMismatch;
        if !is_bounded_text(&self.display_name, 1, 64) || self.display_name.trim().is_empty() {
            return Err(invalid("runtime.display_name"));
        }
        if target_platform(&self.target).is_none() {
            return Err(invalid("runtime.target"));
        }
        if self.android_context == AndroidContext::Required && !self.target.ends_with("-android") {
            return Err(invalid("runtime.android_context"));
        }
        if !(1..=MAX_CORE_IMPLEMENTATIONS).contains(&self.implementations.len())
            || self
                .implementations
                .iter()
                .any(|item| !is_core_id(&item.plugin_id) || !is_engine_family_id(&item.family_id))
            || self
                .implementations
                .windows(2)
                .any(|pair| pair[0].plugin_id >= pair[1].plugin_id)
        {
            return Err(invalid("runtime.implementations"));
        }
        Ok(())
    }
}

pub fn is_engine_family_id(value: &str) -> bool {
    value.len() <= 64
        && value.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Maps the supported Rust target triples to their catalog platform keys.
/// Simulator and device packages retain distinct target triples.
pub fn target_platform(target: &str) -> Option<&'static str> {
    Some(match target {
        "wasm32-unknown-unknown" | "wasm32-unknown-emscripten" => "web-wasm32",
        "x86_64-pc-windows-msvc" => "windows-x86_64",
        "x86_64-unknown-linux-gnu" => "linux-x86_64",
        "x86_64-apple-darwin" => "macos-x86_64",
        "aarch64-apple-darwin" => "macos-aarch64",
        "x86_64-linux-android" => "android-x86_64",
        "aarch64-linux-android" => "android-aarch64",
        "aarch64-apple-ios" | "aarch64-apple-ios-sim" => "ios-aarch64",
        "x86_64-apple-ios" => "ios-x86_64",
        "aarch64-unknown-linux-ohos" => "ohos-aarch64",
        "x86_64-unknown-linux-ohos" => "ohos-x86_64",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_descriptor_contract() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/core-runtime-v2.json")).unwrap();
        for (key, expected) in [("valid", true), ("invalid", false)] {
            for case in cases[key].as_array().unwrap() {
                let valid = serde_json::from_value::<RuntimeDescriptor>(case.clone())
                    .is_ok_and(|value| value.validate().is_ok());
                assert_eq!(valid, expected, "{case}");
            }
        }
    }

    #[test]
    fn implementation_count_is_bounded() {
        let mut descriptor = RuntimeDescriptor {
            display_name: "Demo".into(),
            target: "x86_64-pc-windows-msvc".into(),
            android_context: AndroidContext::Optional,
            implementations: (0..128)
                .map(|i| CoreImplementation {
                    plugin_id: format!("demo.{i:03}"),
                    family_id: "fvp".into(),
                })
                .collect(),
        };
        assert!(descriptor.validate().is_ok());
        descriptor.implementations.push(CoreImplementation {
            plugin_id: "demo.128".into(),
            family_id: "fvp".into(),
        });
        assert!(descriptor.validate().is_err());
    }
}
