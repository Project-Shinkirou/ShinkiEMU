mod compatibility;
mod core_identity;
mod core_recognition;
mod core_repository;
mod core_runtime;
mod cores;
mod cover;
pub use cover::cover_url;
mod fields;
mod index;
mod json;
pub mod kana;
mod license;
mod matcher;
mod model;
pub mod nextmoe;
mod patches;
mod presets;
#[cfg(not(target_arch = "wasm32"))]
mod sync;
#[cfg(not(target_arch = "wasm32"))]
mod vndb;
pub use core_identity::{
    AdapterIdentity, CoreIdentity, UpstreamIdentity, UpstreamRefKind, is_git_ref,
    validate_core_version,
};
pub use core_recognition::{CoreRecognition, CoreRecognitionRule};
pub use core_repository::{
    CORE_REPOSITORY_SCHEMA, CoreRepository, OFFICIAL_CORE_REPOSITORY, RuntimeRelease,
    canonical_core_source, is_https_asset, official_repo_name, parse_catalog_for,
    parse_core_repository, parse_portable_catalog, same_https_origin,
};
pub use core_runtime::{
    AndroidContext, CORE_PACKAGE_V2_SCHEMA, CoreImplementation, MAX_CORE_IMPLEMENTATIONS,
    RuntimeDescriptor, is_engine_family_id, target_platform,
};
pub use json::parse_unique_json;
pub use patches::*;

/// The only schema export used by the build tool and checked-in schema files.
pub fn metadata_json_schemas() -> std::collections::BTreeMap<String, serde_json::Value> {
    std::collections::BTreeMap::from([
        (
            "compatibility.v4.schema.json".into(),
            serde_json::from_str(include_str!("../schemas/compatibility.v4.schema.json"))
                .expect("legacy schema"),
        ),
        (
            "compatibility.v5.schema.json".into(),
            compatibility_json_schema(),
        ),
        (
            "cores.v3.schema.json".into(),
            serde_json::to_value(schemars::schema_for!(CoreCatalog)).expect("schema"),
        ),
        (
            "cores.v2.schema.json".into(),
            serde_json::from_str(include_str!("../schemas/cores.v2.schema.json"))
                .expect("legacy schema"),
        ),
        (
            "cores.v1.schema.json".into(),
            serde_json::from_str(include_str!("../schemas/cores.v1.schema.json"))
                .expect("legacy schema"),
        ),
        (
            "presets.v1.schema.json".into(),
            serde_json::to_value(schemars::schema_for!(PresetDatabase)).expect("schema"),
        ),
        (
            "index.v1.schema.json".into(),
            serde_json::to_value(schemars::schema_for!(MetadataIndex)).expect("schema"),
        ),
        (
            "patches.v1.schema.json".into(),
            serde_json::from_str(include_str!("../schemas/patches.v1.schema.json"))
                .expect("legacy schema"),
        ),
        (
            "patches.v2.schema.json".into(),
            serde_json::to_value(schemars::schema_for!(PatchCatalog)).expect("schema"),
        ),
    ])
}

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_env = "ohos")))]
mod bangumi;

#[cfg(not(any(target_arch = "wasm32", target_os = "android", target_env = "ohos")))]
pub use bangumi::{BangumiProvider, BangumiProviderConfig};
pub use compatibility::{
    COMPATIBILITY_SCHEMA_VERSION, CompatibilityDatabase, CompatibilityEntry, CompatibilityError,
    CompatibilityStatus, LEGACY_COMPATIBILITY_SCHEMA_VERSION, compatibility_json_schema,
    parse_compatibility_database,
};
pub use cores::{
    CORE_CATALOG_SCHEMA_VERSION, CORE_CATALOG_V2_SCHEMA_VERSION, CoreCatalog, CoreCatalogEntry,
    LEGACY_CORE_CATALOG_SCHEMA_VERSION, LEGACY_CORE_RELEASE_URL_PREFIX, MAX_CORE_PACKAGE_BYTES,
    parse_core_catalog,
};
#[cfg(not(target_arch = "wasm32"))]
pub use cover::{CoverFetcher, CoverPolicy};
pub use fields::{is_core_id, is_vndb_vn_id};
pub use index::{
    IndexedFile, MAX_METADATA_FILE_BYTES, MAX_METADATA_TOTAL_BYTES, METADATA_INDEX_FILE,
    METADATA_INDEX_SCHEMA_VERSION, MetadataIndex, parse_metadata_index,
};
pub use license::{MetadataLicenseManifest, ReleaseUse};
pub use matcher::{
    MATCHER_VERSION, MatchInput, match_metadata, normalize_title, unique_exact_match,
};
pub use model::*;
#[cfg(not(target_arch = "wasm32"))]
pub use nextmoe::{
    DEFAULT_NEXTMOE_BASE_URL, NextmoeProvider, NextmoeProviderConfig, NextmoeWorkMatch,
};
pub use presets::{PRESET_DATABASE_SCHEMA_VERSION, Preset, PresetDatabase, parse_preset_database};
#[cfg(not(target_arch = "wasm32"))]
pub use sync::{
    CoreRepositorySnapshot, CoreRepositorySyncClient, CoreRepositorySyncOutcome,
    DEFAULT_METADATA_BASE_URL, MetadataSyncClient, SyncOutcome,
};
#[cfg(not(target_arch = "wasm32"))]
pub use vndb::{VndbProvider, VndbProviderConfig, plain_description};

#[allow(async_fn_in_trait)]
pub trait MetadataProvider: Send + Sync {
    fn provider_id(&self) -> MetadataProviderId;
    async fn search(
        &self,
        query: &MetadataSearchQuery,
    ) -> Result<Vec<MetadataRecord>, MetadataError>;
    async fn fetch_by_id(&self, remote_id: &str) -> Result<MetadataRecord, MetadataError>;
    async fn fetch_cover(
        &self,
        record: &MetadataRecord,
        allow_sensitive: bool,
    ) -> Result<CoverAsset, MetadataError>;
    /// Fetch the concrete releases (versions) of a visual novel, keyed by the
    /// VNDB release id (`rID`). Used to pin a local installation to a specific
    /// game version so compatibility can be reported per-version. Only the VNDB
    /// provider returns releases; Bangumi is used solely for progress tracking
    /// and returns an empty list.
    async fn fetch_releases(&self, remote_id: &str) -> Result<Vec<MetadataRelease>, MetadataError>;
}
