//! Shared directory traversal and classification for local and asynchronous providers.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use crate::detection::{DetectionError, EngineDetection};
#[cfg(not(target_arch = "wasm32"))]
use shinki_emu_manager_core::{GameRecord, NativeCancellation};
#[cfg(not(target_arch = "wasm32"))]
use {crate::cache::ProbeCache, std::fs};

pub const DEFAULT_SCAN_DEPTH: usize = 5;
pub fn private_path(path: &Path) -> bool {
    path.components().any(|part| {
        part.as_os_str().to_str().is_some_and(|name| {
            name.eq_ignore_ascii_case(".shinki")
                || name
                    .to_ascii_lowercase()
                    .starts_with(".shinki-patch-staging-")
        })
    })
}
pub(crate) const SCAN_PROGRESS_INTERVAL: usize = 64;

#[derive(Default)]
pub struct Directory {
    pub children: Vec<PathBuf>,
    pub has_files: bool,
    pub media: Vec<PathBuf>,
    pub skipped_io: usize,
}

/// Providers handle I/O only. The scanner owns ordering, depth, exclusion,
/// duplicate suppression and when to stop descending into a detected title.
#[allow(async_fn_in_trait)]
pub trait ScanSource {
    fn is_media_file(&self, _path: &Path) -> bool {
        false
    }
    async fn detect(
        &mut self,
        path: &Path,
        allow_hint: bool,
    ) -> Result<(Vec<EngineDetection>, bool), DetectionError>;
    async fn directory(&mut self, path: &Path) -> std::io::Result<Directory>;
}

pub struct Traversal<'a> {
    pub kind: ScanKind,
    pub max_depth: usize,
    pub roots: BTreeSet<PathBuf>,
    pub known: BTreeMap<PathBuf, Vec<String>>,
    pub excluded: &'a BTreeSet<PathBuf>,
    pub selected: Option<UnrecognizedRoot>,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn canonical_directory(path: &Path) -> Result<Option<PathBuf>, String> {
    let canonical = match fs::canonicalize(path) {
        Ok(path) => path,
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(format!("SHINKI_EMU_GAME_DIRECTORY_IO: {error}")),
    };
    match fs::metadata(&canonical) {
        Ok(metadata) => Ok(metadata.is_dir().then_some(canonical)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("SHINKI_EMU_GAME_DIRECTORY_IO: {error}")),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn canonical_game(path: &Path) -> Result<Option<PathBuf>, String> {
    if crate::detection::media_path(path) && fs::symlink_metadata(path).is_ok_and(|m| m.is_file()) {
        return fs::canonicalize(path).map(Some).map_err(|e| e.to_string());
    }
    canonical_directory(path)
}

#[cfg(not(target_arch = "wasm32"))]
fn confirmed_missing_local_directory(path: &Path) -> bool {
    if !path.is_absolute() {
        return false;
    }
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        use windows::Win32::{
            Storage::FileSystem::GetDriveTypeW, System::WindowsProgramming::DRIVE_FIXED,
        };
        use windows::core::PCWSTR;

        let Some(Component::Prefix(prefix)) = path.components().next() else {
            return false;
        };
        let drive = match prefix.kind() {
            Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => drive,
            _ => return false,
        };
        let root = [u16::from(drive), u16::from(b':'), u16::from(b'\\'), 0];
        // SAFETY: the drive root is a live, nul-terminated UTF-16 string.
        if unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } != DRIVE_FIXED {
            return false;
        }
    }
    // A broken link still exists, and a lost parent cannot prove that its
    // child was deleted rather than temporarily disconnected.
    matches!(fs::symlink_metadata(path), Err(error) if error.kind() == std::io::ErrorKind::NotFound)
        && path
            .parent()
            .is_some_and(|parent| fs::read_dir(parent).is_ok())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanKind {
    Full,
    RootsOnly,
    Import,
}

#[cfg(not(target_arch = "wasm32"))]
pub struct LocalRequest<'a> {
    pub kind: ScanKind,
    pub max_depth: usize,
    pub offer_unrecognized: bool,
    pub paths: &'a [PathBuf],
    pub games: &'a [GameRecord],
    pub excluded: &'a BTreeSet<PathBuf>,
    pub cancel: &'a NativeCancellation,
    pub bypass_cache: bool,
}

pub struct UnrecognizedRoot {
    pub requested: PathBuf,
    pub path: PathBuf,
}

pub struct LocalGameProbe<P> {
    pub path: PathBuf,
    pub game_ids: Vec<String>,
    pub detections: Vec<EngineDetection>,
    pub patch_profile: Option<P>,
}

pub struct LocalReport<P> {
    pub games: Vec<LocalGameProbe<P>>,
    pub unrecognized_root: Option<UnrecognizedRoot>,
    pub missing_local_games: BTreeSet<String>,
    pub skipped_io: usize,
    pub cache_hits: usize,
    pub skipped_candidates: usize,
    pub traversal_limited: bool,
}

