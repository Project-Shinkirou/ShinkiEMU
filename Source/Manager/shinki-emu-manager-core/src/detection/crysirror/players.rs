use super::*;

const SCRIPT_PREFIX: usize = 128 * 1024;

impl<T: DetectionTree> Project<'_, '_, T> {
    pub(super) fn player_projects(&mut self) -> DetectionResult<()> {
        if let Some(family) = self.unity_profile()? {
            let format = match family {
                "cm3d2" => "cm3d2.warc",
                "com3d2" => "com3d2.warc",
                "amanatsu" => "amanatsu.il2cpp",
                _ => "unity.player",
            };
            self.scan.matched(family, format)?;
        }
        if let Some(format) = self.cocos2d()? {
            self.scan.matched("cocos2d-x", format)?;
        }
        if self.tyrano()? {
            self.scan.matched("tyranoscript", "tyranoscript.kag")?;
        }
        const PAK: &str = "PS3_GAME/USRDIR/build/main/pak22";
        if self.read(&format!("{PAK}.psarc"), 4)? == b"PSAR"
            && !self.read(&format!("{PAK}.txt"), 1)?.is_empty()
        {
            self.scan.matched("naughty-dog", "naughty-dog.psarc")?;
        }
        if self.scan.matches.is_empty() {
            self.flash()?;
        }
        Ok(())
    }

