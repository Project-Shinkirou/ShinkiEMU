//! Emscripten filesystem adapter for the same Luau VM, codecs and release
//! validation used on desktop. Inputs are mounted read-only by the Worker.
//! The only writable recipe root is a fresh, isolated MEMFS directory.
use crate::{
    PatchError, PatchErrorKind, PatchMode, PatchProgress, PatchRequest,
    paths::{DirectoryEntry, output_relative, relative},
};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};
fn invalid(message: &str) -> PatchError {
    PatchError::new(PatchErrorKind::InvalidRequest, message.to_owned())
}

// The worker owns one transaction. Reserve copied paths in MEMFS but keep
// the input File as the backing store until a recipe edits the copy. The
// receipt verifier reads the exact same bytes through open_read.
thread_local! {
    static COPIES:std::cell::RefCell<std::collections::BTreeMap<PathBuf,PathBuf>>=const{std::cell::RefCell::new(std::collections::BTreeMap::new())};
}
fn backing(path: PathBuf) -> PathBuf {
    COPIES
        .with_borrow(|files| files.get(&path).cloned())
        .unwrap_or(path)
}
pub(crate) struct AuthorizedRoot(PathBuf);
impl AuthorizedRoot {
    pub fn open(path: &Path) -> Result<Self, PatchError> {
        Ok(Self(path.to_owned()))
    }
    pub fn from_input_dir(path: PathBuf) -> Self {
        Self(path)
    }
    pub fn from_dir(path: PathBuf) -> Self {
        Self(path)
    }
    fn output(&self, value: &str) -> Result<PathBuf, PatchError> {
        if self.0 != Path::new("/out") {
            return Err(invalid("read-only input"));
        }
        Ok(self.0.join(output_relative(value)?))
    }
    pub fn copy_input(
        &self,
        root: &Self,
        source: &str,
        path: &str,
        input: &mut crate::storage::TaskFile,
        _cancelled: Arc<AtomicBool>,
    ) -> Result<String, PatchError> {
        let resolved = root.0.join(relative(source, false)?);
        let dest = self.output(path)?;
        let digest = input.sha256()?;
        drop(self.create(path)?);
        COPIES.with_borrow_mut(|files| files.insert(dest, resolved));
        Ok(digest)
    }
    pub fn open_read(&self, path: &str) -> Result<File, PatchError> {
        Ok(File::open(backing(self.0.join(relative(path, false)?)))?)
    }
    pub fn exists(&self, path: &str) -> Result<bool, PatchError> {
        Ok(self.0.join(relative(path, false)?).try_exists()?)
    }
    pub fn list(&self, path: &str) -> Result<Vec<DirectoryEntry>, PatchError> {
        let mut rows = vec![];
        for item in fs::read_dir(self.0.join(relative(path, true)?))? {
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| invalid("invalid name"))?;
            if name.eq_ignore_ascii_case(crate::GAME_STATE_DIR) {
                continue;
            }
            let meta = fs::metadata(backing(item.path()))?;
            let (kind, size) = if meta.is_file() {
                ("file", meta.len())
            } else if meta.is_dir() {
                ("directory", 0)
            } else {
                return Err(invalid("not a file or directory"));
            };
            rows.push(DirectoryEntry {
                name,
                kind: kind.into(),
                size,
            });
        }
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(rows)
    }
    pub fn create(&self, path: &str) -> Result<File, PatchError> {
        Ok(OpenOptions::new()
            .read(true)
            .write(true)
            .create_new(true)
            .open(self.output(path)?)?)
    }
    pub fn edit(&self, path: &str) -> Result<File, PatchError> {
        let dest = self.output(path)?;
        if let Some(input) = COPIES.with_borrow(|files| files.get(&dest).cloned()) {
            let cancelled = Arc::new(AtomicBool::new(false));
            let mut from =
                crate::storage::TaskFile::new(File::open(input)?, false, cancelled.clone())?;
            let mut to = crate::storage::TaskFile::new(File::create(&dest)?, true, cancelled)?;
            crate::storage::copy(&mut from, &mut to)?;
            to.close()?;
            COPIES.with_borrow_mut(|files| files.remove(&dest));
        }
        Ok(OpenOptions::new()
            .read(true)
            .write(true)
            .open(self.output(path)?)?)
    }
    pub fn mkdir(&self, path: &str) -> Result<(), PatchError> {
        Ok(fs::create_dir_all(self.output(path)?)?)
    }
    pub fn remove(&self, path: &str) -> Result<(), PatchError> {
        let dest = self.output(path)?;
        fs::remove_file(&dest)?;
        COPIES.with_borrow_mut(|files| files.remove(&dest));
        Ok(())
    }
    pub fn rename(&self, from: &str, to: &str) -> Result<(), PatchError> {
        let dest = self.output(to)?;
        if dest.try_exists()? {
            return Err(invalid("output already exists"));
        }
        let src = self.output(from)?;
        if !src.is_file() {
            return Err(invalid("expected a file"));
        }
        fs::rename(&src, &dest)?;
        COPIES.with_borrow_mut(|files| {
            if let Some(input) = files.remove(&src) {
                files.insert(dest, input);
            }
        });
        Ok(())
    }
}
pub(crate) mod transaction {
    use super::*;
    pub struct Transaction;
    impl Transaction {
        pub fn open_source(&self) -> Result<PathBuf, PatchError> {
            Ok("/game".into())
        }
        pub fn open_patch(&self) -> Result<PathBuf, PatchError> {
            Ok("/patch".into())
        }
        pub fn open_staging(&self) -> Result<PathBuf, PatchError> {
            Ok("/out".into())
        }
        pub fn source_dir(&self) -> Result<PathBuf, PatchError> {
            self.open_source()
        }
    }
}
pub(crate) mod download {
    use super::*;
    pub struct DownloadedFile {
        pub file: File,
        pub sha256: String,
    }
    pub fn download(
        _game: &Path,
        url: &str,
        sha: &str,
        size: u64,
        cancelled: &AtomicBool,
        progress: &(impl Fn(PatchProgress) + Send + Sync),
    ) -> Result<DownloadedFile, PatchError> {
        use sha2::{Digest, Sha256};
        use std::io::{Read, Seek};
        crate::download_policy::validate_request(url, sha, size)?;
        let mut file = File::open(format!("/downloads/{}", sha.to_ascii_lowercase()))?;
        let mut hash = Sha256::new();
        let mut buffer = vec![0; 65536];
        if file.metadata()?.len() != size {
            return Err(invalid("download length"));
        }
        loop {
            crate::error::check_cancelled(cancelled)?;
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
        }
        let sha256 = hex::encode(hash.finalize());
        if !sha.eq_ignore_ascii_case(&sha256) {
            return Err(invalid("download hash"));
        }
        file.rewind()?;
        progress(PatchProgress::download(
            format!("{sha256}.bin"),
            sha256.clone(),
            crate::PatchVerification::Ok,
            size,
            Some(size),
        ));
        Ok(DownloadedFile { file, sha256 })
    }
}
#[derive(serde::Deserialize)]
struct Plan {
    entry: String,
    releases: Vec<shinki_emu_metadata::PatchRelease>,
    downloads: Vec<shinki_emu_metadata::PatchDownload>,
}

