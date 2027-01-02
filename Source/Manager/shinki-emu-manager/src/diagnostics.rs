//! Manager's UI level settings retain their existing contract; the log
//! writer and typed native sink are shared with the stdio host.
pub(crate) use shinki_emu_core_host::diagnostic_log::level_is_configurable;
pub use shinki_emu_core_host::diagnostic_log::{ARCHIVES, FILE_NAME, SCHEMA, install};
pub(crate) use shinki_emu_manager_domain::commands::valid_level;

pub(crate) fn set_level(level: &str) -> Result<(), String> {
    if !valid_level(level) {
        return Err("SHINKI_EMU_LOG_LEVEL_UNAVAILABLE".into());
    }
    shinki_emu_core_host::diagnostic_log::set_level(level)
}
