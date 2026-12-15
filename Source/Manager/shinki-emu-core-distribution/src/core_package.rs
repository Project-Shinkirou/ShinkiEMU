//! Core directory layout v2: `cores/<stem>/` holds one Family library, its
//! dependencies and a `core.json` manifest. Installs and removals are staged
//! under `cores/.pending/` and applied before the owner loads any core.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(not(target_arch = "wasm32"))]
use shinki_emu_core_host::library_stem;
#[cfg(target_arch = "wasm32")]
fn library_stem(path: &Path) -> String {
    path.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
use shinki_emu_probe::INDEPENDENT_FAMILY_ABI_FINGERPRINT;

#[cfg(target_arch = "wasm32")]
#[path = "web_target.rs"]
mod target;
#[cfg(not(target_arch = "wasm32"))]
#[path = "core_package_target.rs"]
mod target;

#[path = "core_package_v2.rs"]
mod v2;
pub use v2::*;

pub const PENDING: &str = ".pending";
pub const CORE_MANIFEST: &str = "core.json";
#[cfg(test)]
pub const CORE_PACKAGE_SCHEMA: &str = "shinki.emu.core_package.v1";
const PRODUCT_SOURCE_COMMIT: &str = "source-commit.txt";
const PRODUCT_COMMIT_BYTES: usize = 40;
const INVALID_PRODUCT_COMMIT: &str =
    "SHINKI_EMU_CORE_PACKAGE_MANIFEST: invalid product source commit";
const REMOVE_SUFFIX: &str = ".remove";
const OLD_SUFFIX: &str = ".old";
const PARTIAL_PREFIX: &str = ".partial-";
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_PACKAGE_ENTRIES: usize = 8192;
const MAX_EXTRACTED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_PACKAGE_PATH_BYTES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoreFile {
    pub path: String,
    pub sha256: String,
}

fn read_product_commit(
    mut reader: impl Read,
    record: &CoreFile,
) -> Result<[u8; PRODUCT_COMMIT_BYTES], &'static str> {
    let mut commit = [0; PRODUCT_COMMIT_BYTES];
    reader
        .read_exact(&mut commit)
        .map_err(|_| INVALID_PRODUCT_COMMIT)?;
    if reader.read(&mut [0]).map_err(|_| INVALID_PRODUCT_COMMIT)? != 0
        || !commit
            .iter()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(INVALID_PRODUCT_COMMIT);
    }
    let mut digest = [0; 64];
    hex::encode_to_slice(Sha256::digest(commit), &mut digest).expect("SHA-256 hex length");
    if digest.as_slice() != record.sha256.as_bytes() {
        return Err("SHINKI_EMU_CORE_PACKAGE_HASH_MISMATCH: source-commit.txt");
    }
    Ok(commit)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_digest(Sha256::digest(bytes).as_slice())
}

fn hex_digest(digest: &[u8]) -> String {
    hex::encode(digest)
}

/// A package-relative path: forward slashes, no absolute/drive/`.`/`..` parts.
fn portable_path(path: &str) -> Result<PathBuf, String> {
    let rejected = || "SHINKI_EMU_CORE_PACKAGE_PATH".to_owned();
    if path.is_empty()
        || path.len() > MAX_PACKAGE_PATH_BYTES
        || path.contains(['\\', ':', '\0'])
        || path.starts_with('/')
    {
        return Err(rejected());
    }
    let mut relative = PathBuf::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.chars().any(char::is_control) {
            return Err(rejected());
        }
        relative.push(part);
    }
    Ok(relative)
}

fn io_error(code: &str) -> impl Fn(io::Error) -> String + '_ {
    move |error| format!("{code}: {}", error.kind())
}

fn remove_path(path: &Path) -> io::Result<()> {
    let result = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) => Err(error),
    };
    match result {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn partial_dir(pending: &Path) -> Result<tempfile::TempDir, String> {
    fs::create_dir_all(pending).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
    tempfile::Builder::new()
        .prefix(PARTIAL_PREFIX)
        .tempdir_in(pending)
        .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))
}

type PackageArchive<R = fs::File> = zip::ZipArchive<io::BufReader<R>>;
type ZipEntries = BTreeMap<String, usize>;

