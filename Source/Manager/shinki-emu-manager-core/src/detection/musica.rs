use super::*;
use std::borrow::Cow;

pub(super) const LAYOUT_EVIDENCE: &str = "musica.layout";
const PROFILE_SCHEMA: &str = "shinki.emu.musica.keys.v2";
const PROFILE_PREFIX_BYTES: usize = 4096;
const ROOT_RECEIPT: &str = "shinki-patch-result.json";

#[derive(Default, Deserialize)]
#[serde(default)]
struct Layout {
    profile_file: String,
    scr_archive: String,
    sys_archive: String,
    script_directory: String,
}

fn root_file<'a>(files: &'a [PathBuf], name: &str) -> Option<&'a Path> {
    let mut matches = files
        .iter()
        .filter(|path| path.as_os_str().eq_ignore_ascii_case(name));
    let file = matches.next()?;
    matches.next().is_none().then_some(file.as_path())
}

impl<T: DetectionTree> Scan<'_, T> {
    pub(super) fn musica(
        &mut self,
        root: &Path,
        files: &[PathBuf],
        has_state_directory: bool,
    ) -> DetectionResult<()> {
        let layout = self
            .musica_receipt(root, files, has_state_directory)?
            .unwrap_or_default();
        let Some(profile) = self.musica_path(root, files, &layout.profile_file, "key.toml")? else {
            return Ok(());
        };
        let Some(script) = self.musica_path(root, files, &layout.scr_archive, "scr.paz")? else {
            return Ok(());
        };
        let system = self.musica_path(root, files, &layout.sys_archive, "sys.paz")?;
        let has_loose_fallback =
            layout.sys_archive.is_empty() && !layout.script_directory.is_empty();
        if profile == script
            || system
                .as_ref()
                .is_some_and(|path| path == &profile || path == &script)
            || (system.is_none() && !has_loose_fallback)
            || !self.musica_profile_marker(root, &profile)?
            || !self.musica_archive_layout(root, &script, files)?
        {
            return Ok(());
        }
        let has_system = if let Some(path) = system {
            self.musica_nonempty_file(root, &path)?
        } else {
            false
        };
        if has_system
            || (has_loose_fallback && self.musica_loose_scripts(root, &layout.script_directory)?)
        {
            self.matched("musica", LAYOUT_EVIDENCE)?;
        }
        Ok(())
    }

    fn musica_path<'a>(
        &mut self,
        root: &Path,
        files: &'a [PathBuf],
        configured: &str,
        default: &str,
    ) -> DetectionResult<Option<Cow<'a, Path>>> {
        if configured.is_empty() {
            Ok(root_file(files, default).map(Cow::Borrowed))
        } else {
            Ok(self.relative_path(root, configured)?.map(Cow::Owned))
        }
    }

    fn musica_receipt(
        &mut self,
        root: &Path,
        files: &[PathBuf],
        has_state_directory: bool,
    ) -> DetectionResult<Option<Layout>> {
        #[derive(Deserialize)]
        struct Receipt {
            schema: String,
            profile: Profile,
        }
        #[derive(Deserialize)]
        struct Profile {
            plugin_id: String,
            #[serde(default)]
            configuration: Layout,
        }
        // The public output receipt can name aliases. It is a hint, not proof
        // that any archive meets the selected core's requirements.
        let path = if let Some(path) = root_file(files, ROOT_RECEIPT) {
            Cow::Borrowed(path)
        } else if has_state_directory {
            let Some(path) = self.relative_path(root, ".shinki/patch-result.json")? else {
                return Ok(None);
            };
            Cow::Owned(path)
        } else {
            return Ok(None);
        };
        let bytes = self.resource_bytes(root, &path)?;
        let receipt = serde_json::from_slice::<Receipt>(&bytes);
        self.checkpoint()?;
        Ok(receipt
            .ok()
            .filter(|r| {
                r.schema == "shinki.emu.file_patch.v1" && r.profile.plugin_id == "shinki.emu.musica"
            })
            .map(|r| r.profile.configuration))
    }

    fn musica_source(&mut self, root: &Path, path: &Path) -> DetectionResult<Option<Source>> {
        let source = self.open(&root.join(path), 128)?;
        if source.is_some() && path.parent() != Some(Path::new("")) {
            self.count_file()?;
        }
        Ok(source)
    }

    fn musica_nonempty_file(&mut self, root: &Path, path: &Path) -> DetectionResult<bool> {
        Ok(self
            .musica_source(root, path)?
            .is_some_and(|source| source.length != 0))
    }

    fn musica_profile_marker(&mut self, root: &Path, path: &Path) -> DetectionResult<bool> {
        let Some(mut source) = self.musica_source(root, path)? else {
            return Ok(false);
        };
        let mut prefix = [0; PROFILE_PREFIX_BYTES];
        let len = source.length.min(prefix.len() as u64) as usize;
        self.read_at(&mut source, 0, &mut prefix[..len])?;
        let prefix = if (len as u64) < source.length {
            // Only complete lines count when the prefix ends inside the file.
            let end = prefix[..len]
                .iter()
                .rposition(|&byte| byte == b'\n')
                .map_or(0, |index| index + 1);
            &prefix[..end]
        } else {
            &prefix[..len]
        };
        // Recognize the public schema marker without interpreting key fields.
        let prefix = prefix.strip_prefix(b"\xef\xbb\xbf").unwrap_or(prefix);
        for raw in prefix.split(|&byte| byte == b'\n') {
            let Ok(line) = std::str::from_utf8(raw) else {
                continue;
            };
            let line = line.trim_start();
            if line.starts_with('[') {
                break;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            if key.trim_end() == "schema" {
                let value = value.split('#').next().unwrap().trim();
                let marker = value
                    .strip_prefix('"')
                    .and_then(|s| s.strip_suffix('"'))
                    .or_else(|| value.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')));
                return Ok(marker == Some(PROFILE_SCHEMA));
            }
            if !line.starts_with('#') && (value.contains("\"\"\"") || value.contains("'''")) {
                // A marker inside a multiline value is not a profile field.
                break;
            }
        }
        Ok(false)
    }

    fn musica_archive_layout(
        &mut self,
        root: &Path,
        base: &Path,
        root_files: &[PathBuf],
    ) -> DetectionResult<bool> {
        if !self.musica_nonempty_file(root, base)? {
            return Ok(false);
        }
        let parent = base.parent().unwrap_or(Path::new(""));
        let stem = base.file_name().unwrap().as_encoded_bytes();
        // Only inspect adjacent volume names and lengths: base, baseA..baseZ.
        let mut parts: [Option<OsString>; 26] = Default::default();
        let mut duplicate = false;
        let mut observe = |name: &OsStr| {
            if let Some((&suffix, head)) = name.as_encoded_bytes().split_last()
                && suffix.is_ascii_alphabetic()
                && head.eq_ignore_ascii_case(stem)
            {
                let index = (suffix.to_ascii_uppercase() - b'A') as usize;
                duplicate |= parts[index].replace(name.to_owned()).is_some();
            }
        };
        if parent.as_os_str().is_empty() {
            for path in root_files {
                self.checkpoint()?;
                observe(path.as_os_str());
            }
        } else {
            self.entries(&root.join(parent), |name, kind| {
                if kind == EntryKind::File {
                    observe(&name);
                }
                Ok(())
            })?;
        }
        if duplicate {
            return Ok(false);
        }
        if let Some(last) = parts.iter().rposition(Option::is_some) {
            for part in &parts[..=last] {
                let Some(name) = part else {
                    return Ok(false);
                };
                if !self.musica_nonempty_file(root, &parent.join(name))? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn musica_loose_scripts(&mut self, root: &Path, configured: &str) -> DetectionResult<bool> {
        let Some(directory) = self.relative_path(root, configured)? else {
            return Ok(false);
        };
        let full = root.join(&directory);
        self.checkpoint()?;
        if self.tree.kind(&full)? != EntryKind::Directory {
            return Ok(false);
        }
        let mut scripts = Vec::new();
        self.entries(&full, |name, kind| {
            if kind == EntryKind::File
                && Path::new(&name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("sc"))
            {
                scripts.push(name);
            }
            Ok(())
        })?;
        scripts.sort_unstable();
        for name in scripts {
            if self.musica_nonempty_file(root, &directory.join(name))? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}
