use std::io::{Read, Seek};

pub(super) fn is_packaged_library(name: &str) -> bool {
    name.starts_with("shinki_emu_") && name.ends_with(".wasm")
}
pub(super) fn check_v2(
    name: &str,
    target: &str,
    mut reader: impl Read + Seek,
) -> Result<(), String> {
    let mut magic = [0; 8];
    if !matches!(
        target,
        "wasm32-unknown-unknown" | "wasm32-unknown-emscripten"
    ) || !is_packaged_library(name)
        || reader.read_exact(&mut magic).is_err()
        || &magic != b"\0asm\x01\0\0\0"
    {
        return Err("SHINKI_EMU_CORE_PACKAGE_TARGET".into());
    }
    Ok(())
}
