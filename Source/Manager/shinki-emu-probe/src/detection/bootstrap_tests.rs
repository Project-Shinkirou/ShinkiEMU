use super::*;

// Mirror the Web provider's relative root. Every fixture must match the OS scan.
struct Relative<'a>(&'a Path);
impl DetectionTree for Relative<'_> {
    fn entries(
        &self,
        p: &Path,
        limit: usize,
        visit: &mut dyn FnMut(OsString, EntryKind) -> DetectionResult<()>,
    ) -> DetectionResult<()> {
        LocalTree.entries(&self.0.join(p), limit, visit)
    }
    fn kind(&self, p: &Path) -> io::Result<EntryKind> {
        LocalTree.kind(&self.0.join(p))
    }
    fn open(&self, p: &Path) -> io::Result<Option<(DetectionFile, u64)>> {
        LocalTree.open(&self.0.join(p))
    }
}
fn check(files: &[(&str, &[u8])], expected: &[&str]) {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in files {
        let p = dir.path().join(name);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }
    let cancel = NativeCancellation::new(1);
    let native = detect_game_directory(dir.path(), &cancel).unwrap();
    assert_eq!(
        native,
        detect_game_tree(&Relative(dir.path()), &cancel).unwrap()
    );
    assert_eq!(
        native
            .iter()
            .map(|v| v.family_id.as_str())
            .collect::<Vec<_>>(),
        expected
    );
    for id in expected {
        assert!(crate::engine_families::label(id).is_some());
    }
}

#[test]
fn aquaplus_compiled_script_index() {
    let mut data = [0u8; 104];
    data[..20].copy_from_slice(b"Filename            ");
    put(&mut data, 20, 54);
    put(&mut data, 24, 8);
    put(&mut data, 28, 18);
    data[32..54].copy_from_slice(b"a.mes.bin\0Script.flag\0");
    data[56..76].copy_from_slice(b"Pack                ");
    put(&mut data, 76, 44);
    put(&mut data, 80, 2);
    put(&mut data, 84, 100);
    put(&mut data, 88, 2);
    put(&mut data, 92, 102);
    put(&mut data, 96, 2);
    data[100] = 18;
    let path = "Data/Game/ENG/Script.sdat";
    check(&[(path, &data)], &["aquaplus-sdat"]);
    check(&[(path, &data[..101])], &[]);
    check(&[(path, &data[..103])], &[]);
    check(&[(path, &data[..28])], &[]);
    for index in [20, 24, 28, 76, 80, 84, 88, 92, 96] {
        let mut corrupt = data;
        put(&mut corrupt, index, u32::MAX);
        check(&[(path, &corrupt)], &[]);
    }
    data[34] = b'x';
    check(&[(path, &data)], &[]);
}

#[test]
fn flyingshine_script_pack_header() {
    let mut pack = vec![0; 0x34 + 0x30];
    pack[..8].copy_from_slice(b"PackPlus");
    put(&mut pack, 0x2c, 1);
    put(&mut pack, 0x30, 0x34);
    check(&[("script.pd", &pack)], &["flyingshine-dsf"]);
    pack[0x2c..0x30].copy_from_slice(&0u32.to_le_bytes());
    check(&[("script.pd", &pack)], &[]);
    check(&[("script.pd", b"PackOnly")], &[]);
}

fn ig_family_pack(names: &[&str]) -> Vec<u8> {
    let base = 16 + 48 * names.len();
    let mut data = vec![0; base + names.len()];
    data[..8].copy_from_slice(b"PACKDAT.");
    put(&mut data, 8, names.len() as u32);
    for (i, name) in names.iter().enumerate() {
        let pos = 16 + 48 * i;
        data[pos..pos + name.len()].copy_from_slice(name.as_bytes());
        put(&mut data, pos + 32, (base + i) as u32);
        put(&mut data, pos + 40, 1);
        put(&mut data, pos + 44, 1);
    }
    data
}

fn ig_family_iga(name: &str) -> Vec<u8> {
    let mut data = vec![0; 16];
    data[..4].copy_from_slice(b"IGA0");
    put(&mut data, 8, 2);
    // Two records: an unrelated file "x" and the required resource.
    data.extend([13, 1, 1, 3, 3, 3, 3, (name.len() as u8 + 1) * 2 + 1]);
    data.extend(std::iter::once(b'x').chain(name.bytes()).map(|b| b * 2 + 1));
    data.extend([0, 0]);
    data
}

