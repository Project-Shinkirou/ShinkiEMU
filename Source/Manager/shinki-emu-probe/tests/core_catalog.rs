#[path = "../build_support/catalog.rs"]
mod generation;

use shinki_emu_probe::engine_families;
use std::fs;

#[test]
fn siglus_steam_language_packs_require_a_valid_scene_index() {
    use shinki_emu_manager_core::NativeCancellation;
    use shinki_emu_probe::detection::detect_game_directory;
    let temp = tempfile::tempdir().unwrap();
    let mut scene = [0_u8; 109];
    for (offset, value) in [(0, 92_u32), (52, 92), (56, 1), (64, 1), (68, 100),
        (72, 1), (76, 108), (80, 1), (104, 1)]
    {
        scene[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let detect = || detect_game_directory(temp.path(), &NativeCancellation::new(0)).unwrap();
    for file in ["SceneEN.pck", "SceneZH.pck"] {
        let path = temp.path().join(file);
        fs::write(&path, &scene[..108]).unwrap();
        assert!(detect().is_empty());
        fs::write(&path, scene).unwrap();
        assert!(detect().iter().any(|hit| hit.family_id == "siglus"));
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn siglus_startdata_game_data_layout_matches_outer_root() {
    use shinki_emu_manager_core::NativeCancellation;
    use shinki_emu_probe::detection::detect_game_directory;
    let temp = tempfile::tempdir().unwrap();
    let nested = temp.path().join("StartData").join("GameData");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("Gameexe.dat"), b"fixture").unwrap();
    let mut scene = [0_u8; 109];
    for (offset, value) in [
        (0, 92_u32),
        (52, 92),
        (56, 1),
        (64, 1),
        (68, 100),
        (72, 1),
        (76, 108),
        (80, 1),
        (104, 1),
    ] {
        scene[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fs::write(nested.join("Scene.pck"), scene).unwrap();
    let hits = detect_game_directory(temp.path(), &NativeCancellation::new(0)).unwrap();
    assert_eq!(
        hits.iter()
            .filter(|hit| hit.family_id == "siglus")
            .count(),
        1
    );
    let resource_hits = detect_game_directory(&nested, &NativeCancellation::new(0)).unwrap();
    assert!(resource_hits.iter().all(|hit| hit.family_id != "siglus"));
}

#[test]
fn luca_pak_installation_requires_a_valid_script_and_parameter_pair() {
    use shinki_emu_manager_core::NativeCancellation;
    use shinki_emu_probe::detection::detect_game_directory;

    let temp = tempfile::tempdir().unwrap();
    let files = temp.path().join("files");
    fs::create_dir(&files).unwrap();
    let mut pak = vec![0; 80];
    pak[..4].copy_from_slice(&64_u32.to_le_bytes());
    pak[4..8].copy_from_slice(&2_u32.to_le_bytes());
    pak[12..16].copy_from_slice(&4_u32.to_le_bytes());
    pak[32..36].copy_from_slice(&[1, 6, 11, 8]);
    for (index, word) in [16_u32, 8, 18, 8].into_iter().enumerate() {
        let start = 44 + index * 4;
        pak[start..start + 4].copy_from_slice(&word.to_le_bytes());
    }

    fs::write(files.join("SCRIPT.PAK"), &pak).unwrap();
    let detect = || detect_game_directory(temp.path(), &NativeCancellation::new(0)).unwrap();
    assert!(detect().is_empty());
    fs::write(files.join("PARAM.PAK"), &pak[..79]).unwrap();
    assert!(detect().is_empty());
    fs::write(files.join("PARAM.PAK"), &pak).unwrap();
    let hits = detect();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].family_id, "luca-system");
    assert!(hits[0].is_candidate());
}

#[test]
fn renamed_xp3_is_sufficient_for_kirikiri() {
    use shinki_emu_manager_core::NativeCancellation;
    use shinki_emu_probe::detection::detect_game_directory;

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("custom-start.xp3");
    let mut archive = b"XP3\r\n \n\x1a\x8b\x67\x01".to_vec();
    archive.extend_from_slice(&19_u64.to_le_bytes());
    archive.push(0);
    archive.extend_from_slice(&1_u64.to_le_bytes());
    fs::write(&path, &archive).unwrap();
    assert!(detect_game_directory(root.path(), &NativeCancellation::new(0))
        .unwrap()
        .is_empty());

    archive.push(0);
    fs::write(&path, archive).unwrap();
    let hits = detect_game_directory(root.path(), &NativeCancellation::new(0)).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].family_id, "krkr");
    assert_eq!(hits[0].format, "xp3");
    assert!(!hits[0].is_candidate());
}

fn inventory() -> toml::Value {
    toml::from_str(include_str!("../../../../build/cores.toml")).unwrap()
}

#[test]
fn host_recognizes_canonical_families_independently_of_package_ids() {
    use shinki_emu_probe::engine_families::label;

    assert_eq!(label("ethornell"), Some("BGI/Ethornell"));
    assert_eq!(label("qlie"), Some("QLIE"));
    assert_eq!(label("crysirror-qlie"), None);
    assert_eq!(label("QLIE"), None);
    let mut cores = inventory();
    cores["cores"][0]["family_id"] = "new-engine".into();
    let families = include_str!("../../../../build/engine-families.toml");
    assert!(generation::generate_families(&toml::to_string(&cores).unwrap(), families).is_err());
}

#[test]
fn recognized_family_has_a_label_without_any_core_installation() {
    let root = tempfile::tempdir().unwrap();
    let mut script = vec![0u8; 50];
    script[..4].copy_from_slice(b"PS2A");
    for (offset, value) in [(4, 48u32), (20, 2), (40, 2)] {
        script[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    fs::write(root.path().join("arbitrary-name.bin"), script).unwrap();
    let detected = shinki_emu_probe::detection::detect_game_directory(
        root.path(),
        &shinki_emu_manager_core::NativeCancellation::new(1),
    )
    .unwrap();
    assert_eq!(detected.len(), 1);
    assert_eq!(engine_families::label(&detected[0].family_id), Some("CMVS"));
    assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
}
fn lucifen_header(encoded_index: u32) -> [u8; 8] {
    let mut header = *b"LPK1\0\0\0\0";
    header[4..].copy_from_slice(&encoded_index.to_le_bytes());
    header
}

#[test]
fn lucifen_recognizes_root_indexed_header_without_loading_a_core() {
    use shinki_emu_manager_core::{NativeCancellation};
use shinki_emu_probe::{detection::detect_game_directory};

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
    assert!(found[0].is_candidate());
    assert!(found[0].declared.is_none());
    assert_eq!(found[0].family_id, "lucifen");
    assert_eq!(engine_families::label(&found[0].family_id), Some("Lucifen"));
}

#[test]
fn lucifen_aligned_index_span_must_fit_and_stay_bounded() {
    use shinki_emu_manager_core::{NativeCancellation};
use shinki_emu_probe::{detection::detect_game_directory};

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
