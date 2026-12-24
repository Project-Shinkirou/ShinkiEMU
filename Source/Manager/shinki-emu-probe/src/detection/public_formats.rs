//! Identification of public resource formats. The checks below borrow header
//! facts, not readers or extraction code, from GARbro's ArcFormats handlers,
//! FuckGalEngine's format descriptions, and VNTranslationTools' script readers.
use super::{formats::extension, *};

struct Header<'a> {
    bytes: &'a [u8],
    length: u64,
}

impl Header<'_> {
    fn has(&self, offset: usize, signature: &[u8]) -> bool {
        self.bytes
            .get(offset..)
            .is_some_and(|bytes| bytes.starts_with(signature))
    }

    fn le16(&self, offset: usize) -> u64 {
        self.bytes.get(offset..offset + 2).map_or(0, |field| {
            u16::from_le_bytes(field.try_into().unwrap()).into()
        })
    }

    fn le32(&self, offset: usize) -> u64 {
        self.bytes.get(offset..offset + 4).map_or(0, |field| {
            u32::from_le_bytes(field.try_into().unwrap()).into()
        })
    }

    fn le64(&self, offset: usize) -> u64 {
        self.bytes
            .get(offset..offset + 8)
            .map_or(0, |field| u64::from_le_bytes(field.try_into().unwrap()))
    }

    fn be32(&self, offset: usize) -> u64 {
        self.bytes.get(offset..offset + 4).map_or(0, |field| {
            u32::from_be_bytes(field.try_into().unwrap()).into()
        })
    }

    fn region(&self, offset: u64, length: u64) -> bool {
        length > 0
            && offset
                .checked_add(length)
                .is_some_and(|end| end <= self.length)
    }

    fn index(&self, offset: u64, entries: u64, record_size: u64) -> bool {
        (1..=0x000f_ffff).contains(&entries) && self.region(offset, entries * record_size)
    }

    fn payload(&self, offset: u64, after: u64, size: u64) -> bool {
        offset >= after && self.region(offset, size)
    }
}

type Format = (&'static str, &'static str);

