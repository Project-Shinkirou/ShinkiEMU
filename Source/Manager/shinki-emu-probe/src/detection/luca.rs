//! Recognize LUCA System installations from structurally valid PAK headers.
//!
//! The header checks mirror the core's read-only root probe: the pre-data word
//! count comes from the recorded flag table, the index and payload offsets must
//! stay inside the file, and a subdirectory name table must sit between them.
use super::formats::u32le;
use super::*;

const HEADER_LEN: usize = 36;
const INDEX_STRIDE: u64 = 8;
const MAX_SCAN_DEPTH: u32 = 4;
const MAX_PACKAGES: usize = 1024;

fn pre_count(flags: u32) -> Option<u64> {
    Some(match flags & 7 {
        0 => 1,
        1 => 2,
        2 => 4,
        3 => 5,
        4 => 7,
        _ => return None,
    })
}

fn valid_header(head: &[u8; HEADER_LEN], file_length: u64) -> bool {
    let data_offset = u32le(head, 0);
    let entry_count = u32le(head, 4);
    let block_size = u32le(head, 12);
    let subdir_offset = u32le(head, 16);
    let flags = u32le(head, 32);
    let Some(pre) = pre_count(flags as u32) else {
        return false;
    };
    if block_size == 0 || entry_count == 0 {
        return false;
    }
    let index_offset = HEADER_LEN as u64 + pre * 4;
    let Some(index_length) = entry_count.checked_mul(INDEX_STRIDE) else {
        return false;
    };
    let Some(index_end) = index_offset.checked_add(index_length) else {
        return false;
    };
    if index_end > file_length || data_offset < index_end || data_offset > file_length {
        return false;
    }
    if subdir_offset != 0 && (subdir_offset < index_end || subdir_offset >= data_offset) {
        return false;
    }
    true
}

impl<T: DetectionTree> Scan<'_, T> {
    /// Inspect package headers below the candidate resource root.
    pub(super) fn luca(&mut self, root: &Path) -> DetectionResult<()> {
        let files = root.join("files");
        let start = match self.tree.kind(&files) {
            Ok(EntryKind::Directory) => PathBuf::from("files"),
            Ok(_) => PathBuf::new(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => PathBuf::new(),
            Err(error) => return Err(error.into()),
        };
        let mut packages = Vec::new();
        self.luca_packages(root, &start, 0, &mut packages)?;
        packages.sort();
        for path in packages {
            self.checkpoint()?;
            let Some(mut source) = self.open(&root.join(&path), HEADER_LEN as u64)? else {
                continue;
            };
            if source.length < HEADER_LEN as u64 {
                continue;
            }
            let mut head = [0; HEADER_LEN];
            self.read_at(&mut source, 0, &mut head)?;
            if valid_header(&head, source.length) {
                return self.matched("luca-system", "luca-system.pak");
            }
        }
        Ok(())
    }

    fn luca_packages(
        &mut self,
        root: &Path,
        directory: &Path,
        depth: u32,
        packages: &mut Vec<PathBuf>,
    ) -> DetectionResult<()> {
        if depth > MAX_SCAN_DEPTH || packages.len() >= MAX_PACKAGES {
            return Ok(());
        }
        let mut children = Vec::new();
        self.entries(&root.join(directory), |name, kind| {
            children.push((directory.join(name), kind));
            Ok(())
        })?;
        children.sort_by(|left, right| left.0.cmp(&right.0));
        for (path, kind) in &children {
            if *kind == EntryKind::File
                && path
                    .extension()
                    .and_then(OsStr::to_str)
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("pak"))
            {
                packages.push(path.clone());
                if packages.len() >= MAX_PACKAGES {
                    return Ok(());
                }
            }
        }
        for (path, kind) in &children {
            if *kind == EntryKind::Directory {
                self.luca_packages(root, path, depth + 1, packages)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn package() -> Vec<u8> {
        let mut pak = vec![0; 80];
        pak[0..4].copy_from_slice(&64_u32.to_le_bytes());
        pak[4..8].copy_from_slice(&2_u32.to_le_bytes());
        pak[12..16].copy_from_slice(&4_u32.to_le_bytes());
        pak[16..20].copy_from_slice(&60_u32.to_le_bytes());
        pak[32..36].copy_from_slice(&1_u32.to_le_bytes());
        pak
    }

    fn detect(root: &Path) -> Vec<EngineDetection> {
        detect_game_directory(root, &NativeCancellation::new(1)).unwrap()
    }

    #[test]
    fn luca_accepts_structurally_valid_package() {
        for under_files in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let directory = if under_files {
                root.path().join("files")
            } else {
                root.path().to_path_buf()
            };
            fs::create_dir_all(&directory).unwrap();
            fs::write(directory.join("SCRIPT.PAK"), package()).unwrap();
            let detected = detect(root.path());
            assert_eq!(detected.len(), 1);
            assert_eq!(detected[0].family_id, "luca-system");
            assert_eq!(detected[0].format, "luca-system.pak");
            assert!(detected[0].is_candidate());
        }
    }

    #[test]
    fn luca_rejects_truncated_pak() {
        let root = tempfile::tempdir().unwrap();
        let files = root.path().join("files");
        fs::create_dir_all(&files).unwrap();
        fs::write(files.join("SCRIPT.PAK"), &package()[..HEADER_LEN - 1]).unwrap();
        assert!(detect(root.path()).is_empty());
    }

    #[test]
    fn luca_rejects_out_of_bounds_offset() {
        let root = tempfile::tempdir().unwrap();
        let files = root.path().join("files");
        fs::create_dir_all(&files).unwrap();
        let mut pak = package();
        pak[0..4].copy_from_slice(&81_u32.to_le_bytes());
        fs::write(files.join("SCRIPT.PAK"), pak).unwrap();
        assert!(detect(root.path()).is_empty());
    }

    #[test]
    fn luca_rejects_subdir_outside_name_table() {
        let root = tempfile::tempdir().unwrap();
        let files = root.path().join("files");
        fs::create_dir_all(&files).unwrap();
        let mut pak = package();
        pak[16..20].copy_from_slice(&64_u32.to_le_bytes());
        fs::write(files.join("SCRIPT.PAK"), pak).unwrap();
        assert!(detect(root.path()).is_empty());
    }
}
