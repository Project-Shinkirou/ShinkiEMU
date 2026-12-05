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
#[cfg(test)]
use shinki_emu_manager_core::is_family_library_path;
use shinki_emu_manager_core::{INDEPENDENT_FAMILY_ABI_FINGERPRINT, library_stem};

#[path = "core_package_target.rs"]
mod target;

#[path = "core_package_v2.rs"]
mod v2;
pub(crate) use v2::*;

pub(crate) const PENDING: &str = ".pending";
pub(crate) const CORE_MANIFEST: &str = "core.json";
#[cfg(test)]
pub(crate) const CORE_PACKAGE_SCHEMA: &str = "shinki.emu.core_package.v1";
const PRODUCT_SOURCE_COMMIT: &str = "source-commit.txt";
const PRODUCT_COMMIT_BYTES: usize = 40;
const INVALID_PRODUCT_COMMIT: &str =
    "SHINKI_EMU_CORE_PACKAGE_MANIFEST: invalid product source commit";
#[cfg(test)]
const REQUIRE_PRODUCT_COMMIT: bool = cfg!(target_os = "android");
const REMOVE_SUFFIX: &str = ".remove";
const OLD_SUFFIX: &str = ".old";
const PARTIAL_PREFIX: &str = ".partial-";
const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
const MAX_PACKAGE_ENTRIES: usize = 8192;
const MAX_EXTRACTED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_PACKAGE_PATH_BYTES: usize = 512;

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CoreManifest {
    pub(crate) schema: String,
    pub(crate) plugin_id: String,
    pub(crate) library: String,
    pub(crate) version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) identity: Option<shinki_emu_metadata::CoreIdentity>,
    #[serde(
        default,
        skip_serializing_if = "shinki_emu_metadata::CoreRecognition::is_empty"
    )]
    pub(crate) recognition: shinki_emu_metadata::CoreRecognition,
    pub(crate) abi: String,
    pub(crate) files: Vec<CoreFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CoreFile {
    pub(crate) path: String,
    pub(crate) sha256: String,
}

#[cfg(test)]
#[derive(Debug)]
pub(crate) struct CorePackage {
    pub(crate) manifest: CoreManifest,
    pub(crate) source_commit: Option<String>,
}

#[cfg(test)]
impl CoreManifest {
    fn validate(&self, expected_plugin_id: Option<&str>) -> Result<String, String> {
        self.validate_with_library(expected_plugin_id, None)
    }

    fn validate_with_library(
        &self,
        expected_plugin_id: Option<&str>,
        framework_executable: Option<&str>,
    ) -> Result<String, String> {
        let is_library = |name: &str| {
            if let Some(executable) = framework_executable {
                name == executable
            } else {
                target::is_packaged_library(name)
            }
        };
        let invalid = || "SHINKI_EMU_CORE_PACKAGE_MANIFEST".to_owned();
        if self.schema != CORE_PACKAGE_SCHEMA
            || self.plugin_id.is_empty()
            || self.plugin_id.len() > 128
            || shinki_emu_metadata::validate_core_version(&self.version, self.identity.as_ref())
                .is_err()
            || self.library.contains(['/', '\\'])
            || !is_library(&self.library)
        {
            return Err(invalid());
        }
        if expected_plugin_id.is_some_and(|expected| expected != self.plugin_id) {
            return Err("SHINKI_EMU_CORE_PACKAGE_PLUGIN_MISMATCH".into());
        }
        if self.abi != INDEPENDENT_FAMILY_ABI_FINGERPRINT {
            return Err("SHINKI_EMU_CORE_PACKAGE_ABI".into());
        }
        let mut paths = BTreeSet::new();
        for file in &self.files {
            portable_path(&file.path)?;
            if file.path != PRODUCT_SOURCE_COMMIT
                && file
                    .path
                    .split('/')
                    .next()
                    .is_some_and(|name| name.eq_ignore_ascii_case(PRODUCT_SOURCE_COMMIT))
            {
                return Err(INVALID_PRODUCT_COMMIT.into());
            }
            if !paths.insert(file.path.to_ascii_lowercase())
                || file.sha256.len() != 64
                || !file
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            {
                return Err(invalid());
            }
        }
        let libraries = self
            .files
            .iter()
            .filter(|file| !file.path.contains('/') && is_library(&file.path))
            .count();
        if libraries != 1 || !paths.contains(&self.library.to_ascii_lowercase()) {
            return Err(invalid());
        }
        Ok(library_stem(Path::new(&self.library)))
    }

