//! Scan provider documents without treating their opaque IDs as filesystem paths.
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

use shinki_emu_manager_core::{GameRecord, NativeCancellation};

use crate::{
    detection::{DeclaredRules, DetectionError, DetectionTree, EngineDetection},
    scan::{SCAN_PROGRESS_INTERVAL, ScanKind, record_traversal_limit},
};

#[derive(serde::Deserialize)]
#[serde(from = "(String, String, bool)")]
pub struct Document {
    pub uri: String,
    pub name: String,
    pub directory: bool,
}

impl From<(String, String, bool)> for Document {
    fn from((uri, name, directory): (String, String, bool)) -> Self {
        Self {
            uri,
            name,
            directory,
        }
    }
}

pub trait DocumentSource {
    fn is_document_uri(&self, value: &str) -> bool;
    fn identity<'a>(&self, uri: &'a str) -> (&'a str, &'a str);
    fn document(&self, uri: &str) -> Result<Document, DetectionError>;
    fn child_directories(&self, uri: &str, limit: usize) -> Result<Vec<Document>, DetectionError>;
    fn local_path(&self, uri: &str) -> Result<Option<PathBuf>, String>;
    fn tree<'a>(&'a self, document: &'a Document) -> impl DetectionTree + 'a;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentLocation {
    pub title: String,
    pub local_path: Option<PathBuf>,
}

pub struct DocumentRequest<'a> {
    pub kind: ScanKind,
    pub max_depth: usize,
    pub offer_unrecognized: bool,
    pub paths: &'a [PathBuf],
    pub games: &'a [GameRecord],
    pub excluded: &'a BTreeSet<PathBuf>,
    pub cancel: &'a NativeCancellation,
}

pub struct DocumentRoot {
    pub requested: PathBuf,
    pub path: PathBuf,
    pub document: DocumentLocation,
}

pub struct DocumentGame<P> {
    pub path: PathBuf,
    pub game_ids: Vec<String>,
    pub detections: Vec<EngineDetection>,
    pub patch_profile: Option<P>,
    pub document: DocumentLocation,
}

pub struct DocumentReport<P> {
    pub games: Vec<DocumentGame<P>>,
    pub unrecognized_root: Option<DocumentRoot>,
    pub skipped_io: usize,
    pub skipped_candidates: usize,
    pub traversal_limited: bool,
    pub provider_error: Option<String>,
}

impl<P> Default for DocumentReport<P> {
    fn default() -> Self {
        Self {
            games: Vec::new(),
            unrecognized_root: None,
            skipped_io: 0,
            skipped_candidates: 0,
            traversal_limited: false,
            provider_error: None,
        }
    }
}

