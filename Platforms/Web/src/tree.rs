//! Browser file handles are supplied by the probe Worker. The shared Manager
//! scanner controls traversal, reads, budgets and format recognition.
use shinki_emu_probe::{
    NativeCancellation,
    detection::*,
    scan::{self, Directory, ScanKind, ScanSource, Traversal},
};
use std::cell::RefCell;
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn shinkiList(path: &str) -> Result<JsValue, JsValue>;
    fn shinkiProgress(directories: usize, games: usize);
    fn shinkiResetFiles();
    #[wasm_bindgen(catch)]
    fn shinkiReadAt(id: u32, offset: f64, bytes: &mut [u8]) -> Result<u32, JsValue>;
}
struct BrowserFile {
    index: u32,
    offset: u64,
    len: u64,
}
impl Read for BrowserFile {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        let n = shinkiReadAt(self.index, self.offset as f64, b)
            .map_err(|_| io::Error::other("unreadable file"))?;
        self.offset += n as u64;
        Ok(n as usize)
    }
}
impl Seek for BrowserFile {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.offset = match pos {
            SeekFrom::Start(p) => Some(p),
            SeekFrom::Current(p) => self.offset.checked_add_signed(p),
            SeekFrom::End(p) => self.len.checked_add_signed(p),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.offset)
    }
}
#[derive(Default)]
struct Tree {
    missing: RefCell<Option<PathBuf>>,
    dirs: BTreeMap<PathBuf, BTreeMap<OsString, EntryKind>>,
    files: BTreeMap<PathBuf, (u32, u64)>,
}
impl Tree {
    // A synchronous detector can request a nested directory. Load it
    // asynchronously and replay the same bounded, read-only inspection.
    fn require(&self, p: &Path) -> io::Result<()> {
        if self.dirs.contains_key(p) {
            return Ok(());
        }
        if let Some(parent) = p.parent() {
            self.require(parent)?;
            if p.file_name().and_then(|n| self.dirs.get(parent)?.get(n))
                != Some(&EntryKind::Directory)
            {
                return Err(io::ErrorKind::NotFound.into());
            }
        }
        self.missing
            .borrow_mut()
            .get_or_insert_with(|| p.to_owned());
        Err(io::ErrorKind::WouldBlock.into())
    }

    async fn load(&mut self, base: &Path, relative: &Path) -> io::Result<()> {
        let path = base.join(relative);
        let raw = shinkiList(path.to_str().ok_or(io::ErrorKind::InvalidInput)?)
            .await
            .map_err(|_| io::ErrorKind::PermissionDenied)?;
        let rows: Vec<(String, Option<(u32, u64)>)> =
            serde_json::from_str(&raw.as_string().ok_or(io::ErrorKind::InvalidData)?)
                .map_err(io::Error::other)?;
        let children = self.dirs.entry(relative.to_owned()).or_default();
        for (name, file) in rows {
            if name.is_empty()
                || matches!(name.as_str(), "." | "..")
                || name.contains(['/', '\\', ':', '\0'])
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let kind = if let Some(handle) = file {
                self.files.insert(relative.join(&name), handle);
                EntryKind::File
            } else {
                EntryKind::Directory
            };
            children.insert(name.into(), kind);
        }
        Ok(())
    }
}
impl DetectionTree for Tree {
    fn entries(
        &self,
        p: &Path,
        limit: usize,
        visit: &mut dyn FnMut(OsString, EntryKind) -> Result<(), DetectionError>,
    ) -> Result<(), DetectionError> {
        self.require(p)?;
        let children = self
            .dirs
            .get(p)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if children.len() > limit {
            return Err(DetectionError::ReadLimit);
        }
        for (name, kind) in children {
            visit(name.clone(), *kind)?;
        }
        Ok(())
    }
    fn kind(&self, p: &Path) -> io::Result<EntryKind> {
        if p.as_os_str().is_empty() {
            return Ok(EntryKind::Directory);
        }
        let parent = p.parent().ok_or(io::ErrorKind::NotFound)?;
        self.require(parent)?;
        p.file_name()
            .and_then(|n| self.dirs.get(parent)?.get(n))
            .copied()
            .ok_or(io::ErrorKind::NotFound.into())
    }
    fn open(&self, p: &Path) -> io::Result<Option<(DetectionFile, u64)>> {
        if let Some(parent) = p.parent() {
            self.require(parent)?;
        }
        Ok(self.files.get(p).map(|&(index, len)| {
            (
                Box::new(BrowserFile {
                    index,
                    len,
                    offset: 0,
                }) as DetectionFile,
                len,
            )
        }))
    }
}

#[derive(Default)]
struct BrowserSource {
    current: Tree,
    visited: usize,
}
impl ScanSource for BrowserSource {
    async fn detect(
        &mut self,
        path: &Path,
        _: bool,
    ) -> Result<(Vec<EngineDetection>, bool), DetectionError> {
        self.visited += 1;
        shinkiResetFiles();
        self.current = Tree::default();
        self.current.load(path, Path::new("")).await?;
        loop {
            let result = detect_game_tree(&self.current, &NativeCancellation);
            let Some(missing) = self.current.missing.take() else {
                return result.map(|hits| (hits, false));
            };
            self.current.load(path, &missing).await?;
        }
    }
    async fn directory(&mut self, path: &Path) -> io::Result<Directory> {
        let mut dir = Directory::default();
        if let Some(rows) = self.current.dirs.get(Path::new("")) {
            for (name, kind) in rows {
                if *kind == EntryKind::Directory {
                    dir.children.push(path.join(name))
                } else if *kind == EntryKind::File {
                    dir.has_files = true
                }
            }
        }
        Ok(dir)
    }
}

#[wasm_bindgen]
pub async fn scan_library(known: &str, depth: usize, excluded: &str) -> Result<String, JsValue> {
    let locations: Vec<(PathBuf, String)> =
        serde_json::from_str(known).map_err(|e| e.to_string())?;
    let mut known = BTreeMap::<PathBuf, Vec<String>>::new();
    for (path, id) in locations {
        known.entry(path).or_default().push(id);
    }
    let excluded = serde_json::from_str(excluded).map_err(|e| e.to_string())?;
    let mut source = BrowserSource::default();
    let report = scan::scan_directories(
        &mut source,
        Traversal {
            kind: ScanKind::Import,
            max_depth: depth.min(shinki_emu_manager_domain::MAX_CONFIGURED_SCAN_DEPTH),
            roots: [PathBuf::new()].into(),
            known,
            excluded: &excluded,
            selected: None,
        },
        Default::default(),
        || None,
        scan::private_path,
        |_| Ok(None::<()>),
        shinkiProgress,
    )
    .await?;
    let games = report
        .games
        .into_iter()
        .map(|g| serde_json::json!({"path":g.path,"hits":g.detections,"ids":g.game_ids}))
        .collect::<Vec<_>>();
    Ok(serde_json::json!({"games":games,"checked":source.visited,"skipped":report.skipped_candidates,"errors":report.skipped_io,"limited":report.traversal_limited}).to_string())
}
#[wasm_bindgen]
pub async fn detect() -> Result<String, JsValue> {
    let (hits, _) = BrowserSource::default()
        .detect(Path::new(""), false)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::to_string(&hits).map_err(|e| e.to_string().into())
}
