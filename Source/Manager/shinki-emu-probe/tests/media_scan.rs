use shinki_emu_manager_core::NativeCancellation;
use shinki_emu_probe::{cache::ProbeCache, scan::*};
use std::{fs, path::Path};

fn scan(root: &Path, depth: usize) -> LocalReport<()> {
    scan_known(root, depth, &[])
}

fn scan_known(
    root: &Path,
    depth: usize,
    games: &[shinki_emu_manager_core::GameRecord],
) -> LocalReport<()> {
    let data = tempfile::tempdir().unwrap();
    let mut cache = ProbeCache::load(data.path(), Default::default());
    scan_local(
        &mut cache,
        LocalRequest {
            kind: ScanKind::Import,
            max_depth: depth,
            offer_unrecognized: true,
            paths: &[root.to_owned()],
            games,
            excluded: &Default::default(),
            cancel: &NativeCancellation::new(1),
            bypass_cache: false,
        },
        || None,
        |_| false,
        |p| {
            assert!(p.is_dir());
            Ok(None)
        },
        |_, _| {},
    )
    .unwrap()
}

#[test]
fn images_are_independent_at_depth_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut iso = vec![0; 0x8800];
    fs::write(root.join("ordinary.iso"), &iso).unwrap();
    iso[0x8000..0x8010].copy_from_slice(b"\x01CD001\x01\0PSP GAME");
    for id in ["ULJM-05437", "ULJM-05433"] {
        iso[0x8373..0x837d].copy_from_slice(id.as_bytes());
        let path = root.join(format!("{id}.ISO"));
        fs::write(&path, &iso).unwrap();
        assert_eq!(
            scan(&path, 0).games[0].detections[0].disc_id.as_deref(),
            Some(id)
        );
        assert_eq!(scan(&path, 0).games.len(), 1);
    }
    let mut disk = vec![0; 1024];
    disk[28..32].copy_from_slice(&1024u32.to_le_bytes());
    fs::write(root.join("a.d88"), disk).unwrap();
    let mut nro = vec![0; 128];
    nro[16..20].copy_from_slice(b"NRO0");
    nro[24..28].copy_from_slice(&128u32.to_le_bytes());
    fs::write(root.join("b.nro"), nro).unwrap();
    assert!(
        shinki_emu_probe::detection::detect_game_directory(root, &NativeCancellation::new(1))
            .unwrap()
            .is_empty()
    );
    let report = scan(root, 0);
    assert!(report.unrecognized_root.is_none());
    assert_eq!(report.skipped_io, 0);
    assert!(
        report
            .games
            .iter()
            .all(|g| g.path.is_file() && g.detections[0].is_builtin_family())
    );
    let mut families = report
        .games
        .iter()
        .map(|g| g.detections[0].family_id.as_str())
        .collect::<Vec<_>>();
    families.sort();
    assert_eq!(families, ["pc98", "psp", "psp", "switch"]);
}

#[test]
fn extracted_elf_does_not_stop_child_recognition() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut elf = [0; 128];
    elf[..7].copy_from_slice(b"\x7fELF\x01\x01\x01");
    elf[16..20].copy_from_slice(&[0xa0, 0xff, 8, 0]);
    elf[28] = 52;
    fs::write(root.join("EBOOT_decrypted.elf"), elf).unwrap();
    let child = root.join("extracted");
    fs::create_dir(&child).unwrap();
    let mut script = [0; 50];
    script[..4].copy_from_slice(b"YSTB");
    script[4..8].copy_from_slice(&500u32.to_le_bytes());
    script[8] = 2;
    script[12] = 8;
    script[16] = 6;
    script[20] = 4;
    fs::write(child.join("scene.ybn"), script).unwrap();
    let report = scan(root, 1);
    assert_eq!(report.games.len(), 1);
    assert_eq!(report.games[0].detections[0].family_id, "yu-ris");
}