pub fn scan_documents<P>(
    source: &impl DocumentSource,
    rules: &DeclaredRules,
    request: DocumentRequest<'_>,
    cancelled: impl Fn() -> Option<&'static str>,
    skip_path: impl Fn(&Path) -> bool,
    patch_profile: impl Fn(&Path) -> Result<Option<P>, ()>,
    mut progress: impl FnMut(usize, usize),
) -> Result<DocumentReport<P>, String> {
    fn report_failure<P>(
        report: &mut DocumentReport<P>,
        error: DetectionError,
        scope: &str,
    ) -> Result<(), String> {
        match error {
            DetectionError::Cancelled => return Err("SHINKI_EMU_SCAN_CANCELLED".into()),
            DetectionError::ReadLimit if scope == "candidate" => report.skipped_candidates += 1,
            DetectionError::ReadLimit => {
                record_traversal_limit(&mut report.traversal_limited, scope)
            }
            DetectionError::Io(error) => {
                report.skipped_io += 1;
                report
                    .provider_error
                    .get_or_insert_with(|| format!("SHINKI_EMU_GAME_DIRECTORY_IO: {error}"));
            }
        }
        Ok(())
    }

    let mut report = DocumentReport::default();
    let key = |uri: &str| {
        let (authority, document) = source.identity(uri);
        (authority.to_owned(), document.to_owned())
    };
    let known: BTreeMap<_, _> = request
        .games
        .iter()
        .filter(|game| source.is_document_uri(&game.location))
        .map(|game| (key(&game.location), game))
        .collect();
    let excluded: BTreeSet<_> = request
        .excluded
        .iter()
        .filter_map(|path| path.to_str())
        .filter(|uri| source.is_document_uri(uri))
        .map(key)
        .collect();
    let roots = request
        .paths
        .iter()
        .filter_map(|path| path.to_str())
        .filter(|uri| source.is_document_uri(uri));
    let saved = known
        .values()
        .map(|game| (game.location.as_str(), true))
        .filter(|_| request.kind == ScanKind::Full);
    const MAX_SAF_CHILD_DIRECTORIES: usize = 4_096;
    let mut visited = BTreeSet::new();
    let mut attempted = 0;
    for (uri, saved_only) in roots.map(|uri| (uri, false)).chain(saved) {
        if let Some(error) = cancelled() {
            return Err(error.into());
        }
        if saved_only && visited.contains(&key(uri)) {
            continue;
        }
        let root = match source.document(uri) {
            Ok(root) if root.directory => root,
            Ok(_) => {
                report_failure(
                    &mut report,
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "selected document is not a folder",
                    )
                    .into(),
                    "saf_root",
                )?;
                continue;
            }
            Err(error) => {
                report_failure(&mut report, error, "saf_root")?;
                continue;
            }
        };
        let mut selected = None;
        let mut saw_file = false;
        let mut pending = vec![(root, 0)];
        while let Some((dir, depth)) = pending.pop() {
            if let Some(error) = cancelled() {
                return Err(error.into());
            }
            if skip_path(Path::new(&dir.name)) {
                continue;
            }
            let identity = key(&dir.uri);
            if excluded.contains(&identity) || visited.contains(&identity) {
                continue;
            }
            attempted += 1;
            if attempted % SCAN_PROGRESS_INTERVAL == 0 {
                progress(attempted, report.games.len());
            }
            // The app must be able to open game resources, not just list a trusted volume.
            let local = source.local_path(&dir.uri).ok().flatten().and_then(|path| {
                let (matches, has_files) =
                    rules.inspect_game_directory(&path, request.cancel).ok()?;
                Some((matches, has_files, path))
            });
            let (detected, has_files, local_path) = match local {
                Some((matches, has_files, path)) if !matches.is_empty() => {
                    (Some(matches), has_files, Some(path))
                }
                unrecognized_local => {
                    match rules.inspect_game_tree(&source.tree(&dir), request.cancel) {
                        Ok((matches, has_files)) => {
                            // A provider-only match does not prove direct access to those files.
                            let local_path = unrecognized_local
                                .filter(|_| matches.is_empty())
                                .map(|(_, _, path)| path);
                            (Some(matches), has_files, local_path)
                        }
                        Err(error) => {
                            report_failure(&mut report, error, "candidate")?;
                            // A failed candidate need not hide independently readable child games.
                            (None, false, None)
                        }
                    }
                }
            };
            if let Some(error) = cancelled() {
                return Err(error.into());
            }
            let game_known = known.get(&identity).copied();
            let matched = detected
                .as_ref()
                .is_some_and(|detected| !detected.is_empty());
            if detected.is_some() {
                visited.insert(identity);
            }
            if request.offer_unrecognized {
                saw_file |= has_files;
                if depth == 0 && detected.is_some() && !matched && game_known.is_none() {
                    let no_patch = local_path
                        .as_deref()
                        .is_none_or(|path| matches!(patch_profile(path), Ok(None)));
                    if no_patch {
                        selected = Some(DocumentRoot {
                            requested: PathBuf::from(uri),
                            path: PathBuf::from(&dir.uri),
                            document: DocumentLocation {
                                title: dir.name.clone(),
                                local_path: local_path.clone(),
                            },
                        });
                    }
                }
            }
            if !matched && !saved_only {
                let limit = if depth >= request.max_depth {
                    0
                } else {
                    MAX_SAF_CHILD_DIRECTORIES
                };
                match source.child_directories(&dir.uri, limit) {
                    Ok(mut children) => {
                        children.sort_unstable_by(|left, right| left.name.cmp(&right.name));
                        pending.extend(children.into_iter().rev().map(|child| (child, depth + 1)));
                    }
                    Err(DetectionError::ReadLimit) if depth >= request.max_depth => {
                        record_traversal_limit(&mut report.traversal_limited, "saf_depth")
                    }
                    Err(error) => report_failure(&mut report, error, "saf_children")?,
                }
            }
            if matched || (detected.is_some() && game_known.is_some()) {
                let detections = detected.unwrap_or_default();
                let game_ids = game_known
                    .map(|game| vec![game.game_id.clone()])
                    .unwrap_or_default();
                let patch_profile =
                    if matched && (request.kind == ScanKind::Import || game_known.is_none()) {
                        match local_path.as_deref() {
                            Some(path) => {
                                let Ok(profile) = patch_profile(path) else {
                                    report.skipped_io += 1;
                                    continue;
                                };
                                profile
                            }
                            None => None,
                        }
                    } else {
                        None
                    };
                report.games.push(DocumentGame {
                    path: PathBuf::from(dir.uri),
                    game_ids,
                    detections,
                    patch_profile,
                    document: DocumentLocation {
                        title: dir.name,
                        local_path,
                    },
                });
            }
        }
        if saw_file && selected.is_some() {
            report.unrecognized_root = selected;
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detection::EntryKind;
    use std::{ffi::OsString, fs::File, io};

    struct Documents;

    impl DocumentSource for Documents {
        fn is_document_uri(&self, value: &str) -> bool {
            value.starts_with("content://")
        }

        fn identity<'a>(&self, uri: &'a str) -> (&'a str, &'a str) {
            ("test", uri)
        }

        fn document(&self, uri: &str) -> Result<Document, DetectionError> {
            Ok(Document::from((uri.into(), uri.into(), true)))
        }

        fn child_directories(
            &self,
            uri: &str,
            limit: usize,
        ) -> Result<Vec<Document>, DetectionError> {
            if uri.ends_with("/child") {
                return Ok(Vec::new());
            }
            if limit == 0 {
                return Err(DetectionError::ReadLimit);
            }
            Ok(vec![self.document(&format!("{uri}/child"))?])
        }

        fn local_path(&self, _: &str) -> Result<Option<PathBuf>, String> {
            Ok(None)
        }

        fn tree<'a>(&'a self, _: &'a Document) -> impl DetectionTree + 'a {
            EmptyTree
        }
    }

    struct EmptyTree;

    impl DetectionTree for EmptyTree {
        fn entries(
            &self,
            _: &Path,
            _: usize,
            _: &mut dyn FnMut(OsString, EntryKind) -> Result<(), DetectionError>,
        ) -> Result<(), DetectionError> {
            Ok(())
        }

        fn kind(&self, _: &Path) -> io::Result<EntryKind> {
            Ok(EntryKind::Directory)
        }

        fn open(&self, _: &Path) -> io::Result<Option<(File, u64)>> {
            Ok(None)
        }
    }

    #[test]
    fn provider_child_at_depth_limit_is_reported_as_traversal_limited() {
        for (max_depth, limited) in [(0, true), (1, false)] {
            let report = scan_documents(
                &Documents,
                &DeclaredRules::default(),
                DocumentRequest {
                    kind: ScanKind::RootsOnly,
                    max_depth,
                    offer_unrecognized: false,
                    paths: &[PathBuf::from("content://test/root")],
                    games: &[],
                    excluded: &BTreeSet::new(),
                    cancel: &NativeCancellation::new(0),
                },
                || None,
                |_| false,
                |_| Ok(None::<()>),
                |_, _| {},
            )
            .unwrap();
            assert_eq!(report.traversal_limited, limited);
            assert_eq!(report.skipped_candidates, 0);
            assert!(report.provider_error.is_none());
        }
    }
}