// These two calls run on the same Worker without yielding. Only bytes are
// copied across the patch VM and the producer's independent WASM heaps.
// Keep Cargo's dependency on the accompanying Emscripten import library.
const _: &str = include_str!("browser_imports.js");
unsafe extern "C" {
    fn shinki_transform(
        op: *const u8,
        op_len: usize,
        input: *const u8,
        len: usize,
        params: *const u8,
        params_len: usize,
    ) -> i32;
    fn shinki_result(out: *mut u8, len: usize) -> i32;
}
fn transform(
    operation: &str,
    input: &[u8],
    args: std::borrow::Cow<'static, [u8]>,
    cancelled: &AtomicBool,
) -> Result<Vec<u8>, PatchError> {
    crate::error::check_cancelled(cancelled)?;
    // SAFETY: all three borrows cover the duration of the synchronous copy.
    let count = unsafe {
        shinki_transform(
            operation.as_ptr(),
            operation.len(),
            input.as_ptr(),
            input.len(),
            args.as_ptr(),
            args.len(),
        )
    };
    if count == -1 {
        return Err(crate::transform::missing_core());
    }
    if count < 0 {
        return Err(PatchError::new(
            PatchErrorKind::TransformFailed,
            "core rejected patch operation",
        ));
    }
    let size = count as usize;
    crate::buffer::bounded(size)?;
    let mut result = vec![0; size];
    // SAFETY: the import checks the byte count before writing this buffer.
    if unsafe { shinki_result(result.as_mut_ptr(), size) } != 0 {
        return Err(invalid("patch output size changed"));
    }
    Ok(result)
}

pub fn run() -> Result<Value, PatchError> {
    let plan: Plan =
        serde_json::from_slice(&fs::read("/plan.json")?).map_err(|_| invalid("invalid request"))?;
    let request = PatchRequest {
        script: Path::new("/scripts").join(relative(&plan.entry, false)?),
        source: "/game".into(),
        patch: "/patch".into(),
        mode: PatchMode::NewDirectory {
            output: "/out".into(),
        },
    };
    let tx = transaction::Transaction;
    let cancel = Arc::new(AtomicBool::new(false));
    let notify = |p: PatchProgress| println!("{}", json!(p));
    let source = AuthorizedRoot::from_input_dir(tx.open_source()?);
    if !plan.releases.is_empty() {
        crate::release::validate(&plan.releases)?;
        crate::release::identify(&source, &plan.releases, &cancel, &notify)?;
    }
    let result = crate::vm::execute(
        &request,
        &tx,
        cancel.clone(),
        &notify,
        Some(&plan.downloads),
        None,
        Some(&mut transform),
    )?;
    // Web packages currently declare no native profile capabilities.
    // Refuse unsupported receipts before the host can publish any output.
    if !result.profile.supported_by(&result.profile.plugin_id, 0) {
        return Err(invalid("SHINKI_EMU_PATCH_CAPABILITIES_REQUIRED"));
    }
    let root = AuthorizedRoot::from_dir(tx.open_staging()?);
    crate::receipt::write(&root, &source, &result, cancel, &notify)?;
    Ok(json!({"profile":result.profile,"id":result.id,"copies":COPIES.take()}))
}