#[test]
fn switch_containers_require_internal_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut xci = vec![0; 1024];
    xci[256..260].copy_from_slice(b"HEAD");
    xci[304..312].copy_from_slice(&512u64.to_le_bytes());
    let mut nsp = vec![0; 128];
    nsp[..4].copy_from_slice(b"PFS0");
    nsp[4] = 1;
    nsp[8] = 8;
    nsp[24] = 64;
    fs::write(root.join("bad.xci"), &xci).unwrap();
    fs::write(root.join("bad.nsp"), &nsp).unwrap();
    xci[512..516].copy_from_slice(b"HFS0");
    nsp[40..46].copy_from_slice(b"ab.nca");
    fs::write(root.join("cart.XCI"), xci).unwrap();
    fs::write(root.join("game.nsp"), nsp).unwrap();
    let report = scan(root, 0);
    assert_eq!(report.games.len(), 2);
    assert!(
        report
            .games
            .iter()
            .all(|g| g.detections[0].family_id == "switch")
    );
}

#[test]
fn explicit_disk_set_and_legacy_collection_refresh() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut disk = vec![0; 1024];
    disk[28..32].copy_from_slice(&1024u32.to_le_bytes());
    for name in ["a.d88", "b.d88"] {
        fs::write(root.join(name), &disk).unwrap();
    }
    let old = shinki_emu_manager_core::GameRecord::scanned(
        "old".into(),
        "collection".into(),
        root.to_str().unwrap().into(),
        0,
    );
    let report = scan_known(root, 0, std::slice::from_ref(&old));
    assert!(report.missing_local_games.contains("old"));
    assert_eq!(report.games.len(), 2);
    fs::write(root.join("np2kai.cmd"), "np2kai a.d88 b.d88").unwrap();
    let report = scan_known(root, 0, &[old]);
    assert!(report.missing_local_games.is_empty());
    assert_eq!(report.games.len(), 1);
    assert_eq!(report.games[0].game_ids, ["old"]);
}

#[test]
fn siglus_game_data_is_not_a_separate_library_entry() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let data = root.join("gAmEdAtA");
    fs::create_dir(&data).unwrap();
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
    fs::write(data.join("Scene.pck"), scene).unwrap();

    let report = scan(root, 1);
    assert_eq!(report.games.len(), 1);
    assert_eq!(report.games[0].path, fs::canonicalize(root).unwrap());
    assert_eq!(report.games[0].detections[0].family_id, "siglus");
    assert!(scan(&data, 0).games.is_empty());

    let mut old = shinki_emu_manager_core::GameRecord::scanned(
        "old".into(),
        "GameData".into(),
        data.to_str().unwrap().into(),
        0,
    );
    old.family_id = Some("siglus".into());
    let report = scan_known(&data, 0, &[old]);
    assert!(report.games.is_empty());
    assert!(report.missing_local_games.contains("old"));
}

fn umd_sector() -> Vec<u8> {
    let mut sector = vec![0u8; 2048];
    sector[..16].copy_from_slice(b"\x01CD001\x01\0PSP GAME");
    sector[883..893].copy_from_slice(b"ULJM-05437");
    sector
}

fn cso(umd: bool) -> Vec<u8> {
    use std::io::Write;
    let mut sector = umd_sector();
    if !umd {
        sector[8] = 0;
    }
    let mut encoder =
        flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&sector).unwrap();
    let bytes = encoder.finish().unwrap();
    let mut image = vec![0; 24 + 18 * 4];
    image[..4].copy_from_slice(b"CISO");
    image[4] = 24;
    image[8..16].copy_from_slice(&0x8800u64.to_le_bytes());
    image[16..20].copy_from_slice(&2048u32.to_le_bytes());
    image[20] = 1;
    let start = image.len() as u32;
    image[88..92].copy_from_slice(&start.to_le_bytes());
    image[92..96].copy_from_slice(&(start + bytes.len() as u32).to_le_bytes());
    image.extend(bytes);
    image
}

fn chd_image() -> Vec<u8> {
    let mut image = vec![0; 4096];
    image[..8].copy_from_slice(b"MComprHD");
    image[8..12].copy_from_slice(&124u32.to_be_bytes());
    image[12..16].copy_from_slice(&5u32.to_be_bytes());
    image[32..40].copy_from_slice(&0x8800u64.to_be_bytes());
    image[40..48].copy_from_slice(&124u64.to_be_bytes());
    image[56..60].copy_from_slice(&2048u32.to_be_bytes());
    image[60..64].copy_from_slice(&2048u32.to_be_bytes());
    image[188..192].copy_from_slice(&1u32.to_be_bytes());
    image[2048..].copy_from_slice(&umd_sector());
    image
}