    fn product_commit_record(&self, required: bool) -> Result<Option<&CoreFile>, &'static str> {
        let first_party = matches!(
            self.plugin_id.as_str(),
            "shinki.emu.adv32" | "shinki.emu.cmvs" | "shinki.emu.lucifen" | "shinki.emu.musica"
        );
        match self
            .files
            .iter()
            .find(|file| file.path == PRODUCT_SOURCE_COMMIT)
        {
            Some(file)
                if first_party && self.identity.is_none() && self.version != "0.0.0-local" =>
            {
                Ok(Some(file))
            }
            Some(_) => Err(INVALID_PRODUCT_COMMIT),
            None if required && first_party => {
                Err("SHINKI_EMU_CORE_PACKAGE_RELEASE_UNSUPPORTED: missing product source commit")
            }
            None => Ok(None),
        }
    }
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

#[cfg(test)]
fn read_product_metadata(
    directory: &Path,
    manifest: CoreManifest,
    required: bool,
) -> Result<CorePackage, &'static str> {
    let record = manifest.product_commit_record(required)?;
    let path = directory.join(PRODUCT_SOURCE_COMMIT);
    let source_commit = match (record, fs::symlink_metadata(&path)) {
        (None, Err(error)) if error.kind() == io::ErrorKind::NotFound => None,
        (Some(record), Ok(metadata))
            if metadata.is_file() && metadata.len() == PRODUCT_COMMIT_BYTES as u64 =>
        {
            let reader = fs::File::open(&path).map_err(|_| INVALID_PRODUCT_COMMIT)?;
            let commit = read_product_commit(reader, record)?;
            Some(
                std::str::from_utf8(&commit)
                    .expect("validated ASCII commit")
                    .to_owned(),
            )
        }
        _ => return Err(INVALID_PRODUCT_COMMIT),
    };
    Ok(CorePackage {
        manifest,
        source_commit,
    })
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex_digest(Sha256::digest(bytes).as_slice())
}

fn hex_digest(digest: &[u8]) -> String {
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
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

#[cfg(test)]
/// Copy a staged directory into `pending/<stem>/` atomically: the content is
/// prepared under a partial name and renamed into place; a stale removal
/// marker for the same stem is dropped.
fn publish_pending(pending: &Path, stem: &str, partial: &Path) -> Result<(), String> {
    let target = pending.join(stem);
    remove_path(&target).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
    fs::rename(partial, &target).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
    remove_path(&pending.join(format!("{stem}{REMOVE_SUFFIX}")))
        .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))
}

fn partial_dir(pending: &Path) -> Result<tempfile::TempDir, String> {
    fs::create_dir_all(pending).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
    tempfile::Builder::new()
        .prefix(PARTIAL_PREFIX)
        .tempdir_in(pending)
        .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))
}

#[cfg(test)]
/// Stage an explicitly selected local ZIP without consulting the public catalog.
/// Check its staged library and runtime policy before publishing it.
pub(crate) fn stage_local_package(
    archive: &Path,
    pending: &Path,
    validate: impl FnOnce(&Path, &str, &CoreManifest) -> Result<(), String>,
) -> Result<String, String> {
    let input = fs::File::open(archive).map_err(io_error("SHINKI_EMU_CORE_PACKAGE_READ"))?;
    let (stem, _) = stage_open_package(input, None, pending, REQUIRE_PRODUCT_COMMIT, validate)?;
    Ok(stem)
}

#[cfg(test)]
type ExpectedRelease<'a> = (
    &'a str,
    &'a str,
    Option<&'a shinki_emu_metadata::CoreIdentity>,
);
#[cfg(test)]
/// Validate a core package zip and stage it as `pending/<stem>/`.
///
/// Rejects absolute paths, `..`, symlinks and duplicate entries, a manifest
/// whose plugin/version/provenance differs from `expected`, and any file whose
/// SHA-256 is not the manifest value. Returns the staged stem.
pub(crate) fn stage_package(
    archive: &Path,
    expected: Option<ExpectedRelease<'_>>,
    pending: &Path,
) -> Result<(String, CoreManifest), String> {
    let file = fs::File::open(archive).map_err(io_error("SHINKI_EMU_CORE_PACKAGE_READ"))?;
    stage_open_package(
        file,
        expected,
        pending,
        REQUIRE_PRODUCT_COMMIT,
        |_, _, _| Ok(()),
    )
}

