//! Local ShinkiEMU-metadata cache: `<data_dir>/metadata/` from synchronization
//! or the bundled `<exe_dir>/metadata/` snapshot, whichever is newer.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use shinki_emu_metadata::{
    CORE_CATALOG_SCHEMA_VERSION, CORE_CATALOG_V2_SCHEMA_VERSION, CompatibilityDatabase,
    CoreCatalog, LEGACY_CORE_CATALOG_SCHEMA_VERSION, MAX_METADATA_FILE_BYTES, METADATA_INDEX_FILE,
    MetadataIndex, PresetDatabase, parse_compatibility_database, parse_core_catalog,
    parse_metadata_index, parse_preset_database,
};
use shinki_emu_metadata::{CoreRepository, parse_core_repository};

pub(crate) const METADATA_DIRECTORY: &str = "metadata";
const STAGING_DIRECTORY: &str = "metadata.staging";
const PREVIOUS_DIRECTORY: &str = "metadata.old";
const RUNTIME_DIRECTORY: &str = "metadata-v2";
const RUNTIME_STAGING: &str = "metadata-v2.staging";
const RUNTIME_PREVIOUS: &str = "metadata-v2.old";
const COMPATIBILITY_FILE: &str = "compatibility.json";
const COMPATIBILITY_V5_FILE: &str = "compatibility-v5.json";
const PRESETS_FILE: &str = "presets.json";
const CORES_FILE: &str = "cores.json";
const CORES_V2_FILE: &str = "cores-v2.json";
const CORES_V3_FILE: &str = "cores-v3.json";
const PATCHES_FILE: &str = "patches-v2.json";
const PATCH_DIRECTORY: &str = "patches";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MetadataSource {
    Synchronized,
    Bundled,
}

#[derive(Debug, Clone)]
pub(crate) struct MetadataCatalog {
    pub(crate) root: PathBuf,
    pub(crate) source: MetadataSource,
    pub(crate) index: MetadataIndex,
    pub(crate) compatibility: CompatibilityDatabase,
    pub(crate) presets: PresetDatabase,
    pub(crate) cores: CoreCatalog,
    pub(crate) runtime_cores: Option<CoreRepository>,
    pub(crate) patches: shinki_emu_metadata::PatchCatalog,
}

impl MetadataCatalog {
    /// Read and verify every indexed file, then parse the databases and the
    /// patch catalog. Any failure rejects the whole directory.
    pub(crate) fn load(root: &Path, source: MetadataSource) -> Result<Self, String> {
        let index = parse_metadata_index(&read_bounded(&root.join(METADATA_INDEX_FILE))?)
            .map_err(|error| error.to_string())?;
        let mut contents = BTreeMap::new();
        for file in &index.files {
            let bytes = read_bounded(&indexed_path(root, &file.path))?;
            if bytes.len() as u64 != file.size || sha256_hex(&bytes) != file.sha256 {
                return Err(format!("SHINKI_EMU_METADATA_HASH_MISMATCH: {}", file.path));
            }
            if matches!(
                file.path.as_str(),
                COMPATIBILITY_FILE
                    | COMPATIBILITY_V5_FILE
                    | PRESETS_FILE
                    | CORES_FILE
                    | CORES_V2_FILE
                    | CORES_V3_FILE
                    | PATCHES_FILE
            ) {
                contents.insert(file.path.as_str(), bytes);
            }
        }
        let required = |name: &str| {
            contents
                .get(name)
                .ok_or_else(|| format!("SHINKI_EMU_METADATA_CACHE_INVALID: {name}"))
        };
        let compatibility_file = if contents.contains_key(COMPATIBILITY_V5_FILE) {
            COMPATIBILITY_V5_FILE
        } else {
            COMPATIBILITY_FILE
        };
        let compatibility = parse_compatibility_database(required(compatibility_file)?)
            .map_err(|error| error.to_string())?;
        let presets =
            parse_preset_database(required(PRESETS_FILE)?).map_err(|error| error.to_string())?;
        let runtime_cores = if !contents.contains_key(CORES_V2_FILE)
            && !contents.contains_key(CORES_V3_FILE)
            && shinki_emu_metadata::parse_unique_json(required(CORES_FILE)?)
                .ok()
                .is_some_and(|value| value["schema"] == shinki_emu_metadata::CORE_REPOSITORY_SCHEMA)
        {
            let repository =
                parse_core_repository(required(CORES_FILE)?).map_err(|e| e.to_string())?;
            for entry in &repository.entries {
                entry
                    .validate_official(entry.repo.as_deref().unwrap_or_default())
                    .map_err(|e| e.to_string())?;
            }
            Some(repository)
        } else {
            None
        };
        let cores = if runtime_cores.is_some() {
            CoreCatalog {
                schema: CORE_CATALOG_SCHEMA_VERSION.into(),
                entries: Vec::new(),
            }
        } else {
            let (file, schema) = if contents.contains_key(CORES_V3_FILE) {
                (CORES_V3_FILE, CORE_CATALOG_SCHEMA_VERSION)
            } else if contents.contains_key(CORES_V2_FILE) {
                (CORES_V2_FILE, CORE_CATALOG_V2_SCHEMA_VERSION)
            } else {
                (CORES_FILE, LEGACY_CORE_CATALOG_SCHEMA_VERSION)
            };
            let cores = parse_core_catalog(required(file)?).map_err(|e| e.to_string())?;
            if cores.schema != schema {
                return Err(format!("SHINKI_EMU_METADATA_CACHE_INVALID: {file}"));
            }
            cores
        };
        let patches = shinki_emu_metadata::parse_patch_catalog(required(PATCHES_FILE)?)
            .map_err(|error| error.to_string())?;
        for patch in &patches.entries {
            if index
                .file(&format!("patches/{}", patch.recipe.script))
                .is_none()
            {
                return Err("SHINKI_EMU_METADATA_CACHE_RECIPE_MISSING".into());
            }
        }
        Ok(Self {
            root: root.to_owned(),
            source,
            index,
            compatibility,
            presets,
            cores,
            runtime_cores,
            patches,
        })
    }

