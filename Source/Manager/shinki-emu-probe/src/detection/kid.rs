use super::*;

// AFS is shared by many engines. Require an archive manifest and the paired
// script and texture directories, without reading or executing any member.
pub(super) fn recognize<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    root: &Path,
    files: &[PathBuf],
) -> DetectionResult<()> {
    let find = |name: &str| {
        files
            .iter()
            .find(|p| p.file_name().is_some_and(|s| s.eq_ignore_ascii_case(name)))
    };
    if let Some(script) = find("script.dat") {
        scan.count_file()?;
        if let Some(mut source) = scan.open(&root.join(script), 0)? {
            if sc3_matches(scan, &mut source)? {
                scan.matched("kid-sc3", "kid-sc3.lnk")?;
            }
        }
    }
    let Some(list) = find("file.dir") else {
        return Ok(());
    };
    let required = [
        "mac.afs",
        "etc.afs",
        "bg.afs",
        "chr.afs",
        "ev.afs",
        "se.afs",
        "voice.afs",
    ];
    if !required.iter().all(|n| find(n).is_some()) || find("init.bin").is_none() {
        return Ok(());
    }
    scan.count_file()?;
    let Some(mut source) = scan.open(&root.join(list), 0)? else {
        return Ok(());
    };
    if !(1..=4096).contains(&source.length) {
        return Ok(());
    }
    let len = source.length as usize;
    let bytes = scan.bytes(&mut source, 0, len)?;
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return Ok(());
    };
    if !required
        .iter()
        .all(|n| text.lines().any(|row| row.eq_ignore_ascii_case(n)))
    {
        return Ok(());
    }
    for (name, suffix) in [("mac.afs", b".bip"), ("etc.afs", b".t2p")] {
        scan.count_file()?;
        let Some(mut archive) = scan.open(&root.join(find(name).unwrap()), 0)? else {
            return Ok(());
        };
        if !archive_matches(scan, &mut archive, suffix)? {
            return Ok(());
        }
    }
    scan.matched("kid-bip", "kid-bip.bip")
}

fn sc3_matches<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    source: &mut Source,
) -> DetectionResult<bool> {
    if source.length < 48 {
        return Ok(false);
    }
    let header = scan.bytes(source, 0, 16)?;
    let word = |b: &[u8]| u64::from(u32::from_le_bytes(b[..4].try_into().unwrap()));
    let count = word(&header[4..]);
    let end = 16 + count * 32;
    if !header.starts_with(b"LNK\0") || !(1..=4096).contains(&count) || end > source.length {
        return Ok(false);
    }
    let rows = scan.bytes(source, 16, (end - 16) as usize)?;
    for row in rows.chunks_exact(32) {
        let name = row[8..].split(|&b| b == 0).next().unwrap();
        if !name.eq_ignore_ascii_case(b"startup_.scr") && !name.eq_ignore_ascii_case(b"startup.scr")
        {
            continue;
        }
        let offset = end + word(row);
        let encoded = word(&row[4..]);
        let size = encoded >> 1;
        if size < 16 || offset + size > source.length {
            return Ok(false);
        }
        let data = scan.bytes(source, offset, size.min(21) as usize)?;
        if data.starts_with(b"SC3\0") {
            return Ok(true);
        }
        // LND starts with a literal run. Its first three bytes identify SC3.
        return Ok(encoded & 1 != 0
            && data.starts_with(b"lnd\0")
            && word(&data[8..]) >= 16
            && data.len() >= 20
            && (2..=31).contains(&data[16])
            && &data[17..20] == b"SC3");
    }
    Ok(false)
}

