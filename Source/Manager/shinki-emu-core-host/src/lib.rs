//! Manager-side native engine loading and sessions.

use shinki_emu_probe::family;
mod audio;
pub use audio::AudioPreview;
pub mod callbacks;
mod family_diagnostics;
#[cfg(feature = "diagnostic-log")]
pub mod diagnostic_log;
mod family_loader;
pub use family_loader::{BrowserSession, Entry, Format};
mod file_tree;
pub use file_tree::{NativeFileTree, TreeEntry, TreeProvider};
mod family_registry;
mod native_config;
mod native_frame;
mod native_module_owner;
#[cfg(test)]
mod test_native;
use family::{FamilyCapability, FamilyExtension, FamilyPluginDescriptor, RenderSupport};
pub use family_diagnostics::{
    NativeDiagnostic, set_emit as set_diagnostic_emit, set_enabled as set_diagnostic_enabled,
    set_flush as set_diagnostic_flush,
};
pub use family_loader::{
    FamilyLoadError, LoadedFamilyPlugin, NativeOpenRequest, NativeSession, no_host_services,
};
pub use family_registry::{
    FamilyDirectoryLoadError, FamilyDirectoryLoadReport, FamilyDiscovery, FamilyProviderRegistry,
    discover_core_directories, discover_family_libraries, is_family_library_path, library_stem,
};
pub use native_config::{ConfigFileFilter, ConfigPathOptions};
use shinki_emu_manager_core::{NativeCancellation, model};

use family::INDEPENDENT_FAMILY_ABI_FINGERPRINT;
