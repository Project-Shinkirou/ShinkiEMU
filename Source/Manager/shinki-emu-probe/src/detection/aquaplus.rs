use super::*;

fn le(bytes: &[u8]) -> u64 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap()).into()
}

impl<T: DetectionTree> Scan<'_, T> {
    pub(super) fn aquaplus(&mut self, game: &Path) -> DetectionResult<()> {
        let mut locales = Vec::new();
        self.entries(game, |name, kind| {
            if kind == EntryKind::Directory {
                locales.push(game.join(name));
            }
            Ok(())
        })?;
        locales.sort();
        for locale in locales {
            let mut script = None;
            self.entries(&locale, |name, kind| {
                if kind == EntryKind::File && name.eq_ignore_ascii_case("Script.sdat") {
                    script = Some(locale.join(name));
                }
                Ok(())
            })?;
            if let Some(path) = script {
                self.count_file()?;
                if self.sdat_index(&path)? {
                    return self.matched("aquaplus-sdat", "aquaplus-sdat");
                }
            }
        }
        Ok(())
    }

    // CPack is shared with unrelated resource types. Require an indexed
    // compiled message script and the terminal flag table, not just its magic.
    fn sdat_index(&mut self, path: &Path) -> DetectionResult<bool> {
        let Some(mut file) = self.open(path, 0)? else {
            return Ok(false);
        };
        if file.length < 32 {
            return Ok(false);
        }
        let mut names = [0; 28];
        self.read_at(&mut file, 0, &mut names)?;
        if &names[..20] != b"Filename            " {
            return Ok(false);
        }
        let end = le(&names[20..]);
        let pack = end.next_multiple_of(8);
        if end < 32 || pack + 36 > file.length {
            return Ok(false);
        }
        let mut header = [0; 36];
        self.read_at(&mut file, pack, &mut header)?;
        let count = le(&header[24..]);
        let size = le(&header[20..]);
        let first = 24 + le(&names[24..]);
        let offset = le(&header[28..]);
        let len = le(&header[32..]);
        if &header[..20] != b"Pack                "
            || count < 2
            || size != 28 + 8 * count
            || first != 24 + 4 * count
            || first >= end
            || offset < pack + size
            || len < 2
            || offset + len > file.length
        {
            return Ok(false);
        }
        let mut record = [0; 8];
        self.read_at(&mut file, pack + size - 8, &mut record)?;
        let flag_start = le(&record);
        let flag_len = le(&record[4..]);
        if flag_start < offset + len || flag_len == 0 || flag_start + flag_len > file.length {
            return Ok(false);
        }
        let mut last = [0; 4];
        self.read_at(&mut file, first - 4, &mut last)?;
        let flag = 24 + le(&last);
        if flag <= first || flag + 12 > end {
            return Ok(false);
        }
        let mut name = [0; 128];
        let n = (flag - first).min(name.len() as u64) as usize;
        self.read_at(&mut file, first, &mut name[..n])?;
        let Some(stop) = name[..n].iter().position(|&b| b == 0) else {
            return Ok(false);
        };
        if !name[..stop].ends_with(b".mes.bin") {
            return Ok(false);
        }
        let mut marker = [0; 12];
        self.read_at(&mut file, flag, &mut marker)?;
        Ok(&marker == b"Script.flag\0")
    }
}
