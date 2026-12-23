//! Bootstrap-only project signatures. All reads share Scan's provider and limits.
use super::*;

fn word(b: &[u8]) -> u64 {
    u16::from_le_bytes([b[0], b[1]]) as u64
}
fn sector(b: &[u8]) -> u64 {
    (word(b) | ((b[2] as u64) << 16)) * 256
}

// Reject empty and padded placeholders without decoding protected payloads.
fn plausible(b: &[u8]) -> bool {
    b.len() >= 16 && b.iter().any(|v| *v != b[0])
}

fn field<'a>(s: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut active = section.is_empty();
    for line in s.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            active = section.is_empty() || name.eq_ignore_ascii_case(section);
        } else if active
            && let Some((k, v)) = line.split_once('=')
            && k.trim().eq_ignore_ascii_case(key)
        {
            return Some(v.trim().trim_matches('"'));
        }
    }
    None
}

impl<T: DetectionTree> Project<'_, '_, T> {
    pub(super) fn bootstrap(&mut self) -> DetectionResult<()> {
        if let Some(path) = self.find("adisk.dat", EntryKind::File)?
            && let Some(mut s) = self.open(&path)?
            && let Some(format) = self.alice_disk(&mut s)?
        {
            self.scan.matched("alice-system123", format)?;
        }
        let scripts = self.paths("", |p| {
            p.to_str().is_some_and(|s| {
                s.eq_ignore_ascii_case("adisk.ald")
                    || s.as_bytes()
                        .last_chunk::<6>()
                        .is_some_and(|b| b.eq_ignore_ascii_case(b"sa.ald"))
            })
        })?;
        for path in scripts.iter().take(8) {
            if let Some(mut s) = self.open(path)?
                && self.ald_sco(&mut s)?
            {
                self.scan.matched("system35", "system35.ald-sco")?;
                break;
            }
        }
        if !self.scan.matches.iter().any(|m| m.family_id == "ai6win") && self.ai5()? {
            self.scan.matched("ai5win", "ai5win.ini-mes")?;
        }
        self.overflow()?;
        if self.topcat_startup()? {
            self.scan.matched("topcat-tcd3", "topcat.tsd-tcd3")?;
        }
        Ok(())
    }

    // ADISK.DAT: one-based sectors, two-byte links, page 1 starts at byte 2.
    pub(super) fn dri_page(&mut self, s: &mut Source) -> DetectionResult<bool> {
        if s.length < 768 {
            return Ok(false);
        }
        let h = self.scan.bytes(s, 0, 4)?;
        let link = word(&h);
        let data = word(&h[2..]);
        if link < 2 || data <= link || data * 256 > s.length {
            return Ok(false);
        }
        let pair = self.scan.bytes(s, (link - 1) * 256, 2)?;
        let i = u64::from(pair[1]) * 2;
        if pair[0] != 1 || i < 2 || i + 4 > (link - 1) * 256 {
            return Ok(false);
        }
        let bounds = self.scan.bytes(s, i, 4)?;
        let start = word(&bounds);
        let end = word(&bounds[2..]);
        if start < data || start >= end || (end - 1) * 256 > s.length {
            return Ok(false);
        }
        let code = self.scan.bytes(s, (start - 1) * 256 + 2, 1)?;
        Ok(code[0].is_ascii_uppercase() || b"!{@\\&%$[]:*#<>/".contains(&code[0]))
    }

    // ALD: zero-based sectors and three-byte links. Only inspect SCO page zero.
    fn ald_sco(&mut self, s: &mut Source) -> DetectionResult<bool> {
        if s.length < 6 {
            return Ok(false);
        }
        let h = self.scan.bytes(s, 0, 6)?;
        let table = sector(&h);
        let data = sector(&h[3..]);
        if table == 0 || table >= data || data >= s.length {
            return Ok(false);
        }
        let link = self.scan.bytes(s, table, 3)?;
        let index = word(&link[1..]) * 3;
        if link[0] != 1 || index == 0 || index + 3 > table {
            return Ok(false);
        }
        let pos = sector(&self.scan.bytes(s, index, 3)?);
        if pos < data || pos + 8 > s.length {
            return Ok(false);
        }
        let entry = self.scan.bytes(s, pos, 8)?;
        let off = u32le(&entry, 0);
        let size = u32le(&entry, 4);
        if off < 8 || size < 9 || pos + off + size > s.length {
            return Ok(false);
        }
        let sco = self.scan.bytes(s, pos + off, 8)?;
        Ok(matches!(&sco[..4], [b'S', b'3', b'5'..=b'9', b'0'..=b'9'])
            && (8..size).contains(&u32le(&sco, 4)))
    }

