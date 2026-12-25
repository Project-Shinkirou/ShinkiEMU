//! Recognize Leaf scenario banks using only the on-disk directory.
use super::formats::{ScanResult, range, require, u32le};
use super::*;
use std::collections::HashMap;

impl<T: DetectionTree> Scan<'_, T> {
    pub(super) fn leaf(&mut self, path: &Path, source: &mut Source, head: &[u8]) -> ScanResult<()> {
        // The game root directly contains its scenario bank. An archive in a
        // lookahead directory belongs to that candidate, not to its parent.
        require(path.parent() == Some(Path::new("")))?;
        if self.matches.iter().any(|item| item.family_id == "leaf-lscr") {
            return Ok(());
        }
        // Matches upstream Archive::open, including the two name encodings
        // and KCAP's zero-length directory markers with unspecified flags.
        let kcap = head.starts_with(b"KCAP");
        let (start, stride, name_start, name_width, mask) = if kcap {
            (16, 44, 4, 24, 0)
        } else {
            (8, 40, 0, 31, 0xff)
        };
        require(head.len() >= start)?;
        let count = u32le(head, start - 4);
        require((2..=1_000_000).contains(&count))?;
        let index_size = count * stride as u64;
        range(start as u64, index_size, source.length)?;
        let index = self.bytes(source, start as u64, index_size as usize)?;
        let data_start = start as u64 + index_size;
        let mut names = HashMap::<[u8; 31], u8>::new();
        let mut paired = false;
        for record in index.chunks_exact(stride) {
            self.checkpoint()?;
            let (offset, size, flags, minimum) = if kcap {
                (u32le(record, 36), u32le(record, 40), u32le(record, 0), 8)
            } else {
                (u32le(record, 36), u32le(record, 32), record[31].into(), 4)
            };
            require(flags <= 1 || (kcap && size == 0))?;
            require(offset >= data_start)?;
            range(offset, size, source.length)?;
            require(flags != 1 || (kcap && size == 0) || size >= minimum)?;
            if paired || size == 0 {
                continue;
            }
            let raw = &record[name_start..name_start + name_width];
            let raw = &raw[..raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len())];
            if raw.len() <= 4 {
                continue;
            }
            let (stem, suffix) = raw.split_at(raw.len() - 4);
            let suffix = [suffix[0], suffix[1], suffix[2], suffix[3]]
                .map(|byte| (byte ^ mask).to_ascii_lowercase());
            let kind = match &suffix {
                b".bnr" => 1,
                b".txt" => 2,
                _ => continue,
            };
            let mut key = [0; 31];
            for (out, &byte) in key.iter_mut().zip(stem) {
                *out = (byte ^ mask).to_ascii_lowercase();
            }
            // An LAC name is XOR-encoded, so a decoded NUL can occur in the
            // stored field. Retain the stem length to keep that name distinct.
            key[30] = stem.len() as u8;
            let seen = names.entry(key).or_default();
            *seen |= kind;
            paired = *seen == 3;
        }
        require(paired)?;
        self.matched("leaf-lscr", "leaf-lscr.bnr")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(kcap: bool, names: &[(&[u8], u32)]) -> Vec<u8> {
        let (start, stride) = if kcap { (16, 44) } else { (8, 40) };
        let end = start + stride * names.len();
        let mut bytes = vec![0; end + 1];
        let magic = if kcap { b"KCAP" } else { b"LAC\0" };
        bytes[..4].copy_from_slice(magic);
        bytes[start - 4..start].copy_from_slice(&(names.len() as u32).to_le_bytes());
        for (record, &(name, size)) in bytes[start..end].chunks_exact_mut(stride).zip(names) {
            if kcap {
                record[4..4 + name.len()].copy_from_slice(name);
                record[40..44].copy_from_slice(&size.to_le_bytes());
            } else {
                for (out, &byte) in record.iter_mut().zip(name) {
                    *out = byte ^ 0xff;
                }
                record[32..36].copy_from_slice(&size.to_le_bytes());
            }
            record[36..40].copy_from_slice(&(end as u32).to_le_bytes());
        }
        bytes
    }

    #[test]
    fn accepts_case_insensitive_scenario_pairs_in_both_archive_layouts() {
        for kcap in [true, false] {
            let root = tempfile::tempdir().unwrap();
            fs::write(
                root.path().join("renamed.bin"),
                archive(kcap, &[(b"alternate.BnR", 1), (b"ALTERNATE.txt", 1)]),
            )
            .unwrap();
            let detected = detect_game_directory(root.path(), &NativeCancellation::new(1)).unwrap();
            assert_eq!(detected.len(), 1);
            assert_eq!(detected[0].family_id, "leaf-lscr");
            assert_eq!(detected[0].format, "leaf-lscr.bnr");
        }
    }

    #[test]
    fn rejects_unpaired_empty_or_out_of_bounds_members() {
        for names in [
            [
                (b"alpha.bnr".as_slice(), 1),
                (b"other.txt".as_slice(), 1),
                (b"asset", 1),
            ],
            [(b"alpha.bnr", 1), (b"alpha.txt", 0), (b"asset", 1)],
            [(b"alpha.bnr", 1), (b"alpha.txt", 1), (b"asset", 2)],
        ] {
            let root = tempfile::tempdir().unwrap();
            fs::write(root.path().join("script.pak"), archive(true, &names)).unwrap();
            assert!(
                detect_game_directory(root.path(), &NativeCancellation::new(1))
                    .unwrap()
                    .is_empty()
            );
        }
    }

    #[test]
    fn leaf_bank_in_a_lookahead_child_belongs_to_that_child() {
        let root = tempfile::tempdir().unwrap();
        let child = root.path().join("Data");
        fs::create_dir(&child).unwrap();
        fs::write(
            child.join("scenes.pak"),
            archive(true, &[(b"alpha.bnr", 1), (b"alpha.txt", 1)]),
        )
        .unwrap();
        let cancel = NativeCancellation::new(1);
        assert!(
            detect_game_directory(root.path(), &cancel)
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            detect_game_directory(&child, &cancel).unwrap()[0].family_id,
            "leaf-lscr"
        );
    }
}
