//! Manager-side native engine loading and sessions.

use shinki_emu_probe::family;
mod family_diagnostics;
mod family_loader;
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

#[repr(C)]
pub(crate) struct CaptionV1 {
    context: *mut std::ffi::c_void,
    publish: unsafe extern "C" fn(
        *mut std::ffi::c_void,
        u64,
        u64,
        u64,
        shinki_emu_abi::Bytes,
        shinki_emu_abi::Bytes,
    ),
    preview: unsafe extern "C" fn(
        *mut std::ffi::c_void,
        u64,
        u64,
        u64,
        shinki_emu_abi::Bytes,
        shinki_emu_abi::Bytes,
    ),
}
static CAPTION: std::sync::Mutex<Option<(u64, u64, u64, String, String)>> =
    std::sync::Mutex::new(None);
pub fn take_caption() -> Option<(String, String)> {
    CAPTION.lock().ok()?.take().map(|v| (v.3, v.4))
}
unsafe extern "C" fn publish_caption(
    _: *mut std::ffi::c_void,
    session: u64,
    context: u64,
    seq: u64,
    source: shinki_emu_abi::Bytes,
    target: shinki_emu_abi::Bytes,
) {
    let (Ok(a), Ok(b)) = (unsafe { source.text(65536) }, unsafe {
        target.text(1048576)
    }) else {
        return;
    };
    if let Ok(mut slot) = CAPTION.lock() {
        if slot
            .as_ref()
            .is_some_and(|s| (s.0, s.1, s.2) > (session, context, seq))
        {
            return;
        }
        *slot = Some((
            session,
            context,
            seq,
            a.to_owned(),
            if b == a { String::new() } else { b.to_owned() },
        ));
    }
}
