#[path = "../build_support/catalog.rs"]
mod generation;

use shinki_emu_manager_core::core_catalog;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn inventory() -> (toml::Value, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    (
        toml::from_str(&fs::read_to_string(root.join("build/cores.toml")).unwrap()).unwrap(),
        fs::read_to_string(root.join("build/targets.toml")).unwrap(),
    )
}

fn declared(core: &toml::Value, key: &str, target: &str) -> bool {
    core.get(key)
        .and_then(toml::Value::as_array)
        .is_some_and(|values| values.iter().any(|value| value.as_str() == Some(target)))
}

fn consume_generated(cores: &toml::Value, targets: &str, target: &str, enabled: bool) {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("empty-installation");
    fs::create_dir(&data).unwrap();
    fs::write(
        root.path().join("core-catalog.rs"),
        generation::generate(&toml::to_string(cores).unwrap(), targets, target).unwrap(),
    )
    .unwrap();
    // Compile the actual public catalog module against each target's generated
    // data, using the host compiler. This executes Android data consumption on
    // Windows without pretending to cross-link or run an Android application.
    let module = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/core_catalog.rs");
    let rows = cores["cores"].as_array().unwrap();
    let count = rows.len()
        + rows
            .iter()
            .map(|row| {
                row.get("logical_cores")
                    .and_then(toml::Value::as_array)
                    .map_or(0, Vec::len)
            })
            .sum::<usize>();
    let mut consumer = format!(
        "#[path = {:?}] mod catalog;\nfn main() {{\nassert!(!std::path::Path::new(\"cores\").exists());\nassert!(catalog::lookup(\"unknown.external.plugin\").is_none());\nassert_eq!(catalog::entries().len(), {});\n",
        module.to_str().unwrap(),
        count
    );
    for core in rows {
        let id = core["id"].as_str().unwrap();
        let family = core["family_id"].as_str().unwrap();
        let family_name = rows
            .iter()
            .find(|row| row["family_id"].as_str() == Some(family))
            .unwrap()["family_name"]
            .as_str()
            .unwrap();
        let name = core["display_name"].as_str().unwrap();
        let supported = enabled && declared(core, "supported_targets", target);
        consumer.push_str(&format!(
            "let entry = catalog::lookup({id:?}).unwrap();\nassert_eq!((entry.family_id, entry.family_name, entry.display_name, entry.supported), ({family:?}, {family_name:?}, {name:?}, {supported}));\nprintln!(\"{{}}\\t{{}}\\t{{}}\\t{{}}\", entry.plugin_id, entry.family_id, entry.display_name, entry.supported);\n"
        ));
        let first_party = core.get("attribution").is_none();
        consumer.push_str(&format!("assert_eq!(entry.first_party, {first_party});\n"));
        let android = ["aarch64-linux-android", "x86_64-linux-android"].contains(&target);
        let policy = core.get("android_dynamic").filter(|_| android && supported);
        let requires_context = policy.map(|policy| policy["requires_context"].as_bool().unwrap());
        consumer.push_str(&format!(
            "assert_eq!(entry.android_dynamic.map(|policy| policy.requires_context), {requires_context:?});\n"
        ));
        consumer.push_str(&format!("assert_eq!(entry.package_id, {id:?});\n"));
        if let Some(logical) = core.get("logical_cores").and_then(toml::Value::as_array) {
            for entry in logical {
                let alias = entry["id"].as_str().unwrap();
                let family = entry["family_id"].as_str().unwrap();
                consumer.push_str(&format!(
                    "let entry = catalog::lookup({alias:?}).unwrap();\nassert_eq!((entry.package_id, entry.family_id, entry.first_party, entry.supported), ({id:?}, {family:?}, {first_party}, {supported}));\nassert_eq!(entry.android_dynamic.map(|policy| policy.requires_context), {requires_context:?});\n"
                ));
            }
        }
    }
    consumer.push_str("}\n");
    let source = root.path().join("consumer.rs");
    fs::write(&source, consumer).unwrap();
    let executable: PathBuf = root
        .path()
        .join(format!("consumer{}", std::env::consts::EXE_SUFFIX));
    let output = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .args(["--edition=2024", "--crate-name", "catalog_consumer"])
        .arg(source)
        .arg("-o")
        .arg(&executable)
        .env("OUT_DIR", root.path())
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = Command::new(executable)
        .current_dir(&data)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    println!("{target}:\n{}", String::from_utf8_lossy(&output.stdout));
    assert!(fs::read_dir(data).unwrap().next().is_none());
}