fn package_archive<R: Read + io::Seek>(
    file: R,
    bytes: u64,
    mut validate_entry: impl FnMut(&str, bool) -> Result<(), String>,
) -> Result<(PackageArchive<R>, ZipEntries, Vec<u8>), String> {
    if bytes > shinki_emu_metadata::MAX_CORE_PACKAGE_BYTES {
        return Err("SHINKI_EMU_CORE_PACKAGE_BOUNDS".into());
    }
    let mut zip = zip::ZipArchive::new(io::BufReader::new(file))
        .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT".to_owned())?;
    if zip.len() > MAX_PACKAGE_ENTRIES {
        return Err("SHINKI_EMU_CORE_PACKAGE_BOUNDS".into());
    }
    let mut entries = BTreeMap::new();
    let mut names = BTreeSet::new();
    let mut manifest_index = None;
    let mut total = 0_u64;
    for index in 0..zip.len() {
        let entry = zip
            .by_index_raw(index)
            .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT".to_owned())?;
        let name = entry
            .name()
            .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_PATH".to_owned())?
            .into_owned();
        if entry.is_symlink() || entry.enclosed_name().is_none() {
            return Err("SHINKI_EMU_CORE_PACKAGE_PATH".into());
        }
        let directory = entry.is_dir();
        let trimmed = if directory {
            name.strip_suffix('/').unwrap_or(&name).to_owned()
        } else {
            name.clone()
        };
        portable_path(&trimmed)?;
        validate_entry(&trimmed, directory)?;
        if !names.insert(trimmed.to_ascii_lowercase()) {
            return Err("SHINKI_EMU_CORE_PACKAGE_DUPLICATE".into());
        }
        if directory {
            continue;
        }
        total = total.saturating_add(entry.size());
        if total > MAX_EXTRACTED_BYTES {
            return Err("SHINKI_EMU_CORE_PACKAGE_BOUNDS".into());
        }
        if trimmed == CORE_MANIFEST {
            manifest_index = Some(index);
        } else {
            entries.insert(trimmed, index);
        }
    }
    let manifest_index = manifest_index.ok_or("SHINKI_EMU_CORE_PACKAGE_MANIFEST")?;
    let mut manifest_bytes = Vec::new();
    zip.by_index(manifest_index)
        .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT".to_owned())?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut manifest_bytes)
        .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT".to_owned())?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("SHINKI_EMU_CORE_PACKAGE_MANIFEST".into());
    }
    Ok((zip, entries, manifest_bytes))
}

fn check_file_table(files: &[CoreFile], entries: &ZipEntries) -> Result<(), String> {
    let listed: BTreeSet<&str> = files.iter().map(|file| file.path.as_str()).collect();
    if listed.len() != entries.len() || !entries.keys().all(|path| listed.contains(path.as_str())) {
        return Err("SHINKI_EMU_CORE_PACKAGE_MANIFEST".into());
    }
    Ok(())
}

