use super::*;

pub(in super::super) fn majiro_archive(head: &[u8], length: u64) -> bool {
    if head.len() < 28 || &head[11..16] != b".000\0" {
        return false;
    }
    let count = u32le(head, 16);
    let names = u32le(head, 20);
    let data = u32le(head, 24);
    let table_size = match head[10] {
        b'1' => (count + 1) * 8,
        b'2' => count * 12,
        b'3' => count * 16,
        _ => return false,
    };
    count != 0 && 28 + table_size <= names && names < data && data <= length
}

impl<T: DetectionTree> Project<'_, '_, T> {
    pub(super) fn native_archives(&mut self) -> DetectionResult<()> {
        if self.bank("msd", fjsys)? && self.bank("mgd", fjsys)? {
            self.scan.matched("n-system", "n-system.fjsys")?;
        }
        if self.bank("nss.npa", npa)? && self.bank("system.npa", npa)? {
            self.scan.matched("n2system", "n2system.npa")?;
        }
        if self.sugarpot_bank("scr.aos")? && self.sugarpot_bank("grp.aos")? {
            self.scan.matched("sugarpot", "sugarpot.aos2")?;
        }
        if self.rscript()? {
            self.scan.matched("rscript", "rscript.xfl")?;
        }
        if self.has("AdvHD.exe", EntryKind::File)? {
            for path in self.paths("", |path| extension(path, "arc"))? {
                if self.ws2_archive(&path)? {
                    self.scan.matched("willplus", "willplus.ws2-arc")?;
                    break;
                }
            }
        }
        Ok(())
    }

    fn bank(&mut self, name: &str, valid: fn(&[u8], u64) -> bool) -> DetectionResult<bool> {
        let Some(path) = self.find(name, EntryKind::File)? else {
            return Ok(false);
        };
        let (head, length) = self.sample(&path, 64)?;
        Ok(valid(&head, length))
    }

    fn sugarpot_bank(&mut self, name: &str) -> DetectionResult<bool> {
        let Some(path) = self.find(name, EntryKind::File)? else {
            return Ok(false);
        };
        let Some(mut source) = self.open(&path)? else {
            return Ok(false);
        };
        const RECORD: u64 = 40;
        if source.length < 12 {
            return Ok(false);
        }
        let mut head = [0; 12];
        self.scan.read_at(&mut source, 0, &mut head)?;
        let body = u32le(&head, 4);
        let table = u32le(&head, 8);
        if u32le(&head, 0) != 0
            || table == 0
            || table % RECORD != 0
            || body < 12 + table
            || body >= source.length
        {
            return Ok(false);
        }
        let mut end = [0; 8];
        self.scan.read_at(&mut source, body - 8, &mut end)?;
        Ok(body + u32le(&end, 0) + u32le(&end, 4) == source.length)
    }

    fn rscript(&mut self) -> DetectionResult<bool> {
        let mut has_archive = false;
        for path in self.paths("", |path| extension(path, "xfl"))? {
            let (head, length) = self.sample(&path, 12)?;
            if head.len() == 12 && head.starts_with(b"LB\x01\0") {
                let table = u32le(&head, 4);
                let count = u32le(&head, 8);
                if count != 0 && count * 40 <= table && 12 + table < length {
                    has_archive = true;
                    break;
                }
            }
        }
        if has_archive {
            for path in self
                .paths("", |path| extension(path, "exe"))?
                .into_iter()
                .take(8)
            {
                let (head, _) = self.sample(&path, 1024 * 1024)?;
                if head.starts_with(b"MZ")
                    && contains(&head, b"RSCRIPT")
                    && contains(&head, b"APINI\0")
                {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn ws2_archive(&mut self, path: &Path) -> DetectionResult<bool> {
        let Some(mut source) = self.open(path)? else {
            return Ok(false);
        };
        if source.length < 8 {
            return Ok(false);
        }
        let mut head = [0; 8];
        self.scan.read_at(&mut source, 0, &mut head)?;
        let count = u32le(&head, 0);
        let table_size = u32le(&head, 4);
        if count == 0 {
            return Ok(false);
        }
        if count <= 100 && 4 + 12 * count < source.length {
            let groups = self.scan.bytes(&mut source, 4, 12 * count as usize)?;
            let table_end = 4 + 12 * count;
            for row in groups.chunks_exact(12) {
                let entries = u32le(row, 4);
                let offset = u32le(row, 8);
                if row[..4].eq_ignore_ascii_case(b"ws2\0")
                    && entries > 0
                    && offset >= table_end
                    && offset + entries * 17 < source.length
                {
                    return Ok(true);
                }
            }
        }
        if table_size < count * 10
            || table_size > 2 * 1024 * 1024
            || 8 + table_size >= source.length
        {
            return Ok(false);
        }
        let table = self.scan.bytes(&mut source, 8, table_size as usize)?;
        let base = 8 + table_size;
        let mut rest = table.as_slice();
        let mut has_script = false;
        let mut last_end = base;
        for _ in 0..count {
            self.scan.checkpoint()?;
            let Some((entry, name_and_tail)) = rest.split_at_checked(8) else {
                return Ok(false);
            };
            let Some(words) = name_and_tail
                .chunks_exact(2)
                .position(|word| word == [0, 0])
            else {
                return Ok(false);
            };
            if words == 0 {
                return Ok(false);
            }
            let name = &name_and_tail[..2 * words];
            let end = base + u32le(entry, 4) + u32le(entry, 0);
            if end > source.length {
                return Ok(false);
            }
            last_end = last_end.max(end);
            has_script |= name
                .last_chunk::<8>()
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(b".\0w\0s\x002\0"));
            rest = &name_and_tail[2 * (words + 1)..];
        }
        Ok(has_script && last_end == source.length)
    }
}

fn fjsys(head: &[u8], length: u64) -> bool {
    if head.len() < 20 || !head.starts_with(b"FJSYS\0\0\0") {
        return false;
    }
    let header = u32le(head, 8);
    let names = u32le(head, 12);
    let count = u32le(head, 16);
    count > 0 && names > 0 && 84 + count * 16 + names <= header && header < length
}

fn npa(head: &[u8], length: u64) -> bool {
    head.len() >= 41
        && head.starts_with(b"NPA\x01\0\0\0")
        && u32le(head, 17) > 0
        && u32le(head, 37) > 0
        && 41 + u32le(head, 37) < length
}
