//! Installed resource layouts, including the CrySirror launch detectors.
//! These checks read only bootstrap metadata. The selected core validates and
//! loads the actual archive, executable metadata and runtime profile at launch.
use super::{formats::u32le, *};
use std::{collections::BTreeMap, path::Component};

mod alice;
mod archives;
mod bootstrap;
mod pairs;
mod players;
mod projects;
pub(super) use archives::majiro_archive;

pub(super) fn recognize<T: DetectionTree>(
    scan: &mut Scan<'_, T>,
    root: &Path,
    files: &[PathBuf],
    directories: &[PathBuf],
) -> DetectionResult<()> {
    let mut project = Project {
        scan,
        root,
        entries: BTreeMap::from([(
            PathBuf::new(),
            files
                .iter()
                .cloned()
                .map(|path| (path, EntryKind::File))
                .chain(
                    directories
                        .iter()
                        .cloned()
                        .map(|path| (path, EntryKind::Directory)),
                )
                .collect(),
        )]),
    };
    project.native_projects()?;
    project.bootstrap()?;
    project.player_projects()?;
    project.public_archive_pairs()?;
    Ok(())
}

struct Project<'a, 'tree, T> {
    scan: &'a mut Scan<'tree, T>,
    root: &'a Path,
    entries: BTreeMap<PathBuf, Vec<(PathBuf, EntryKind)>>,
}

impl<T: DetectionTree> Project<'_, '_, T> {
    fn entries(&mut self, directory: &Path) -> DetectionResult<&[(PathBuf, EntryKind)]> {
        if let std::collections::btree_map::Entry::Vacant(entry) =
            self.entries.entry(directory.to_owned())
        {
            let mut children = Vec::new();
            self.scan
                .entries(&self.root.join(directory), |name, kind| {
                    children.push((directory.join(name), kind));
                    Ok(())
                })?;
            children.sort_by(|(left, _), (right, _)| left.cmp(right));
            entry.insert(children);
        }
        Ok(&self.entries[directory])
    }

    fn find(&mut self, path: &str, wanted: EntryKind) -> DetectionResult<Option<PathBuf>> {
        if path.is_empty() || path.len() > 4096 || path.contains(['\\', ':', '\0']) {
            return Ok(None);
        }
        let mut actual = PathBuf::new();
        let mut parts = Path::new(path).components().peekable();
        while let Some(part) = parts.next() {
            let Component::Normal(name) = part else {
                return Ok(None);
            };
            let expected = if parts.peek().is_some() {
                EntryKind::Directory
            } else {
                wanted
            };
            let mut matching = self.entries(&actual)?.iter().filter(|(path, _)| {
                path.file_name()
                    .is_some_and(|entry| entry.eq_ignore_ascii_case(name))
            });
            let Some((path, kind)) = matching.next() else {
                return Ok(None);
            };
            if *kind != expected || matching.next().is_some() {
                return Ok(None);
            }
            actual.clone_from(path);
        }
        Ok(Some(actual))
    }

    fn has(&mut self, path: &str, kind: EntryKind) -> DetectionResult<bool> {
        Ok(self.find(path, kind)?.is_some())
    }

    fn paths(
        &mut self,
        directory: &str,
        matches: impl Fn(&Path) -> bool,
    ) -> DetectionResult<Vec<PathBuf>> {
        let dir = if directory.is_empty() {
            PathBuf::new()
        } else {
            let Some(path) = self.find(directory, EntryKind::Directory)? else {
                return Ok(Vec::new());
            };
            path
        };
        Ok(self
            .entries(&dir)?
            .iter()
            .filter_map(|(path, kind)| {
                (*kind == EntryKind::File && matches(path)).then(|| path.clone())
            })
            .collect())
    }

    fn read(&mut self, path: &str, limit: usize) -> DetectionResult<Vec<u8>> {
        let Some(path) = self.find(path, EntryKind::File)? else {
            return Ok(Vec::new());
        };
        self.sample(&path, limit).map(|(bytes, _)| bytes)
    }

    fn sample(&mut self, path: &Path, limit: usize) -> DetectionResult<(Vec<u8>, u64)> {
        let Some(mut source) = self.open(path)? else {
            return Ok((Vec::new(), 0));
        };
        let length = source.length;
        Ok((
            self.scan
                .bytes(&mut source, 0, length.min(limit as u64) as usize)?,
            length,
        ))
    }

    fn open(&mut self, path: &Path) -> DetectionResult<Option<Source>> {
        self.scan.count_file()?;
        match self.scan.open(&self.root.join(path), 0) {
            Err(DetectionError::Io(error)) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            result => result,
        }
    }
}

fn extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|value| value.eq_ignore_ascii_case(ext))
}

fn leaf(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\', ':', '\0']) && name != "." && name != ".."
}

fn contains(bytes: &[u8], pattern: &[u8]) -> bool {
    bytes.windows(pattern.len()).any(|window| window == pattern)
}

fn be32(bytes: &[u8], offset: usize) -> u64 {
    u32::from_be_bytes(bytes[offset..offset + 4].try_into().unwrap()).into()
}

fn ini_value<'a>(text: &'a str, section: &str, key: &str) -> Option<&'a str> {
    let mut current = "";
    for line in text.lines() {
        let line = line
            .split(';')
            .next()?
            .trim()
            .trim_start_matches('\u{feff}');
        if let Some(name) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            current = name.trim();
        } else if current.eq_ignore_ascii_case(section)
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case(key)
        {
            return Some(value.trim().trim_matches('"'));
        }
    }
    None
}
