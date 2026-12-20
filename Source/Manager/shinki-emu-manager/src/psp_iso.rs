//! Read only the contiguous ISO 9660 extents used on PSP UMDs.
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const BLOCK: u64 = 2048;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid or unsupported PSP ISO")
}

#[derive(Clone, Copy)]
struct Entry {
    offset: u64,
    size: u64,
    directory: bool,
}

impl Entry {
    fn parse(record: &[u8]) -> io::Result<Self> {
        if record.len() < 34 || record[1] != 0 || record[25] & 0x80 != 0 || record[26..28] != [0, 0]
        {
            return Err(invalid());
        }
        Ok(Self {
            offset: u64::from(u32::from_le_bytes(record[2..6].try_into().unwrap())) * BLOCK,
            size: u64::from(u32::from_le_bytes(record[10..14].try_into().unwrap())),
            directory: record[25] & 2 != 0,
        })
    }
}

struct Disc {
    file: File,
    remaining: u64,
    entries: usize,
}

impl Disc {
    fn children(&mut self, dir: Entry) -> io::Result<Vec<(String, Entry)>> {
        if !dir.directory || dir.size == 0 || dir.size > 8 * 1024 * 1024 {
            return Err(invalid());
        }
        self.remaining = self.remaining.checked_sub(dir.size).ok_or_else(invalid)?;
        self.file.seek(SeekFrom::Start(dir.offset))?;
        let mut data = vec![0; dir.size as usize];
        self.file.read_exact(&mut data)?;
        let mut result = Vec::new();
        for mut block in data.chunks(BLOCK as usize) {
            while let Some(&length) = block.first().filter(|&&n| n != 0) {
                let record = block.get(..length as usize).ok_or_else(invalid)?;
                block = &block[record.len()..];
                let entry = Entry::parse(record)?;
                let raw = record
                    .get(33..33 + record[32] as usize)
                    .ok_or_else(invalid)?;
                if raw == [0] || raw == [1] {
                    continue;
                }
                self.entries = self.entries.checked_sub(1).ok_or_else(invalid)?;
                let name = std::str::from_utf8(raw).map_err(|_| invalid())?;
                let name = name.strip_suffix(";1").unwrap_or(name);
                if name.is_empty()
                    || name.ends_with([' ', '.'])
                    || name.contains(['/', '\\', ':'])
                    || name.chars().any(char::is_control)
                {
                    return Err(invalid());
                }
                result.push((name.to_owned(), entry));
            }
        }
        Ok(result)
    }

    fn unpack(&mut self, dir: Entry, path: &Path, depth: u8) -> io::Result<u64> {
        if depth > 16 {
            return Err(invalid());
        }
        let mut bytes = 0;
        for (name, entry) in self.children(dir)? {
            let target = path.join(name);
            if entry.directory {
                fs::create_dir(&target)?;
                bytes += self.unpack(entry, &target, depth + 1)?;
            } else {
                self.remaining = self.remaining.checked_sub(entry.size).ok_or_else(invalid)?;
                self.file.seek(SeekFrom::Start(entry.offset))?;
                let mut out = File::create_new(target)?;
                if io::copy(&mut (&mut self.file).take(entry.size), &mut out)? != entry.size {
                    return Err(invalid());
                }
                bytes += entry.size;
            }
        }
        Ok(bytes)
    }
}

pub(super) fn extract(source: &Path, parent: &Path) -> io::Result<PathBuf> {
    let mut file = File::open(source)?;
    let mut volume = [0; BLOCK as usize];
    file.seek(SeekFrom::Start(16 * BLOCK))?;
    file.read_exact(&mut volume)?;
    if !shinki_emu_probe::detection::is_psp_umd(&volume)
        || volume[128..130] != 2048u16.to_le_bytes()
    {
        return Err(invalid());
    }
    let mut disc = Disc {
        remaining: file.metadata()?.len().min(2 * 1024 * 1024 * 1024),
        file,
        entries: 100_000,
    };
    let mut dir = Entry::parse(&volume[156..190])?;
    for part in ["PSP_GAME", "USRDIR"] {
        dir = disc
            .children(dir)?
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(part))
            .ok_or_else(invalid)?
            .1;
    }
    let stem = source.file_stem().ok_or_else(invalid)?;
    if stem == "." || stem == ".." {
        return Err(invalid());
    }
    let output = tempfile::Builder::new()
        .prefix(stem)
        .rand_bytes(0)
        .tempdir_in(parent)?;
    if disc.unpack(dir, output.path(), 0)? == 0 {
        return Err(invalid());
    }
    Ok(output.keep())
}

#[cfg(test)]
#[path = "psp_iso_tests.rs"]
mod tests;
