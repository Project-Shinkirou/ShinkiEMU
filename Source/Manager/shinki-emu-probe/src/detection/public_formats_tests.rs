use super::*;
use crate::engine_families;

struct Sample {
    name: &'static str,
    engine: &'static str,
    length: usize,
    bytes: &'static [(usize, &'static [u8])],
    words: &'static [(usize, u32)],
}

impl Sample {
    fn build(&self) -> Vec<u8> {
        let mut data = vec![0; self.length];
        for &(offset, bytes) in self.bytes {
            data[offset..offset + bytes.len()].copy_from_slice(bytes);
        }
        for &(offset, word) in self.words {
            data[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        }
        data
    }
}

const SAMPLES: &[Sample] = &[
    Sample {
        name: "data00000.hfa",
        engine: "hunex-gge",
        length: 145,
        bytes: &[(0, b"HUNEXGGEFA10"), (16, b"sample.chs")],
        words: &[(12, 1), (116, 1)],
    },
    Sample {
        name: "disk.d88",
        engine: "pc98",
        length: 1024,
        bytes: &[(27, &[0x20])],
        words: &[(28, 1024)],
    },
    Sample {
        name: "demo.prx",
        engine: "psp",
        length: 128,
        bytes: &[(0, b"\x7fELF\x01\x01\x01"), (16, &[0xa0, 0xff, 8, 0])],
        words: &[(28, 52)],
    },
    Sample {
        name: "disc.iso",
        engine: "psp",
        length: 0x8800,
        bytes: &[(0x8000, b"\x01CD001\x01\0PSP GAME")],
        words: &[],
    },
    Sample {
        name: "script.arc",
        engine: "kaguya",
        length: 64,
        bytes: &[(0, b"LIN2")],
        words: &[(4, 1), (8, 4), (14, 48), (18, 4)],
    },
    Sample {
        name: "scene.ybn",
        engine: "yu-ris",
        length: 50,
        bytes: &[(0, b"YSTB")],
        words: &[(4, 500), (8, 2), (12, 8), (16, 6), (20, 4)],
    },
    Sample {
        name: "data.pak",
        engine: "a98sys",
        length: 96,
        bytes: &[(0, b"ADPACK32")],
        words: &[(12, 2), (44, 80), (76, 92)],
    },
    Sample {
        name: "data.arc",
        engine: "adv-engine",
        length: 96,
        bytes: &[(0, b"arc\0")],
        words: &[(8, 1), (12, 36), (16, 12), (20, 38)],
    },
    Sample {
        name: "data.pak",
        engine: "advscripter",
        length: 128,
        bytes: &[(0, b"MD002"), (0x20, b"100V")],
        words: &[(0x24, 1)],
    },
    Sample {
        name: "script.bin",
        engine: "arcgameengine",
        length: 96,
        bytes: &[(0, b"SYS4")],
        words: &[(32, 28), (36, 1)],
    },
    Sample {
        name: "data.arc",
        engine: "az-system",
        length: 112,
        bytes: &[(0, b"ARC\x1a")],
        words: &[(4, 2), (8, 1), (12, 48)],
    },
    Sample {
        name: "data.pac",
        engine: "dai-system",
        length: 96,
        bytes: &[(0, b"DAI_SYSTEM_01000"), (16, &[0, 1, 0, 0, 0, 16])],
        words: &[],
    },
    Sample {
        name: "data.dat",
        engine: "ddsystem",
        length: 80,
        bytes: &[(0, b"DDP2")],
        words: &[(4, 1), (0x20, 48), (0x28, 4)],
    },
    Sample {
        name: "data.pak",
        engine: "debonosufactory",
        length: 80,
        bytes: &[(0, b"PAK\0")],
        words: &[(4, 12), (12, 20), (20, 1), (24, 8), (28, 4)],
    },
    Sample {
        name: "data.dat",
        engine: "densdk",
        length: 100,
        bytes: &[(0, b"DAF2")],
        words: &[(4, 20), (8, 2), (16, 78)],
    },
    Sample {
        name: "data.epk",
        engine: "ellefin",
        length: 96,
        bytes: &[(0, b"EPK\x1a")],
        words: &[(4, 16)],
    },
    Sample {
        name: "data.eme",
        engine: "emon-engine",
        length: 180,
        bytes: &[(0, b"RREDATA ")],
        words: &[(176, 1)],
    },
    Sample {
        name: "data.csx",
        engine: "entisgls",
        length: 256,
        bytes: &[
            (0, b"Entis\x1a\0\0"),
            (0x10, b"Cotopha Image file"),
            (0x40, b"image   "),
        ],
        words: &[(0x38, 192), (0x48, 64)],
    },
    Sample {
        name: "data.arc",
        engine: "family-adv-system",
        length: 4200,
        bytes: &[(0, b"CSAF")],
        words: &[(8, 1), (12, 16)],
    },
    Sample {
        name: "data.dat",
        engine: "g2",
        length: 128,
        bytes: &[(0, b"GCEX"), (16, b"GCE3")],
        words: &[(8, 16), (24, 68), (40, 1)],
    },
    Sample {
        name: "data.dat",
        engine: "glnk-engine",
        length: 112,
        bytes: &[(0, b"GLNK")],
        words: &[(4, 32), (6, 1), (10, 18), (14, 64)],
    },
    Sample {
        name: "data.gpk",
        engine: "gpk2",
        length: 232,
        bytes: &[(0, b"GPK2")],
        words: &[(4, 32), (32, 1)],
    },
    Sample {
        name: "data.fpk",
        engine: "interheart-fpk",
        length: 80,
        bytes: &[(0, b"FPK 2.00")],
        words: &[(0x1c, 1)],
    },
    Sample {
        name: "data.pac",
        engine: "ipac",
        length: 80,
        bytes: &[(0, b"IPAC")],
        words: &[(4, 1), (44, 60), (48, 4)],
    },
    Sample {
        name: "data.isa",
        engine: "ism",
        length: 64,
        bytes: &[(0, b"ISM ARCHIVED"), (12, &[1, 0, 2, 0])],
        words: &[],
    },
    Sample {
        name: "message.dat",
        engine: "kaguya",
        length: 64,
        bytes: &[(0, b"[SCR-MESSAGE]ver4.0")],
        words: &[],
    },
    Sample {
        name: "game.dat",
        engine: "livemaker",
        length: 96,
        bytes: &[(0, b"vff\0")],
        words: &[(6, 1)],
    },
    Sample {
        name: "data.arc",
        engine: "mai-engine",
        length: 96,
        bytes: &[(0, b"MAI\n")],
        words: &[(4, 96), (8, 1)],
    },
    Sample {
        name: "data.dat",
        engine: "nekopack",
        length: 100,
        bytes: &[(0, b"NEKOPACK")],
        words: &[(0x14, 20)],
    },
    Sample {
        name: "data.pak",
        engine: "nekosdk",
        length: 80,
        bytes: &[(0, b"NEKOPACK4A")],
        words: &[(10, 20)],
    },
    Sample {
        name: "data.pac",
        engine: "nexas",
        length: 80,
        bytes: &[(0, b"PAC\0"), (12, b"script")],
        words: &[(4, 1), (44, 56), (48, 4), (52, 4)],
    },
    Sample {
        name: "script.dat",
        engine: "pajamas-adv",
        length: 80,
        bytes: &[(0, b"GAMEDAT PAC2")],
        words: &[(12, 1)],
    },
    Sample {
        name: "data.pcf",
        engine: "primel",
        length: 256,
        bytes: &[(0, b"PackCode")],
        words: &[(8, 1), (0x10, 128), (0x28, 64), (0x30, 16)],
    },
    Sample {
        name: "data.pac",
        engine: "riddle-soft",
        length: 80,
        bytes: &[(0, b"PAC1")],
        words: &[(4, 1), (0x18, 4)],
    },
    Sample {
        name: "data.hxp",
        engine: "sh-system",
        length: 96,
        bytes: &[(0, b"SHS6")],
        words: &[(4, 1), (8, 12)],
    },
    Sample {
        name: "data.warc",
        engine: "shiina-rio",
        length: 80,
        bytes: &[(0, b"WARC 1.0")],
        words: &[(8, 24)],
    },
    Sample {
        name: "voice.arc",
        engine: "shiina-rio",
        length: 80,
        bytes: &[(0, b"WARC 1.7")],
        words: &[(8, 24 ^ 0xf182_ad82)],
    },
    Sample {
        name: "data.ifl",
        engine: "silky-engine",
        length: 80,
        bytes: &[(0, b"IFLS")],
        words: &[(4, 36), (8, 1), (28, 36), (32, 4)],
    },
    Sample {
        name: "data.szs",
        engine: "slg-system",
        length: 300,
        bytes: &[(0, b"SZS100__")],
        words: &[(12, 1)],
    },
    Sample {
        name: "data.vfs",
        engine: "systemaoi",
        length: 96,
        bytes: &[(0, b"VF\0\x02"), (4, &[1, 0, 12, 0])],
        words: &[(8, 12), (12, 96)],
    },
    Sample {
        name: "data.pac",
        engine: "tmr-hiro-adv",
        length: 80,
        bytes: &[(0, &[2, 0, 8]), (7, b"scene"), (23, b"ending")],
        words: &[(3, 39), (19, 4), (31, 4), (35, 4)],
    },
    Sample {
        name: "old.tcd",
        engine: "topcat-engine",
        length: 80,
        bytes: &[(0, b"TCD1")],
        words: &[(4, 1), (8, 16), (12, 24)],
    },
    Sample {
        name: "data.tcd",
        engine: "topcat-engine",
        length: 192,
        bytes: &[(0, b"TCD3")],
        words: &[(4, 1), (8, 4), (12, 176), (24, 1)],
    },
    Sample {
        name: "data.vfs",
        engine: "vnsystem",
        length: 96,
        bytes: &[(0, b"VFS File")],
        words: &[(12, 1), (0x28, 4)],
    },
    Sample {
        name: "data.wbp",
        engine: "wild-bug",
        length: 96,
        bytes: &[(0, b"ARCFORM2 WBUG ")],
        words: &[(16, 1), (20, 32), (24, 8), (28, 40)],
    },
    Sample {
        name: "data.xarc",
        engine: "xuse-engine",
        length: 96,
        bytes: &[(0, b"XARC"), (10, &[1, 16]), (0x16, b"DFNM")],
        words: &[(16, 1), (26, 40)],
    },
    Sample {
        name: "data.dat",
        engine: "yox-adv",
        length: 80,
        bytes: &[(0, b"YOX\0")],
        words: &[(8, 32), (12, 1)],
    },
    Sample {
        name: "data.ypf",
        engine: "yu-ris",
        length: 96,
        bytes: &[(0, b"YPF\0")],
        words: &[(4, 500), (8, 1), (12, 32)],
    },
    Sample {
        name: "data.YKC",
        engine: "yuka-system",
        length: 64,
        bytes: &[(0, b"YKC001\0\0")],
        words: &[(0x10, 32), (0x14, 20)],
    },
    Sample {
        name: "script.arc",
        engine: "ai6win",
        length: 568,
        bytes: &[
            (4, b"scenario"),
            (276, b"ending"),
            (264, &[0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 2, 36]),
            (536, &[0, 0, 0, 4, 0, 0, 0, 4, 0, 0, 2, 40]),
        ],
        words: &[(0, 2)],
    },
];

#[test]
fn kaleido_requires_both_scenario_and_script_archives() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("wind3d11data");
    fs::create_dir(&data).unwrap();
    let detect = || detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();
    for name in [
        "script_info.psb.m",
        "script_body.bin",
        "scenario_info.psb.m",
        "scenario_body.bin",
    ] {
        assert!(!detect().iter().any(|hit| hit.family_id == "kaleido"));
        fs::write(data.join(name), b"mzs\0\x08\0\0\0payload").unwrap();
    }
    assert!(detect().iter().any(|hit| hit.family_id == "kaleido"));
    fs::write(data.join("script_body.bin"), b"PSB\0").unwrap();
    assert!(!detect().iter().any(|hit| hit.family_id == "kaleido"));
}

