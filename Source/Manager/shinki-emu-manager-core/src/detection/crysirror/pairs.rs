use super::*;

impl<T: DetectionTree> Project<'_, '_, T> {
    pub(super) fn public_archive_pairs(&mut self) -> DetectionResult<()> {
        for list in self.paths("", |path| extension(path, "lst"))? {
            let Some(name) = list.file_stem().and_then(OsStr::to_str) else {
                continue;
            };
            let Some(archive) = self.find(name, EntryKind::File)? else {
                continue;
            };
            if self.lc_script_index(&list, &archive)? {
                self.scan
                    .matched("lc-script-engine", "lc-script-engine.lst")?;
                break;
            }
        }
        Ok(())
    }

    // FuckGalEngine LC-ScriptEngine/lcse-unpack.cpp documents a 4-byte
    // count followed by 76-byte directory records. Inspect directory fields
    // only. Names and file contents are opaque.
    fn lc_script_index(&mut self, list: &Path, archive: &Path) -> DetectionResult<bool> {
        const ENTRY: u64 = 76;
        let Some(mut index) = self.open(list)? else {
            return Ok(false);
        };
        let body = index.length.saturating_sub(4);
        let count = body / ENTRY;
        if body % ENTRY != 0 || !(2..=0x000f_ffff).contains(&count) {
            return Ok(false);
        }
        let mut header = [0; 8];
        self.scan.read_at(&mut index, 0, &mut header)?;
        let mask = u32::from_le_bytes([header[7]; 4]) as u64;
        if u32le(&header, 0) ^ mask != count {
            return Ok(false);
        }
        let Some(data) = self.open(archive)? else {
            return Ok(false);
        };
        let mut row = [0; ENTRY as usize];
        for offset in [4, index.length - ENTRY] {
            self.scan.read_at(&mut index, offset, &mut row)?;
            let offset = u32le(&row, 0) ^ mask;
            let length = u32le(&row, 4) ^ mask;
            if row[8] == 0
                || !(1..=5).contains(&u32le(&row, 72))
                || length == 0
                || offset + length > data.length
            {
                return Ok(false);
            }
        }
        Ok(true)
    }
}
