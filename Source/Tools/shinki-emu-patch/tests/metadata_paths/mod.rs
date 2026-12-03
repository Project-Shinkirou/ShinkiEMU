#![allow(dead_code)]

use std::path::{Path, PathBuf};

pub fn metadata_root() -> PathBuf {
    if let Some(env_dir) = std::env::var_os("SHINKI_EMU_METADATA_DIR")
        && !env_dir.is_empty()
    {
        return PathBuf::from(env_dir);
    }
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    for candidate in [
        repo_root.join("../shinki-metadata"),
        repo_root.join(".work/shinki-metadata"),
    ] {
        if candidate.is_dir() {
            return candidate;
        }
    }
    panic!(
        "shinki-metadata repository not found; set SHINKI_EMU_METADATA_DIR or clone https://github.com/Project-Shinkirou/shinki-metadata alongside ShinkiEMU"
    );
}

pub fn read(rel: &str) -> String {
    let path = metadata_root().join(rel);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed reading metadata file {}: {e}", path.display()))
}

pub fn path(rel: &str) -> PathBuf {
    metadata_root().join(rel)
}
