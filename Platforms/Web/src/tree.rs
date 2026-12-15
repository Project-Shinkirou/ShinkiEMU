//! Browser file handles are supplied by the probe Worker. The shared Manager
//! scanner controls traversal, reads, budgets and format recognition.
use shinki_emu_probe::{NativeCancellation, detection::*};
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
    dirs: BTreeMap<PathBuf, BTreeMap<OsString, EntryKind>>,
    files: BTreeMap<PathBuf, (u32, u64)>,
}
impl DetectionTree for Tree {
    fn entries(
        &self,
        p: &Path,
        limit: usize,
        visit: &mut dyn FnMut(OsString, EntryKind) -> Result<(), DetectionError>,
    ) -> Result<(), DetectionError> {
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
        if self.dirs.contains_key(p) {
            Ok(EntryKind::Directory)
        } else if self.files.contains_key(p) {
            Ok(EntryKind::File)
        } else {
            Err(io::ErrorKind::NotFound.into())
        }
    }
    fn open(&self, p: &Path) -> io::Result<Option<(DetectionFile, u64)>> {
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
#[wasm_bindgen]
pub fn detect(files: &str) -> Result<String, JsValue> {
    let mut tree = Tree::default();
    let files: Vec<(String, u64)> = serde_json::from_str(files).map_err(|_| "invalid listing")?;
    for (index, (name, len)) in files.into_iter().enumerate() {
        let mut path = PathBuf::new();
        let mut parts = name.split('/').peekable();
        while let Some(part) = parts.next() {
            if matches!(part, "" | "." | "..") || part.contains(['\\', ':']) {
                return Err("invalid path".into());
            }
            let kind = if parts.peek().is_some() {
                EntryKind::Directory
            } else {
                EntryKind::File
            };
            tree.dirs
                .entry(path.clone())
                .or_default()
                .insert(part.into(), kind);
            path.push(part);
        }
        tree.files.insert(path, (index as u32, len));
    }
    let hits = detect_game_tree(&tree, &NativeCancellation).map_err(|e| e.to_string())?;
    serde_json::to_string(&hits).map_err(|e| e.to_string().into())
}
