use super::*;
use std::collections::HashSet;

const MAX_TABLE: u64 = 2 * 1024 * 1024;

enum Resource {
    Script,
    EpsilonSystem,
    OmegaSystem,
    Images,
}

impl Resource {
    fn matches(&self, names: &HashSet<&[u8]>) -> bool {
        match self {
            Self::Script => names.contains(b"start.s".as_slice()),
            Self::EpsilonSystem => {
                names.contains(b"sys_m_moji.bmp".as_slice())
                    && names.contains(b"save_base.bmp".as_slice())
            }
            Self::OmegaSystem => names.contains(b"save_base.png".as_slice()),
            Self::Images => names.iter().any(|n| n.len() > 4 && n.ends_with(b".bmp")),
        }
    }
}

fn word(bytes: &[u8]) -> u64 {
    u32::from_le_bytes(bytes[..4].try_into().unwrap()).into()
}

// IGA stores most significant groups first, with bit zero marking the last group.
fn number(input: &mut &[u8]) -> Option<u32> {
    let mut value = 0u32;
    for _ in 0..5 {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        value = value.checked_mul(128)? | u32::from(byte >> 1);
        if byte & 1 != 0 {
            return Some(value);
        }
    }
    None
}

fn valid_name(name: &[u8]) -> bool {
    !name.is_empty()
        && !name.ends_with(b".")
        && !name.ends_with(b" ")
        && !name.iter().any(|&b| b < 32 || matches!(b, b'/' | b'\\' | b':'))
}

fn iga_index(mut dir: &[u8], table: &mut [u8], length: u64, resource: Resource) -> Option<bool> {
    // This layout uses exactly one packed byte per name character.
    for byte in table.iter_mut() {
        if *byte & 1 == 0 {
            return None;
        }
        *byte = (*byte >> 1).to_ascii_lowercase();
    }
    if number(&mut dir)? != 0 {
        return None;
    }
    let mut names = HashSet::new();
    let mut start = 0;
    let mut end = 0;
    loop {
        let offset = u64::from(number(&mut dir)?);
        let size = u64::from(number(&mut dir)?);
        if offset < end || size == 0 || offset + size > length {
            return None;
        }
        end = offset + size;
        let last = dir.is_empty();
        let next = if last {
            table.len()
        } else {
            number(&mut dir)? as usize
        };
        let name = table.get(start..next)?;
        if name.len() > 4096 || !valid_name(name) || !names.insert(name) {
            return None;
        }
        if last {
            return Some(resource.matches(&names));
        }
        start = next;
    }
}

impl<T: DetectionTree> Scan<'_, T> {
    pub(super) fn ig(&mut self, root: &Path, files: &[PathBuf]) -> DetectionResult<()> {
        let named = |name: &'static str| {
            files.iter().filter(move |p| {
                p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
            })
        };
        let (iga, archives) = match (named("script.dat").count(), named("script.iga").count()) {
            (1, 0) => (false, [
                ("script.dat", Resource::Script),
                ("system.dat", Resource::EpsilonSystem),
                ("bmp.dat", Resource::Images),
            ]),
            (0, 1) => (true, [
                ("script.iga", Resource::Script),
                ("system.iga", Resource::OmegaSystem),
                ("bgimage.iga", Resource::Images),
            ]),
            _ => return Ok(()),
        };
        for (name, resource) in archives {
            let mut hits = named(name);
            let (Some(path), None) = (hits.next(), hits.next()) else {
                return Ok(());
            };
            let Some(mut source) = self.open(&root.join(path), 0)? else {
                return Ok(());
            };
            if source.length < 16 {
                return Ok(());
            }
            let mut header = [0; 16];
            self.read_at(&mut source, 0, &mut header)?;
            if iga {
                if &header[..4] != b"IGA0" || word(&header[8..]) != 2 {
                    return Ok(());
                }
                let mut base = 16;
                let Some(dir) = self.iga_table(&mut source, &mut base)? else {
                    return Ok(());
                };
                let Some(mut names) = self.iga_table(&mut source, &mut base)? else {
                    return Ok(());
                };
                if iga_index(&dir, &mut names, source.length - base, resource) != Some(true) {
                    return Ok(());
                }
            } else {
                let size = word(&header[8..]) * 48;
                if &header[..8] != b"PACKDAT." || !(1..=MAX_TABLE).contains(&size)
                    || 16 + size >= source.length
                {
                    return Ok(());
                }
                let mut dir = self.bytes(&mut source, 16, size as usize)?;
                let mut names = HashSet::new();
                let mut end = 16 + size;
                for entry in dir.as_chunks_mut::<48>().0 {
                    let offset = word(&entry[32..]);
                    let unpacked = word(&entry[40..]);
                    let packed = word(&entry[44..]);
                    let name = entry[..32].split_mut(|&b| b == 0).next().unwrap();
                    if offset < end
                        || unpacked == 0
                        || packed == 0
                        || offset + packed > source.length
                        || !valid_name(name)
                    {
                        return Ok(());
                    }
                    name.make_ascii_lowercase();
                    if !names.insert(&*name) {
                        return Ok(());
                    }
                    end = offset + packed;
                }
                if !resource.matches(&names) {
                    return Ok(());
                }
            }
        }
        if iga {
            self.matched("system-omega", "IGA0")
        } else {
            self.matched("system-epsilon", "PACKDAT")
        }
    }

    fn iga_table(&mut self, source: &mut Source, base: &mut u64) -> DetectionResult<Option<Vec<u8>>> {
        let mut prefix = [0; 5];
        let available = (source.length - *base).min(5) as usize;
        self.read_at(source, *base, &mut prefix[..available])?;
        let mut input = &prefix[..available];
        let Some(size) = number(&mut input).map(u64::from) else {
            return Ok(None);
        };
        *base += (available - input.len()) as u64;
        if !(1..=MAX_TABLE).contains(&size) || *base + size >= source.length {
            return Ok(None);
        }
        let bytes = self.bytes(source, *base, size as usize)?;
        *base += size;
        Ok(Some(bytes))
    }
}