fn pbp() -> Vec<u8> {
    let mut image = vec![0; 128];
    image[..4].copy_from_slice(b"\0PBP");
    for (i, offset) in [40u32, 100, 100, 100, 100, 100, 100, 128]
        .iter()
        .enumerate()
    {
        image[8 + i * 4..12 + i * 4].copy_from_slice(&offset.to_le_bytes());
    }
    image[40..44].copy_from_slice(b"\0PSF");
    image[48] = 36;
    image[52] = 44;
    image[56] = 1;
    image[64] = 10;
    image[68] = 10;
    image[76..84].copy_from_slice(b"DISC_ID\0");
    image[84..94].copy_from_slice(b"ULJM05437\0");
    image
}

#[test]
fn compressed_umd_and_pbp_share_disc_identity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for (name, bytes) in [
        ("a.CSO", cso(true)),
        ("b.chd", chd_image()),
        ("EBOOT.PBP", pbp()),
    ] {
        let file = root.join(name);
        fs::write(&file, bytes).unwrap();
        let result = scan(&file, 0);
        assert_eq!(result.games.len(), 1, "{name}");
        let hits = &result.games[0].detections;
        assert_eq!(hits[0].disc_id.as_deref(), Some("ULJM-05437"));
        assert_eq!(
            shinki_emu_probe::detection::media_identity(name, hits)
                .unwrap()
                .0,
            "psp-ULJM-05437"
        );
    }
    fs::write(root.join("other.cso"), cso(false)).unwrap();
    let mut other = chd_image();
    other[2056] = 0;
    fs::write(root.join("other.chd"), other).unwrap();
    let mut bad = pbp();
    bad[12] = 2;
    fs::write(root.join("bad.pbp"), bad).unwrap();
    let result = scan(root, 0);
    assert_eq!(result.games.len(), 3);
    assert_eq!(result.skipped_io, 0);
}

#[test]
fn nested_disk_set_requires_real_disks_within_grant() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("Disks")).unwrap();
    let mut disk = vec![0; 1024];
    disk[28..32].copy_from_slice(&1024u32.to_le_bytes());
    fs::write(root.join("Disks/Disk A.d88"), disk).unwrap();
    let list = root.join("np2kai.cmd");
    fs::write(&list, r#"np2kai "Disks/Disk A.d88""#).unwrap();
    let result = scan(root, 0);
    assert_eq!(result.games[0].detections[0].format, "pc98-set");
    fs::write(list, r#"np2kai "../Disks/Disk A.d88""#).unwrap();
    assert!(scan(root, 0).games.is_empty());
}

#[test]
fn extracted_psp_fallback_requires_boot_signature() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("PSP_GAME/SYSDIR")).unwrap();
    let path = root.join("PSP_GAME/SYSDIR/EBOOT.BIN");
    fs::write(&path, [0; 64]).unwrap();
    assert!(scan(root, 0).games.is_empty());
    let mut bytes = [0; 64];
    bytes[..4].copy_from_slice(b"~PSP");
    fs::write(path, bytes).unwrap();
    assert_eq!(scan(root, 0).games[0].detections[0].format, "psp-directory");
}

#[test]
fn musica_dat_requires_matching_archive_headers_and_executable() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let detected = || {
        scan(root, 0).games.iter().any(|game| {
            game.detections
                .iter()
                .any(|d| d.family_id == "musica" && d.format == "musica.dat")
        })
    };
    for name in ["SCR.dat", "sys.dat", "bg.dat"] {
        fs::write(root.join(name), b"sample\0abcdefghijklmnopqrstuvwxy").unwrap();
    }
    assert!(!detected());
    fs::write(root.join("Sample.EXE"), b"MZ").unwrap();
    assert!(detected());
    fs::write(root.join("sys.dat"), b"others\0abcdefghijklmnopqrstuvwxy").unwrap();
    assert!(!detected());
}