    fn ai5(&mut self) -> DetectionResult<bool> {
        for name in ["ai5eng.ini", "ai5win.ini", "syuusaku.ini", "aiwin.ini"] {
            let ini = self.read(name, 16384)?;
            if ini.is_empty() {
                continue;
            }
            let text = encoding_rs::SHIFT_JIS.decode(&ini).0;
            let start = field(&text, "CONFIG", "STARTMES");
            let arc = field(&text, "FILE", "ARCMESNAME");
            let enabled = field(&text, "FILE", "bARCMES");
            if start.is_none() && arc.is_none() && enabled.is_none() {
                return Ok(false);
            }
            if enabled == Some("0") {
                let script = start.unwrap_or("START.MES");
                return Ok(extension(Path::new(script), "mes")
                    && plausible(&self.read(script, 24)?)
                    && field(&text, "CONFIG", "TITLE").is_some());
            }
            let archive = arc.unwrap_or("MES.ARC");
            if !extension(Path::new(archive), "arc") {
                return Ok(false);
            }
            let Some(path) = self.find(archive, EntryKind::File)? else {
                return Ok(false);
            };
            let (head, len) = self.sample(&path, 24)?;
            if head.len() != 24 || !plausible(&head[4..]) {
                return Ok(false);
            }
            let count = u32le(&head, 0);
            return Ok((1..=100000).contains(&count)
                && 4 + count * 20 < len
                && start.is_none_or(|v| extension(Path::new(v), "mes")));
        }
        Ok(false)
    }