fn extract_package(
    zip: &mut PackageArchive,
    entries: &ZipEntries,
    files: &[CoreFile],
    directory: &Path,
) -> Result<(), String> {
    let mut buffer = vec![0_u8; 64 * 1024];
    for file in files {
        let destination = directory.join(portable_path(&file.path)?);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
        }
        let mut source = zip
            .by_index(entries[&file.path])
            .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT".to_owned())?;
        let mut output =
            fs::File::create_new(&destination).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
        if file.path == PRODUCT_SOURCE_COMMIT {
            let commit = read_product_commit(&mut source, file)?;
            output
                .write_all(&commit)
                .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
            output
                .sync_all()
                .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
            continue;
        }
        let mut hasher = Sha256::new();
        let mut remaining = source.size();
        loop {
            let read = source
                .read(&mut buffer)
                .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT".to_owned())?;
            if read == 0 {
                break;
            }
            remaining = remaining
                .checked_sub(read as u64)
                .ok_or("SHINKI_EMU_CORE_PACKAGE_BOUNDS")?;
            hasher.update(&buffer[..read]);
            output
                .write_all(&buffer[..read])
                .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
        }
        if remaining != 0 {
            return Err("SHINKI_EMU_CORE_PACKAGE_FORMAT".into());
        }
        output
            .sync_all()
            .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
        if hex_digest(hasher.finalize().as_slice()) != file.sha256 {
            return Err(format!(
                "SHINKI_EMU_CORE_PACKAGE_HASH_MISMATCH: {}",
                file.path
            ));
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    Install,
    Remove,
}

fn is_stem(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
}

/// Pending installs (`pending/<stem>/`) and removals (`pending/<stem>.remove`).
pub fn pending_entries(cores: &Path) -> Result<BTreeMap<String, PendingKind>, String> {
    let entries = match fs::read_dir(cores.join(PENDING)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(format!("SHINKI_EMU_CORE_PENDING_APPLY: {}", error.kind())),
    };
    let mut pending = BTreeMap::new();
    for entry in entries {
        let entry =
            entry.map_err(|error| format!("SHINKI_EMU_CORE_PENDING_APPLY: {}", error.kind()))?;
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if let Some(stem) = name
            .strip_suffix(REMOVE_SUFFIX)
            .filter(|stem| is_stem(stem))
        {
            if !directory {
                pending.insert(stem.to_owned(), PendingKind::Remove);
            }
        } else if directory && is_stem(&name) && !name.ends_with(OLD_SUFFIX) {
            pending.entry(name).or_insert(PendingKind::Install);
        }
    }
    Ok(pending)
}

pub fn mark_removal(cores: &Path, stem: &str) -> Result<(), String> {
    let _lock = lock_install();
    let pending = v2::checked_pending(cores, stem)?;
    fs::create_dir_all(&pending).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
    let marker = pending.join(format!("{stem}{REMOVE_SUFFIX}"));
    let created = match fs::File::create_new(&marker) {
        Ok(_) => true,
        Err(error)
            if error.kind() == io::ErrorKind::AlreadyExists && v2::removal_exists(&marker)? =>
        {
            false
        }
        Err(error) => return Err(io_error("SHINKI_EMU_CORE_INSTALL_COPY")(error)),
    };
    if let Err(error) = remove_path(&pending.join(stem)) {
        if created {
            fs::remove_file(marker).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
        }
        return Err(io_error("SHINKI_EMU_CORE_INSTALL_COPY")(error));
    }
    Ok(())
}

pub fn cancel_pending_install(cores: &Path, stem: &str) -> Result<(), String> {
    let _lock = lock_install();
    let pending = v2::checked_pending(cores, stem)?;
    remove_path(&pending.join(stem)).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))
}

#[cfg(test)]
pub mod tests {
    /// Minimal host dynamic-library header, sufficient for staging but never dlopened.
    pub fn host_test_library() -> Vec<u8> {
        let arm = cfg!(target_arch = "aarch64");
        match std::env::consts::DLL_EXTENSION {
            "dll" => {
                let mut bytes = vec![0; 512];
                let machine: u16 = if arm { 0xaa64 } else { 0x8664 };
                bytes[..2].copy_from_slice(b"MZ");
                bytes[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
                bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
                bytes[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
                bytes[0x94..0x96].copy_from_slice(&0xf0u16.to_le_bytes());
                bytes[0x96..0x98].copy_from_slice(&0x2000u16.to_le_bytes());
                bytes[0x98..0x9a].copy_from_slice(&0x20bu16.to_le_bytes());
                bytes
            }
            "so" => {
                let mut bytes = vec![0; 64];
                let machine: u16 = if arm { 183 } else { 62 };
                bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
                bytes[16..18].copy_from_slice(&3u16.to_le_bytes());
                bytes[18..20].copy_from_slice(&machine.to_le_bytes());
                bytes[20..24].copy_from_slice(&1u32.to_le_bytes());
                bytes[52..54].copy_from_slice(&64u16.to_le_bytes());
                bytes
            }
            "dylib" => {
                let mut bytes = vec![0; 32];
                let machine: u32 = if arm { 0x0100_000c } else { 0x0100_0007 };
                bytes[..4].copy_from_slice(&0xfeed_facfu32.to_le_bytes());
                bytes[4..8].copy_from_slice(&machine.to_le_bytes());
                bytes[12..16].copy_from_slice(&6u32.to_le_bytes());
                bytes
            }
            extension => panic!("unexpected library extension: {extension}"),
        }
    }
}