    /// `path → sha256` of the files present in this catalog's directory.
    pub(crate) fn cached_files(&self) -> BTreeMap<String, String> {
        self.index
            .files
            .iter()
            .map(|file| (file.path.clone(), file.sha256.clone()))
            .collect()
    }

    pub(crate) fn patch_directory(&self) -> PathBuf {
        self.root.join(PATCH_DIRECTORY)
    }
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn indexed_path(root: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(root.to_owned(), |path, part| path.join(part))
}

fn read_bounded(path: &Path) -> Result<Vec<u8>, String> {
    let metadata = fs::metadata(path).map_err(|_| "SHINKI_EMU_METADATA_CACHE_READ".to_owned())?;
    if !metadata.is_file() || metadata.len() > MAX_METADATA_FILE_BYTES {
        return Err("SHINKI_EMU_METADATA_CACHE_READ".into());
    }
    fs::read(path).map_err(|_| "SHINKI_EMU_METADATA_CACHE_READ".into())
}

pub(crate) fn bundled_directory() -> Option<PathBuf> {
    Some(shinki_emu_manager::platform::bundled_resource_dir()?.join(METADATA_DIRECTORY))
}

fn load_optional(root: &Path, source: MetadataSource) -> Option<MetadataCatalog> {
    if !root.join(METADATA_INDEX_FILE).is_file() {
        return None;
    }
    match MetadataCatalog::load(root, source) {
        Ok(catalog) => Some(catalog),
        Err(error) => {
            tracing::warn!(
                event = "shinki.emu.metadata.cache_rejected",
                source = ?source,
                diagnostic_code = %error
            );
            None
        }
    }
}

/// The synchronized cache wins when it is at least as new as the bundled one.
pub(crate) fn select_catalog(data_dir: &Path, bundled: Option<&Path>) -> Option<MetadataCatalog> {
    let synchronized = load_optional(
        &data_dir.join(RUNTIME_DIRECTORY),
        MetadataSource::Synchronized,
    )
    .filter(|catalog| catalog.runtime_cores.is_some())
    .or_else(|| {
        load_optional(
            &data_dir.join(METADATA_DIRECTORY),
            MetadataSource::Synchronized,
        )
    });
    let bundled = bundled.and_then(|root| load_optional(root, MetadataSource::Bundled));
    match (synchronized, bundled) {
        (Some(synchronized), Some(bundled))
            if bundled.index.generated_at_unix_ms > synchronized.index.generated_at_unix_ms =>
        {
            Some(bundled)
        }
        (Some(synchronized), _) => Some(synchronized),
        (None, bundled) => bundled,
    }
}

fn remove_directory(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

fn cache_write(_: io::Error) -> String {
    "SHINKI_EMU_METADATA_CACHE_WRITE".into()
}

/// Write a synchronized index into `metadata.staging/`, verify it as a whole
/// and swap it in for `<data_dir>/metadata/`. Files not downloaded are copied
/// from `current`. On any failure the previous cache stays in place.
#[cfg(test)]
pub(crate) fn store_synchronized(
    data_dir: &Path,
    current: Option<&MetadataCatalog>,
    index: &MetadataIndex,
    files: Vec<(String, Vec<u8>)>,
) -> Result<MetadataCatalog, String> {
    store_snapshot(data_dir, current, index, files, false)
}

pub(crate) fn store_runtime(
    data_dir: &Path,
    current: Option<&MetadataCatalog>,
    index: &MetadataIndex,
    files: Vec<(String, Vec<u8>)>,
) -> Result<MetadataCatalog, String> {
    store_snapshot(data_dir, current, index, files, true)
}

fn store_snapshot(
    data_dir: &Path,
    current: Option<&MetadataCatalog>,
    index: &MetadataIndex,
    files: Vec<(String, Vec<u8>)>,
    runtime: bool,
) -> Result<MetadataCatalog, String> {
    let (directory, staging, previous) = if runtime {
        (RUNTIME_DIRECTORY, RUNTIME_STAGING, RUNTIME_PREVIOUS)
    } else {
        (METADATA_DIRECTORY, STAGING_DIRECTORY, PREVIOUS_DIRECTORY)
    };
    let staging = data_dir.join(staging);
    remove_directory(&staging).map_err(cache_write)?;
    let result = (|| {
        fs::create_dir_all(&staging).map_err(cache_write)?;
        let mut downloaded: BTreeMap<String, Vec<u8>> = files.into_iter().collect();
        let reusable = current
            .map(MetadataCatalog::cached_files)
            .unwrap_or_default();
        for file in &index.files {
            let bytes = match downloaded.remove(&file.path) {
                Some(bytes) => bytes,
                None => match current.filter(|_| reusable.get(&file.path) == Some(&file.sha256)) {
                    Some(catalog) => read_bounded(&indexed_path(&catalog.root, &file.path))?,
                    None => {
                        return Err(format!("SHINKI_EMU_METADATA_HASH_MISMATCH: {}", file.path));
                    }
                },
            };
            let destination = indexed_path(&staging, &file.path);
            if let Some(parent) = destination.parent() {
                fs::create_dir_all(parent).map_err(cache_write)?;
            }
            fs::write(&destination, bytes).map_err(cache_write)?;
        }
        let encoded =
            serde_json::to_vec(index).map_err(|_| "SHINKI_EMU_METADATA_CACHE_WRITE".to_owned())?;
        fs::write(staging.join(METADATA_INDEX_FILE), encoded).map_err(cache_write)?;
        let catalog = MetadataCatalog::load(&staging, MetadataSource::Synchronized)?;
        if catalog.runtime_cores.is_some() != runtime {
            return Err("SHINKI_EMU_METADATA_CACHE_WRONG_GENERATION".into());
        }
        Ok(catalog)
    })();
    let mut catalog = match result {
        Ok(catalog) => catalog,
        Err(error) => {
            let _ = remove_directory(&staging);
            return Err(error);
        }
    };
    let target = data_dir.join(directory);
    let previous = data_dir.join(previous);
    let swapped = (|| {
        remove_directory(&previous)?;
        let had_previous = target.exists();
        if had_previous {
            fs::rename(&target, &previous)?;
        }
        if let Err(error) = fs::rename(&staging, &target) {
            if had_previous {
                fs::rename(&previous, &target)?;
            }
            return Err(error);
        }
        remove_directory(&previous)
    })();
    if let Err(error) = swapped {
        let _ = remove_directory(&staging);
        return Err(cache_write(error));
    }
    catalog.root = target;
    Ok(catalog)
}

#[cfg(test)]
#[path = "metadata_cache_tests.rs"]
pub(crate) mod tests;
