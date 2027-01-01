//! Optional, release-specific game configuration from an indexed metadata snapshot.
//! This is a single-file import, not a recipe transaction: no script, game copy,
//! replacement or deletion is involved.
use crate::{PatchError, PatchErrorKind, paths::AuthorizedRoot};
use sha2::{Digest, Sha256};
use shinki_emu_metadata::{IndexedFile, MetadataIndex, is_core_id, is_vndb_vn_id};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

const MAX_BYTES: u64 = 1024 * 1024;

/// A match is exact, including the logical implementation (not its family).
/// Older snapshots without a configuration are valid and simply offer nothing.
pub fn game_config<'a>(
    index: &'a MetadataIndex,
    vn: &str,
    release: &str,
    plugin: &str,
) -> Option<&'a IndexedFile> {
    let digits = release.strip_prefix('r')?;
    if !is_vndb_vn_id(vn)
        || digits.is_empty()
        || digits.len() > 63
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || !is_core_id(plugin)
    {
        return None;
    }
    let name = format!("resources/{vn}/{release}/{plugin}/config.toml");
    index
        .file(&name)
        .filter(|entry| (1..=MAX_BYTES).contains(&entry.size))
}

/// Recheck cached bytes immediately before saving. The caller supplies a
/// validated catalog index and the current game selection, never a relative
/// path, destination name or remote URL from the UI.
pub fn install_game_config(
    metadata: &Path,
    index: &MetadataIndex,
    game: &Path,
    vn: &str,
    release: &str,
    plugin: &str,
) -> Result<(), PatchError> {
    let entry = game_config(index, vn, release, plugin).ok_or_else(|| {
        PatchError::new(
            PatchErrorKind::ReleaseMismatch,
            "no matching game configuration",
        )
    })?;
    let mut data = Vec::new();
    AuthorizedRoot::open(metadata)?
        .open_read(&entry.path)?
        .take(entry.size + 1)
        .read_to_end(&mut data)?;
    if data.len() as u64 != entry.size || hex::encode(Sha256::digest(&data)) != entry.sha256 {
        return Err(PatchError::new(
            PatchErrorKind::Integrity,
            "game configuration size or SHA-256 mismatch",
        ));
    }
    let valid = std::str::from_utf8(&data)
        .ok()
        .and_then(|s| toml::from_str::<toml::Table>(s).ok());
    if valid.is_none_or(|t| t.is_empty()) {
        return Err(PatchError::new(
            PatchErrorKind::InvalidRequest,
            "invalid game configuration",
        ));
    }
    let dir = fs::symlink_metadata(game)?;
    #[cfg(windows)]
    let reparse = {
        use std::os::windows::fs::MetadataExt;
        dir.file_attributes() & windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT.0
            != 0
    };
    #[cfg(not(windows))]
    let reparse = dir.is_symlink();
    if !dir.is_dir() || reparse || crate::is_staging_path(game) {
        return Err(PatchError::new(
            PatchErrorKind::Path,
            "expected an ordinary game directory",
        ));
    }
    let mut temp = tempfile::Builder::new()
        .prefix(".shinki-config-")
        .tempfile_in(game)?;
    temp.write_all(&data)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(game.join("config.toml"))
        .map_err(|failure| {
            let kind = if failure.error.kind() == std::io::ErrorKind::AlreadyExists {
                PatchErrorKind::OutputExists
            } else {
                PatchErrorKind::Publish
            };
            PatchError::with_source(
                kind,
                "cannot create config.toml without replacing a file",
                failure.error,
            )
        })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use shinki_emu_metadata::METADATA_INDEX_SCHEMA_VERSION;
    const CONTENT: &[u8] = b"canvas = [800, 600]\n";
    fn fixture() -> (tempfile::TempDir, MetadataIndex) {
        let root = tempfile::tempdir().unwrap();
        let entry = IndexedFile {
            path: "resources/v1/r2/example/config.toml".into(),
            size: CONTENT.len() as u64,
            sha256: hex::encode(Sha256::digest(CONTENT)),
        };
        let p = root.path().join(&entry.path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, CONTENT).unwrap();
        let index = MetadataIndex {
            schema: METADATA_INDEX_SCHEMA_VERSION.into(),
            source_commit: "a".repeat(40),
            generated_at_unix_ms: 1,
            files: vec![entry],
        };
        index.validate().unwrap();
        (root, index)
    }

    #[test]
    fn edition_and_core_are_required() {
        let (_, mut index) = fixture();
        for (v, r, c) in [
            ("v11", "r2", "example"),
            ("v1", "r20", "example"),
            ("v1", "r2", "example2"),
            ("v1", "r2", "../example"),
            ("v1", "r2", "EXAMPLE"),
            ("v1", "r2/..", "example"),
        ] {
            assert!(game_config(&index, v, r, c).is_none());
        }
        index.files[0].size = MAX_BYTES + 1;
        assert!(game_config(&index, "v1", "r2", "example").is_none());
        index.files.clear();
        assert!(game_config(&index, "v1", "r2", "example").is_none());
    }

    #[test]
    fn offline_import_preserves_user_files_and_does_not_replace() {
        let (root, index) = fixture();
        let game = tempfile::tempdir().unwrap();
        let save = game.path().join("save.dat");
        fs::write(&save, b"untouched").unwrap();
        let run = || install_game_config(root.path(), &index, game.path(), "v1", "r2", "example");
        run().unwrap();
        let config = game.path().join("config.toml");
        assert_eq!(fs::read(&config).unwrap(), CONTENT);
        fs::write(&config, b"mine = true").unwrap();
        assert_eq!(run().unwrap_err().kind(), PatchErrorKind::OutputExists);
        assert_eq!(fs::read(&config).unwrap(), b"mine = true");
        assert_eq!(fs::read(save).unwrap(), b"untouched");
        assert_eq!(fs::read_dir(game.path()).unwrap().count(), 2);
    }

    #[test]
    fn altered_or_invalid_config_does_not_create_output() {
        let (root, mut index) = fixture();
        let game = tempfile::tempdir().unwrap();
        let p = root.path().join(&index.files[0].path);
        for bytes in [
            b"a".as_slice(),
            &[b'x'; CONTENT.len()],
            &[b'x'; CONTENT.len() + 1],
        ] {
            fs::write(&p, bytes).unwrap();
            let err = install_game_config(root.path(), &index, game.path(), "v1", "r2", "example")
                .unwrap_err();
            assert_eq!(err.kind(), PatchErrorKind::Integrity);
        }
        fs::write(&p, b"[").unwrap();
        index.files[0].sha256 = hex::encode(Sha256::digest(b"["));
        index.files[0].size = 1;
        let err = install_game_config(root.path(), &index, game.path(), "v1", "r2", "example")
            .unwrap_err();
        assert_eq!(err.kind(), PatchErrorKind::InvalidRequest);
        assert_eq!(fs::read_dir(game.path()).unwrap().count(), 0);
    }
}
