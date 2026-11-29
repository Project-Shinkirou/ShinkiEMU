use super::*;

const PROFILE: &[u8] = b"# Private profile\nschema = \"shinki.emu.musica.keys.v2\"\n";

fn detect(root: &Path) -> Vec<EngineDetection> {
    detect_game_directory(root, &NativeCancellation::new(1)).unwrap()
}

fn assert_candidate(root: &Path) {
    let found = detect(root);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].family_id, "musica");
    assert!(found[0].is_candidate());
}

#[test]
fn standard_musica_layout_is_only_a_candidate_without_native_validation() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("Original");
    fs::create_dir(&root).unwrap();

    // These files deliberately contain no usable archive or key data. Their
    // placement suggests Musica, but offline recognition cannot certify them.
    fs::write(root.join("KEY.TOML"), PROFILE).unwrap();
    fs::write(root.join("SCR.PAZ"), b"opaque script resource").unwrap();
    assert!(detect(&root).is_empty());
    fs::write(root.join("SYS.PAZ"), b"opaque system resource").unwrap();
    assert_candidate(&root);

    let renamed = parent.path().join("Localized title");
    fs::rename(&root, &renamed).unwrap();
    assert_candidate(&renamed);
    // The parent is not a candidate just because a child has a game layout.
    assert!(detect(parent.path()).is_empty());
}

#[test]
fn missing_empty_and_unrelated_musica_signals_do_not_match() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let profile = dir.join("key.toml");
    let script = dir.join("scr.paz");
    let system = dir.join("sys.paz");
    fs::write(&script, b"script resource").unwrap();
    fs::write(&system, b"system resource").unwrap();
    assert!(detect(dir).is_empty());
    for bytes in [
        b"schema = \"other.profile\"\n".as_slice(),
        b"# schema = \"shinki.emu.musica.keys.v2\"\n",
        b"[other]\nschema = \"shinki.emu.musica.keys.v2\"\n",
        b"message = '''\nschema = \"shinki.emu.musica.keys.v2\"\n'''\n",
    ] {
        fs::write(&profile, bytes).unwrap();
        assert!(detect(dir).is_empty());
    }
    fs::write(&profile, PROFILE).unwrap();
    fs::write(&script, []).unwrap();
    assert!(detect(dir).is_empty());
    fs::write(&script, b"script resource").unwrap();
    fs::write(&system, []).unwrap();
    assert!(detect(dir).is_empty());
    fs::write(&system, b"system resource").unwrap();
    fs::create_dir(dir.join("localized")).unwrap();
    fs::rename(script, dir.join("localized/unconfigured.bundle")).unwrap();
    assert!(detect(dir).is_empty());
}

#[test]
fn musica_reads_only_a_bounded_profile_prefix() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    let profile = dir.join("key.toml");
    fs::write(dir.join("scr.paz"), b"script resource").unwrap();
    fs::write(dir.join("sys.paz"), b"system resource").unwrap();
    let mut bytes = vec![b'#'; 8192];
    bytes.extend_from_slice(b"\n");
    bytes.extend_from_slice(PROFILE);
    fs::write(&profile, bytes).unwrap();
    assert!(detect(dir).is_empty());

    fs::write(&profile, PROFILE).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(profile)
        .unwrap()
        .set_len(MAX_FILE_READ_BYTES + 1)
        .unwrap();
    assert_candidate(dir);
}

#[test]
fn musica_layout_rejects_multipart_gaps_and_empty_volumes() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path();
    fs::write(dir.join("key.toml"), PROFILE).unwrap();
    fs::write(dir.join("scr.paz"), b"ab").unwrap();
    fs::write(dir.join("sys.paz"), b"system resource").unwrap();
    fs::write(dir.join("scr.pazA"), b"remaining resource").unwrap();
    assert_candidate(dir);
    fs::write(dir.join("scr.pazA"), []).unwrap();
    assert!(detect(dir).is_empty());
    fs::write(dir.join("scr.pazA"), b"remaining resource").unwrap();
    fs::rename(dir.join("scr.pazA"), dir.join("scr.pazC")).unwrap();
    assert!(detect(dir).is_empty());
}

#[test]
fn musica_receipt_resolves_confined_case_insensitive_profile_and_resource_aliases() {
    let parent = tempfile::tempdir().unwrap();
    let root = parent.path().join("renamed-game");
    fs::create_dir_all(root.join("Private")).unwrap();
    fs::create_dir(root.join("Archives")).unwrap();
    fs::create_dir(root.join("Translated")).unwrap();
    fs::write(root.join("Private/keys.toml"), PROFILE).unwrap();
    fs::write(root.join("Archives/translated.bundle"), b"script resource").unwrap();
    fs::write(root.join("Archives/system.bundle"), b"system resource").unwrap();
    fs::write(parent.path().join("keys.toml"), PROFILE).unwrap();
    let mut receipt = serde_json::json!({
        "schema": "shinki.emu.file_patch.v1",
        "profile": {
            "plugin_id": "shinki.emu.musica",
            "configuration": {
                "profile_file": "PRIVATE/keys.toml",
                "scr_archive": "ARCHIVES/translated.bundle",
                "sys_archive": "ARCHIVES/system.bundle"
            }
        }
    });
    let main = root.join("shinki-patch-result.json");
    let write = |path: &Path, receipt: &serde_json::Value| {
        fs::write(path, serde_json::to_vec(receipt).unwrap()).unwrap();
    };
    assert!(detect(&root).is_empty());
    write(&main, &receipt);
    assert_candidate(&root);

    fs::create_dir(root.join(".shinki")).unwrap();
    let alternate = root.join(".shinki/patch-result.json");
    fs::rename(&main, &alternate).unwrap();
    assert_candidate(&root);
    receipt["profile"]["plugin_id"] = "shinki.emu.lucifen".into();
    write(&main, &receipt);
    assert!(detect(&root).is_empty());
    fs::remove_file(&main).unwrap();

    receipt["profile"]["plugin_id"] = "shinki.emu.musica".into();
    let config = &mut receipt["profile"]["configuration"];
    config["sys_archive"] = "".into();
    config["script_directory"] = "TRANSLATED".into();
    write(&alternate, &receipt);
    assert!(detect(&root).is_empty());
    fs::write(root.join("Translated/entry.SC"), b"loose script").unwrap();
    assert_candidate(&root);

    receipt["profile"]["configuration"]["profile_file"] = "../keys.toml".into();
    write(&alternate, &receipt);
    assert!(detect(&root).is_empty());
}