fn detect_single(name: &str, bytes: &[u8]) -> Vec<EngineDetection> {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join(name), bytes).unwrap();
    detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap()
}

#[test]
fn mages_pc_layouts_require_the_executable_and_both_valid_archives() {
    let mpk = Sample {
        name: "script.mpk",
        engine: "mages",
        length: 321,
        bytes: &[(0, b"MPK\0\0\0\x02\0"), (96, b"script\0")],
        words: &[(8, 1), (72, 320), (80, 1)],
    }
    .build();
    let mut cpk = vec![0; 48];
    cpk[..4].copy_from_slice(b"CPK ");
    cpk[8..16].copy_from_slice(&32_u64.to_le_bytes());
    cpk[16..20].copy_from_slice(b"@UTF");
    cpk[20..24].copy_from_slice(&24_u32.to_be_bytes());

    for (directory, script, companion, marker, archive, format) in [
        ("USRDIR", "ScRiPt.MpK", "SYSTEM.MPK", None, &mpk, "mpk"),
        (
            "UsrDir",
            "SCRIPT.MPK",
            "system.mpk",
            Some("MPK_BG.LST"),
            &mpk,
            "mpk",
        ),
        ("DaTa", "Script.CPK", "MES00.CPK", None, &cpk, "cpk"),
    ] {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join(directory);
        fs::create_dir(&data).unwrap();
        let exe = root.path().join("gAmE.ExE");
        let script = data.join(script);
        let companion = data.join(companion);
        if let Some(marker) = marker {
            fs::write(data.join(marker), []).unwrap();
        }
        let detect = || detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();
        fs::write(&script, archive).unwrap();
        fs::write(&companion, archive).unwrap();
        assert!(detect().is_empty(), "{directory}: missing executable");

        fs::write(exe, []).unwrap();
        let hits = detect();
        assert_eq!(hits.len(), 1, "{directory}");
        assert_eq!(hits[0].family_id, "mages");
        assert_eq!(hits[0].format, format);

        for path in [script, companion] {
            fs::remove_file(&path).unwrap();
            assert!(detect().is_empty(), "{path:?}: missing archive");
            fs::write(&path, &archive[..4]).unwrap();
            assert!(detect().is_empty(), "{path:?}: magic without header");
            let mut invalid = archive.clone();
            invalid[0] = 0;
            fs::write(&path, invalid).unwrap();
            assert!(detect().is_empty(), "{path:?}: invalid magic");
            fs::write(&path, archive).unwrap();
        }
    }

    assert_eq!(detect_single("archive.mpk", &mpk)[0].family_id, "mages");
}

