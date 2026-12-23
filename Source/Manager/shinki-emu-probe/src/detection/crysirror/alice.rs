//! Disk fingerprints from kichikuou/system3-sdl2 2a2c6f8, src/sys/game_id.cpp.
//! Each fingerprint covers exactly the first 256 bytes. No title lookup.
use super::*;

fn crc(block: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(block);
    crc.sum()
}

impl<T: DetectionTree> Project<'_, '_, T> {
    pub(super) fn alice_disk(&mut self, s: &mut Source) -> DetectionResult<Option<&'static str>> {
        if s.length < 768 {
            return Ok(None);
        }
        let a = crc(&self.scan.bytes(s, 0, 256)?);
        let Some(&(version, required)) = fingerprints(a) else {
            return Ok(self.dri_page(s)?.then_some("alice.dri-page"));
        };
        if !required.is_empty() {
            let b = self.read("bdisk.dat", 256)?;
            if b.len() != 256 || !required.contains(&crc(&b)) {
                return Ok(None);
            }
        }
        Ok(Some(version))
    }
}

fn fingerprints(a: u32) -> Option<&'static (&'static str, &'static [u32])> {
    match a {
        0xab4cda48 => Some(&(
            "alice.system1-crc",
            &[
                0xe405d57c, 0x23e67d18, 0x2ec116f2, 0x41fe8b3d, 0x6b562c09, 0x1098e78c,
            ],
        )),
        0xb77ae133 => Some(&("alice.system1-crc", &[0xa3228b6c, 0x09b4448a, 0xbc4525d8])),
        0x026de326 | 0x28f8298f | 0x2a85e5fa | 0x2fffbd60 | 0x42351f2c | 0x61985a7f
        | 0x62327908 | 0x69ea4865 | 0x6ba8c102 | 0x8cef6fa6 | 0x957bcfbf | 0xa7520fb2
        | 0xac337537 | 0xc80f99b8 | 0xc942ff58 | 0xe4d6ec66 => Some(&("alice.system1-crc", &[])),
        0xc7a20cdf => Some(&("alice.system2-crc", &[0x80d4eaca, 0xbb1edff1, 0xf81829e3])),
        0x2df591ff | 0x4793b843 | 0x47a399a1 | 0x4e2f5678 | 0x4e2fed2a | 0x5ffbfee7
        | 0x73fa86c4 | 0x77227088 | 0x8d5ec610 | 0xbe91c161 | 0xebcfaff1 | 0xf6bd963a => {
            Some(&("alice.system2-crc", &[]))
        }
        0x00d15a2b | 0x04d24d1e | 0x09f47cbd | 0x2172c7b2 | 0x49a4db15 | 0x4b10db69
        | 0x58ebcc99 | 0x5f66ff1d | 0x731267fa | 0x7e46c85 | 0x7f8f5e2a | 0x832aeb97
        | 0x8ba18bff | 0xa43fb4b6 | 0xa6b48dfe | 0xb5eba798 | 0xbb27d1ba | 0xc1d13e44
        | 0xc39ca9e6 | 0xd1bf243b | 0xd2bed9ee | 0xd48b4ec6 | 0xd491e7ab | 0xe14e3971
        | 0xe27dd441 | 0xfabe6302 | 0xfb0e4a63 => Some(&("alice.system3-crc", &[])),
        _ => None,
    }
}

#[test]
fn first_sector_fingerprints() {
    assert_eq!(crc(b"123456789"), 0xcbf43926);
    assert_eq!(
        fingerprints(0xc80f99b8),
        Some(&("alice.system1-crc", &[][..]))
    );
    let (version, disks) = fingerprints(0xc7a20cdf).unwrap();
    assert_eq!(*version, "alice.system2-crc");
    assert!(disks.contains(&0x80d4eaca));
    assert!(!disks.contains(&0x23e67d18));
    assert!(fingerprints(0).is_none());
}
