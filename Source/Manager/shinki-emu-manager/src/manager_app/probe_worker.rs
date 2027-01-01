use super::*;
pub(super) use shinki_emu_probe::scan::{ScanKind, canonical_directory};


pub(super) struct ScanRequest {
    pub(super) kind: ScanKind,
    pub(super) max_depth: usize,
    pub(super) offer_unrecognized: bool,
    pub(super) paths: Vec<PathBuf>,
    pub(super) games: Vec<GameRecord>,
    pub(super) excluded: BTreeSet<PathBuf>,
    pub(super) cancel: shinki_emu_manager_core::NativeCancellation,
    #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
    pub(super) optical: Option<OpticalVolume>,
}

pub(super) struct GameProbe {
    pub(super) path: PathBuf,
    pub(super) game_ids: Vec<String>,
    pub(super) detections: Vec<shinki_emu_probe::detection::EngineDetection>,
    pub(super) patch_profile: Option<Result<shinki_emu_patch::OutputProfile, String>>,
    #[cfg(target_os = "android")]
    pub(super) saf: Option<SafProbe>,
}

impl GameProbe {
    pub(super) fn matches_output(&self, output: &Path) -> bool {
        if self.path == output { return true; }
        #[cfg(target_os = "android")]
        if self.saf.as_ref().and_then(|saf| saf.local_path.as_deref()) == Some(output) {
            return true;
        }
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct UnrecognizedRoot {
    pub(super) requested: PathBuf,
    pub(super) path: PathBuf,
    #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
    pub(super) optical: Option<OpticalVolume>,
    #[cfg(target_os = "android")]
    pub(super) saf: Option<SafProbe>,
}

#[cfg(target_os = "android")]
pub(super) use shinki_emu_probe::documents::DocumentLocation as SafProbe;

#[derive(Default)]
pub(super) struct ScanReport {
    pub(super) games: Vec<GameProbe>,
    pub(super) steam_app_ids: BTreeMap<PathBuf, u32>,
    pub(super) unrecognized_root: Option<UnrecognizedRoot>,
    pub(super) missing_local_games: BTreeSet<String>,
    pub(super) skipped_io: usize,
    pub(super) cache_hits: usize,
    pub(super) cache_error: Option<String>,
    pub(super) skipped_candidates: usize,
    pub(super) traversal_limited: bool,
    #[cfg(target_os = "android")]
    pub(super) saf_error: Option<String>,
}

impl ScanReport {
    pub(super) fn has_io_error(&self) -> bool {
        #[cfg(target_os = "android")]
        if self.saf_error.is_some() {
            return true;
        }
        self.skipped_io != 0
    }


}

/// An unreadable receipt does not prove that this is an unpatched game.
fn read_patch_profile(
    path: &Path,
    shutdown: &std::sync::atomic::AtomicBool,
) -> Result<Option<Result<shinki_emu_patch::OutputProfile, String>>, ()> {
    match shinki_emu_patch::read_output_profile(path, shutdown) {
        Ok(profile) => Ok(profile.map(Ok)),
        Err(error) if error.kind() == shinki_emu_patch::PatchErrorKind::Io => Err(()),
        Err(error) => Ok(Some(Err(error.to_string()))),
    }
}

pub(super) fn scan(
    cache: &mut probe_cache::ProbeCache,
    request: ScanRequest,
    shutdown: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(super::owner::PrepareProgress),
) -> Result<ScanReport, String> {
    let cancelled = || {
        if request.cancel.is_cancelled() {
            Some("SHINKI_EMU_SCAN_CANCELLED")
        } else if shutdown.load(std::sync::atomic::Ordering::Acquire) {
            Some("SHINKI_EMU_OWNER_CANCELLED")
        } else {
            None
        }
    };
    if let Some(error) = cancelled() {
        return Err(error.into());
    }
    #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
    if let Some(volume) = &request.optical {
        volume.validate()?;
    }
    let mut report = ScanReport::default();
    #[cfg(target_os = "android")]
    {
        use shinki_emu_manager::platform::android_tree::SafSource;
        use shinki_emu_probe::documents::{DocumentRequest, scan_documents};

        let documents = scan_documents(
            &SafSource,
            cache.rules(),
            DocumentRequest {
                kind: request.kind,
                max_depth: request.max_depth,
                offer_unrecognized: request.offer_unrecognized,
                paths: &request.paths,
                games: &request.games,
                excluded: &request.excluded,
                cancel: &request.cancel,
            },
            cancelled,
            shinki_emu_patch::is_staging_path,
            |path| read_patch_profile(path, shutdown),
            |directories, games| progress(super::owner::PrepareProgress::Scan { directories, games }),
        )?;
        report.games.extend(documents.games.into_iter().map(|game| GameProbe {
            path: game.path,
            game_ids: game.game_ids,
            detections: game.detections,
            patch_profile: game.patch_profile,
            saf: Some(game.document),
        }));
        report.unrecognized_root = documents.unrecognized_root.map(|root| UnrecognizedRoot {
            requested: root.requested,
            path: root.path,
            saf: Some(root.document),
        });
        report.missing_local_games.extend(documents.superseded);
        report.skipped_io = documents.skipped_io;
        report.skipped_candidates = documents.skipped_candidates;
        report.traversal_limited = documents.traversal_limited;
        report.saf_error = documents.provider_error;
    }
    #[cfg(target_os = "android")]
    let local_paths: Vec<_> = request.paths.iter().filter(|path| {
        !path.to_str().is_some_and(shinki_emu_manager::platform::android_tree::is_library_uri)
    }).cloned().collect();
    #[cfg(target_os = "android")]
    let local_games: Vec<_> = request.games.iter().filter(|game| {
        !shinki_emu_manager::platform::android_tree::is_library_uri(&game.location)
    }).cloned().collect();
    #[cfg(target_os = "android")]
    let (paths, games) = (local_paths.as_slice(), local_games.as_slice());
    #[cfg(not(target_os = "android"))]
    let (paths, games) = (request.paths.as_slice(), request.games.as_slice());
    let local = shinki_emu_probe::scan::scan_local(
        cache,
        shinki_emu_probe::scan::LocalRequest {
            kind: request.kind,
            max_depth: request.max_depth,
            offer_unrecognized: request.offer_unrecognized,
            paths,
            games,
            excluded: &request.excluded,
            cancel: &request.cancel,
            #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
            bypass_cache: request.optical.is_some(),
            #[cfg(not(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos")))))]
            bypass_cache: false,
        },
        cancelled,
        shinki_emu_patch::is_staging_path,
        |path| read_patch_profile(path, shutdown),
        |directories, games| progress(super::owner::PrepareProgress::Scan { directories, games }),
    )?;
    report.games.extend(local.games.into_iter().map(|game| GameProbe {
        path: game.path,
        game_ids: game.game_ids,
        detections: game.detections,
        patch_profile: game.patch_profile,
        #[cfg(target_os = "android")]
        saf: None,
    }));
    if let Some(root) = local.unrecognized_root {
        report.unrecognized_root = Some(UnrecognizedRoot {
            requested: root.requested,
            path: root.path,
            #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
            optical: request.optical.clone(),
            #[cfg(target_os = "android")]
            saf: None,
        });
    }
    report.missing_local_games.extend(local.missing_local_games);
    report.skipped_io += local.skipped_io;
    report.cache_hits += local.cache_hits;
    report.skipped_candidates += local.skipped_candidates;
    report.traversal_limited |= local.traversal_limited;
    if let Some(error) = cancelled() {
        return Err(error.into());
    }
    #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
    if let Some(volume) = &request.optical {
        volume.validate()?;
        return Ok(report);
    }
    report.steam_app_ids = steam::discover(report.games.iter().map(|game| game.path.as_path()));
    report.cache_error = cache.save().err();
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_depth_counts_from_the_library_root() {
        let work = tempfile::tempdir().unwrap();
        let root = work.path().join("library");
        fs::create_dir_all(root.join("one/two")).unwrap();
        let shutdown = std::sync::atomic::AtomicBool::new(false);
        let mut cache = probe_cache::ProbeCache::load(work.path(), Default::default());
        for (max_depth, limited) in [(0, true), (1, true), (2, false)] {
            let report = scan(
                &mut cache,
                ScanRequest {
                    kind: ScanKind::RootsOnly,
                    max_depth,
                    offer_unrecognized: false,
                    paths: vec![root.clone()],
                    games: Vec::new(),
                    excluded: BTreeSet::new(),
                    cancel: shinki_emu_manager_core::NativeCancellation::new(0),
                    #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
                    optical: None,
                },
                &shutdown,
                &mut |_| {},
            ).unwrap();
            assert_eq!(report.traversal_limited, limited, "depth {max_depth}");
        }
    }
}
