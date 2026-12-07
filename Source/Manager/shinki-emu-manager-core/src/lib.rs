//! Independent ShinkiEMU Manager data and host-side configuration.
//!
//! The Manager persists library metadata, play records, and user settings. A
//! Family owns engine execution, native files, media, and native saves; this
//! crate does not depend on the product Runtime, package/save containers, or
//! the former Family service interfaces.

mod appearance;
pub mod detection;
pub mod engine_families;
pub mod extensions;
mod family;
mod family_loader;
mod family_registry;
mod filter_settings;
mod input_mapping;
mod library;
mod metadata;
pub mod model;
mod native_cancel;
mod native_config;
mod native_frame;
mod native_module_owner;
mod play;
mod work_settings;
pub use native_cancel::NativeCancellation;
#[cfg(test)]
extern crate self as shinki_emu_manager_core;
#[cfg(test)]
mod test_native;
pub use family_diagnostics::{
    NativeDiagnostic, set_emit as set_diagnostic_emit, set_enabled as set_diagnostic_enabled,
    set_flush as set_diagnostic_flush,
};

pub use appearance::AppearanceSettings;
pub use family::{
    FamilyCapability, FamilyExtension, FamilyPluginDescriptor, FamilyPluginRegistry,
    FamilyPolicyError, FamilyProbeCandidate, FamilyProbeReport, FamilyProbeSelection,
    INDEPENDENT_FAMILY_ABI_FINGERPRINT, RenderSupport, SessionMenuEntry,
};
pub use family_loader::{
    FamilyLoadError, LoadedFamilyPlugin, NativeOpenRequest, NativeSession, no_host_services,
};
pub use family_registry::{
    FamilyDirectoryLoadError, FamilyDirectoryLoadReport, FamilyDiscovery, FamilyProviderRegistry,
    discover_core_directories, discover_family_libraries, is_family_library_path, library_stem,
};
pub use filter_settings::{
    Anime4kMode, Anime4kNetwork, Anime4kSize, FILTER_DEFAULT_STRENGTH, FILTER_SOURCE_BYTE_LIMIT,
    FilterSettings, FilterStage,
};
pub use input_mapping::{
    GamepadDeadzone, GamepadInput, InputMapping, default_vn_preset, input_key_code, input_key_name,
};
pub use library::{
    ExcludedGame, GameRecord, GameRelease, Library, LibraryError, LibraryRoot, LibrarySnapshot,
};
pub use metadata::{
    DisplayTitle, DisplayTitleSource, ExternalIdentityRecord, MetadataSnapshotRecord,
    MetadataSnapshotState,
};
pub use native_config::{ConfigFileFilter, ConfigPathOptions};
pub use play::{PlaySessionEndReason, PlaySessionRecord, PlayStats, RecentGameRecord};
pub use work_settings::{
    GameSettings, MAX_RENDER_EXTENT, RENDER_PRESET_HEIGHTS, RenderPreference, SurfaceRecord,
};

pub use family_configuration::{FamilyConfiguration, RetiredConfigEntry};
mod family_configuration;

mod family_diagnostics;
