//! Independent ShinkiEMU Manager data and host-side configuration.
//!
//! The Manager persists library metadata, play records, and user settings. A
//! Family owns engine execution, native files, media, and native saves; this
//! crate does not depend on the product Runtime, package/save containers, or
//! the former Family service interfaces.

mod records;
pub use records::{GameRecord, PlayStats};
#[cfg(not(target_arch = "wasm32"))]
mod appearance;
#[cfg(not(target_arch = "wasm32"))]
pub mod extensions;
#[cfg(not(target_arch = "wasm32"))]
mod filter_settings;
#[cfg(not(target_arch = "wasm32"))]
mod input_mapping;
#[cfg(not(target_arch = "wasm32"))]
mod library;
#[cfg(not(target_arch = "wasm32"))]
mod metadata;
#[cfg(not(target_arch = "wasm32"))]
pub mod model;
#[cfg(not(target_arch = "wasm32"))]
mod native_cancel;
#[cfg(not(target_arch = "wasm32"))]
mod play;
#[cfg(not(target_arch = "wasm32"))]
mod work_settings;
#[cfg(not(target_arch = "wasm32"))]
pub use native_cancel::NativeCancellation;
#[cfg(test)]
extern crate self as shinki_emu_manager_core;

#[cfg(not(target_arch = "wasm32"))]
pub use appearance::AppearanceSettings;
#[cfg(not(target_arch = "wasm32"))]
pub use filter_settings::{
    Anime4kMode, Anime4kNetwork, Anime4kSize, FILTER_DEFAULT_STRENGTH, FILTER_SOURCE_BYTE_LIMIT,
    FilterSettings, FilterStage,
};
#[cfg(not(target_arch = "wasm32"))]
pub use input_mapping::{
    GamepadDeadzone, GamepadInput, InputMapping, default_vn_preset, input_key_code, input_key_name,
};
#[cfg(not(target_arch = "wasm32"))]
pub use library::{ExcludedGame, GameRelease, Library, LibraryError, LibraryRoot, LibrarySnapshot};
#[cfg(not(target_arch = "wasm32"))]
pub use metadata::{
    DisplayTitle, DisplayTitleSource, ExternalIdentityRecord, MetadataSnapshotRecord,
    MetadataSnapshotState,
};
#[cfg(not(target_arch = "wasm32"))]
pub use play::{PlaySessionEndReason, PlaySessionRecord, RecentGameRecord};
#[cfg(not(target_arch = "wasm32"))]
pub use work_settings::{
    GameSettings, MAX_RENDER_EXTENT, RENDER_PRESET_HEIGHTS, RenderPreference, SurfaceRecord,
};

#[cfg(not(target_arch = "wasm32"))]
pub use family_configuration::{FamilyConfiguration, RetiredConfigEntry};
#[cfg(not(target_arch = "wasm32"))]
mod family_configuration;
