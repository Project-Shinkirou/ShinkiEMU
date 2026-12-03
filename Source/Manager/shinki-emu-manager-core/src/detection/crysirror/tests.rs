use super::*;

fn recognize_sample(files: &[(&str, &[u8])]) -> Vec<EngineDetection> {
    let root = tempfile::tempdir().unwrap();
    for (name, bytes) in files {
        let path = root.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap()
}

#[test]
fn identifies_crysirror_installed_layouts_without_a_core() {
    let mut majiro = [0; 48];
    majiro[..16].copy_from_slice(b"MajiroArcV2.000\0");
    majiro[16..20].copy_from_slice(&1u32.to_le_bytes());
    majiro[20..24].copy_from_slice(&40u32.to_le_bytes());
    majiro[24..28].copy_from_slice(&46u32.to_le_bytes());

    let mut aos2 = [0; 53];
    aos2[4..8].copy_from_slice(&52u32.to_le_bytes());
    aos2[8..12].copy_from_slice(&40u32.to_le_bytes());
    aos2[48] = 1;

    let mut fjsys = [0; 112];
    fjsys[..8].copy_from_slice(b"FJSYS\0\0\0");
    fjsys[8] = 110;
    fjsys[12] = 10;
    fjsys[16] = 1;

    let mut npa = [0; 82];
    npa[..7].copy_from_slice(b"NPA\x01\0\0\0");
    npa[17] = 1;
    npa[37] = 40;

    let mut xfl = [0; 53];
    xfl[..4].copy_from_slice(b"LB\x01\0");
    xfl[4] = 40;
    xfl[8] = 1;

    let mut advhd = [0; 29];
    advhd[0] = 1;
    advhd[4] = 20;
    advhd[8] = 1;
    advhd[16..26].copy_from_slice(b"a\0.\0w\0s\x002\0");

    let mut unity = [0; 64];
    unity[3] = 12;
    unity[7] = 64;
    unity[11] = 17;
    unity[15] = 32;

    let mut ain = [0; 18];
    ain[..8].copy_from_slice(b"AI2\0\0\0\0\0");
    ain[8] = 20;
    ain[12] = 2;

    let scenarios: &[(&str, &[(&str, &[u8])])] = &[
        (
            "avg32",
            &[
                ("GAMEEXE.INI", b"#CAPTION=\"Game\""),
                ("PDT/a.pdt", b"PDT10\0\0\0"),
            ],
        ),
        (
            "reallive",
            &[
                ("gameexe.ini", b"#SCREENSIZE_MOD=0"),
                ("Seen.txt", b"\x01\0\0\0"),
            ],
        ),
        (
            "catsystem2",
            &[
                (
                    "DATA/Config/Startup.xml",
                    b"<document><SCRIPT><start>kcs.int/main.kcs</start></SCRIPT></document>",
                ),
                ("DATA/kcs.int", b"KIF\0\x01\0\0\0"),
            ],
        ),
        ("majiro", &[("script.arc", &majiro)]),
        (
            "system4",
            &[
                ("GameData/AliceStart.ini", b"CodeName = \"Game.ain\""),
                ("GameData/Game.ain", &ain),
            ],
        ),
        (
            "system-nnn",
            &[("spt/sys.spt", b"script"), ("init2/game.fxf", b"settings")],
        ),
        ("sugarpot", &[("scr.aos", &aos2), ("grp.aos", &aos2)]),
        (
            "rscript",
            &[
                ("script.xfl", &xfl),
                ("game.exe", b"MZ...RSCRIPT...APINI\0"),
            ],
        ),
        ("n-system", &[("msd", &fjsys), ("mgd", &fjsys)]),
        ("n2system", &[("nss.npa", &npa), ("system.npa", &npa)]),
        (
            "malie",
            &[
                (
                    "malie.ini",
                    b"[System]\nScreenWidth=800\nScreenHeight=600\n",
                ),
                ("malie.exe", b"MZ"),
                ("data1.dat", &[1; 16]),
            ],
        ),
        ("willplus", &[("AdvHD.exe", b"MZ"), ("script.arc", &advhd)]),
        (
            "cvns",
            &[
                (
                    "cvns.cfg",
                    b"[CVNS_SYSTEM_MAIN]\nSCRIPT_INIT_PATH = data\\script\\\n",
                ),
                ("data/script/start.pss", b"PSS0"),
            ],
        ),
        (
            "exhibit",
            &[
                (
                    "ExHIBIT.ini",
                    b"[release]\nScenario=scenario.dll\nEntry=boot\n",
                ),
                ("scenario.dll", b"MZ"),
                ("rld/boot.rld", b"\0DLR\x01\0\0\0"),
            ],
        ),
        (
            "cm3d2",
            &[
                ("CM3D2x64_Data/mainData", b"asset"),
                ("GameData/script.arc", b"warc\xff\xaa\x45\xf1"),
            ],
        ),
        (
            "com3d2",
            &[
                ("COM3D2x64_Data/app.info", b"KISS\nCUSTOM ORDER MAID 3D 2\n"),
                ("COM3D2x64_Data/globalgamemanagers", &unity),
                ("GameData/script.arc.bz2", b"BZh9"),
            ],
        ),
        (
            "amanatsu",
            &[
                ("AmanatsuLocation_Data/globalgamemanagers", &unity),
                ("GameAssembly.dll", b"MZ"),
                ("lib/map.bundle", b"UnityFS"),
            ],
        ),
        (
            "cocos2d-x",
            &[
                ("src/main.lua", b"require 'boot'"),
                ("src/boot.lua", b"cc.Director:getInstance()"),
            ],
        ),
        (
            "cocos2d-x",
            &[("project.json", b"{}"), ("main.js", b"cc.game.run()")],
        ),
        (
            "tyranoscript",
            &[
                ("Resources/App/data/scenario/first.ks", b"*start"),
                (
                    "Resources/App/tyrano/plugins/kag/kag.tag.js",
                    b"tyrano.plugin.kag.tag.text = {}",
                ),
            ],
        ),
        (
            "unity",
            &[
                ("Game.exe", b"MZ"),
                ("Game_Data/globalgamemanagers", &unity),
                ("Game_Data/level0", &unity),
                ("Game_Data/Managed/Assembly-CSharp.dll", b"MZ"),
            ],
        ),
        ("flash", &[("game.swf", b"FWS\x09\x0c\0\0\0abcd")]),
        (
            "naughty-dog",
            &[
                ("PS3_GAME/USRDIR/build/main/pak22.psarc", b"PSAR"),
                ("PS3_GAME/USRDIR/build/main/pak22.txt", b"list"),
            ],
        ),
    ];
    for (family, files) in scenarios {
        let detections = recognize_sample(files);
        assert_eq!(detections.len(), 1, "{family}: {detections:?}");
        assert_eq!(detections[0].family_id, *family);
    }
}

#[test]
fn rejects_unrelated_archives_and_partial_player_layouts() {
    let files: &[(&str, &[u8])] = &[
        ("data1.dat", &[0; 32]),
        ("malie.exe", b"MZ"),
        ("malie.ini", b"[Other]\nba=12"),
        ("scr.aos", &[0; 64]),
        ("grp.aos", &[0; 64]),
        ("system.npa", b"NPA\x01\0\0\0"),
        ("nss.npa", b"NPA\x01\0\0\0"),
        ("Update.msi", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"),
        (
            "config/startup.xml",
            b"<document><start>other.int/main.ks</start></document>",
        ),
        ("kcs.int", b"KIF\0\x01\0\0\0"),
        ("data/scenario/first.ks", b"script"),
        ("tyrano/plugins/kag/kag.tag.js", b"var unrelated = {}"),
        ("project.json", b"{}"),
        ("main.js", b"alert('hello')"),
        ("src/main.lua", b"require('utils')"),
        (
            "cvns.cfg",
            b"[CVNS_SYSTEM_MAIN]\nSCRIPT_INIT_PATH=../escape",
        ),
        ("game.swf", b"FWS\x09\x0c\0\0\0"),
    ];
    assert!(recognize_sample(files).is_empty());
}