#[test]
fn ig_family_epsilon() {
    let script = ig_family_pack(&["start.s"]);
    let system = ig_family_pack(&["sys_m_moji.bmp", "save_base.bmp"]);
    let bmp = ig_family_pack(&["scene.bmp"]);
    let mut files: [(&str, &[u8]); 3] = [
        ("Script.DAT", &script),
        ("system.dat", &system),
        ("bmp.dat", &bmp),
    ];
    check(&files, &["system-epsilon"]);
    check(&files[..1], &[]);
    files[2].1 = &bmp[..bmp.len() - 1];
    check(&files, &[]);
    files[2].1 = &bmp;
    files[1].1 = &script;
    check(&files, &[]);
    files[1].1 = &system;
    files[0].1 = &script[..16];
    check(&files, &[]);
}

#[test]
fn ig_family_omega() {
    let script = ig_family_iga("start.s");
    let system = ig_family_iga("save_base.png");
    let bmp = ig_family_iga("scene.bmp");
    let mut files: [(&str, &[u8]); 3] = [
        ("script.iga", &script),
        ("SYSTEM.iga", &system),
        ("bgimage.iga", &bmp),
    ];
    check(&files, &["system-omega"]);
    check(&files[..1], &[]);
    files[2].1 = &bmp[..bmp.len() - 1];
    check(&files, &[]);
    files[2].1 = &bmp;
    files[0].1 = &script[..18];
    check(&files, &[]);
    let mut malformed = script.clone();
    malformed[20] = 1; // Repeated name offset.
    files[0].1 = &malformed;
    check(&files, &[]);
}

#[test]
fn ig_family_conflict() {
    let system = ig_family_pack(&["sys_m_moji.bmp", "save_base.bmp"]);
    check(
        &[
            ("script.dat", &ig_family_pack(&["start.s"])),
            ("system.dat", &system),
            ("bmp.dat", &ig_family_pack(&["scene.bmp"])),
            ("script.iga", &ig_family_iga("start.s")),
            ("system.iga", &ig_family_iga("save_base.png")),
            ("bgimage.iga", &ig_family_iga("scene.bmp")),
        ],
        &[],
    );
}

fn put(b: &mut [u8], at: usize, value: u32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes())
}

#[test]
fn alice_disk_generations() {
    let mut dat = vec![0; 768];
    dat[..6].copy_from_slice(&[2, 0, 3, 0, 4, 0]);
    dat[256..258].copy_from_slice(&[1, 1]);
    dat[514] = b'!';
    check(&[("ADISK.DAT", &dat)], &["alice-system123"]);
    dat[4] = 5;
    check(&[("adisk.dat", &dat)], &[]);
    let mut ald = vec![0; 768];
    ald[0] = 1;
    ald[3] = 2;
    ald[256] = 1;
    ald[257] = 1;
    put(&mut ald, 512, 32);
    put(&mut ald, 516, 64);
    ald[544..548].copy_from_slice(b"S380");
    put(&mut ald, 548, 16);
    check(&[("testSA.ALD", &ald)], &["system35"]);
    check(&[("adisk.ald", &ald)], &["system35"]);
    check(&[("testGA.ald", &ald)], &[]);
    ald[546] = b'4';
    check(&[("testSA.ald", &ald)], &[]);
    ald[546] = b'5';
    ald[257] = 255;
    check(&[("testSA.ald", &ald)], &[]);
    ald[257] = 1;
    put(&mut ald, 512, u32::MAX);
    check(&[("testSA.ald", &ald)], &[]);
}

#[test]
fn system4_requires_named_code() {
    let config = (
        "AliceStart.ini",
        b";CodeName=wrong.ain\nCodeName = \"Game.ain\"".as_slice(),
    );
    let ain = ("GAME.AIN", b"VERS\x06\0\0\0".as_slice());
    check(&[config, ain], &["system4"]);
    check(&[ain], &[]);
    check(&[("System40.ini", b"OtherCodeName=Game.ain"), ain], &[]);
    check(&[config, ("game.ain", &[1; 48])], &[]);
    let mut ai2 = vec![0; 24];
    ai2[..4].copy_from_slice(b"AI2\0");
    put(&mut ai2, 8, 32);
    put(&mut ai2, 12, 8);
    ai2[16..18].copy_from_slice(&[0x78, 0x9c]);
    check(&[config, ("game.ain", &ai2)], &["system4"]);
    ai2[12] = 9;
    check(&[config, ("game.ain", &ai2)], &[]);
}