#[cfg(test)]
fn stage_open_package(
    file: fs::File,
    expected: Option<ExpectedRelease<'_>>,
    pending: &Path,
    require_product_commit: bool,
    validate: impl FnOnce(&Path, &str, &CoreManifest) -> Result<(), String>,
) -> Result<(String, CoreManifest), String> {
    let (mut zip, entries, manifest_bytes) = package_archive(file, |_, _| Ok(()))?;
    let manifest: CoreManifest = serde_json::from_slice(&manifest_bytes)
        .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_MANIFEST".to_owned())?;
    let expected_plugin = expected.map(|(plugin, _, _)| plugin);
    let stem = manifest.validate(expected_plugin)?;
    if expected.is_some_and(|(_, version, identity)| {
        manifest.version != version || manifest.identity.as_ref() != identity
    }) {
        return Err("SHINKI_EMU_CORE_PACKAGE_MANIFEST".into());
    }
    check_file_table(&manifest.files, &entries)?;
    let library = entries
        .get(&manifest.library)
        .ok_or("SHINKI_EMU_CORE_PACKAGE_MANIFEST")?;
    target::check(
        &manifest.library,
        zip.by_index(*library)
            .map_err(|_| "SHINKI_EMU_CORE_PACKAGE_FORMAT")?,
    )?;
    manifest.product_commit_record(require_product_commit)?;
    let partial = partial_dir(pending)?;
    extract_package(&mut zip, &entries, &manifest.files, partial.path())?;
    validate(partial.path(), &stem, &manifest)?;
    fs::write(partial.path().join(CORE_MANIFEST), &manifest_bytes)
        .map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))?;
    publish_pending(pending, &stem, &partial.keep())?;
    Ok((stem, manifest))
}

type PackageArchive = zip::ZipArchive<io::BufReader<fs::File>>;
type ZipEntries = BTreeMap<String, usize>;

fn package_archive(
    file: fs::File,
    mut validate_entry: impl FnMut(&str, bool) -> Result<(), String>,
) -> Result<(PackageArchive, ZipEntries, Vec<u8>), String> {
    let bytes = file
        .metadata()
        .map_err(io_error("SHINKI_EMU_CORE_PACKAGE_READ"))?
        .len();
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

#[cfg(test)]
/// Read package identity and verify the small, optional product provenance payload.
pub(crate) fn read_package(directory: &Path) -> Result<CorePackage, &'static str> {
    let invalid = "SHINKI_EMU_CORE_PACKAGE_MANIFEST";
    let manifest = read_manifest(directory).ok_or(invalid)?;
    read_product_metadata(directory, manifest, REQUIRE_PRODUCT_COMMIT)
}

#[cfg(test)]
/// Read only the manifest, for comparing the installed identity during replacement.
pub(crate) fn read_manifest(directory: &Path) -> Option<CoreManifest> {
    let manifest = read_package_manifest(directory)?;
    if !is_family_library_path(Path::new(&manifest.library)) {
        return None;
    }
    manifest.validate(None).ok()?;
    Some(manifest)
}

/// Read the signed app resource for an already selected Framework executable.
#[cfg(test)]
pub(crate) fn read_bundled_package(directory: &Path, executable_name: &str) -> Option<CorePackage> {
    let manifest = read_package_manifest(directory)?;
    manifest
        .validate_with_library(Some(executable_name), Some(executable_name))
        .ok()?;
    if !manifest
        .files
        .iter()
        .any(|file| file.path == executable_name)
    {
        return None;
    }
    read_product_metadata(directory, manifest, true).ok()
}