/// Most formats need no extra reads. Formats with a separately located
/// directory read a fixed-size header through the same cancellation and budget.
pub(super) fn identify<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    path: &Path,
    source: &mut Source,
    bytes: &[u8],
) -> DetectionResult<Option<Format>> {
    let h = Header {
        bytes,
        length: source.length,
    };
    let format = match bytes.get(..4) {
        Some(b"HUNE") if h.has(0, b"HUNEXGGEFA10") => {
            let count = h.le32(12);
            (h.index(16, count, 128) && 16 + count * 128 < h.length)
                .then_some(("hunex-gge", "hunex-gge.hfa"))
        }
        Some(b"GPK2") => {
            let offset = h.le32(4);
            if !h.payload(offset, 8, 4) {
                return Ok(None);
            }
            let mut count = [0; 4];
            scan.read_at(source, offset, &mut count)?;
            h.index(offset + 4, u32::from_le_bytes(count).into(), 0x88)
                .then_some(("gpk2", "gpk2.archive"))
        }
        Some(b"GCEX") => {
            let offset = h.le64(8);
            if h.le32(4) != 0 || !h.payload(offset, 16, 0x28) {
                return Ok(None);
            }
            let mut directory = [0; 0x28];
            scan.read_at(source, offset, &mut directory)?;
            let index = Header {
                bytes: &directory,
                length: h.length,
            };
            (index.has(0, b"GCE3")
                && index.le32(0x18) != 0
                && index.le32(8) > 0x28
                && h.region(offset, index.le32(8)))
            .then_some(("g2", "g2.gcex"))
        }
        Some(b"RRED") if h.has(4, b"ATA ") && h.length >= 8 + 40 + 0x60 + 4 => {
            let mut count = [0; 4];
            scan.read_at(source, h.length - 4, &mut count)?;
            h.index(8 + 40 + 4, u32::from_le_bytes(count).into(), 0x60)
                .then_some(("emon-engine", "emon.eme"))
        }
        Some(b"LIN2") => {
            let name_length = h.le16(8);
            let offset = 10 + name_length;
            if !h.index(8, h.le32(4), 13)
                || !(1..=1024).contains(&name_length)
                || !h.region(offset, 10)
            {
                return Ok(None);
            }
            let mut first = [0; 10];
            scan.read_at(source, offset, &mut first)?;
            let row = Header {
                bytes: &first,
                length: h.length,
            };
            h.payload(row.le32(0), offset + 10, row.le32(4))
                .then_some(("kaguya", "kaguya.lin2"))
        }
        Some(b"TCD2" | b"TCD3") => {
            let sections = if h.has(0, b"TCD3") { 5 } else { 4 };
            let table_end = 8 + sections * 0x20;
            if source.length < table_end as u64 {
                return Ok(None);
            }
            let mut prefix = [0; 8 + 5 * 0x20];
            scan.read_at(source, 0, &mut prefix[..table_end])?;
            let header = Header {
                bytes: &prefix[..table_end],
                length: h.length,
            };
            sectioned_tcd(&header, sections).then_some(("topcat-engine", "topcat.sectioned-tcd"))
        }
        Some(b"PAK\0") if h.bytes.len() >= 12 && h.le16(10) == 0 => {
            let offset = h.le16(4);
            if !h.payload(offset, 12, 20) {
                return Ok(None);
            }
            let mut directory = [0; 20];
            scan.read_at(source, offset, &mut directory)?;
            let index = Header {
                bytes: &directory,
                length: h.length,
            };
            (index.le32(0) >= 20
                && index.le32(8) != 0
                && index.le32(12) != 0
                && h.region(offset + index.le32(0), index.le32(16)))
            .then_some(("debonosufactory", "debonosufactory.pak"))
        }
        _ => fixed_header(path, &h),
    };
    if format.is_some() {
        return Ok(format);
    }
    if extension(path, "arc") && ai6win(scan, source, &h)? {
        return Ok(Some(("ai6win", "ai6win.arc")));
    }
    if extension(path, "pac") && tmr_hiro(scan, source, &h)? {
        return Ok(Some(("tmr-hiro-adv", "tmr-hiro.pac")));
    }
    if extension(path, "pac") && rahu(scan, source, &h)? {
        return Ok(Some(("rahu-engine", "rahu-engine.pac")));
    }
    Ok(None)
}