fn archive_matches<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    source: &mut Source,
    suffix: &[u8],
) -> DetectionResult<bool> {
    if source.length < 24 {
        return Ok(false);
    }
    let header = scan.bytes(source, 0, 8)?;
    let word = |b: &[u8]| u64::from(u32::from_le_bytes(b[..4].try_into().unwrap()));
    let count = word(&header[4..]);
    let end = 16 + count * 8;
    if !header.starts_with(b"AFS\0") || !(1..=4096).contains(&count) || end > source.length {
        return Ok(false);
    }
    let rows = scan.bytes(source, 8, (end - 8) as usize)?;
    let (index, directory) = rows.split_at(count as usize * 8);
    // Earlier AFS writers put the directory pair immediately before
    // the first payload. Never override a malformed nonzero pair.
    let alternate;
    let directory = if directory == [0; 8] {
        let first = word(index);
        if first < end + 8 || first >= source.length {
            return Ok(false);
        }
        alternate = scan.bytes(source, first - 8, 8)?;
        &alternate[..]
    } else {
        directory
    };
    let names = word(directory);
    let size = word(&directory[4..]);
    if size != 48 * count || names + size > source.length {
        return Ok(false);
    }
    let mut previous = end;
    for row in index.chunks_exact(8) {
        let start = word(row);
        let length = word(&row[4..]);
        // A resource directory can reserve empty interior slots. Never
        // accept a missing first member or a half-empty index entry.
        if previous > end && start == 0 && length == 0 {
            continue;
        }
        if start < previous || length == 0 || start + length > names {
            return Ok(false);
        }
        previous = start + length;
    }
    let first = scan.bytes(source, names, 32)?;
    let stem = first.split(|b| *b == 0).next().unwrap();
    Ok(stem.len() > suffix.len() && stem.to_ascii_lowercase().ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(name: &[u8]) -> Vec<u8> {
        let mut bytes = vec![0; 80];
        bytes[..4].copy_from_slice(b"AFS\0");
        for (i, value) in [1u32, 24, 8, 32, 48].into_iter().enumerate() {
            bytes[4 + i * 4..8 + i * 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[32..32 + name.len()].copy_from_slice(name);
        bytes
    }

    #[test]
    fn kid_sc3_requires_a_bounded_startup_script() {
        let root = tempfile::tempdir().unwrap();
        let detected = |data: &[u8]| {
            fs::write(root.path().join("script.dat"), data).unwrap();
            detect_game_directory(root.path(), &NativeCancellation::new(1))
                .unwrap()
                .iter()
                .any(|d| d.family_id == "kid-sc3" && d.format == "kid-sc3.lnk")
        };
        let mut data = [0u8; 80];
        data[..4].copy_from_slice(b"LNK\0");
        data[4] = 1;
        data[20] = 64;
        data[24..36].copy_from_slice(b"Startup_.scr");
        assert!(!detected(&data));
        data[48..52].copy_from_slice(b"SC3\0");
        assert!(detected(&data));
        assert!(!detected(&data[..79]));
        data[48..52].copy_from_slice(b"lnd\0");
        data[56] = 64;
        data[64..68].copy_from_slice(b"\x02SC3");
        assert!(!detected(&data));
        data[20] |= 1;
        assert!(detected(&data));
        data[65] = b'X';
        assert!(!detected(&data));
    }

    #[test]
    fn kid_psp_requires_manifest_and_valid_pair() {
        for layout in ["", "USRDIR", "PSP_GAME/USRDIR"] {
            let root = tempfile::tempdir().unwrap();
            let dir = root.path().join(layout);
            fs::create_dir_all(&dir).unwrap();
            let detected = || {
                detect_game_directory(root.path(), &NativeCancellation::new(1))
                    .unwrap()
                    .iter()
                    .any(|d| d.family_id == "kid-bip" && d.format == "kid-bip.bip")
            };
            let manifest =
                "mac.afs\r\netc.afs\r\nchr.afs\r\nbg.afs\r\nev.afs\r\nse.afs\r\nvoice.afs\r\n";
            for n in manifest.lines().chain(["init.bin"]) {
                fs::write(dir.join(n), [0; 8]).unwrap();
            }
            fs::write(dir.join("file.dir"), manifest).unwrap();
            assert!(!detected());
            let mac = dir.join("mac.afs");
            fs::write(&mac, fixture(b"opening.bip")).unwrap();
            fs::write(dir.join("etc.afs"), fixture(b"menu.T2P")).unwrap();
            assert!(detected());
            let mut padded = fixture(b"opening.bip");
            padded.splice(16..16, [0; 8]);
            padded[8] = 32;
            padded[24] = 40;
            fs::write(&mac, &padded).unwrap();
            assert!(detected());
            for (at, bad) in [(8, 24), (8, 100), (16, 1), (28, 47), (40 + 8, b'x')] {
                let mut broken = padded.clone();
                broken[at] = bad;
                fs::write(&mac, broken).unwrap();
                assert!(!detected());
            }
            fs::write(&mac, fixture(b"opening.bip")).unwrap();
            let mut sparse = vec![0; 136];
            sparse[..4].copy_from_slice(b"AFS\0");
            for (i, v) in [2u32, 32, 8, 0, 0, 40, 96].into_iter().enumerate() {
                sparse[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            sparse[40..48].copy_from_slice(b"menu.T2P");
            fs::write(dir.join("etc.afs"), &sparse).unwrap();
            assert!(detected());
            sparse[16] = 40;
            fs::write(dir.join("etc.afs"), sparse).unwrap();
            assert!(!detected());
            fs::write(dir.join("etc.afs"), fixture(b"menu.T2P")).unwrap();
            fs::write(&mac, fixture(b"opening.wav")).unwrap();
            assert!(!detected());
            fs::write(&mac, &fixture(b"opening.bip")[..23]).unwrap();
            assert!(!detected());
            let mut overlap = fixture(b"opening.bip");
            overlap[8] = 16;
            fs::write(&mac, overlap).unwrap();
            assert!(!detected());
            fs::write(&mac, fixture(b"opening.bip")).unwrap();
            fs::write(dir.join("file.dir"), "mac.afs").unwrap();
            assert!(!detected());
            fs::write(dir.join("file.dir"), manifest).unwrap();
            fs::remove_file(dir.join("voice.afs")).unwrap();
            assert!(!detected());
        }
    }
}
