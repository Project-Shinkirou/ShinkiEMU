use super::*;

impl<T: DetectionTree> Scan<'_, T> {
    pub(super) fn hunex_ps(
        &mut self,
        root: &Path,
        files: &[PathBuf],
        children: &[PathBuf],
    ) -> DetectionResult<()> {
        let has = |paths: &[PathBuf], name: &str| {
            paths
                .iter()
                .any(|p| p.as_os_str().eq_ignore_ascii_case(name))
        };
        // A UMD alone says nothing about the engine. Inspect extracted resources only.
        for (present, prefix, archive) in [
            (has(files, "allpac.hed"), "", "INSDIR/ALLPAC.MRG"),
            (has(children, "USRDIR"), "USRDIR/", "INSDIR/ALLPAC.MRG"),
            (
                has(children, "PSP_GAME"),
                "PSP_GAME/USRDIR/",
                "PSP_GAME/INSDIR/ALLPAC.MRG",
            ),
        ] {
            if !present {
                continue;
            }
            let Some(mut names) = self.hunex_file(root, &format!("{prefix}allpac.nam"))? else {
                continue;
            };
            if names.length < 64 || names.length % 32 != 0 {
                continue;
            }
            let mut row = [0; 32];
            self.read_at(&mut names, 0, &mut row)?;
            if !row.starts_with(b"1STFILE.DAT\0") {
                continue;
            }
            let tail = names.length - 32;
            self.read_at(&mut names, tail, &mut row)?;
            if row != [0; 32] {
                continue;
            }
            let Some(mut index) = self.hunex_file(root, &format!("{prefix}allpac.hed"))? else {
                continue;
            };
            let end = names.length / 4 - 8;
            if index.length <= end || index.length % 8 != 0 {
                continue;
            }
            let mut sentinel = [0; 8];
            self.read_at(&mut index, end, &mut sentinel)?;
            if sentinel != [255; 8] {
                continue;
            }
            let Some(mut parts) = self.hunex_file(root, &format!("{prefix}parts.mrg"))? else {
                continue;
            };
            if parts.length < 8 {
                continue;
            }
            let mut magic = [0; 6];
            self.read_at(&mut parts, 0, &mut magic)?;
            if &magic == b"mrgd00"
                && self
                    .hunex_file(root, &format!("{prefix}parts.hed"))?
                    .is_some_and(|s| s.length >= 16 && s.length % 8 == 0)
                && self
                    .hunex_file(root, archive)?
                    .is_some_and(|s| s.length >= 2048)
            {
                return self.matched("hunex-ps", "psp-umd");
            }
        }
        Ok(())
    }

    fn hunex_file(&mut self, root: &Path, name: &str) -> DetectionResult<Option<Source>> {
        let Some(path) = self.relative_path(root, name)? else {
            return Ok(None);
        };
        self.open(&root.join(path), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hunex_ps_requires_matching_tables_and_archive() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let game = root.join("PSP_GAME");
        let data = game.join("USRDIR");
        fs::create_dir_all(&data).unwrap();
        let detect =
            |path: &Path| detect_game_directory(path, &NativeCancellation::new(1)).unwrap();
        let mut names = [0; 64];
        names[..11].copy_from_slice(b"1STFILE.DAT");
        fs::write(data.join("allpac.nam"), names).unwrap();
        let mut hed = [255; 16];
        hed[..8].copy_from_slice(&[0, 0, 0, 0, 1, 0, 0, 8]);
        for name in ["allpac.hed", "parts.hed"] {
            fs::write(data.join(name), hed).unwrap();
        }
        fs::write(data.join("parts.mrg"), b"mrgd00\x01\0").unwrap();
        assert!(detect(root).is_empty());
        fs::create_dir(game.join("INSDIR")).unwrap();
        fs::write(game.join("INSDIR/ALLPAC.MRG"), [0; 2048]).unwrap();
        for path in [root, game.as_path()] {
            let hits = detect(path);
            assert_eq!(hits.len(), 1);
            assert_eq!(hits[0].family_id, "hunex-ps");
            assert_eq!(hits[0].format, "psp-umd");
        }
        fs::rename(game.join("INSDIR"), data.join("INSDIR")).unwrap();
        assert_eq!(detect(&data)[0].family_id, "hunex-ps");
        hed[8] = 0;
        fs::write(data.join("allpac.hed"), hed).unwrap();
        assert!(detect(&data).is_empty());
    }
}