    fn unity_profile(&mut self) -> DetectionResult<Option<&'static str>> {
        const WARC: &[u8] = b"warc\xff\xaa\x45\xf1";
        if self.has("CM3D2x64_Data/mainData", EntryKind::File)?
            && self.read("GameData/script.arc", 8)? == WARC
        {
            return Ok(Some("cm3d2"));
        }
        if self
            .read("COM3D2x64_Data/app.info", 512)?
            .split(|&byte| byte == b'\n')
            .next()
            .is_some_and(|line| line.trim_ascii() == b"KISS")
            && self.serialized_file("COM3D2x64_Data/globalgamemanagers")?
            && (self.read("GameData/script.arc", 8)? == WARC
                || self.read("GameData/script.arc.bz2", 4)?.starts_with(b"BZh"))
        {
            return Ok(Some("com3d2"));
        }
        let assembly = self.has("GameAssembly.dll", EntryKind::File)?;
        if assembly
            && self.serialized_file("AmanatsuLocation_Data/globalgamemanagers")?
            && self.has("lib", EntryKind::Directory)?
        {
            return Ok(Some("amanatsu"));
        }
        for path in self.paths("", |path| extension(path, "exe"))? {
            let Some(stem) = path.file_stem().and_then(OsStr::to_str) else {
                continue;
            };
            let data = format!("{stem}_Data");
            if self.serialized_file(&format!("{data}/globalgamemanagers"))?
                && self.has(&format!("{data}/level0"), EntryKind::File)?
                && (self.has(
                    &format!("{data}/Managed/Assembly-CSharp.dll"),
                    EntryKind::File,
                )? || (assembly
                    && self.read(
                        &format!("{data}/il2cpp_data/Metadata/global-metadata.dat"),
                        4,
                    )? == [0xaf, 0x1b, 0xb1, 0xfa]))
            {
                return Ok(Some("unity"));
            }
        }
        Ok(None)
    }

    fn serialized_file(&mut self, path: &str) -> DetectionResult<bool> {
        let Some(path) = self.find(path, EntryKind::File)? else {
            return Ok(false);
        };
        let (head, length) = self.sample(&path, 48)?;
        if head.len() < 20 {
            return Ok(false);
        }
        let version = be32(&head, 8);
        let (metadata, declared, data, header) = match version {
            9..=21 => (be32(&head, 0), be32(&head, 4), be32(&head, 12), 20),
            22 if head.len() == 48 => (
                be32(&head, 20),
                u64::from_be_bytes(head[24..32].try_into().unwrap()),
                u64::from_be_bytes(head[32..40].try_into().unwrap()),
                48,
            ),
            _ => return Ok(false),
        };
        Ok(head[16] <= 1
            && declared == length
            && metadata > 0
            && header + metadata <= data
            && data <= length)
    }

    fn cocos2d(&mut self) -> DetectionResult<Option<&'static str>> {
        use serde_json::Value;
        let project = self.read("project.json", SCRIPT_PREFIX)?;
        if let Ok(project) = serde_json::from_slice::<Value>(&project) {
            let script = self.read("main.js", SCRIPT_PREFIX)?;
            if !script.is_empty()
                && (contains(&script, b"cc.game")
                    || project.get("jsList").is_some_and(Value::is_array))
            {
                return Ok(Some("cocos2d-x.js"));
            }
        }

        let config = self.read("config.json", SCRIPT_PREFIX)?;
        let config = serde_json::from_slice::<Value>(&config).ok();
        let declared = config
            .as_ref()
            .and_then(|value| value["init_cfg"]["entry"].as_str());
        let mut entries = vec!["src/main.lua", "Resources/main.lua"];
        if self.has("res", EntryKind::Directory)? {
            entries.push("scripts/main.lua");
        }
        for entry in declared.into_iter().chain(entries) {
            let entry = entry.replace('\\', "/");
            let entry = entry.strip_prefix("./").unwrap_or(&entry);
            let Some(path) = self.find(entry, EntryKind::File)? else {
                continue;
            };
            if uses_cocos(&self.sample(&path, SCRIPT_PREFIX)?.0) {
                return Ok(Some("cocos2d-x.lua"));
            }
            let mut scripts = Vec::new();
            for (sibling, kind) in self.entries(path.parent().unwrap_or(Path::new("")))? {
                if *kind == EntryKind::File && sibling != &path && extension(sibling, "lua") {
                    scripts.push(sibling.clone());
                }
            }
            for script in scripts.into_iter().take(16) {
                if uses_cocos(&self.sample(&script, SCRIPT_PREFIX)?.0) {
                    return Ok(Some("cocos2d-x.lua"));
                }
            }
        }
        Ok(None)
    }

    fn tyrano(&mut self) -> DetectionResult<bool> {
        for prefix in [
            "",
            "resources/app/",
            "www/",
            "package.nw/",
            "app/",
            "public/",
        ] {
            if self
                .read(&format!("{prefix}data/scenario/first.ks"), 1)?
                .is_empty()
            {
                continue;
            }
            let scripts = self.paths(&format!("{prefix}tyrano/plugins/kag"), |path| {
                extension(path, "js")
                    && path
                        .file_name()
                        .and_then(OsStr::to_str)
                        .is_some_and(|name| name.to_ascii_lowercase().starts_with("kag.tag"))
            })?;
            for path in scripts.into_iter().take(16) {
                if contains(
                    &self.sample(&path, SCRIPT_PREFIX)?.0,
                    b"tyrano.plugin.kag.tag",
                ) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    fn flash(&mut self) -> DetectionResult<()> {
        for path in self.paths("", |path| extension(path, "swf"))? {
            let (head, length) = self.sample(&path, 8)?;
            if head.len() == 8 && head[3] != 0 {
                let expanded = u32le(&head, 4);
                let format = match &head[..3] {
                    b"FWS" if expanded == length && length >= 12 => "flash.fws",
                    b"CWS" if expanded >= 12 && length >= 10 => "flash.cws",
                    b"ZWS" if expanded >= 12 && length >= 17 => "flash.zws",
                    _ => continue,
                };
                return self.scan.matched("flash", format);
            }
        }
        Ok(())
    }
}

fn uses_cocos(bytes: &[u8]) -> bool {
    [
        "cc.Director",
        "CCDirector",
        "require \"Cocos2d\"",
        "require(\"Cocos2d\")",
        "cc.FileUtils",
        "CCFileUtils",
        "LuaLoadChunksFromZIP",
        "cocos.init",
    ]
    .iter()
    .any(|marker| contains(bytes, marker.as_bytes()))
}
