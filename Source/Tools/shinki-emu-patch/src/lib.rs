//! Explicit trusted Luau file conversion, separate from runtime text extensions.
#[cfg(any(target_pointer_width = "32", test))]
#[path = "../vendor/repugnant-pickle/mod.rs"]
mod bounded_pickle;
#[cfg(target_os = "emscripten")]
mod browser;
mod buffer;
#[cfg(not(target_os = "emscripten"))]
mod catalog;
mod codecs;
mod data;
#[cfg(not(target_os = "emscripten"))]
mod download;
mod download_policy;
mod error;
#[cfg(not(target_os = "emscripten"))]
mod game_config;
#[cfg(not(target_os = "emscripten"))]
pub use game_config::{game_config, install_game_config};
#[cfg(not(target_os = "emscripten"))]
mod inplace;
#[cfg(not(target_os = "emscripten"))]
mod package;
mod paths;
mod pickle;
mod receipt;
mod release;
mod storage;
#[cfg(not(target_os = "emscripten"))]
mod transaction;
mod transform;
mod vm;
#[cfg(target_os = "emscripten")]
pub use browser::run;
#[cfg(target_os = "emscripten")]
use browser::{download, transaction};
#[cfg(not(target_os = "emscripten"))]
pub use catalog::list_recipes;
pub use error::{PatchError, PatchErrorKind};
#[cfg(not(target_os = "emscripten"))]
pub use receipt::read_output_profile;
pub use release::read_release_bindings;
pub use shinki_emu_patch_model::*;
pub use transform::{PatchTransform, invoke_patch_transform};

pub(crate) const STAGING_PREFIX: &str = ".shinki-patch-staging-";
pub const GAME_STATE_DIR: &str = ".shinki";
pub const BACKUP_DIR: &str = "backup";
pub const PATCH_DIR: &str = "patch";
pub const STAGING_DIR: &str = "staging";
#[cfg(not(target_os = "emscripten"))]
pub use inplace::{has_backup, restore_latest};

/// The private transaction namespace is never a discoverable game/output root.
pub fn is_staging_path(path: &std::path::Path) -> bool {
    path.components().any(|component| {
        component.as_os_str().to_str().is_some_and(|name| {
            name.eq_ignore_ascii_case(GAME_STATE_DIR)
                || name
                    .get(..STAGING_PREFIX.len())
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case(STAGING_PREFIX))
        })
    })
}

use std::path::PathBuf;

pub struct PatchRequest {
    pub script: PathBuf,
    pub source: PathBuf,
    pub patch: PathBuf,
    pub mode: PatchMode,
}

#[derive(Clone, Debug)]
pub enum PatchMode {
    NewDirectory { output: PathBuf },
    InPlace,
}

pub struct PatchResult {
    pub output: PathBuf,
    pub profile: OutputProfile,
}

#[cfg(not(target_os = "emscripten"))]
pub fn apply(
    request: PatchRequest,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: impl Fn(PatchProgress) + Send + Sync,
) -> Result<PatchResult, PatchError> {
    error::check_cancelled(&cancelled)?;
    let transaction = transaction::Transaction::new(&request)?;
    apply_transaction(request, transaction, cancelled, progress, None, None)
}

/// Optional host constraints share the same executor. Catalog callers provide
/// concrete releases; local scripts may omit them and validate their own inputs.
#[cfg(not(target_os = "emscripten"))]
pub fn apply_bound(
    request: PatchRequest,
    releases: &[shinki_emu_metadata::PatchRelease],
    downloads: Option<&[shinki_emu_metadata::PatchDownload]>,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: impl Fn(PatchProgress) + Send + Sync,
) -> Result<PatchResult, PatchError> {
    apply_with_transform(request, releases, downloads, cancelled, progress, None)
}

/// Apply the same transaction with a host-selected native transform handler.
/// The handler runs synchronously on the thread executing the recipe.
#[cfg(not(target_os = "emscripten"))]
pub fn apply_with_transform(
    request: PatchRequest,
    releases: &[shinki_emu_metadata::PatchRelease],
    downloads: Option<&[shinki_emu_metadata::PatchDownload]>,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: impl Fn(PatchProgress) + Send + Sync,
    transform: Option<&mut PatchTransform<'_>>,
) -> Result<PatchResult, PatchError> {
    if !releases.is_empty() {
        release::validate(releases)?;
    }
    error::check_cancelled(&cancelled)?;
    let transaction = transaction::Transaction::with_source_check(&request, |directory| {
        if !releases.is_empty() {
            let source = paths::AuthorizedRoot::from_input_dir(directory.try_clone()?);
            let identified = release::identify(&source, releases, &cancelled, &progress)?;
            progress(PatchProgress {
                phase: format!("Release identified: {}", identified.release_id),
                completed: 1,
                total: Some(1),
                ..Default::default()
            });
        }
        Ok(())
    })?;
    apply_transaction(
        request,
        transaction,
        cancelled,
        progress,
        downloads,
        transform,
    )
}

#[cfg(not(target_os = "emscripten"))]
fn apply_transaction(
    mut request: PatchRequest,
    transaction: transaction::Transaction,
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
    progress: impl Fn(PatchProgress) + Send + Sync,
    downloads: Option<&[shinki_emu_metadata::PatchDownload]>,
    transform: Option<&mut PatchTransform<'_>>,
) -> Result<PatchResult, PatchError> {
    let mut prepared = package::prepare(&request.script)?;
    request.script = std::mem::take(&mut prepared.path);
    progress(PatchProgress {
        phase: "applying recipe".into(),
        completed: 0,
        total: None,
        ..Default::default()
    });
    let execution = vm::execute(
        &request,
        &transaction,
        cancelled.clone(),
        &progress,
        downloads,
        prepared.package_root(),
        transform,
    )
    .map_err(PatchError::recovered)?;
    let root = paths::AuthorizedRoot::from_dir(transaction.open_staging()?);
    let source = paths::AuthorizedRoot::from_input_dir(transaction.open_source()?);
    receipt::write(&root, &source, &execution, cancelled.clone(), &progress)
        .map_err(PatchError::recovered)?;
    drop(source);
    drop(root);
    let output = match request.mode {
        PatchMode::NewDirectory { .. } => transaction.publish(&cancelled)?,
        PatchMode::InPlace => inplace::commit(transaction, &execution.id, &cancelled, &progress)?,
    };
    progress(PatchProgress {
        phase: "complete".into(),
        completed: 1,
        total: Some(1),
        ..Default::default()
    });
    Ok(PatchResult {
        output,
        profile: execution.profile,
    })
}
