use crate::{
    OutputProfile, PatchError, PatchErrorKind, PatchProgress,
    error::check_cancelled,
    paths::AuthorizedRoot,
    storage::TaskFile,
    vm::{Execution, InputRecord, ScriptRecord},
};
#[cfg(not(target_os = "emscripten"))]
use cap_fs_ext::DirExt;
#[cfg(not(target_os = "emscripten"))]
use serde::Deserialize;
use serde::Serialize;
#[cfg(not(target_os = "emscripten"))]
use std::io::{BufReader, Read};
use std::{
    fs::File,
    io::{self, Write},
    sync::{Arc, atomic::AtomicBool},
};

pub(crate) const RECEIPT_FILE: &str = "shinki-patch-result.json";

#[derive(Serialize)]
struct Recipe<'a> {
    id: &'a str,
    version: u64,
}

#[derive(Serialize)]
struct OutputRecord {
    path: String,
    size: u64,
    sha256: String,
}

#[derive(Serialize)]
struct Receipt<'a> {
    schema: &'static str,
    recipe: Recipe<'a>,
    scripts: &'a [ScriptRecord],
    inputs: &'a [InputRecord],
    outputs: Vec<OutputRecord>,
    profile: &'a OutputProfile,
}

struct CancelledWriter<'a> {
    file: File,
    cancelled: &'a AtomicBool,
}

impl Write for CancelledWriter<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.cancelled.load(std::sync::atomic::Ordering::Acquire) {
            return Err(io::Error::other("conversion cancelled"));
        }
        self.file.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

pub(crate) fn write(
    root: &AuthorizedRoot,
    source: &AuthorizedRoot,
    execution: &Execution,
    cancelled: Arc<AtomicBool>,
    progress: &(impl Fn(PatchProgress) + Send + Sync),
) -> Result<(), PatchError> {
    let mut outputs = Vec::new();
    let mut pending = vec![String::new()];
    while let Some(directory) = pending.pop() {
        check_cancelled(&cancelled)?;
        for entry in root.list(&directory)? {
            let path = if directory.is_empty() {
                entry.name
            } else {
                format!("{directory}/{}", entry.name)
            };
            match entry.kind.as_str() {
                "directory" => pending.push(path),
                "file" => {
                    if path == RECEIPT_FILE {
                        return Err(PatchError::new(
                            PatchErrorKind::OutputExists,
                            "receipt filename is reserved",
                        ));
                    }
                    let mut file = TaskFile::new(root.open_read(&path)?, false, cancelled.clone())?;
                    let size = file.size()?;
                    let sha256 = file.sha256()?;
                    if std::path::Path::new(&path)
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
                    {
                        let original = source.open_read(&path).map_err(|_| {
                            PatchError::new(
                                PatchErrorKind::InvalidRequest,
                                "resource patches cannot create replacement executables",
                            )
                        })?;
                        let mut original = TaskFile::new(original, false, cancelled.clone())?;
                        if original.size()? != size || original.sha256()? != sha256 {
                            return Err(PatchError::new(
                                PatchErrorKind::InvalidRequest,
                                format!("resource patches must preserve executable bytes: {path}"),
                            ));
                        }
                    }
                    outputs.push(OutputRecord { path, size, sha256 });
                    progress(PatchProgress {
                        phase: "verifying output".into(),
                        completed: outputs.len() as u64,
                        total: None,
                        ..Default::default()
                    });
                }
                _ => {
                    return Err(PatchError::new(
                        PatchErrorKind::Path,
                        "output contains a link or nonregular entry",
                    ));
                }
            }
        }
    }
    outputs.sort_unstable_by(|left, right| left.path.cmp(&right.path));
    let receipt = Receipt {
        schema: "shinki.emu.file_patch.v1",
        recipe: Recipe {
            id: &execution.id,
            version: execution.version,
        },
        scripts: &execution.scripts,
        inputs: &execution.inputs,
        outputs,
        profile: &execution.profile,
    };
    check_cancelled(&cancelled)?;
    let mut writer = std::io::BufWriter::new(CancelledWriter {
        file: root.create(RECEIPT_FILE)?,
        cancelled: &cancelled,
    });
    let result = serde_json::to_writer_pretty(&mut writer, &receipt);
    check_cancelled(&cancelled)?;
    result.map_err(|cause| {
        PatchError::with_source(PatchErrorKind::Io, "writing output receipt failed", cause)
    })?;
    writer.flush()?;
    writer
        .into_inner()
        .map_err(|cause| cause.into_error())?
        .file
        .sync_all()?;
    check_cancelled(&cancelled)
}

