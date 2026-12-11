//! Independent ShinkiEMU Manager data and host-side configuration.
//!
//! The Manager persists library metadata, play records, and user settings. A
//! Family owns engine execution, native files, media, and native saves; this
//! crate does not depend on the product Runtime, package/save containers, or
//! the former Family service interfaces.

mod appearance;
pub mod extensions;
mod filter_settings;
mod input_mapping;
mod library;
mod metadata;
pub mod model;
mod native_cancel;
mod play;
mod work_settings;
pub use native_cancel::NativeCancellation;
#[cfg(test)]
extern crate self as shinki_emu_manager_core;

pub use appearance::AppearanceSettings;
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
pub use play::{PlaySessionEndReason, PlaySessionRecord, PlayStats, RecentGameRecord};
pub use work_settings::{
    GameSettings, MAX_RENDER_EXTENT, RENDER_PRESET_HEIGHTS, RenderPreference, SurfaceRecord,
};

pub use family_configuration::{FamilyConfiguration, RetiredConfigEntry};
mod family_configuration;
