use crate::{Platform, signed_bundle};
use anyhow::{Context, Result, ensure};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::TempDir;
use walkdir::WalkDir;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub fn safe_path(path: &str) -> Result<()> {
    ensure!(
        path.split('/').all(|part| {
            let stem = part
                .split('.')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase();
            !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !part
                    .chars()
                    .any(|c| c.is_control() || "<>:\"\\|?*".contains(c))
                && !matches!(
                    stem.as_str(),
                    "CON" | "AUX" | "PRN" | "NUL" | "CONIN$" | "CONOUT$"
                )
                && !["COM", "LPT"].iter().any(|prefix| {
                    stem.strip_prefix(prefix).is_some_and(|suffix| {
                        matches!(
                            suffix,
                            "0" | "1"
                                | "2"
                                | "3"
                                | "4"
                                | "5"
                                | "6"
                                | "7"
                                | "8"
                                | "9"
                                | "¹"
                                | "²"
                                | "³"
                        )
                    })
                })
        }),
        "unsafe path: {path:?}"
    );
    Ok(())
}

#[derive(Default)]
pub struct Paths(BTreeMap<String, (String, bool)>);

impl Paths {
    pub fn insert(&mut self, path: &str, dir: bool) -> Result<()> {
        safe_path(path)?;
        for (part, directory) in path
            .match_indices('/')
            .map(|(index, _)| (&path[..index], true))
            .chain(std::iter::once((path, dir)))
        {
            let folded = part.to_lowercase();
            if let Some((original, existing_dir)) = self.0.get(&folded) {
                ensure!(
                    directory && *existing_dir && original == part,
                    "colliding path: {part}"
                );
            } else {
                self.0.insert(folded, (part.into(), directory));
            }
        }
        Ok(())
    }
}

fn real_dir(path: &Path) -> Result<()> {
    ensure!(
        fs::symlink_metadata(path)?.is_dir(),
        "expected a plain directory: {}",
        path.display()
    );
    Ok(())
}

pub fn plain_file(root: &Path, relative: &str) -> Result<PathBuf> {
    real_dir(root)?;
    safe_path(relative)?;
    let mut path = root.to_owned();
    let mut parts = relative.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        if parts.peek().is_some() {
            real_dir(&path)?;
        }
    }
    ensure!(
        fs::symlink_metadata(&path)?.is_file(),
        "expected a plain file: {}",
        path.display()
    );
    Ok(path)
}

pub fn read_small(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(signed_bundle::MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= signed_bundle::MAX_BYTES,
        "oversized metadata: {}",
        path.display()
    );
    Ok(bytes)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    serde_json::from_slice(&read_small(path)?)
        .with_context(|| format!("reading {}", path.display()))
}

pub fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    let mut input = File::open(path)?;
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = input.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hex::encode(hash.finalize()))
}

pub fn copy_checked(input: &Path, output: &Path, sha: &str, shared: bool) -> Result<()> {
    fs::create_dir_all(output.parent().context("missing output directory")?)?;
    if shared && output.exists() {
        ensure!(
            digest(input)? == sha,
            "wrong file digest: {}",
            input.display()
        );
        ensure!(
            output.is_file() && digest(output)? == sha,
            "conflicting native library: {}",
            output.display()
        );
    } else {
        let mut destination = File::create_new(output)?;
        io::copy(&mut File::open(input)?, &mut destination)?;
        ensure!(
            digest(output)? == sha,
            "wrong file digest: {}",
            input.display()
        );
    }
    Ok(())
}

pub fn unpack(path: &Path, core: bool) -> Result<TempDir> {
    let mut zip = ZipArchive::new(File::open(path)?)
        .with_context(|| format!("opening {}", path.display()))?;
    ensure!(!zip.has_duplicate_names(), "duplicate ZIP entries");
    if core {
        ensure!(zip.len() <= 8192, "too many core ZIP members");
        ensure!(
            zip.decompressed_size().is_some_and(|size| size <= u128::from(shinki_emu_metadata::MAX_CORE_PACKAGE_BYTES)),
            "oversized core package"
        );
    }
    let dest = tempfile::tempdir()?;
    let mut paths = Paths::default();
    let mut names = BTreeSet::new();
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let raw = std::str::from_utf8(entry.name_raw())?;
        let name = raw.strip_suffix('/').unwrap_or(raw);
        let dir = entry.is_dir();
        let mode = entry.unix_mode().unwrap_or(0);
        let kind = mode & 0o170000;
        ensure!(
            !entry.is_symlink()
                && [0, if dir { 0o040000 } else { 0o100000 }].contains(&kind)
                && entry.enclosed_name().is_some()
                && names.insert(name.to_owned()),
            "unsafe ZIP member: {name}"
        );
        paths.insert(name, dir)?;
        let out = dest.path().join(name);
        if dir {
            fs::create_dir_all(out)?;
        } else {
            fs::create_dir_all(out.parent().context("missing extraction directory")?)?;
            let size = entry.size();
            let copied = io::copy(
                &mut (&mut entry).take(size.saturating_add(1)),
                &mut File::create_new(&out)?,
            )?;
            ensure!(
                copied == entry.size(),
                "incorrect ZIP member size: {}",
                out.display()
            );
            set_mode(&out, mode & 0o777)?;
        }
    }
    Ok(dest)
}

