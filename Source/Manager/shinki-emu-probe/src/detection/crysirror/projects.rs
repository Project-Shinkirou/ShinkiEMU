use super::*;

const CONFIG_LIMIT: usize = 64 * 1024;

impl<T: DetectionTree> Project<'_, '_, T> {
    pub(super) fn native_projects(&mut self) -> DetectionResult<()> {
        self.visualart()?;
        if self.luca_pak("files/SCRIPT.PAK")? && self.luca_pak("files/PARAM.PAK")? {
            self.scan.matched("luca-system", "luca-system.pak")?;
        }
        for prefix in ["", "data/"] {
            if self.catsystem2(prefix)? {
                self.scan.matched("catsystem2", "catsystem2.kif")?;
                break;
            }
        }
        for prefix in ["", "gamedata/"] {
            if let Some(format) = self.system4(prefix)? {
                self.scan.matched("system4", format)?;
                break;
            }
        }
        if !self.read("spt/sys.spt", 1)?.is_empty()
            && (!self.read("init2/game.fxf", 1)?.is_empty()
                || !self.read("init/game.xtx", 1)?.is_empty())
        {
            self.scan.matched("system-nnn", "system-nnn.installed")?;
        }
        if self.cvns()? {
            self.scan.matched("cvns", "cvns.pss")?;
        }
        if self.exhibit()? {
            self.scan.matched("exhibit", "exhibit.rld")?;
        }
        if self.malie()? {
            self.scan.matched("malie", "malie.encrypted")?;
        }
        self.native_archives()
    }

    fn luca_pak(&mut self, path: &str) -> DetectionResult<bool> {
        let Some(path) = self.find(path, EntryKind::File)? else {
            return Ok(false);
        };
        let Some(mut archive) = self.open(&path)? else {
            return Ok(false);
        };
        let mut head = [0; 36];
        if archive.length < head.len() as u64 {
            return Ok(false);
        }
        self.scan.read_at(&mut archive, 0, &mut head)?;
        let end = u32le(&head, 0);
        let count = u32le(&head, 4);
        let block = u32le(&head, 12);
        if head[32..36] != [1, 6, 11, 8]
            || !(1..=65_536).contains(&count)
            || !block.is_power_of_two()
            || block > 65_536
            || end % block != 0
            || !(36 + count * 8..=1024 * 1024).contains(&end)
            || end >= archive.length
        {
            return Ok(false);
        }
        let table = self.scan.bytes(&mut archive, 0, end as usize)?;
        for start in (36..=(end - count * 8).min(256) as usize).step_by(4) {
            if u32le(&table, start) * block != end {
                continue;
            }
            let rows = table[start..start + count as usize * 8].chunks_exact(8);
            if rows
                .map(|row| (u32le(row, 0) * block, u32le(row, 4)))
                .all(|(offset, length)| offset >= end && offset + length <= archive.length)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn visualart(&mut self) -> DetectionResult<()> {
        let config = self.read("gameexe.ini", CONFIG_LIMIT)?;
        let has_options = config.split(|&byte| byte == b'\n').any(|line| {
            let line = line.trim_ascii_start();
            line.starts_with(b"#") && line.contains(&b'=')
        });
        if !has_options {
            return Ok(());
        }
        if !self.read("seen.txt", 12)?.is_empty() {
            return self.scan.matched("reallive", "reallive.seen");
        }
        for path in self.paths("pdt", |path| extension(path, "pdt"))? {
            let (header, _) = self.sample(&path, 8)?;
            if matches!(header.as_slice(), b"PDT10\0\0\0" | b"PDT11\0\0\0")
                || header.first() == Some(&b'9')
            {
                return self.scan.matched("avg32", "avg32.pdt");
            }
        }
        if self
            .paths("", |path| {
                extension(path, "exe")
                    && path
                        .file_stem()
                        .and_then(OsStr::to_str)
                        .is_some_and(|name| {
                            name.get(..5)
                                .is_some_and(|name| name.eq_ignore_ascii_case("avg32"))
                        })
            })?
            .len()
            == 1
        {
            self.scan.matched("avg32", "avg32.executable-layout")?;
        }
        Ok(())
    }

    fn catsystem2(&mut self, prefix: &str) -> DetectionResult<bool> {
        let config = self.read(&format!("{prefix}config/startup.xml"), CONFIG_LIMIT)?;
        let text = String::from_utf8_lossy(&config);
        let Some(script) = text
            .split_once("<start>")
            .and_then(|(_, text)| text.split_once("</start>"))
            .map(|(path, _)| path.trim())
        else {
            return Ok(false);
        };
        let Some((archive, script)) = script.split_once(['/', '\\']) else {
            return Ok(false);
        };
        if !leaf(archive) || !extension(Path::new(archive), "int") || script.is_empty() {
            return Ok(false);
        }
        let archive = self.read(&format!("{prefix}{archive}"), 8)?;
        Ok(archive.len() == 8 && archive.starts_with(b"KIF\0") && u32le(&archive, 4) > 0)
    }

    fn system4(&mut self, prefix: &str) -> DetectionResult<Option<&'static str>> {
        for ini in ["system40.ini", "alicestart.ini"] {
            let data = self.read(&format!("{prefix}{ini}"), CONFIG_LIMIT)?;
            let text = encoding_rs::SHIFT_JIS
                .decode(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))
                .0;
            let Some(value) = text.lines().find_map(|line| {
                let (key, value) = line.split_once('=')?;
                (key.trim() == "CodeName").then_some(value)
            }) else {
                continue;
            };
            let value = value.trim_start();
            let program = if let Some(quoted) = value.strip_prefix('"') {
                quoted.split('"').next().unwrap_or_default()
            } else {
                value.split_whitespace().next().unwrap_or_default()
            };
            let program = program.replace('\\', "/");
            if !extension(Path::new(&program), "ain") || program.starts_with('/') {
                continue;
            }
            let Some(path) = self.find(&format!("{prefix}{program}"), EntryKind::File)? else {
                continue;
            };
            let (head, len) = self.sample(&path, 18)?;
            if head.starts_with(b"AI2\0") {
                if head.len() == 18
                    && (8..=0x7fff_ffff).contains(&u32le(&head, 8))
                    && (8..=0x7fff_ffff).contains(&u32le(&head, 12))
                    && u32le(&head, 12) + 16 == len
                    && head[16] & 15 == 8
                    && head[16] >> 4 <= 7
                    && head[17] & 32 == 0
                    && u16::from_be_bytes([head[16], head[17]]) % 31 == 0
                {
                    return Ok(Some("system4.ai2"));
                }
            } else if head.len() >= 8
                && head.starts_with(b"VERS")
                && (1..=255).contains(&u32le(&head, 4))
            {
                return Ok(Some("system4.ain"));
            } else if head.len() == 18
                && len > 18
                && !head.starts_with(b"VERS")
                && head.iter().any(|&b| b != head[0])
                && text
                    .lines()
                    .filter_map(|l| l.split_once('='))
                    .any(|(k, v)| {
                        matches!(k.trim(), "GameName" | "SaveFolder") && !v.trim().is_empty()
                    })
            {
                // Opaque AIN is only a layout candidate. Never decode it in the scanner.
                return Ok(Some("system4.encrypted-ain"));
            }
        }
        Ok(None)
    }