#[test]
fn windows_and_both_android_catalogs_are_consumable_without_installed_plugins() {
    let (cores, targets) = inventory();
    for target in [
        "x86_64-pc-windows-msvc",
        "aarch64-linux-android",
        "x86_64-linux-android",
    ] {
        consume_generated(&cores, &targets, target, true);
    }
}

#[test]
fn android_policy_does_not_enable_a_foreign_or_blocked_target() {
    let (mut cores, targets) = inventory();
    let siglus = cores["cores"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|core| core["id"].as_str() == Some("siglus_rs"))
        .unwrap();
    siglus["supported_targets"]
        .as_array_mut()
        .unwrap()
        .retain(|target| target.as_str() != Some("x86_64-linux-android"));
    siglus.as_table_mut().unwrap().insert(
        "android_dynamic".into(),
        toml::from_str::<toml::Value>("minimum_release = 3\nrequires_context = true").unwrap(),
    );
    consume_generated(&cores, &targets, "aarch64-linux-android", true);
    consume_generated(&cores, &targets, "x86_64-linux-android", true);
    consume_generated(&cores, &targets, "x86_64-pc-windows-msvc", true);
}

#[test]
fn target_blocks_and_undeclared_targets_preserve_visible_but_unsupported_entries() {
    let (cores, targets) = inventory();
    let target = "aarch64-linux-android";
    let mut targets: toml::Value = toml::from_str(&targets).unwrap();
    let row = targets["targets"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["triple"].as_str() == Some(target))
        .unwrap();
    row.as_table_mut()
        .unwrap()
        .insert("blocked".into(), "temporarily unavailable".into());
    let targets = toml::to_string(&targets).unwrap();
    consume_generated(&cores, &targets, target, false);
    consume_generated(&cores, &targets, "undeclared-target", false);
}

#[test]
fn generated_strings_preserve_escaping() {
    let (mut cores, targets) = inventory();
    let core = &mut cores["cores"][0];
    core["display_name"] = "A \"quoted\" engine\\with\na new line 🦊".into();
    core["family_name"] = "Engine \"Family\" \\ イ".into();
    consume_generated(&cores, &targets, "x86_64-pc-windows-msvc", true);
}

#[test]
fn malformed_family_fields_and_duplicate_plugin_ids_are_rejected() {
    let (cores, targets) = inventory();
    let target = "x86_64-pc-windows-msvc";
    for family in ["", "Siglus", "../cmvs", " softpal", "1family", "引擎"] {
        let mut changed = cores.clone();
        changed["cores"][0]["family_id"] = family.into();
        assert!(
            generation::generate(&toml::to_string(&changed).unwrap(), &targets, target).is_err(),
            "{family}"
        );
    }
    let mut changed = cores.clone();
    changed["cores"][0]
        .as_table_mut()
        .unwrap()
        .remove("family_id");
    assert!(generation::generate(&toml::to_string(&changed).unwrap(), &targets, target).is_err());
    for field in ["display_name", "family_name"] {
        let mut changed = cores.clone();
        changed["cores"][0][field] = " \n".into();
        assert!(
            generation::generate(&toml::to_string(&changed).unwrap(), &targets, target).is_err()
        );
    }
    let mut changed = cores;
    changed["cores"][1]["id"] = changed["cores"][0]["id"].clone();
    assert!(generation::generate(&toml::to_string(&changed).unwrap(), &targets, target).is_err());
}