pub fn files(root: &Path) -> Result<Vec<String>> {
    let mut paths = Paths::default();
    let mut names = Vec::new();
    for entry in WalkDir::new(root).min_depth(1) {
        let entry = entry?;
        let path = entry
            .path()
            .strip_prefix(root)?
            .components()
            .map(|part| part.as_os_str().to_str().context("non-UTF-8 bundle path"))
            .collect::<Result<Vec<_>>>()?
            .join("/");
        let kind = entry.file_type();
        ensure!(
            kind.is_dir() || kind.is_file(),
            "unexpected bundle member: {path}"
        );
        paths.insert(&path, kind.is_dir())?;
        if kind.is_file() {
            names.push(path);
        }
    }
    names.sort_unstable();
    Ok(names)
}

pub fn signature_path(path: &str) -> bool {
    path.split('/').any(|part| {
        part.eq_ignore_ascii_case("_CodeSignature")
            || part.eq_ignore_ascii_case("embedded.mobileprovision")
    })
}

pub fn clean_signatures(root: &Path, platform: Platform) -> Result<()> {
    // Rebuilding the HAP ZIP also discards its out-of-band signing block.
    for name in files(root)? {
        if (platform == Platform::Ios && signature_path(&name))
            || (platform == Platform::Ohos
                && name.to_ascii_uppercase().starts_with("META-INF/")
                && [".SF", ".RSA", ".DSA", ".EC"]
                    .iter()
                    .any(|suffix| name.to_ascii_uppercase().ends_with(suffix)))
        {
            fs::remove_file(root.join(&name))?;
        }
    }
    for entry in WalkDir::new(root).contents_first(true).min_depth(1) {
        let entry = entry?;
        if entry.file_type().is_dir() && entry.file_name().eq_ignore_ascii_case("_CodeSignature") {
            fs::remove_dir(entry.path())?;
        }
    }
    Ok(())
}

pub fn pack(root: &Path, platform: Platform, output: &mut File) -> Result<()> {
    let mut zip = ZipWriter::new(output);
    for name in files(root)? {
        let path = root.join(&name);
        let mut input = File::open(&path)?;
        let options = SimpleFileOptions::default()
            .unix_permissions(mode(&path, &name)?)
            .large_file(input.metadata()?.len() >= u32::MAX as u64);
        let options = if platform == Platform::Ohos {
            let options = options.compression_method(CompressionMethod::Stored);
            if name.starts_with("libs/") {
                options.with_alignment(4096)
            } else {
                options
            }
        } else {
            options.compression_method(CompressionMethod::Deflated)
        };
        zip.start_file(name, options)?;
        io::copy(&mut input, &mut zip)?;
    }
    zip.finish()?.flush()?;
    Ok(())
}

pub fn set_executable(path: &Path) -> Result<()> {
    set_mode(path, 0o755)
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(
        path,
        fs::Permissions::from_mode(if mode == 0 { 0o644 } else { mode }),
    )?;
    Ok(())
}

#[cfg(not(unix))]
fn set_mode(_: &Path, _: u32) -> Result<()> {
    Ok(())
}

#[cfg(unix)]
fn mode(path: &Path, _: &str) -> Result<u32> {
    use std::os::unix::fs::PermissionsExt;
    Ok(fs::metadata(path)?.permissions().mode() & 0o777)
}

#[cfg(not(unix))]
fn mode(_: &Path, name: &str) -> Result<u32> {
    let executable = name == format!("{}/shinki-emu-manager", crate::APP)
        || name
            .rsplit_once(".framework/")
            .is_some_and(|(framework, leaf)| framework.rsplit('/').next() == Some(leaf));
    Ok(if executable { 0o755 } else { 0o644 })
}
