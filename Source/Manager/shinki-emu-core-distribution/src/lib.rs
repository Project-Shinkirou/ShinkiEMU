//! Core package validation, installation and download jobs.
#[cfg(not(target_arch="wasm32"))]
pub mod core_download;
pub mod core_package;