#[test]
fn recognized_family_has_displayable_candidates_without_any_core_installation() {
    let root = tempfile::tempdir().unwrap();
    let mut script = vec![0u8; 50];
    script[..4].copy_from_slice(b"PS2A");
    for (offset, value) in [(4, 48u32), (20, 2), (40, 2)] {
        script[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fs::write(root.path().join("arbitrary-name.bin"), script).unwrap();
    let detected = shinki_emu_manager_core::detection::detect_game_directory(
        root.path(),
        &shinki_emu_manager_core::NativeCancellation::new(1),
    )
    .unwrap();
    assert_eq!(detected.len(), 1);
    let candidates: Vec<_> = core_catalog::entries()
        .iter()
        .filter(|entry| entry.family_id == detected[0].family_id)
        .map(|entry| (entry.plugin_id, entry.display_name))
        .collect();
    assert!(
        !candidates.is_empty(),
        "recognized family must have catalog candidates"
    );
    assert!(
        candidates
            .iter()
            .all(|(id, name)| !id.is_empty() && !name.is_empty())
    );
    assert!(core_catalog::lookup("unknown.external.plugin").is_none());
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
    println!("recognized {}: {candidates:?}", detected[0].family_id);
}

#[test]
fn logical_engine_uses_the_package_install_identity() {
    use shinki_emu_manager_core::core_catalog::lookup;

    let package = lookup("CrySirror").unwrap();
    let qlie = lookup("crysirror-qlie").unwrap();
    let tyrano = lookup("crysirror-tyranoscript").unwrap();
    assert_eq!(package.package_id, package.plugin_id);
    assert_eq!(qlie.package_id, package.plugin_id);
    assert_eq!(tyrano.package_id, package.plugin_id);
    assert_eq!(qlie.family_id, "qlie");
    assert_eq!(tyrano.family_id, "tyranoscript");
    assert_eq!(qlie.supported, package.supported);
    assert_eq!(tyrano.supported, package.supported);
}

fn lucifen_header(encoded_index: u32) -> [u8; 8] {
    let mut header = *b"LPK1\0\0\0\0";
    header[4..].copy_from_slice(&encoded_index.to_le_bytes());
    header
}

#[test]
fn lucifen_recognizes_root_indexed_header_without_loading_a_core() {
    use shinki_emu_manager_core::{NativeCancellation, detection::detect_game_directory};

    const INDEX_BYTES: u32 = 70;
    const INDEX_END: usize = 8 + INDEX_BYTES as usize;
    let mut script = [0x5a; INDEX_END + 8];
    // Opaque index bytes suffice; the built-in rule only inspects the header.
    script[..8].copy_from_slice(&lucifen_header((0x0200_0000 | INDEX_BYTES) ^ 0xa742_f274));

    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("data")).unwrap();
    fs::write(root.path().join("data/SCRIPT.LPK"), script).unwrap();
    fs::write(root.path().join("sample.lpk"), script).unwrap();
    let path = root.path().join("ScRiPt.LpK");
    let scan = || detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();

    // Even at the expected path, magic with a truncated index is insufficient.
    fs::write(&path, &script[..8]).unwrap();
    assert!(scan().is_empty());

    // The LPK1 signature is not enough even when the advertised span fits.
    let mut invalid = script;
    invalid[7] ^= 0x02; // Clear the trie-index flag.
    fs::write(&path, &invalid).unwrap();
    assert!(scan().is_empty());

    // Cut off one byte before the end of the declared index span.
    fs::write(&path, &script[..INDEX_END - 1]).unwrap();
    assert!(scan().is_empty());

    fs::write(&path, script).unwrap();
    let found = scan();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].format, "lucifen.lpk1-sob");
    assert!(!found[0].is_candidate());
    assert!(found[0].declared.is_none());
    let core = core_catalog::lookup("shinki.emu.lucifen").unwrap();
    assert_eq!(core.family_id, found[0].family_id);
}

#[test]
fn lucifen_aligned_index_span_must_fit_and_stay_bounded() {
    use shinki_emu_manager_core::{NativeCancellation, detection::detect_game_directory};

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("SCRIPT.LPK");
    let scan = || detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();
    let write_header = |sectors: u32, size: u64| {
        // Second standard SCRIPT header variant, with trie and aligned-index flags.
        let code = (0x0300_0000 | sectors) ^ 0xc54d_c345;
        fs::write(&path, lucifen_header(code)).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(size)
            .unwrap();
    };
    write_header(1, 2047);
    assert!(scan().is_empty());
    write_header(1, 2048);
    let found = scan();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].family_id, "lucifen");
    write_header(16_385, 16_385 * 2048);
    assert!(scan().is_empty());
}
