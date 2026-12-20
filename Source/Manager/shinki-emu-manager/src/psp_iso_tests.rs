use super::*;

fn image(name: &[u8]) -> Vec<u8> {
    let mut data = vec![0; 22 * 2048];
    let pvd = 16 * 2048;
    data[pvd..pvd + 16].copy_from_slice(b"\x01CD001\x01\0PSP GAME");
    data[pvd + 128..pvd + 130].copy_from_slice(&2048u16.to_le_bytes());
    for (at, sector, id) in [
        (pvd + 156, 17u8, &[0u8][..]),
        (17 * 2048, 18, b"PSP_GAME"),
        (18 * 2048, 19, b"USRDIR"),
        (19 * 2048, 20, b"DATA"),
        (20 * 2048, 21, name),
    ] {
        let r = &mut data[at..];
        r[0] = (33 + id.len()) as u8;
        r[2] = sector;
        r[11] = 8;
        r[25] = if sector == 21 { 0 } else { 2 };
        r[32] = id.len() as u8;
        r[33..33 + id.len()].copy_from_slice(id);
    }
    data[21 * 2048..].fill(42);
    data
}

#[test]
fn imports_usrdir_without_overwriting() {
    let temp = tempfile::tempdir().unwrap();
    let iso = temp.path().join("Game.iso");
    let data = image(b"STORY.DAT;1");
    fs::write(&iso, &data).unwrap();
    let root = extract(&iso, temp.path()).unwrap();
    assert_eq!(root, temp.path().join("Game"));
    assert!(extract(&iso, temp.path()).is_err());
    assert_eq!(
        fs::read(root.join("DATA/STORY.DAT")).unwrap(),
        vec![42; 2048]
    );
    assert_eq!(fs::read(iso).unwrap(), data);
}

#[test]
fn rejects_invalid_images_and_cleans_up() {
    let temp = tempfile::tempdir().unwrap();
    let iso = temp.path().join("Game.iso");
    let mut other = image(b"A");
    other[16 * 2048 + 8] = 0;
    let mut truncated = image(b"A");
    truncated.pop();
    for data in [
        other,
        truncated,
        image(b"../escape"),
        image(b"..\\escape"),
        image(b"C:bad"),
        image(b".."),
    ] {
        fs::write(&iso, data).unwrap();
        assert!(extract(&iso, temp.path()).is_err());
        assert!(!temp.path().join("Game").exists());
    }
}