    fn cvns(&mut self) -> DetectionResult<bool> {
        let config = self.read("cvns.cfg", CONFIG_LIMIT)?;
        let text = encoding_rs::SHIFT_JIS.decode(&config).0;
        let Some(path) = ini_value(&text, "CVNS_SYSTEM_MAIN", "SCRIPT_INIT_PATH") else {
            return Ok(false);
        };
        let path = path.replace('\\', "/");
        let path = path.trim_end_matches('/');
        Ok(self.read(&format!("{path}/start.pss"), 4)? == b"PSS0")
    }

    fn exhibit(&mut self) -> DetectionResult<bool> {
        let config = self.read("exhibit.ini", CONFIG_LIMIT)?;
        let text = encoding_rs::SHIFT_JIS.decode(&config).0;
        let Some(entry) = ini_value(&text, "release", "entry").filter(|entry| {
            !entry.is_empty()
                && entry.len() <= 128
                && entry
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
        }) else {
            return Ok(false);
        };
        let Some(module) = ini_value(&text, "release", "scenario") else {
            return Ok(false);
        };
        let script = self.read(&format!("rld/{entry}.rld"), 8)?;
        Ok(script.len() == 8
            && script.starts_with(b"\0DLR")
            && self.read(&module.replace('\\', "/"), 2)? == b"MZ")
    }

    fn malie(&mut self) -> DetectionResult<bool> {
        let config = self.read("malie.ini", CONFIG_LIMIT)?;
        let text = encoding_rs::SHIFT_JIS.decode(&config).0;
        let resolution = ["ScreenWidth", "ScreenHeight"].iter().all(|key| {
            ini_value(&text, "system", key)
                .and_then(|value| value.parse::<u32>().ok())
                .is_some_and(|value| (1..=8192).contains(&value))
        });
        Ok(resolution
            && self.read("malie.exe", 2)? == b"MZ"
            && self.read("data1.dat", 16)?.len() == 16)
    }
}
