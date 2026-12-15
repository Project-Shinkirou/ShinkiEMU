use shinki_emu_probe::detection::{DetectionError, EngineDetection};
use shinki_emu_probe::scan::{
    Directory, ScanKind, ScanSource, Traversal, private_path, scan_directories,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Default)]
struct Provider(Vec<PathBuf>);
impl ScanSource for Provider {
    async fn detect(
        &mut self,
        path: &Path,
        _: bool,
    ) -> Result<(Vec<EngineDetection>, bool), DetectionError> {
        self.0.push(path.into());
        match path.to_str().unwrap().replace(char::from(92), "/").as_str() {
            "library/broken" => Err(DetectionError::ReadLimit),
            "library/denied" => {
                Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied).into())
            }
            "unknown" | "unknown/data" | "library" | "library/group" | "library/group/deeper" => {
                Ok((vec![], false))
            }
            _ => Ok((
                vec![EngineDetection {
                    family_id: "ethornell".into(),
                    format: "bgi-bp-arc".into(),
                    declared: None,
                }],
                false,
            )),
        }
    }
    async fn directory(&mut self, path: &Path) -> std::io::Result<Directory> {
        let children = match path.to_str().unwrap().replace(char::from(92), "/").as_str() {
            "unknown" => vec!["data"],
            "unknown/data" => vec![],
            "library" => vec![
                "one",
                "group",
                "excluded",
                "denied",
                "broken",
                ".shinki",
                ".shinki-patch-staging-42",
                "one",
            ],
            "library/group" => vec!["two", "deeper"],
            "library/broken" => vec!["three"],
            "library/denied" => vec![],
            "library/group/deeper" => vec!["too-deep"],
            _ => panic!("must not descend into recognized games"),
        };
        Ok(Directory {
            children: children.into_iter().map(|p| path.join(p)).collect(),
            has_files: path.ends_with("data"),
            ..Default::default()
        })
    }
}

#[test]
fn import_preserves_boundaries_recovers_siblings_and_deduplicates() {
    let mut provider = Provider::default();
    let excluded = BTreeSet::from([PathBuf::from("library/excluded")]);
    let report = pollster::block_on(scan_directories(
        &mut provider,
        Traversal {
            kind: ScanKind::Import,
            max_depth: 2,
            roots: ["library".into(), "library/one/nested".into()].into(),
            known: BTreeMap::from([("library/one".into(), vec!["existing".to_owned()])]),
            excluded: &excluded,
            selected: None,
        },
        Default::default(),
        || None,
        private_path,
        |_| Ok(None::<()>),
        |_, _| {},
    ))
    .unwrap();
    let names: Vec<_> = report
        .games
        .iter()
        .map(|g| g.path.file_name().unwrap().to_str().unwrap())
        .collect();
    assert_eq!(names, ["three", "two", "one"]);
    assert_eq!(report.games[2].game_ids, ["existing"]);
    assert_eq!((report.skipped_candidates, report.skipped_io), (1, 1));
    assert!(report.traversal_limited);
    assert_eq!(provider.0.len(), 8);
}

#[test]
fn cancellation_discards_partial_scan() {
    let mut provider = Provider::default();
    let stop = std::cell::Cell::new(false);
    let report = pollster::block_on(scan_directories(
        &mut provider,
        Traversal {
            kind: ScanKind::Import,
            max_depth: 5,
            roots: ["library".into()].into(),
            known: Default::default(),
            excluded: &Default::default(),
            selected: None,
        },
        Default::default(),
        || stop.get().then_some("cancelled"),
        private_path,
        |_| Ok(None::<()>),
        |_, found| stop.set(found > 0),
    ));
    assert!(matches!(report,Err(s) if s=="cancelled"));
}

#[test]
fn nested_files_keep_manual_import_available() {
    let mut provider = Provider::default();
    let report = pollster::block_on(scan_directories(
        &mut provider,
        Traversal {
            kind: ScanKind::Import,
            max_depth: 5,
            roots: ["unknown".into()].into(),
            known: Default::default(),
            excluded: &Default::default(),
            selected: Some(shinki_emu_probe::scan::UnrecognizedRoot {
                requested: "unknown".into(),
                path: "unknown".into(),
            }),
        },
        Default::default(),
        || None,
        private_path,
        |_| Ok(None::<()>),
        |_, _| {},
    ))
    .unwrap();
    assert!(report.games.is_empty());
    assert_eq!(report.unrecognized_root.unwrap().path, Path::new("unknown"));
}