#[cfg(not(target_os = "emscripten"))]
struct CancelledReader<'a> {
    file: File,
    cancelled: &'a AtomicBool,
}

#[cfg(not(target_os = "emscripten"))]
impl Read for CancelledReader<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if self.cancelled.load(std::sync::atomic::Ordering::Acquire) {
            return Err(io::Error::other("receipt read cancelled"));
        }
        let length = bytes.len().min(roukaku_byte_source::AUDIT_CHUNK_BYTES);
        self.file.read(&mut bytes[..length])
    }
}

/// Read import metadata only; unknown receipt data is streamed past without
/// retaining resource manifests or loading any of the referenced scripts.
#[cfg(not(target_os = "emscripten"))]
pub fn read_output_profile(
    output: &std::path::Path,
    cancelled: &AtomicBool,
) -> Result<Option<OutputProfile>, PatchError> {
    check_cancelled(cancelled)?;
    if crate::is_staging_path(output) {
        return Err(PatchError::new(
            PatchErrorKind::InvalidRequest,
            "staging is not a published output",
        ));
    }
    let root = AuthorizedRoot::open(output)?;
    let receipt_root = if root.exists(RECEIPT_FILE)? {
        root
    } else {
        let game = cap_std::fs::Dir::open_ambient_dir(output, cap_std::ambient_authority())?;
        let state = match game.open_dir_nofollow(crate::GAME_STATE_DIR) {
            Ok(state) => state,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
                return Err(PatchError::with_source(
                    PatchErrorKind::Io,
                    "cannot open game state",
                    error,
                ));
            }
            Err(error) => {
                return Err(PatchError::with_source(
                    PatchErrorKind::Path,
                    "cannot open game state",
                    error,
                ));
            }
        };
        let root = AuthorizedRoot::from_input_dir(state);
        if !root.exists("patch-result.json")? {
            return Ok(None);
        }
        root
    };
    let receipt_file = if receipt_root.exists(RECEIPT_FILE)? {
        RECEIPT_FILE
    } else {
        "patch-result.json"
    };
    #[derive(Deserialize)]
    struct RecipeIdentity {
        id: String,
        version: u64,
    }
    #[derive(Deserialize)]
    struct ImportMetadata {
        recipe: Option<RecipeIdentity>,
        schema: String,
        profile: OutputProfile,
    }
    let reader = BufReader::new(CancelledReader {
        file: receipt_root.open_read(receipt_file)?,
        cancelled,
    });
    let metadata = serde_json::from_reader::<_, ImportMetadata>(reader);
    check_cancelled(cancelled)?;
    let metadata = metadata.map_err(|cause| {
        if cause.is_io() {
            return PatchError::with_source(
                PatchErrorKind::Io,
                "cannot read output receipt",
                cause,
            );
        }
        let detail = io::Error::new(
            io::ErrorKind::InvalidData,
            format!("JSON line {}, column {}", cause.line(), cause.column()),
        );
        PatchError::with_source(
            PatchErrorKind::InvalidRequest,
            "invalid output receipt",
            detail,
        )
    })?;
    if metadata.schema != "shinki.emu.file_patch.v1" {
        return Err(PatchError::new(
            PatchErrorKind::UnsupportedInput,
            "unsupported output receipt schema",
        ));
    }
    let mut profile = metadata.profile;
    if let Some(recipe) = metadata.recipe {
        migrate_profile(&recipe.id, recipe.version, &mut profile);
    }
    Ok(Some(profile))
}

// This recipe emits ordinary GBK HCB and BIN files. Its v2 receipt classified
// two RFVP enhancements as format requirements. Keep other receipts strict.
pub(crate) fn migrate_profile(id: &str, version: u64, profile: &mut OutputProfile) {
    if (id, version) == ("fvp-sakura-cn", 2)
        && profile.plugin_id == "rfvp"
        && profile.required_capabilities
            == (crate::PROFILE_NATIVE_SCRIPT_IDENTITY | crate::PROFILE_CONFIGURED_FONT_PRIORITY)
    {
        profile.required_capabilities = 0;
    }
}

#[test]
fn patch_migration_only_applies_to_legacy_native_conversion() {
    let mut p = OutputProfile {
        plugin_id: "rfvp".into(),
        configuration: Default::default(),
        required_capabilities: 192,
    };
    migrate_profile("another", 2, &mut p);
    migrate_profile("fvp-sakura-cn", 3, &mut p);
    assert_eq!(p.required_capabilities, 192);
    migrate_profile("fvp-sakura-cn", 2, &mut p);
    assert_eq!(p.required_capabilities, 0);
}