impl<P> Default for LocalReport<P> {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            unrecognized_root: None,
            missing_local_games: BTreeSet::new(),
            skipped_io: 0,
            cache_hits: 0,
            skipped_candidates: 0,
            traversal_limited: false,
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn scan_local<P>(
    cache: &mut ProbeCache,
    request: LocalRequest<'_>,
    cancelled: impl Fn() -> Option<&'static str>,
    skip_path: impl Fn(&Path) -> bool,
    patch_profile: impl Fn(&Path) -> Result<Option<P>, ()>,
    progress: impl FnMut(usize, usize),
) -> Result<LocalReport<P>, String> {
    let excluded: BTreeSet<PathBuf> = request
        .excluded
        .iter()
        .map(|path| fs::canonicalize(path).unwrap_or_else(|_| path.clone()))
        .collect();
    let mut report = LocalReport::default();
    let skip_path = |path: &Path| private_path(path) || skip_path(path);
    let mut known = BTreeMap::<PathBuf, Vec<String>>::new();
    for game in request.games {
        if let Some(error) = cancelled() {
            return Err(error.into());
        }
        let location = Path::new(&game.location);
        match canonical_game(location) {
            Ok(Some(path)) if excluded.contains(&path) => continue,
            Ok(Some(path)) if !skip_path(&path) => {
                known.entry(path).or_default().push(game.game_id.clone())
            }
            Ok(Some(_)) => continue,
            Ok(None) | Err(_) if request.kind == ScanKind::RootsOnly => continue,
            Ok(None) => {
                report.skipped_io += 1;
                if confirmed_missing_local_directory(location) {
                    report.missing_local_games.insert(game.game_id.clone());
                }
            }
            Err(_) => report.skipped_io += 1,
        }
    }
    let mut roots = BTreeSet::new();
    let mut selected = None;
    if request.kind == ScanKind::Full {
        roots.extend(known.keys().cloned());
        cache.retain_registered(request.games);
    }
    for root in request.paths {
        let path = match canonical_game(root) {
            Ok(Some(path)) if skip_path(&path) => {
                if request.kind != ScanKind::Import {
                    continue;
                }
                return Err(
                    "SHINKI_EMU_PATCH_INVALID_REQUEST: private staging cannot be imported".into(),
                );
            }
            Ok(Some(path)) => path,
            Ok(None) | Err(_) => {
                report.skipped_io += 1;
                continue;
            }
        };
        if request.offer_unrecognized && !known.contains_key(&path) && !excluded.contains(&path) {
            selected = Some(UnrecognizedRoot {
                requested: root.clone(),
                path: path.clone(),
            });
        }
        roots.insert(path);
    }
    let mut source = LocalSource {
        cache,
        cancel: request.cancel,
        bypass_cache: request.bypass_cache,
    };
    // The native provider completes each operation synchronously on the existing scan worker.
    let mut report = pollster::block_on(scan_directories(
        &mut source,
        Traversal {
            roots,
            known,
            selected,
            excluded: &excluded,
            kind: request.kind,
            max_depth: request.max_depth,
        },
        report,
        cancelled,
        skip_path,
        patch_profile,
        progress,
    ))?;
    // Hide superseded records without deleting history or settings.
    // A directory with its own engine or a patch receipt remains independent.
    let collections: BTreeSet<_> = report
        .games
        .iter()
        .filter(|game| {
            game.detections.iter().any(EngineDetection::is_media_image) && game.path.is_file()
        })
        .filter_map(|game| game.path.parent().map(Path::to_owned))
        .collect();
    report.games.retain(|game| {
        if game.detections.is_empty()
            && game.patch_profile.is_none()
            && game.game_ids.iter().all(|id| {
                request
                    .games
                    .iter()
                    .find(|record| &record.game_id == id)
                    .is_some_and(|record| {
                        let family = record.family_id.as_deref();
                        (collections.contains(&game.path)
                            && matches!(family, None | Some("psp" | "pc98" | "switch")))
                            || (crate::detection::is_siglus_game_data(&game.path)
                                && family == Some("siglus"))
                    })
            })
        {
            report
                .missing_local_games
                .extend(game.game_ids.iter().cloned());
            return false;
        }
        true
    });
    Ok(report)
}

#[cfg(not(target_arch = "wasm32"))]
struct LocalSource<'a> {
    cache: &'a mut ProbeCache,
    cancel: &'a NativeCancellation,
    bypass_cache: bool,
}

#[cfg(not(target_arch = "wasm32"))]
impl ScanSource for LocalSource<'_> {
    fn is_media_file(&self, path: &Path) -> bool {
        crate::detection::media_path(path) && path.is_file()
    }
    async fn detect(
        &mut self,
        path: &Path,
        allow_hint: bool,
    ) -> Result<(Vec<EngineDetection>, bool), DetectionError> {
        if self.is_media_file(path) {
            return crate::detection::detect_game_directory(path, self.cancel)
                .map(|hits| (hits, false));
        }
        let (mut hits, cached) = if self.bypass_cache {
            self.cache
                .rules()
                .detect_game_directory(path, self.cancel)
                .map(|hits| (hits, false))
        } else {
            self.cache.detect(path, allow_hint, self.cancel)
        }?;
        crate::detection::retain_directory_hits(&mut hits);
        Ok((hits, cached))
    }
    async fn directory(&mut self, path: &Path) -> std::io::Result<Directory> {
        let mut out = Directory::default();
        for item in fs::read_dir(path)? {
            let Ok((entry, kind)) =
                item.and_then(|entry| entry.file_type().map(|kind| (entry, kind)))
            else {
                out.skipped_io += 1;
                continue;
            };
            out.has_files |= kind.is_file();
            if kind.is_file() && crate::detection::media_path(&entry.path()) {
                out.media.push(entry.path());
            }
            if kind.is_dir() && !kind.is_symlink() {
                out.children.push(entry.path());
            }
        }
        Ok(out)
    }
}

