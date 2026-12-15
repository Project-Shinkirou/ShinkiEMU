//! Engine recognition rules and game-tree detection.
pub mod detection;
pub mod engine_families;

pub const INDEPENDENT_FAMILY_ABI_FINGERPRINT: &str = "shinki.emu.native.c.v4";

#[cfg(not(target_arch = "wasm32"))]
use shinki_emu_manager_core::NativeCancellation;

#[cfg(not(target_arch = "wasm32"))]
pub mod cache;
#[cfg(not(target_arch = "wasm32"))]
pub mod documents;
#[cfg(not(target_arch = "wasm32"))]
pub mod family;
#[cfg(not(target_arch = "wasm32"))]
pub mod scan;

// A dedicated browser worker is cancelled by terminating the worker.
#[cfg(target_arch = "wasm32")]
pub struct NativeCancellation;
#[cfg(target_arch = "wasm32")]
impl NativeCancellation {
    pub fn is_cancelled(&self) -> bool {
        false
    }
}