    // VNRevival vnr-tcd3 assets.rs and VNTools-rs save.rs. Compare only
    // startup metadata with existing file names. Never read an executable.
    fn topcat_startup(&mut self) -> DetectionResult<bool> {
        if !self
            .scan
            .matches
            .iter()
            .any(|m| m.family_id == "topcat-engine")
        {
            return Ok(false);
        }
        let packs = self.paths("", |p| extension(p, "tcd"))?;
        let mut names = Vec::new();
        for p in packs.iter().take(8) {
            let Some(stem) = p
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| s.is_ascii() && s.len() <= 255)
            else {
                continue;
            };
            let (h, len) = self.sample(p, 168)?;
            if public_formats::tcd3_pack(&h, len) {
                names.push(stem);
            }
        }
        if names.is_empty() {
            return Ok(false);
        }
        for p in self.paths("", |p| extension(p, "tsd"))?.iter().take(8) {
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if !self.has(&format!("{stem}.exe"), EntryKind::File)? {
                continue;
            }
            let (data, len) = self.sample(p, 16384)?;
            if data.len() as u64 != len || !data.ends_with(&[0, 0]) {
                continue;
            }
            let mut found = false;
            for record in data.split(|&b| b == 0) {
                let Some((&key, name)) = record.split_first() else {
                    break;
                };
                if key == 10u8.rotate_left(1)
                    && names.iter().any(|stem| {
                        stem.len() == name.len()
                            && stem.bytes().zip(name).all(|(c, &v)| {
                                v == c.to_ascii_lowercase().rotate_left(1)
                                    || v == c.to_ascii_uppercase().rotate_left(1)
                            })
                    })
                {
                    found = true;
                }
            }
            if found {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn overflow(&mut self) -> DetectionResult<()> {
        if self.has("property.cnf", EntryKind::File)?
            && self.has("module/scrth.dll", EntryKind::File)?
        {
            let cfg = self.read("property.cnf", 16384)?;
            let text = encoding_rs::SHIFT_JIS.decode(&cfg).0;
            let pack = field(&text, "", "PackFolder")
                .unwrap_or("PACK")
                .trim_end_matches(['\\', '/']);
            if let Some(path) = self.find(&format!("{pack}/script.cmp"), EntryKind::File)?
                && let Some(mut s) = self.open(&path)?
                && s.length > 72
                && self.scan.bytes(&mut s, 0, 2)? == b"MZ"
            {
                let end = s.length - 4;
                let index = u32le(&self.scan.bytes(&mut s, end, 4)?, 0);
                if (64..s.length - 12).contains(&index) {
                    self.scan
                        .matched("overflow-mainsystem", "overflow.module-cmp")?;
                }
            }
        }
        let Some(path) = self.find("pack/script.dat", EntryKind::File)? else {
            return Ok(());
        };
        let Some(mut s) = self.open(&path)? else {
            return Ok(());
        };
        if s.length <= 12 {
            return Ok(());
        }
        // ADV2 and ADV3 share a container. Never infer the generation from DAT alone.
        let v2 = self.has("of_adv2.ini", EntryKind::File)?;
        let v3 = self.has("of_adv3.ini", EntryKind::File)?;
        let lpp = self.has("mainsys.ini", EntryKind::File)?;
        if !v3 && self.has("of_adv3.exe", EntryKind::File)? {
            return Ok(());
        }
        if u8::from(v2) + u8::from(v3) + u8::from(lpp) != 1 {
            return Ok(());
        }
        if lpp {
            if s.length >= 2048 && s.length % 512 == 0 {
                let h = self.scan.bytes(&mut s, 0, 8)?;
                let first = u32le(&h, 0);
                let bucket = u32le(&h, 4);
                if (3..s.length / 512).contains(&first)
                    && (1024..first * 512).contains(&bucket)
                    && bucket % 16 == 0
                    && first <= 128
                    && valid_lpp_index(
                        &self
                            .scan
                            .bytes(&mut s, 1024, (first * 512 - 1024) as usize)?,
                        first,
                        s.length / 512,
                    )
                {
                    self.scan
                        .matched("overflow-mainsys", "overflow.sector-pack")?;
                }
            }
        } else {
            let ini = self.read(if v2 { "of_adv2.ini" } else { "of_adv3.ini" }, 32768)?;
            let section = if v2 {
                b"[OverflowADV2]"
            } else {
                b"[0verflowADV3]"
            };
            let mut active = false;
            let settings = ini
                .split(|&b| b == b'\n')
                .map(<[u8]>::trim_ascii)
                .any(|line| {
                    if line.starts_with(b"[") {
                        active = line.eq_ignore_ascii_case(section);
                    }
                    let Some(i) = line.iter().position(|&b| b == b'=') else {
                        return false;
                    };
                    let key = line[..i].trim_ascii();
                    active
                        && !line[i + 1..].trim_ascii().is_empty()
                        && (key.eq_ignore_ascii_case(b"MesWin_R")
                            || (key.len() > 7
                                && key[..4].eq_ignore_ascii_case(b"Char")
                                && key[4..6].iter().all(u8::is_ascii_digit)
                                && key[6] == b'_'))
                });
            if settings
                && s.length >= 24
                && plausible(&self.scan.bytes(&mut s, 0, 24)?)
                && plausible(&self.read("pack/graphic.dat", 24)?)
            {
                if v2 {
                    self.scan
                        .matched("overflow-adv2", "overflow.adv2-project")?;
                } else {
                    self.scan
                        .matched("overflow-adv3", "overflow.adv3-project")?;
                }
            }
        }
        Ok(())
    }
}

fn valid_lpp_index(index: &[u8], first: u64, end: u64) -> bool {
    let mut prev = first - 1;
    for (i, entry) in index.chunks_exact(16).enumerate() {
        let sector = u32le(entry, 12);
        if entry[..12] == [0xff; 12] {
            return i > 0 && sector == end;
        }
        if (i == 0 && sector != first) || sector <= prev || sector >= end {
            return false;
        }
        prev = sector;
    }
    false
}
