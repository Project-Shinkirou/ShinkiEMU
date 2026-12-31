pub mod browser_export;
pub mod browser;
pub mod diagnostics;
mod gamepad;
mod graphics_backend;
mod host;
pub mod modal_service;
pub mod platform;

pub const MCP_ENABLED_KEY: &str = "mcp.enabled";

/// Keep existing stdio integrations working until the user opts out.
pub fn mcp_enabled(library: &shinki_emu_manager_core::Library) -> Result<bool, String> {
    library.app_state::<bool>(MCP_ENABLED_KEY)
        .map(|value| value.unwrap_or(true))
        .map_err(|error| error.to_string())
}

pub const SCAN_DEPTH_KEY: &str = "library.scan_depth";
pub use shinki_emu_probe::scan::DEFAULT_SCAN_DEPTH;
pub use shinki_emu_manager_domain::MAX_CONFIGURED_SCAN_DEPTH;
pub mod startup;
pub mod filter_platform;
pub mod window_service;

extern crate self as shinki_emu_manager;

/// Product builds inject their release version; local builds use the package version.
pub const fn version() -> &'static str {
    env!("SHINKI_EMU_PRODUCT_VERSION")
}

pub use host::{
    CloseDecision, ConfigPathPick, FilterApply, FilterChainEdit,
    HostError, HostExit, KeyCaptureState, ManagerController, SnackbarOutcome, close_requested, run_manager,
    run_manager_with_initial_state,
};
#[cfg(not(any(target_os = "android", target_os = "ios", target_env = "ohos")))]
pub use host::{HeadlessLiveConfig, HeadlessLiveReport, LiveAction, run_manager_headless};

// Android (NativeActivity) and OHOS (NAPI) load the Manager as a cdylib; the
// application modules and their entrypoints come from the shared binary root.
#[cfg(any(target_os = "android", target_env = "ohos"))]
include!("main.rs");

#[cfg(test)]
#[test]
fn manager_mcp_access_defaults_to_enabled_and_follows_the_library() {
    use shinki_emu_manager_core::Library;
    let mut db = Library::in_memory().unwrap();
    assert!(mcp_enabled(&db).unwrap());
    for enabled in [false, true] {
        db.set_app_state(MCP_ENABLED_KEY, &enabled).unwrap();
        assert_eq!(mcp_enabled(&db).unwrap(), enabled);
    }
}