#[test]
fn public_formats_identify_classic_families_without_loading_cores() {
    for sample in SAMPLES {
        let hits = detect_single(sample.name, &sample.build());
        assert_eq!(
            hits.iter()
                .map(|hit| hit.family_id.as_str())
                .collect::<Vec<_>>(),
            [sample.engine],
            "{}",
            sample.name,
        );
        assert!(
            engine_families::label(sample.engine).is_some(),
            "{}",
            sample.engine
        );
    }
}

#[test]
fn public_formats_reject_truncated_headers() {
    for sample in SAMPLES {
        let data = sample.build();
        for current in 0..=7 {
            assert!(
                detect_single(sample.name, &data[..current]).is_empty(),
                "{}",
                sample.engine
            );
        }
    }
}

#[test]
fn public_formats_reject_out_of_bounds_directories_and_a_generic_pac() {
    for (family, offset) in [
        ("advscripter", 0x24),
        ("ddsystem", 4),
        ("entisgls", 0x38),
        ("g2", 8),
        ("gpk2", 4),
        ("hunex-gge", 12),
        ("nexas", 44),
        ("topcat-engine", 8),
        ("xuse-engine", 26),
        ("yu-ris", 12),
        ("yuka-system", 0x10),
    ] {
        let sample = SAMPLES
            .iter()
            .find(|sample| sample.engine == family)
            .unwrap();
        let mut data = sample.build();
        data[offset..offset + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(detect_single(sample.name, &data).is_empty(), "{family}");
    }
    let mut pac = vec![0; 80];
    pac[..4].copy_from_slice(b"PAC\0");
    pac[4..8].copy_from_slice(&1u32.to_le_bytes());
    assert!(detect_single("generic.pac", &pac).is_empty());
}

#[test]
fn public_formats_validate_rahu_names_and_data_index() {
    let mut archive = vec![0u8; 96];
    for (offset, word) in [
        (0, 2u32),
        (4, 6),
        (8, 7),
        (12, 8),
        (24, 6),
        (28, 7),
        (32, 8),
        (44, 68),
        (48, 8),
        (52, 12),
        (56, 76),
        (60, 8),
        (64, 12),
    ] {
        archive[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
    archive[16..18].copy_from_slice(b"\x78\x9c");
    archive[36..38].copy_from_slice(b"\x78\x9c");
    let hits = detect_single("data.pac", &archive);
    assert_eq!(
        hits.iter()
            .map(|hit| hit.family_id.as_str())
            .collect::<Vec<_>>(),
        ["rahu-engine"]
    );
    archive[56..60].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(detect_single("data.pac", &archive).is_empty());
}

#[test]
fn public_formats_require_both_lc_script_archive_members() {
    let root = tempfile::tempdir().unwrap();
    let list = root.path().join("script.PAK.lst");
    let archive = root.path().join("Script.pak");
    let mask = 0x0707_0707;
    let mut bytes = vec![0u8; 4 + 2 * 76];
    for (offset, word) in [
        (0, 2u32 ^ mask),
        (4, mask),
        (8, 8 ^ mask),
        (76, 1),
        (80, 8 ^ mask),
        (84, 4 ^ mask),
        (152, 3),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
    bytes[12] = b'a';
    bytes[88] = b'b';
    fs::write(&list, &bytes).unwrap();
    let detect = || detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();
    assert!(detect().is_empty());
    fs::write(&archive, [0; 16]).unwrap();
    let hits = detect();
    assert_eq!(
        hits.iter()
            .map(|hit| hit.family_id.as_str())
            .collect::<Vec<_>>(),
        ["lc-script-engine"]
    );
    fs::write(&archive, [0; 8]).unwrap();
    assert!(detect().is_empty());
}

#[test]
fn reject_non_psp_or_truncated_media() {
    let mut iso = vec![0u8; 0x8800];
    iso[0x8000..0x8007].copy_from_slice(b"\x01CD001\x01");
    assert!(detect_single("disc.iso", &iso).is_empty());
    let mut disk = vec![0u8; 688];
    disk[28..32].copy_from_slice(&1024_u32.to_le_bytes());
    assert!(detect_single("disk.d88", &disk).is_empty());
}

#[test]
fn ps3_archive_and_manifest_do_not_identify_a_vn() {
    let root = tempfile::tempdir().unwrap();
    let main = root.path().join("PS3_GAME/USRDIR/build/main");
    fs::create_dir_all(&main).unwrap();
    fs::write(main.join("pak22.psarc"), b"PSAR").unwrap();
    fs::write(main.join("pak22.txt"), b"manifest").unwrap();
    let hits = detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();
    assert!(hits.is_empty(), "{hits:?}");
}

#[test]
fn unity_requires_player_evidence_even_for_simulation_layouts() {
    let root = tempfile::tempdir().unwrap();
    let write = |name: &str, data: &[u8]| {
        let path = root.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    };
    let detect = || detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();
    let mut header = [0u8; 24];
    for (index, word) in [4u32, 24, 17, 24].into_iter().enumerate() {
        header[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    write("GameData/script.arc", b"warc\xff\xaa\x45\xf1");
    write("CM3D2x64_Data/mainData", &header);
    write("COM3D2x64_Data/app.info", b"KISS\n");
    write("COM3D2x64_Data/globalgamemanagers", &header);
    write("AmanatsuLocation_Data/globalgamemanagers", &header);
    write("GameAssembly.dll", b"");
    write("lib/placeholder", b"");
    assert!(detect().is_empty());

    write("Story.exe", b"");
    write("Story_Data/globalgamemanagers", &header);
    write("Story_Data/level0", b"");
    write("Story_Data/Managed/Assembly-CSharp.dll", b"");
    let hits = detect();
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].family_id, "unity");
}