/// Check the exact delivered image before simulator dlopen.
#[cfg(test)]
pub(crate) fn verify_bundled_executable(
    manifest: &CoreManifest,
    path: &Path,
) -> Result<(), String> {
    const INVALID: &str = "SHINKI_EMU_IOS_FRAMEWORK_EXECUTABLE";
    let expected = manifest
        .files
        .iter()
        .find(|file| file.path == manifest.library)
        .ok_or(INVALID)?;
    if path.file_name().and_then(|leaf| leaf.to_str()) != Some(&manifest.library)
        || !fs::symlink_metadata(path)
            .map_err(io_error(INVALID))?
            .is_file()
    {
        return Err(INVALID.into());
    }
    let mut file = fs::File::open(path).map_err(io_error(INVALID))?;
    let mut digest = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(io_error(INVALID))?;
        if read == 0 {
            break;
        }
        digest.update(&buffer[..read]);
    }
    if hex_digest(&digest.finalize()) != expected.sha256 {
        return Err(format!(
            "SHINKI_EMU_CORE_PACKAGE_HASH_MISMATCH: {}",
            manifest.library
        ));
    }
    Ok(())
}

#[cfg(test)]
fn read_package_manifest(directory: &Path) -> Option<CoreManifest> {
    let path = directory.join(CORE_MANIFEST);
    let metadata = fs::symlink_metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_MANIFEST_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PendingKind {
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
pub(crate) fn pending_entries(cores: &Path) -> Result<BTreeMap<String, PendingKind>, String> {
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

pub(crate) fn mark_removal(cores: &Path, stem: &str) -> Result<(), String> {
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

pub(crate) fn cancel_pending_install(cores: &Path, stem: &str) -> Result<(), String> {
    let _lock = lock_install();
    let pending = v2::checked_pending(cores, stem)?;
    remove_path(&pending.join(stem)).map_err(io_error("SHINKI_EMU_CORE_INSTALL_COPY"))
}

#[cfg(test)]
fn failure(stem: &str, error: &io::Error) -> (String, String) {
    tracing::error!(
        event = "shinki.emu.manager.core_pending_failed",
        core = %stem,
        error = %error
    );
    (
        stem.to_owned(),
        format!("SHINKI_EMU_CORE_PENDING_APPLY: {}", error.kind()),
    )
}

#[cfg(test)]
pub(crate) fn apply_pending(cores: &Path) -> Vec<(String, String)> {
    apply_pending_checked(cores, |_, directory| read_package(directory).map(|_| ()))
}

#[cfg(test)]
/// Apply staged removals and then installs before the owner loads cores.
/// An install renames the old directory to `.pending/<stem>.old`, moves the
/// new one into place and deletes the old copy. A failed move restores it.
pub(crate) fn apply_pending_checked(
    cores: &Path,
    validate_install: impl Fn(&str, &Path) -> Result<(), &'static str>,
) -> Vec<(String, String)> {
    let mut failures = Vec::new();
    let pending = cores.join(PENDING);
    let entries = match pending_entries(cores) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(%error, path = %pending.display(), "cannot read staged core directory");
            return failures;
        }
    };
    for (stem, kind) in &entries {
        if *kind != PendingKind::Remove {
            continue;
        }
        if let Err(error) = remove_path(&cores.join(stem)) {
            failures.push(failure(stem, &error));
            continue;
        }
        if let Err(error) = fs::remove_file(pending.join(format!("{stem}{REMOVE_SUFFIX}"))) {
            failures.push(failure(stem, &error));
        }
    }
    for (stem, kind) in &entries {
        if *kind != PendingKind::Install {
            continue;
        }
        let staged = pending.join(stem);
        if let Err(error) = validate_install(stem, &staged) {
            failures.push((stem.clone(), error.to_owned()));
            continue;
        }
        let target = cores.join(stem);
        let old = pending.join(format!("{stem}{OLD_SUFFIX}"));
        if let Err(error) = remove_path(&old) {
            failures.push(failure(stem, &error));
            continue;
        }
        let had_old = target.exists();
        if had_old && let Err(error) = fs::rename(&target, &old) {
            failures.push(failure(stem, &error));
            continue;
        }
        if let Err(error) = fs::rename(staged, &target) {
            if had_old && let Err(restore) = fs::rename(&old, &target) {
                failures.push(failure(stem, &restore));
            }
            failures.push(failure(stem, &error));
            continue;
        }
        if let Err(error) = remove_path(&old) {
            failures.push(failure(stem, &error));
        }
    }
    failures
}

#[cfg(test)]
#[path = "core_package_tests.rs"]
pub(crate) mod tests;
