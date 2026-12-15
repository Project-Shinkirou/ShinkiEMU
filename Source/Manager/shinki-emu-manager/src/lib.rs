pub mod diagnostics;
mod gamepad;
mod graphics_backend;
mod host;
pub mod modal_service;
pub mod platform;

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

// Android (NativeActivity) and OHOS (NAPI) load the Manager as a cdylib; the
// application modules and their entrypoints come from the shared binary root.
#[cfg(any(target_os = "android", target_env = "ohos"))]
include!("main.rs");