pub async fn scan_directories<P>(
    source: &mut impl ScanSource,
    request: Traversal<'_>,
    mut report: LocalReport<P>,
    cancelled: impl Fn() -> Option<&'static str>,
    skip_path: impl Fn(&Path) -> bool,
    patch_profile: impl Fn(&Path) -> Result<Option<P>, ()>,
    mut progress: impl FnMut(usize, usize),
) -> Result<LocalReport<P>, String> {
    let Traversal {
        roots,
        known,
        excluded,
        selected,
        ..
    } = request;
    let mut visited = BTreeSet::new();
    let mut recognized = std::collections::HashSet::<PathBuf>::new();
    let mut saw_file = false;
    for root in roots {
        let media = source.is_media_file(&root);
        let mut queue = vec![(root, 0_usize, media)];
        while let Some((path, depth, media)) = queue.pop() {
            if let Some(error) = cancelled() {
                return Err(error.into());
            }
            if excluded.contains(&path)
                || (!known.contains_key(&path)
                    && path
                        .ancestors()
                        .any(|ancestor| recognized.contains(ancestor)))
                || visited.contains(&path)
            {
                continue;
            }
            visited.insert(path.clone());
            if visited.len() == 1 || visited.len() % SCAN_PROGRESS_INTERVAL == 0 {
                progress(visited.len(), recognized.len());
            }
            let allow_hint = request.kind != ScanKind::Import && known.contains_key(&path);
            let detection = source.detect(&path, allow_hint).await;
            let detected = match detection {
                Ok((detections, hit)) => {
                    report.cache_hits += usize::from(hit);
                    Some(detections)
                }
                Err(DetectionError::ReadLimit) => {
                    report.skipped_candidates += 1;
                    None
                }
                Err(DetectionError::Cancelled) => return Err("SHINKI_EMU_SCAN_CANCELLED".into()),
                Err(DetectionError::Io(_)) => {
                    report.skipped_io += 1;
                    None
                }
            };
            let examined = detected.is_some();
            let detections = detected.unwrap_or_default();
            let matched = !detections.is_empty();
            // Refresh can find games whose import was interrupted after saving
            // the root. Validate the receipt before registering those games.
            let patch_profile = if examined
                && !media
                && (request.kind == ScanKind::Import || (matched && !known.contains_key(&path)))
            {
                let Ok(profile) = patch_profile(&path) else {
                    report.skipped_io += 1;
                    continue;
                };
                profile
            } else {
                None
            };
            let has_receipt = patch_profile.is_some();
            if matched || (examined && known.contains_key(&path)) || has_receipt {
                report.games.push(LocalGameProbe {
                    path: path.clone(),
                    game_ids: known.get(&path).cloned().unwrap_or_default(),
                    detections,
                    patch_profile,
                });
            }
            if matched || has_receipt {
                recognized.insert(path);
                progress(visited.len(), recognized.len());
            } else if !media {
                let Ok(directory) = source.directory(&path).await else {
                    report.skipped_io += 1;
                    continue;
                };
                report.skipped_io += directory.skipped_io;
                saw_file |= selected.is_some() && directory.has_files;
                // Image files belong to this depth, even at the directory limit.
                let mut images = directory.media;
                images.sort();
                queue.extend(
                    images
                        .into_iter()
                        .rev()
                        .filter(|p| !skip_path(p))
                        .map(|p| (p, depth, true)),
                );
                let mut children = directory.children;
                children.retain(|child| !skip_path(child));
                if depth >= request.max_depth && !children.is_empty() {
                    record_traversal_limit(&mut report.traversal_limited, "local_depth");
                    continue;
                }
                children.sort();
                queue.extend(
                    children
                        .into_iter()
                        .rev()
                        .map(|path| (path, depth + 1, false)),
                );
            }
        }
    }
    if saw_file {
        report.unrecognized_root = selected.filter(|root| {
            visited.contains(&root.path)
                && !recognized
                    .iter()
                    .any(|p| p.parent() == Some(root.path.as_path()) && source.is_media_file(p))
        });
    }
    if let Some(error) = cancelled() {
        return Err(error.into());
    }
    Ok(report)
}

pub(crate) fn record_traversal_limit(limited: &mut bool, scope: &str) {
    tracing::info!(
        event = "shinki.emu.manager.library_scan_traversal_limited",
        scope
    );
    *limited = true;
}
