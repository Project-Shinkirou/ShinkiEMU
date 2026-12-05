#[path = "build_support/catalog.rs"]
mod catalog;

use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"))
        .join("../../..");
    let cores = root.join("build/cores.toml");
    let families = root.join("build/engine-families.toml");
    for input in [&cores, &families] {
        println!("cargo:rerun-if-changed={}", input.display());
    }
    let cores = fs::read_to_string(cores).expect("core inventory");
    println!("cargo:rerun-if-changed=build_support/catalog.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let generated = catalog::generate_families(
        &cores,
        &fs::read_to_string(families).expect("engine vocabulary"),
    )
    .expect("valid engine vocabulary");
    fs::write(out.join("engine-families.rs"), generated).expect("engine vocabulary output");
}
