#[cfg(target_os = "emscripten")]
fn main() {
    let result = shinki_emu_patch::run()
        .unwrap_or_else(|error| serde_json::json!({"error":error.to_string()}));
    std::fs::write("/result.json", result.to_string()).expect("worker result");
}
#[cfg(not(target_os = "emscripten"))]
fn main() {
    panic!("browser worker requires wasm32-unknown-emscripten")
}