fn ai6win<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    source: &mut Source,
    h: &Header<'_>,
) -> DetectionResult<bool> {
    const STRIDE: u64 = 0x110;
    let count = h.le32(0);
    let data = 4 + count * STRIDE;
    // The magic-less index uses fixed-size names and big-endian sizes/offsets.
    // Sample both ends so a generic ARC file cannot match on one record.
    if count < 2 || !h.index(4, count, STRIDE) || data >= h.length {
        return Ok(false);
    }
    let mut entry = [0; STRIDE as usize];
    for offset in [4, data - STRIDE] {
        scan.read_at(source, offset, &mut entry)?;
        let row = Header {
            bytes: &entry,
            length: h.length,
        };
        if entry[0] == 0
            || row.be32(0x108) == 0
            || !h.payload(row.be32(0x10c), data, row.be32(0x104))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn tmr_hiro<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    source: &mut Source,
    h: &Header<'_>,
) -> DetectionResult<bool> {
    let count = h.le16(0);
    let name = h.bytes.get(2).copied().unwrap_or(0) as u64;
    let data = h.le32(3);
    if count < 2 || !(1..=64).contains(&name) || data >= h.length {
        return Ok(false);
    }
    let stride = match data {
        end if end == 7 + (name + 8) * count => name + 8,
        end if end == 7 + (name + 12) * count => name + 12,
        _ => return Ok(false),
    };
    let name = name as usize;
    let mut entry = [0; 76];
    for offset in [7, data - stride] {
        let len = stride as usize;
        scan.read_at(source, offset, &mut entry[..len])?;
        if !entry[..name].first().is_some_and(|byte| *byte >= 0x21) {
            return Ok(false);
        }
        let row = Header {
            bytes: &entry[..len],
            length: h.length,
        };
        let offset = if len - name == 8 {
            row.le32(name)
        } else {
            row.le64(name)
        };
        let size = row.le32(len - 4);
        if data
            .checked_add(offset)
            .is_none_or(|start| !h.region(start, size))
        {
            return Ok(false);
        }
    }
    Ok(true)
}

// Fuyin's Rahu PAC writer describes a count, per-name zlib records, then
// an array of data offsets/sizes. The zlib streams need not be inflated.
fn rahu<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    source: &mut Source,
    h: &Header<'_>,
) -> DetectionResult<bool> {
    const MAX_INDEX: u64 = 256 * 1024;
    let count = h.le32(0);
    if !(2..=4096).contains(&count) || rahu_name_end(h, 4).is_none() {
        return Ok(false);
    }
    let bytes = scan.bytes(source, 0, h.length.min(MAX_INDEX) as usize)?;
    let index = Header {
        bytes: &bytes,
        length: h.length,
    };
    let mut cursor = 4;
    for _ in 0..count {
        scan.checkpoint()?;
        let Some(next) = rahu_name_end(&index, cursor) else {
            return Ok(false);
        };
        cursor = next;
    }
    let data = cursor as u64 + count * 12;
    if data > bytes.len() as u64 {
        return Ok(false);
    }
    for row in (cursor..data as usize).step_by(12) {
        scan.checkpoint()?;
        if index.le32(row + 8) == 0 || !index.payload(index.le32(row), data, index.le32(row + 4)) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn rahu_name_end(h: &Header<'_>, cursor: usize) -> Option<usize> {
    let name = h.le32(cursor);
    let unpacked = h.le32(cursor + 4);
    let packed = h.le32(cursor + 8);
    if !(8..=512).contains(&packed) {
        return None;
    }
    let zlib = h.bytes.get(cursor + 12..cursor + 14)?;
    let end = cursor + 12 + packed as usize;
    ((1..=256).contains(&name)
        && (name..=256).contains(&unpacked)
        && h.region((cursor + 12) as u64, packed)
        && zlib[0] & 0x0f == 8
        && zlib[0] >> 4 <= 7
        && zlib[1] & 0x20 == 0
        && u16::from_be_bytes([zlib[0], zlib[1]]) % 31 == 0)
        .then_some(end)
}

fn fixed_header(path: &Path, h: &Header<'_>) -> Option<Format> {
    let (family, format, valid) = match h.bytes.get(..4)? {
        b"ADPA" => (
            "a98sys",
            "a98sys.adpack32",
            h.has(4, b"CK32")
                && extension(path, "pak")
                && h.le32(12) >= 2
                && h.index(16, h.le32(12), 32)
                && h.payload(
                    h.le32(44),
                    16 + h.le32(12) * 32,
                    h.le32(76).saturating_sub(h.le32(44)),
                ),
        ),
        b"arc\0" => (
            "adv-engine",
            "adv-engine.arc",
            (1..=0x000f_ffff).contains(&h.le32(8))
                && h.le32(0x0c) < h.length
                && h.le32(0x14) / 0x26 == h.le32(8)
                && h.le32(0x10) > 0
                && 0x18 + h.le32(0x10) <= h.le32(0x0c),
        ),
        b"MD00" => (
            "advscripter",
            "advscripter.md",
            h.has(4, b"2")
                && h.has(0x21, b"00V")
                && matches!(h.bytes.get(0x20), Some(b'1'..=b'9'))
                && h.index(0x28, h.le32(0x24), 0x30),
        ),
        b"SYS4" => (
            "arcgameengine",
            "arcgameengine.sys4",
            extension(path, "bin")
                && h.le32(32) == 0x1c
                && h.length > 60
                && [36, 44, 52]
                    .into_iter()
                    .all(|at| h.le32(at) <= h.length / 4),
        ),
        b"ARC\x1a" => (
            "az-system",
            "az-system.arc",
            (1..=8).contains(&h.le32(4))
                && (1..=0x000f_ffff).contains(&h.le32(8))
                && h.le32(12) > 0x14
                && h.region(0x30, h.le32(12)),
        ),
        b"DAI_" => (
            "dai-system",
            "dai-system.pac",
            h.has(4, b"SYSTEM_01000") && h.le16(0x10) > 0 && h.region(0x16, h.be32(0x12)),
        ),
        b"DDP2" | b"DDP3" => (
            "ddsystem",
            "ddsystem.ddp",
            h.index(0x20, h.le32(4), 0x10)
                && h.payload(h.le32(0x20), 0x20 + h.le32(4) * 0x10, h.le32(0x28)),
        ),
        b"DAF1" | b"DAF2" => (
            "densdk",
            "densdk.daf",
            h.le32(4) >= 0x14
                && (1..=0x000f_ffff).contains(&h.le32(8))
                && h.le32(0x10) <= h.length
                && h.le32(0x10).saturating_sub(h.le32(4)) >= h.le32(8) * 0x19,
        ),
        b"Enti" => (
            "entisgls",
            "entisgls.csx",
            h.has(4, b"s\x1a\0\0")
                && h.has(0x10, b"Cotopha Image file")
                && h.le32(0x38) + 0x40 == h.length
                && h.le32(0x38) > 0x60
                && h.has(0x40, b"image   ")
                && h.region(0x50, h.le64(0x48)),
        ),
        b"EPK\x1a" | b"EPK\x1e" => (
            "ellefin",
            "ellefin.epk",
            extension(path, "epk") && h.length >= 32 && h.le32(4) != 0,
        ),
        b"FPK " => (
            "interheart-fpk",
            "interheart.fpk2",
            h.has(4, b"2.00") && h.index(0x20, h.le32(0x1c), 0x20),
        ),
        b"CSAF" => (
            "family-adv-system",
            "family-adv-system.csaf",
            (1..=0x000f_ffff).contains(&h.le32(8))
                && h.le32(12) != 0
                && h.region(0x20, ((h.le32(8) * 24 + 31) & !0xfff) + 0xfe0 + h.le32(12)),
        ),
        b"GLNK" => (
            "glnk-engine",
            "glnk-engine.archive",
            h.le16(4) != 0
                && (1..=0x000f_ffff).contains(&h.le32(6))
                && h.le32(0x0a) >= 0x12
                && h.le32(0x0e) >= 10 * h.le32(6)
                && h.region(h.le32(0x0a), h.le32(0x0e)),
        ),
        b"IPAC" => (
            "ipac",
            "ipac.archive",
            h.index(8, h.le16(4), 0x2c)
                && h.payload(h.le32(0x2c), 8 + h.le16(4) * 0x2c, h.le32(0x30)),
        ),
        b"ISM " => (
            "ism",
            "ism.isa",
            h.has(4, b"ARCHIVED") && h.index(0x10, h.le16(0x0c), 0x10),
        ),
        b"LNK\0" => (
            "kid-engine",
            "kid-engine.lnk",
            h.index(16, h.le32(4), 32)
                && h.payload(
                    16 + 32 * h.le32(4) + h.le32(16),
                    16 + 32 * h.le32(4),
                    h.le32(20),
                ),
        ),
        b"vff\0" => (
            "livemaker",
            "livemaker.vf",
            (extension(path, "dat") || extension(path, "ext")) && h.index(10, h.le32(6), 12),
        ),
        b"MAI\n" => (
            "mai-engine",
            "mai-engine.arc",
            h.le32(4) == h.length
                && h.index(0x10, h.le32(8), 0x18)
                && h.region(0x10, h.le32(8) * 0x18 + h.le16(0x0e) * 8),
        ),
        b"NEKO" if h.has(4, b"PACK4") => (
            "nekosdk",
            "nekosdk.nekopack4",
            match h.bytes.get(9) {
                Some(b'A') => h.le32(10) >= 12 && h.region(14, h.le32(10)),
                Some(b'S') => h.le32(10) >= 12 && h.region(10, 12 + h.le32(10)),
                _ => false,
            },
        ),
        b"NEKO" => (
            "nekopack",
            "nekopack.archive",
            h.has(4, b"PACK")
                && !matches!(h.bytes.get(8), Some(b'4'))
                && h.le32(0x14) >= 0x10
                && h.region(0x18, h.le32(0x14)),
        ),
        b"GAME" => (
            "pajamas-adv",
            "pajamas.gamedat",
            h.has(4, b"DAT PAC")
                && match h.bytes.get(11) {
                    Some(b'K') => h.index(16, h.le32(12), 24),
                    Some(b'2') => h.index(16, h.le32(12), 40),
                    _ => false,
                },
        ),
        b"Pack" => (
            "primel",
            "primel.pcf",
            h.has(4, b"Code")
                && (1..=0x000f_ffff).contains(&h.le32(8))
                && (96..h.length).contains(&h.le64(0x10))
                && h.le64(0x28) <= h.le64(0x10)
                && h.region(h.length - h.le64(0x10) + h.le64(0x28), h.le32(0x30)),
        ),
        b"PAC\0" => (
            "nexas",
            "nexas.pac",
            extension(path, "pac")
                && h.bytes.len() >= 12
                && h.le32(8) <= 4
                && [0x20, 0x40].into_iter().any(|name| {
                    let end = 12 + h.le32(4) * (name as u64 + 12);
                    h.index(12, h.le32(4), name as u64 + 12)
                        && h.bytes.get(12).is_some_and(|&byte| byte >= 0x21)
                        && h.le32(16 + name) > 0
                        && h.payload(h.le32(12 + name), end, h.le32(20 + name))
                }),
        ),
        b"PAC1" => (
            "riddle-soft",
            "riddle-soft.pac",
            extension(path, "pac")
                && h.index(8, h.le32(4), 32)
                && h.region(8 + 32 * h.le32(4), h.le32(0x18)),
        ),
        b"Him4" | b"Him5" | b"SHS6" | b"SHS7" => (
            "sh-system",
            "sh-system.hxp",
            extension(path, "hxp")
                && h.index(8, h.le32(4), 4)
                && h.le32(8) >= 8 + 4 * h.le32(4)
                && h.le32(8) < h.length,
        ),
        b"WARC" => (
            "shiina-rio",
            "shiina-rio.warc",
            h.has(4, b" 1.")
                && match h.bytes.get(7) {
                    Some(b'0') => h.payload(h.le32(8), 12, 24),
                    Some(b'1'..=b'7') => h.payload(h.le32(8) ^ 0xf182_ad82, 12, 8),
                    _ => false,
                },
        ),
        b"IFLS" => (
            "silky-engine",
            "silky.ifl",
            h.index(12, h.le32(8), 0x18)
                && h.le32(4) >= 12 + h.le32(8) * 0x18
                && h.payload(h.le32(0x1c), h.le32(4), h.le32(0x20)),
        ),
        b"SZS1" => (
            "slg-system",
            "slg-system.szs",
            h.has(5, b"0__") && h.bytes[4].is_ascii_digit() && h.index(0x10, h.le32(0x0c), 0x110),
        ),
        b"VF\x01\x01" | b"VF\0\x01" | b"VF\0\x02" => (
            "systemaoi",
            "systemaoi.vfs",
            extension(path, "vfs")
                && h.length == h.le32(12)
                && h.le16(4) > 0
                && h.le16(6) > 0
                && h.region(16, h.le32(8)),
        ),
        b"TCD1" => (
            "topcat-engine",
            "topcat.tcd1",
            h.le32(8) >= 16
                && h.index(h.le32(8), h.le32(4), 4)
                && h.le32(12) >= h.le32(8) + 4 * (h.le32(4) + 1)
                && h.le32(12) < h.length,
        ),
        b"VFS " => (
            "vnsystem",
            "vnsystem.vfs",
            h.has(4, b"File")
                && h.index(16, h.le32(12), 0x1c)
                && h.region(16 + 0x1c * h.le32(12) + h.le32(0x24), h.le32(0x28)),
        ),
        b"ARCF" => (
            "wild-bug",
            "wild-bug.wbp",
            h.has(4, b"ORM")
                && h.has(8, b" WBUG ")
                && matches!(h.bytes[7], b'2'..=b'4')
                && h.le32(0x10) > 0
                && h.le32(0x14) >= 0x20
                && h.le32(0x14) + h.le32(0x18) <= h.le32(0x1c)
                && h.region(h.le32(0x14), h.le32(0x18))
                && h.le32(0x1c) < h.length,
        ),
        b"MIKO" | b"XARC" | b"KOTO" => (
            "xuse-engine",
            "xuse-engine.archive",
            (extension(path, "arc") || extension(path, "xarc"))
                && h.le16(0x0a) == 0x1001
                && (1..=0x000f_ffff).contains(&h.le32(0x10))
                && h.has(0x16, b"DFNM")
                && h.region(h.le64(0x1a), 8),
        ),
        b"YOX\0" => (
            "yox-adv",
            "yox-adv.archive",
            h.le32(8) >= 16 && h.index(h.le32(8), h.le32(12), 8),
        ),
        b"YSTB" => (
            "yu-ris",
            "yu-ris.ystb",
            extension(path, "ybn")
                && h.le32(8) > 0
                && h.le32(12) == 4 * h.le32(8)
                && 32 + h.le32(12) + h.le32(16) + h.le32(20) + h.le32(24) == h.length,
        ),
        b"YKS0" if extension(path, "yks") && h.bytes.len() >= 48 => (
            "yuka-system",
            "yuka-system.yks",
            h.has(4, b"01")
                && h.le16(6) <= 1
                && h.le32(8) >= 48
                && h.le32(8) <= h.le32(16)
                && h.index(h.le32(16), h.le32(20), 4)
                && h.le32(16) + h.le32(20) * 4 <= h.le32(24)
                && h.index(h.le32(24), h.le32(28), 16)
                && h.le32(24) + h.le32(28) * 16 <= h.le32(32)
                && h.region(h.le32(32), h.le32(36)),
        ),
        b"YKC0" => (
            "yuka-system",
            "yuka-system.ykc",
            (h.has(4, b"01\0\0") || h.has(4, b"02\0\0"))
                && h.le32(0x10) >= 0x18
                && h.le32(0x14) % 0x14 == 0
                && h.index(h.le32(0x10), h.le32(0x14) / 0x14, 0x14),
        ),
        b"YPF\0" => (
            "yu-ris",
            "yu-ris.ypf",
            (1..=0x000f_ffff).contains(&h.le32(8))
                && h.le32(12) >= h.le32(8) * 0x17
                && h.region(0x20, h.le32(12)),
        ),
        _ if h.has(0, b"[SCR-MESSAGE]ver4.0") => (
            "kaguya",
            "kaguya.message",
            extension(path, "dat") && h.length >= 0x20,
        ),
        _ => return None,
    };
    valid.then_some((family, format))
}

fn sectioned_tcd(h: &Header<'_>, sections: usize) -> bool {
    let modern = sections == 5;
    let table_end = 8 + sections * 0x20;
    let total = h.le32(4);
    if !(1..=0x000f_ffff).contains(&total) || h.bytes.len() < table_end {
        return false;
    }
    let mut count = 0;
    for start in (8..table_end).step_by(0x20) {
        let (files, offset) = if modern {
            (h.le32(start + 16), h.le32(start + 4))
        } else {
            (h.le32(start + 4), h.le32(start + 12))
        };
        if files == 0 && offset == 0 {
            continue;
        }
        if files > total || offset < table_end as u64 || !h.index(offset, files, 4) {
            return false;
        }
        count += files;
    }
    count == total
}

pub(super) fn tcd3_pack(bytes: &[u8], length: u64) -> bool {
    bytes.starts_with(b"TCD3") && sectioned_tcd(&Header { bytes, length }, 5)
}