#[test]
fn ai5_requires_metadata_and_rejects_ai6_index() {
    let cfg = (
        "AI5WIN.ini",
        b"[CONFIG]\nSTARTMES=Start.mes\n[FILE]\nARCMESNAME=Mes.arc".as_slice(),
    );
    let mut arc = vec![0; 568];
    put(&mut arc, 0, 2);
    check(&[cfg], &[]);
    check(&[cfg, ("mes.arc", &arc)], &[]);
    arc[4] = 42;
    check(&[("mes.arc", &arc)], &[]);
    check(&[cfg, ("mes.arc", &arc)], &["ai5win"]);
    check(&[cfg, ("mes.arc", &arc[..28])], &[]);
    for (i, offset) in [(4, 548u32), (276, 552)] {
        arc[i] = b'a';
        for (j, v) in [(260, 4u32), (264, 4), (268, offset)] {
            arc[i + j..i + j + 4].copy_from_slice(&v.to_be_bytes());
        }
    }
    check(&[cfg, ("mes.arc", &arc)], &["ai6win"]);
}

#[test]
fn independent_script_signatures() {
    let ons = (
        "00.txt",
        b"\xef\xbb\xbf*define\ngame\n*start\nend\n".as_slice(),
    );
    let mut yks = vec![0; 72];
    yks[..6].copy_from_slice(b"YKS001");
    for (i, v) in [
        (8, 48),
        (16, 48),
        (20, 1),
        (24, 52),
        (28, 1),
        (32, 68),
        (36, 4),
    ] {
        put(&mut yks, i, v)
    }
    check(&[ons, ("story.yks", &yks)], &["onscripter", "yuka-system"]);
    put(&mut yks, 28, u32::MAX);
    check(&[("story.yks", &yks)], &[]);
    check(&[("onscript.nt3", b"opaque"), ("arc.nsa", &[0; 48])], &[]);
}

#[test]
fn overflow_needs_generation_specific_evidence() {
    let data = ("PaCk/Script.dat", b"script data fixture 123456".as_slice());
    let gfx = (
        "PaCk/Graphic.dat",
        b"graphic data fixture 123456".as_slice(),
    );
    let ini2 = ("of_adv2.ini", b"[OverflowADV2]\nMesWin_R=1".as_slice());
    let ini3 = ("OF_ADV3.INI", b"[0verflowADV3]\nChar01_Name=A".as_slice());
    check(&[data, gfx], &[]);
    check(&[data, gfx, ("of_adv2.ini", ini3.1)], &[]);
    check(&[data, gfx, ini2], &["overflow-adv2"]);
    check(&[data, gfx, ini3], &["overflow-adv3"]);
    check(&[data, gfx, ini2, ini3], &[]);
    check(&[data, gfx, ini2, ("of_adv3.exe", b"MZ")], &[]);
    let mut lpp = vec![0; 2048];
    put(&mut lpp, 0, 3);
    put(&mut lpp, 4, 1024);
    put(&mut lpp, 1036, 3);
    lpp[1040..1052].fill(0xff);
    put(&mut lpp, 1052, 4);
    let ini = ("MainSys.ini", b"[config]".as_slice());
    check(&[ini, ("pack/script.dat", &lpp)], &["overflow-mainsys"]);
    put(&mut lpp, 1036, 4);
    check(&[ini, ("pack/script.dat", &lpp)], &[]);
    let mut cmp = vec![0; 256];
    cmp[..2].copy_from_slice(b"MZ");
    put(&mut cmp, 252, 128);
    let cfg = ("property.cnf", b"PackFolder=Res".as_slice());
    let module = ("module/scrth.dll", b"MZ".as_slice());
    check(
        &[cfg, module, ("Res/script.cmp", &cmp)],
        &["overflow-mainsystem"],
    );
    check(&[cfg, ("Res/script.cmp", &cmp)], &[]);
}

#[test]
fn topcat_generation_requires_linked_startup() {
    let mut pack = [0; 192];
    pack[..4].copy_from_slice(b"TCD3");
    put(&mut pack, 4, 1);
    put(&mut pack, 12, 168);
    put(&mut pack, 24, 1);
    let list = b"\x0aStory\0\0".map(|b| b.rotate_left(1));
    let exe = ("player.exe", b"MZ".as_slice());
    let tsd = ("PLAYER.TSD", list.as_slice());
    let tcd = ("Story.tcd", pack.as_slice());
    check(&[exe, tsd, tcd], &["topcat-engine", "topcat-tcd3"]);
    check(&[tsd, tcd], &["topcat-engine"]);
    check(&[exe, tsd, ("Other.TCD", &pack)], &["topcat-engine"]);
    check(&[exe, tsd, ("Story.TCD", b"TCD3")], &[]);
}
