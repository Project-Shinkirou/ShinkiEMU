mod metadata_paths;

use sha2::{Digest, Sha256};
use shinki_emu_patch::{PatchErrorKind, PatchMode, PatchRequest, apply};
use std::{
    fs,
    path::Path,
    sync::{Arc, atomic::AtomicBool},
};

const SOURCE_PINS: &[(&str, &[u8])] = &[
    ("script.pak", b"base script"),
    ("grp.pak", b"base graphics"),
];
const PATCH_PINS: &[(&str, &[u8])] = &[
    ("script_cn.pak", b"translated script"),
    ("gcn.pak", b"translated graphics"),
    ("fon.pak", b"translated fonts"),
];

fn setup(root: &Path) -> PatchRequest {
    let source = root.join("game");
    let patch = root.join("authorized-inputs");
    let script = root.join("recipe.luau");
    let mut recipe = metadata_paths::read("patches/leaf-special-contents-cn.luau");
    // Rebind only size and hash literals; run the shipped recipe and executor
    // without real game or translation payloads.
    for (kind, dir, inputs) in [
        ("source", &source, SOURCE_PINS),
        ("patch", &patch, PATCH_PINS),
    ] {
        fs::create_dir(dir).unwrap();
        for &(file, bytes) in inputs {
            fs::write(dir.join(file), bytes).unwrap();
            let prefix = format!("pinned(ctx, \"{kind}\", \"{file}\", ");
            let start = recipe.find(&prefix).unwrap() + prefix.len();
            let end = start + recipe[start..].find(')').unwrap();
            recipe.replace_range(
                start..end,
                &format!(
                    "{}, \"{}\"",
                    bytes.len(),
                    hex::encode(Sha256::digest(bytes))
                ),
            );
        }
    }
    fs::write(&script, recipe).unwrap();
    for (name, bytes) in [
        ("SE.PAK", b"audio".as_slice()),
        ("fon.pak", b"old font"),
        ("launcher.exe", b"source launcher"),
        ("autosave.dat", b"saved progress"),
    ] {
        fs::write(source.join(name), bytes).unwrap();
    }
    fs::write(patch.join("launcher_cn.exe"), b"binary translation").unwrap();
    PatchRequest {
        source,
        script,
        patch,
        mode: PatchMode::NewDirectory {
            output: root.join("adapted"),
        },
    }
}

#[test]
fn preserves_base_banks_and_selects_verified_translated_resources() {
    let root = tempfile::tempdir().unwrap();
    let request = setup(root.path());
    let source = request.source.clone();
    let result = apply(request, Arc::new(AtomicBool::new(false)), |_| {}).unwrap();
    for &(name, bytes) in SOURCE_PINS.iter().chain(PATCH_PINS) {
        assert_eq!(fs::read(result.output.join(name)).unwrap(), bytes);
    }
    assert_eq!(fs::read(result.output.join("SE.PAK")).unwrap(), b"audio");
    for file in ["launcher.exe", "launcher_cn.exe", "autosave.dat"] {
        assert!(!result.output.join(file).exists());
    }
    assert_eq!(fs::read(source.join("fon.pak")).unwrap(), b"old font");
    assert_eq!(result.profile.plugin_id, "whitealbum2-Android");
    assert_eq!(result.profile.configuration["script_bank"], "script_cn");
    assert_eq!(result.profile.configuration["graphics_bank"], "gcn");
    assert_eq!(result.profile.configuration["entry_scene"], "4000");
}

#[test]
fn rejects_same_size_wrong_translation_before_publishing() {
    let root = tempfile::tempdir().unwrap();
    let request = setup(root.path());
    fs::write(
        request.patch.join("fon.pak"),
        vec![0; PATCH_PINS[2].1.len()],
    )
    .unwrap();
    let source = request.source.clone();
    let error = apply(request, Arc::new(AtomicBool::new(false)), |_| {})
        .err()
        .unwrap();
    assert_eq!(error.kind(), PatchErrorKind::UnsupportedInput);
    assert!(!root.path().join("adapted").exists());
    assert_eq!(fs::read(source.join("fon.pak")).unwrap(), b"old font");
}
