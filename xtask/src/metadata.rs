use crate::cores::Inventory;
use anyhow::{Context, Result, anyhow, ensure};
use clap::{Subcommand, ValueEnum};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use shinki_emu_metadata::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
};

pub const DEFAULT_METADATA_REPO: &str = "Project-Shinkirou/shinki-metadata";
pub const METADATA_DIR_ENV: &str = "SHINKI_EMU_METADATA_DIR";

pub fn resolve_metadata_root(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(root) = explicit {
        return Ok(root.to_path_buf());
    }
    if let Some(env_dir) = std::env::var_os(METADATA_DIR_ENV)
        && !env_dir.is_empty()
    {
        return Ok(PathBuf::from(env_dir));
    }
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask repository root");
    for candidate in [
        repo_root.join("../shinki-metadata"),
        repo_root.join(".work/shinki-metadata"),
    ] {
        if candidate.is_dir() {
            return Ok(candidate);
        }
    }
    Err(anyhow!(
        "metadata repository not found; pass --root <path>, set {METADATA_DIR_ENV}, or clone https://github.com/{DEFAULT_METADATA_REPO} alongside ShinkiEMU"
    ))
}

#[derive(Debug, Subcommand)]
pub enum MetadataCommand {
    Schema {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    Validate {
        #[arg(long)]
        root: Option<PathBuf>,
    },
    Build {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Build the v2 runtime feed, without publishing legacy core packages.
    BuildRuntime {
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// Resolve an installable published core without downloading or publishing it.
    ResolveCore {
        #[arg(long)]
        plugin_id: String,
        #[arg(long)]
        platform: String,
        #[arg(long)]
        abi: String,
        #[arg(long)]
        root: Option<PathBuf>,
    },
    Intake {
        #[arg(long, value_enum)]
        kind: IntakeKind,
        #[arg(long, default_value = DEFAULT_METADATA_REPO)]
        repo: String,
        #[arg(long)]
        event: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        root: Option<PathBuf>,
    },
}
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum IntakeKind {
    Compatibility,
    Patch,
}
pub fn run(cmd: MetadataCommand) -> Result<()> {
    match cmd {
        MetadataCommand::Schema { out } => {
            let out = match out {
                Some(path) => path,
                None => resolve_metadata_root(None)?.join("schema"),
            };
            fs::create_dir_all(&out)?;
            for (name, schema) in metadata_json_schemas() {
                fs::write(out.join(name), pretty(&schema)?)?;
            }
            Ok(())
        }
        MetadataCommand::Validate { root } => {
            let root = resolve_metadata_root(root.as_deref())?;
            let catalog = runtime_catalog(&root)?;
            collect_snapshot(&root, 0, true, &catalog, false)?;
            collect_snapshot(&root, 0, false, &catalog, true)?;
            Ok(())
        }
        MetadataCommand::ResolveCore {
            plugin_id,
            platform,
            abi,
            root,
        } => {
            let root = resolve_metadata_root(root.as_deref())?;
            let files = collect(&root, 0, true)?;
            let catalog = parse_core_catalog(
                files
                    .get("cores-v3.json")
                    .unwrap_or(&files["cores-v2.json"]),
            )?;
            let entry = catalog
                .latest(&plugin_id, &platform, &abi)
                .context("no published core matches plugin/platform/ABI")?;
            println!("{}", serde_json::to_string(entry)?);
            Ok(())
        }
        MetadataCommand::Build { out, root } => build_snapshot(&out, root.as_deref(), false),
        MetadataCommand::BuildRuntime { out, root } => build_snapshot(&out, root.as_deref(), true),
        MetadataCommand::Intake {
            kind,
            repo,
            event,
            out,
            root,
        } => intake::intake_with_root(kind, &repo, &event, &out, root.as_deref()),
    }
}

fn build_snapshot(out: &Path, root: Option<&Path>, runtime: bool) -> Result<()> {
    let root = resolve_metadata_root(root)?;
    let (commit, timestamp) = revision(&root)?;
    let mut files = if runtime {
        collect_runtime(&root, timestamp, true)?
    } else {
        collect(&root, timestamp, true)?
    };
    let index = MetadataIndex {
        schema: METADATA_INDEX_SCHEMA_VERSION.into(),
        generated_at_unix_ms: timestamp,
        source_commit: commit,
        files: files
            .iter()
            .map(|(p, b)| IndexedFile {
                path: p.clone(),
                sha256: digest(b),
                size: b.len() as u64,
            })
            .collect(),
    };
    index.validate()?;
    files.insert("index.json".into(), pretty(&index)?);
    write_new_tree(out, &files)
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RuntimeProducer {
    repo: String,
}

fn reviewed_producers(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut producers = BTreeMap::new();
    for (path, producer) in entries::<RuntimeProducer>(root, "engines/producers")? {
        ensure!(
            official_repo_name(&producer.repo).is_some(),
            "invalid producer repository: {path}"
        );
        let id = path
            .strip_prefix("engines/producers/")
            .and_then(|name| name.strip_suffix(".json"))
            .filter(|id| is_core_id(id))
            .context("invalid runtime producer path")?;
        ensure!(
            producers.insert(id.to_owned(), producer.repo).is_none(),
            "duplicate producer: {path}"
        );
    }
    Ok(producers)
}

// V3 packages may introduce logical engines before a Manager release.
// Resolve metadata references without adding new rows to the archived feed.
fn current_release_ids(root: &Path) -> Result<BTreeSet<String>> {
    let mut ids = BTreeSet::new();
    let producers = reviewed_producers(root)?;
    for (path, row) in entries::<RuntimeRelease>(root, "engines/catalog-v3")? {
        let repo = producers
            .get(&row.plugin_id)
            .with_context(|| format!("no reviewed producer: {path}"))?;
        row.validate_official(repo)
            .with_context(|| format!("invalid current release: {path}"))?;
        ensure!(
            path == format!(
                "engines/catalog-v3/{}/{}/{}.json",
                row.plugin_id, row.platform, row.version
            ),
            "current release path/content mismatch: {path}"
        );
        ids.insert(row.plugin_id);
        ids.extend(
            row.runtime
                .implementations
                .into_iter()
                .map(|item| item.plugin_id),
        );
    }
    Ok(ids)
}

fn runtime_catalog(root: &Path) -> Result<CoreRepository> {
    let producers = reviewed_producers(root)?;
    let mut catalog = CoreRepository {
        schema: CORE_REPOSITORY_SCHEMA.into(),
        entries: Vec::new(),
    };
    for (path, row) in entries::<RuntimeRelease>(root, "engines/runtime-cores")? {
        let repo = producers
            .get(&row.plugin_id)
            .with_context(|| format!("no reviewed producer: {path}"))?;
        row.validate_archived_native(repo)
            .with_context(|| format!("invalid official release: {path}"))?;
        ensure!(
            path == format!(
                "engines/runtime-cores/{}/{}/{}.json",
                row.plugin_id, row.platform, row.version
            ),
            "runtime release path/content mismatch: {path}"
        );
        catalog.entries.push(row);
    }
    catalog.validate_archived_native()?;
    Ok(catalog)
}
fn pretty(value: &impl Serialize) -> Result<Vec<u8>> {
    let mut b = serde_json::to_vec_pretty(value)?;
    b.push(b'\n');
    Ok(b)
}
fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
fn read(path: &Path) -> Result<Vec<u8>> {
    let m = fs::symlink_metadata(path).with_context(|| format!("reading {}", path.display()))?;
    ensure!(
        m.is_file() && !m.file_type().is_symlink() && !reparse(&m),
        "not a regular file: {}",
        path.display()
    );
    ensure!(
        m.len() <= MAX_METADATA_FILE_BYTES,
        "file exceeds 8 MiB: {}",
        path.display()
    );
    let b = fs::read(path)?;
    ensure!(
        b.len() as u64 <= MAX_METADATA_FILE_BYTES,
        "file grew past limit"
    );
    Ok(b)
}
#[cfg(windows)]
fn reparse(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes() & 0x400 != 0
}
#[cfg(not(windows))]
fn reparse(_: &fs::Metadata) -> bool {
    false
}
fn decode<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_value(parse_unique_json(&read(path)?)?)?)
}
fn walk(root: &Path, relative: &str, out: &mut Vec<String>) -> Result<()> {
    let dir = root.join(relative);
    if !dir.exists() {
        return Ok(());
    }
    let m = fs::symlink_metadata(&dir)?;
    ensure!(
        m.is_dir() && !m.file_type().is_symlink() && !reparse(&m),
        "unsafe directory: {}",
        dir.display()
    );
    for e in fs::read_dir(dir)? {
        let e = e?;
        let name = e
            .file_name()
            .into_string()
            .map_err(|_| anyhow!("non-Unicode path"))?;
        if name == ".gitkeep" {
            continue;
        }
        let p = if relative.is_empty() {
            name
        } else {
            format!("{relative}/{name}")
        };
        ensure!(is_safe_metadata_relative_path(&p), "unsafe path: {p}");
        let m = fs::symlink_metadata(e.path())?;
        ensure!(
            !m.file_type().is_symlink() && !reparse(&m),
            "links forbidden: {p}"
        );
        if m.is_dir() {
            walk(root, &p, out)?;
        } else {
            ensure!(m.is_file(), "special file: {p}");
            out.push(p);
        }
        ensure!(out.len() <= 4096, "too many metadata files");
    }
    out.sort();
    Ok(())
}
fn entries<T: DeserializeOwned>(root: &Path, dir: &str) -> Result<Vec<(String, T)>> {
    let mut paths = Vec::new();
    walk(root, dir, &mut paths)?;
    paths
        .into_iter()
        .map(|p| {
            ensure!(p.ends_with(".json"), "unexpected entry: {p}");
            let v = decode(&root.join(&p))?;
            Ok((p, v))
        })
        .collect()
}
fn compat_path(e: &CompatibilityEntry) -> String {
    format!(
        "compatibility/entries/{}/{}/{}/{}-{}-{}.json",
        e.vn_id, e.release_id, e.emulator, e.platform, e.architecture, e.variant
    )
}
fn publication_inventory() -> Result<Inventory> {
    // The inventory belongs to xtask's checkout, not an input supplied via --root.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask repository root");
    Inventory::load(root).context("loading the metadata publication core inventory")
}
fn collect(root: &Path, timestamp: i64, schemas: bool) -> Result<BTreeMap<String, Vec<u8>>> {
    collect_snapshot(root, timestamp, schemas, &runtime_catalog(root)?, false)
}

fn collect_runtime(
    root: &Path,
    timestamp: i64,
    schemas: bool,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let catalog = runtime_catalog(root)?;
    collect_snapshot(root, timestamp, schemas, &catalog, true)
}

fn collect_snapshot(
    root: &Path,
    timestamp: i64,
    schemas: bool,
    runtime: &CoreRepository,
    publish_runtime: bool,
) -> Result<BTreeMap<String, Vec<u8>>> {
    let metadata_root = fs::symlink_metadata(root)?;
    ensure!(
        metadata_root.is_dir()
            && !metadata_root.file_type().is_symlink()
            && !reparse(&metadata_root),
        "metadata root must be a real directory"
    );
    let mut native_reports_only = false;
    if schemas {
        let mut paths = Vec::new();
        walk(root, "schema", &mut paths)?;
        let expected = metadata_json_schemas();
        ensure!(
            paths.len() == expected.len(),
            "schema set differs; run cargo xtask metadata schema"
        );
        for (name, schema) in expected {
            let actual = decode::<Value>(&root.join("schema").join(&name))?;
            // Rebuilding an old pin must still check the entire native-only schema.
            let historical = name == "compatibility.v5.schema.json"
                && actual
                    == serde_json::from_str::<Value>(include_str!(
                        "metadata/compatibility-native-v5.schema.json"
                    ))?;
            native_reports_only |= historical;
            ensure!(
                actual == schema || historical,
                "stale schema; run cargo xtask metadata schema"
            );
        }
    }
    let inventory = publication_inventory()?;
    let current_ids = current_release_ids(root)?;
    let runtime_ids: BTreeSet<&str> = runtime
        .entries
        .iter()
        .flat_map(|row| {
            std::iter::once(row.plugin_id.as_str()).chain(
                row.runtime
                    .implementations
                    .iter()
                    .map(|item| item.plugin_id.as_str()),
            )
        })
        .collect();
    let check_plugin = |id: &str| -> Result<bool> {
        match inventory.core_for_plugin(id) {
            Ok(_) => Ok(true),
            Err(_) if runtime_ids.contains(id) || current_ids.contains(id) => Ok(publish_runtime),
            Err(error) => Err(error),
        }
    };
    let mut compatibility = CompatibilityDatabase {
        schema: COMPATIBILITY_SCHEMA_VERSION.into(),
        generated_at_unix_ms: timestamp,
        entries: Vec::new(),
    };
    for (path, e) in entries::<CompatibilityEntry>(root, "compatibility/entries")? {
        e.validate()?;
        ensure!(
            !native_reports_only || e.platform != "web",
            "Web report requires updated v5 schema"
        );
        if !check_plugin(&e.emulator)? {
            continue;
        }
        ensure!(
            path == compat_path(&e),
            "compatibility path/content mismatch: {path}"
        );
        // The v3 snapshot owns Web reports. Historical clients reject new platforms.
        if e.platform != "web" {
            compatibility.entries.push(e);
        }
    }
    compatibility.validate()?;
    let legacy_compatibility = CompatibilityDatabase {
        schema: LEGACY_COMPATIBILITY_SCHEMA_VERSION.into(),
        generated_at_unix_ms: timestamp,
        entries: compatibility
            .entries
            .iter()
            .filter(|entry| {
                entry
                    .emulator_version
                    .as_deref()
                    .is_none_or(|version| version.chars().count() <= 64)
            })
            .cloned()
            .collect(),
    };
    legacy_compatibility.validate()?;
    let mut presets = PresetDatabase {
        schema: PRESET_DATABASE_SCHEMA_VERSION.into(),
        entries: Vec::new(),
    };
    for (path, p) in entries::<Preset>(root, "engines/presets")? {
        p.validate()?;
        if !check_plugin(&p.emulator)? {
            continue;
        }
        ensure!(
            path == format!(
                "engines/presets/{}/{}/{}.json",
                p.vn_id, p.release_id, p.emulator
            ),
            "preset path/content mismatch: {path}"
        );
        presets.entries.push(p);
    }
    presets.validate()?;
    let mut cores = CoreCatalog {
        schema: CORE_CATALOG_SCHEMA_VERSION.into(),
        entries: Vec::new(),
    };
    for (path, c) in entries::<CoreCatalogEntry>(root, "engines/cores")? {
        inventory.core(&c.plugin_id)?;
        ensure!(
            path == format!(
                "engines/cores/{}/{}/{}.json",
                c.plugin_id, c.platform, c.version
            ),
            "core path/content mismatch: {path}"
        );
        cores.entries.push(c);
    }
    cores.validate()?;
    // Keep old Managers on monorepo releases. Only add an indexed v3 when it
    // carries separate-repository entries that the previous schemas cannot read.
    let separate = cores
        .entries
        .iter()
        .any(|entry| !entry.url.starts_with(LEGACY_CORE_RELEASE_URL_PREFIX));
    let cores_v3 = if separate {
        let bytes = pretty(&cores)?;
        cores
            .entries
            .retain(|entry| entry.url.starts_with(LEGACY_CORE_RELEASE_URL_PREFIX));
        Some(bytes)
    } else {
        None
    };
    cores.schema = CORE_CATALOG_V2_SCHEMA_VERSION.into();
    let cores_v2 = pretty(&cores)?;
    cores.entries.retain(|entry| entry.identity.is_none());
    cores.schema = LEGACY_CORE_CATALOG_SCHEMA_VERSION.into();
    let mut patches = PatchCatalog {
        schema: PATCH_CATALOG_SCHEMA_VERSION.into(),
        entries: Vec::new(),
    };
    for (path, mut p) in entries::<PatchCatalogEntry>(root, "patches/entries")? {
        p.validate()?;
        p.emulators = p
            .emulators
            .into_iter()
            .map(|id| check_plugin(&id).map(|keep| keep.then_some(id)))
            .collect::<Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect();
        if p.emulators.is_empty() {
            continue;
        }
        ensure!(
            path == format!("patches/entries/{}.json", p.id),
            "patch path/content mismatch: {path}"
        );
        patches.entries.push(p);
    }
    patches.validate()?;
    for preset in &presets.entries {
        if let Some(id) = &preset.patch {
            ensure!(
                patches.entries.iter().any(|p| p.id == *id
                    && p.emulators.contains(&preset.emulator)
                    && p.releases
                        .iter()
                        .any(|release| release.vn_id == preset.vn_id
                            && release.release_id == preset.release_id)),
                "preset references missing or inapplicable recipe: {id}"
            );
        }
    }
    let mut files = BTreeMap::from([
        ("compatibility.json".into(), pretty(&legacy_compatibility)?),
        ("compatibility-v5.json".into(), pretty(&compatibility)?),
        ("presets.json".into(), pretty(&presets)?),
        ("cores.json".into(), pretty(&cores)?),
        ("cores-v2.json".into(), cores_v2),
        ("patches-v2.json".into(), pretty(&patches)?),
        (
            "patches.json".into(),
            read(&root.join("legacy/patches.json"))?,
        ),
        (
            "patches/catalog.json".into(),
            read(&root.join("legacy/patches/catalog.json"))?,
        ),
    ]);
    if publish_runtime {
        files.remove("cores-v2.json");
        files.insert("cores.json".into(), pretty(runtime)?);
    } else if let Some(cores_v3) = cores_v3 {
        files.insert("cores-v3.json".into(), cores_v3);
    }
    let mut script_paths = Vec::new();
    walk(root, "patches", &mut script_paths)?;
    for path in script_paths {
        if path.ends_with(".luau") {
            files.insert(path.clone(), read(&root.join(path))?);
        }
    }
    let mut legacy_scripts = Vec::new();
    walk(root, "legacy/patches", &mut legacy_scripts)?;
    for path in legacy_scripts {
        if let Some(relative) = path.strip_prefix("legacy/patches/")
            && path.ends_with(".luau")
        {
            files.insert(
                format!("patches/legacy/{relative}"),
                read(&root.join(&path))?,
            );
        }
    }
    for p in &patches.entries {
        ensure!(
            files.contains_key(&format!("patches/{}", p.recipe.script)),
            "missing recipe script: {}",
            p.recipe.script
        );
        let manifest = format!(
            "patches/{}.patch.json",
            p.recipe
                .script
                .strip_suffix(".luau")
                .expect("validated recipe suffix")
        );
        ensure!(
            files.insert(manifest, pretty(&p.releases)?).is_none(),
            "duplicate recipe manifest"
        );
    }
    let mut case_paths = BTreeSet::new();
    for path in files.keys() {
        ensure!(
            case_paths.insert(path.to_ascii_lowercase()),
            "case-colliding path: {path}"
        );
    }
    ensure!(
        files.len() <= 4096
            && files.values().map(|b| b.len() as u64).sum::<u64>() <= MAX_METADATA_TOTAL_BYTES,
        "snapshot exceeds bounds"
    );
    ensure!(
        files
            .values()
            .all(|b| b.len() as u64 <= MAX_METADATA_FILE_BYTES),
        "generated file exceeds 8 MiB"
    );
    Ok(files)
}
fn revision(root: &Path) -> Result<(String, i64)> {
    let o = Command::new("git")
        .args(["log", "-1", "--format=%H%n%ct"])
        .current_dir(root)
        .output()?;
    ensure!(o.status.success(), "cannot read source revision");
    let text = String::from_utf8(o.stdout)?;
    let mut lines = text.lines();
    let commit = lines.next().context("missing commit")?.to_owned();
    let time: i64 = lines.next().context("missing commit time")?.parse()?;
    ensure!(time >= 0, "negative source timestamp");
    Ok((
        commit,
        time.checked_mul(1000).context("timestamp overflow")?,
    ))
}
/// Creates the root exclusively. Failure removes only files created by this call.
fn write_new_tree(out: &Path, files: &BTreeMap<String, Vec<u8>>) -> Result<()> {
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(out)
        .with_context(|| format!("output must be a new directory: {}", out.display()))?;
    let mut written = Vec::new();
    let mut dirs = BTreeSet::new();
    let result = (|| -> Result<()> {
        for (name, bytes) in files {
            ensure!(is_safe_metadata_relative_path(name), "unsafe output path");
            let path = out.join(name);
            let mut parent = path.parent().unwrap();
            let mut parents = Vec::new();
            while parent != out {
                parents.push(parent.to_path_buf());
                parent = parent.parent().context("invalid output")?;
            }
            for dir in parents.into_iter().rev() {
                if !dirs.contains(&dir) {
                    fs::create_dir(&dir)?;
                    dirs.insert(dir);
                }
            }
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)?;
            written.push(path);
            f.write_all(bytes)?;
            f.sync_all()?;
        }
        Ok(())
    })();
    if result.is_err() {
        for path in written.into_iter().rev() {
            let _ = fs::remove_file(path);
        }
        for dir in dirs.into_iter().rev() {
            let _ = fs::remove_dir(dir);
        }
        let _ = fs::remove_dir(out);
    }
    result
}
mod intake;
#[cfg(test)]
use intake::intake;

#[cfg(test)]
mod tests {
    use super::*;
    fn root(path: &Path) {
        fs::create_dir_all(path.join("schema")).unwrap();
        for (n, s) in metadata_json_schemas() {
            fs::write(path.join("schema").join(n), pretty(&s).unwrap()).unwrap();
        }
        fs::create_dir_all(path.join("legacy/patches")).unwrap();
        fs::write(
            path.join("legacy/patches.json"),
            br#"{"schema":"shinki.emu.patches.v1","entries":[]}"#,
        )
        .unwrap();
        fs::write(path.join("legacy/patches/catalog.json"), b"[]").unwrap();
    }

    #[test]
    fn runtime_release_requires_its_reviewed_repository_and_stays_out_of_v1() {
        let temp = crate::temporary::directory().unwrap();
        let root_path = temp.path();
        root(root_path);
        let legacy = collect(root_path, 0, true).unwrap();
        let relative = "engines/runtime-cores/demo.fvp/windows-x86_64/1.0.0.json";
        let release = root_path.join(relative);
        fs::create_dir_all(release.parent().unwrap()).unwrap();
        let repository = "https://github.com/Project-Shinkirou/demo";
        let row = json!({
            "plugin_id":"demo.fvp", "version":"1.0.0", "abi":"shinki.emu.native.c.v3",
            "platform":"windows-x86_64", "url":format!("{repository}/releases/download/1.0.0/demo.zip"),
            "size":1, "sha256":"a".repeat(64), "license":"MIT", "release_tag":"1.0.0", "repo":repository,
            "runtime":{"display_name":"Demo", "target":"x86_64-pc-windows-msvc", "android_context":"optional",
                       "implementations":[{"plugin_id":"demo.fvp.alt", "family_id":"fvp"}]}
        });
        fs::write(&release, pretty(&row).unwrap()).unwrap();
        assert!(
            collect_runtime(root_path, 0, true)
                .unwrap_err()
                .to_string()
                .contains("no reviewed producer")
        );
        let producer = root_path.join("engines/producers/demo.fvp.json");
        fs::create_dir_all(producer.parent().unwrap()).unwrap();
        fs::write(
            &producer,
            pretty(&json!({"repo":"https://github.com/Project-Shinkirou/other"})).unwrap(),
        )
        .unwrap();
        assert!(
            collect_runtime(root_path, 0, true)
                .unwrap_err()
                .to_string()
                .contains("invalid official release")
        );
        fs::write(&producer, pretty(&json!({"repo":repository})).unwrap()).unwrap();
        let runtime = collect_runtime(root_path, 0, true).unwrap();
        let catalog: CoreRepository = serde_json::from_slice(&runtime["cores.json"]).unwrap();
        catalog.validate_archived_native().unwrap();
        assert!(parse_core_repository(&runtime["cores.json"]).is_err());
        assert!(parse_catalog_for(&runtime["cores.json"], "x86_64-pc-windows-msvc").is_err());
        let mut incompatible = catalog.clone();
        incompatible.entries[0].abi = "shinki.emu.native.c.v4".into();
        assert!(incompatible.validate_archived_native().is_err());
        assert_eq!(catalog.entries[0].plugin_id, "demo.fvp");
        assert!(!runtime.contains_key("cores-v2.json"));
        // Runtime-only packages and implementations can receive compatibility
        // reports without adding either ID to the Manager build inventory.
        let inventory = publication_inventory().unwrap();
        let logical = &catalog.entries[0].runtime.implementations[0].plugin_id;
        assert!(inventory.core_for_plugin("demo.fvp").is_err());
        assert!(inventory.core_for_plugin(logical).is_err());
        let issue = root_path.join("issue.json");
        event(&issue, "windows", logical);
        let out = root_path.join("intake");
        intake::intake_with_root(
            IntakeKind::Compatibility,
            DEFAULT_METADATA_REPO,
            &issue,
            &out,
            Some(root_path),
        )
        .unwrap();
        let path = "compatibility/entries/v1/r2/demo.fvp.alt/windows-x86_64-desktop.json";
        fs::create_dir_all(root_path.join(path).parent().unwrap()).unwrap();
        fs::copy(out.join("files").join(path), root_path.join(path)).unwrap();
        let runtime = collect_runtime(root_path, 0, true).unwrap();
        let db = parse_compatibility_database(&runtime["compatibility.json"]).unwrap();
        assert_eq!(db.entries[0].emulator, *logical);
        assert_eq!(legacy, collect(root_path, 0, true).unwrap());
    }

    #[test]
    fn current_catalog_references_require_review_and_do_not_rewrite_archived_releases() {
        let temp = crate::temporary::directory().unwrap();
        let base = temp.path();
        root(base);
        let path = base.join("engines/catalog-v3/demo.engine/windows-x86_64/1.0.0.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let repo = "https://github.com/Project-Shinkirou/demo";
        let release = json!({
            "plugin_id":"demo.engine", "version":"1.0.0", "abi":"shinki.emu.native.c.v4",
            "platform":"windows-x86_64","url":format!("{repo}/releases/download/1.0.0/demo.zip"),
            "repo":repo,"size":1,"sha256":"a".repeat(64),"license":"MIT","release_tag":"1.0.0",
            "runtime":{"display_name":"Demo","target":"x86_64-pc-windows-msvc","android_context":"optional",
                       "implementations":[{"plugin_id":"demo.child","family_id":"demo"}]}
        });
        fs::write(&path, pretty(&release).unwrap()).unwrap();
        assert!(current_release_ids(base).is_err());
        let producer = base.join("engines/producers/demo.engine.json");
        fs::create_dir_all(producer.parent().unwrap()).unwrap();
        fs::write(&producer, pretty(&json!({"repo":repo})).unwrap()).unwrap();
        let ids = current_release_ids(base).unwrap();
        assert!(ids.contains("demo.child") && ids.contains("demo.engine"));
        assert!(runtime_catalog(base).unwrap().entries.is_empty());
        fs::write(
            &producer,
            pretty(&json!({"repo":format!("{repo}-wrong")})).unwrap(),
        )
        .unwrap();
        assert!(current_release_ids(base).is_err());
    }

    fn event(path: &Path, platform: &str, core: &str) {
        let body = format!(
            "### VNDB vID\r\n\r\nv1\r\n### VNDB rID\r\nr2\r\n### Core\r\n{core}\r\n### Status\r\nflawed\r\n### Platform\r\n{platform}\r\n### Architecture\r\nx86_64\r\n### Variant\r\ndesktop\r\n### Core version\r\n0.1.0\r\n### Manager version\r\n0.1.0\r\n### Notes / reproduction\r\n_No response_\r\n"
        );
        fs::write(
            path,
            pretty(
                &json!({"issue":{"number":1,"body":body,"updated_at":"2026-10-24T10:00:00+08:00"}}),
            )
            .unwrap(),
        )
        .unwrap();
    }
    #[test]
    fn intake_roundtrip_keeps_platforms_separate_and_parses_timezone_crlf() {
        let t = crate::temporary::directory().unwrap();
        let r = t.path().join("root");
        root(&r);
        let ev = t.path().join("event.json");
        for platform in ["windows", "linux"] {
            event(&ev, platform, "ReMinori");
            let out = t.path().join(platform);
            intake(IntakeKind::Compatibility, DEFAULT_METADATA_REPO, &ev, &out).unwrap();
            let p = format!("compatibility/entries/v1/r2/ReMinori/{platform}-x86_64-desktop.json");
            fs::create_dir_all(r.join(&p).parent().unwrap()).unwrap();
            fs::copy(out.join("files").join(&p), r.join(&p)).unwrap();
        }
        let files = collect(&r, 0, true).unwrap();
        let db = parse_compatibility_database(&files["compatibility.json"]).unwrap();
        assert_eq!(db.entries.len(), 2);
        assert_eq!(db.entries[0].notes, None);
        assert_eq!(
            db.entries[0].updated_at_unix_ms,
            chrono::DateTime::parse_from_rfc3339("2026-10-24T02:00:00Z")
                .unwrap()
                .timestamp_millis()
        );
    }
    #[test]
    fn split_snapshot_keeps_legacy_catalogs_usable_and_resolves_designated_releases() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let old = CoreCatalogEntry {
            plugin_id: "rfvp".into(),
            display_name: "RFVP".into(),
            family_name: "FVP".into(),
            version: "0.1.0-beta.1".into(),
            abi: "shinki.emu.native.c.v4".into(),
            platform: "windows-x86_64".into(),
            url: format!("{LEGACY_CORE_RELEASE_URL_PREFIX}core-rfvp-0.1.0-beta.1/core.zip"),
            sha256: digest(b"rfvp-old"),
            size: 8,
            license: "MPL-2.0".into(),
            release_tag: "core-rfvp-0.1.0-beta.1".into(),
            identity: None,
        };
        let inventory = crate::cores::Inventory::load(repository).unwrap();
        let identity = inventory
            .core("rfvp")
            .unwrap()
            .identity(repository)
            .unwrap()
            .unwrap();
        let mut new = old.clone();
        new.version = identity.version();
        new.release_tag = format!(
            "{}-shinki-{}",
            identity.upstream.ref_name.trim_start_matches('v'),
            identity.release_sequence
        );
        new.url = format!(
            "{}/releases/download/{}/core.zip",
            identity.adapter.repo, new.release_tag
        );
        new.identity = Some(identity);
        let mut monorepo = new.clone();
        monorepo.platform = "linux-x86_64".into();
        monorepo.release_tag = format!("core-rfvp-{}", new.version);
        monorepo.url = format!(
            "{LEGACY_CORE_RELEASE_URL_PREFIX}{}/core.zip",
            monorepo.release_tag
        );
        let first_party = CoreCatalogEntry {
            plugin_id: "shinki.emu.musica".into(),
            display_name: "Shinki Musica".into(),
            family_name: "Musica".into(),
            version: "0.9.0".into(),
            abi: "shinki.emu.native.c.v4".into(),
            platform: "windows-x86_64".into(),
            url: "https://github.com/Project-Shinkirou/shinki-emu-musica/releases/download/0.9.0/core.zip".into(),
            sha256: digest(b"musica-new"),
            size: 10,
            license: "MIT OR Apache-2.0".into(),
            release_tag: "0.9.0".into(),
            identity: None,
        };
        let temp = crate::temporary::directory().unwrap();
        root(temp.path());
        for entry in [&old, &new, &monorepo, &first_party] {
            let path = temp.path().join(format!(
                "engines/cores/{}/{}/{}.json",
                entry.plugin_id, entry.platform, entry.version
            ));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, pretty(entry).unwrap()).unwrap();
        }
        let report: CompatibilityEntry = serde_json::from_value(json!({
            "vn_id":"v1","release_id":"r1","emulator":"rfvp","status":"boot_only",
            "emulator_version":new.version,"platform":"windows","architecture":"x86_64",
            "variant":"desktop","updated_at_unix_ms":0
        }))
        .unwrap();
        let report_path = temp.path().join(compat_path(&report));
        fs::create_dir_all(report_path.parent().unwrap()).unwrap();
        fs::write(report_path, pretty(&report).unwrap()).unwrap();
        let files = collect(temp.path(), 0, true).unwrap();
        let legacy = parse_core_catalog(&files["cores.json"]).unwrap();
        assert_eq!(legacy.entries, vec![old.clone()]);
        let v2 = parse_core_catalog(&files["cores-v2.json"]).unwrap();
        assert_eq!(v2.entries.len(), 2);
        assert_eq!(v2.latest("rfvp", &old.platform, &old.abi), Some(&old));
        assert_eq!(
            v2.latest("rfvp", &monorepo.platform, &monorepo.abi),
            Some(&monorepo)
        );
        let v3 = parse_core_catalog(&files["cores-v3.json"]).unwrap();
        assert_eq!(v3.entries.len(), 4);
        assert_eq!(v3.latest("rfvp", &old.platform, &old.abi), Some(&new));
        assert!(v3.entries.contains(&old));
        assert!(v3.entries.contains(&first_party));
        let modern_reports = parse_compatibility_database(&files["compatibility-v5.json"]).unwrap();
        assert_eq!(modern_reports.entries, vec![report]);
        let legacy_reports = parse_compatibility_database(&files["compatibility.json"]).unwrap();
        assert_eq!(legacy_reports.schema, LEGACY_COMPATIBILITY_SCHEMA_VERSION);
        assert!(legacy_reports.entries.is_empty());
    }
    #[test]
    fn deterministic_snapshot_and_existing_output_protection() {
        let t = crate::temporary::directory().unwrap();
        let r = t.path().join("root");
        root(&r);
        let a = collect(&r, 123, true).unwrap();
        let b = collect(&r, 123, true).unwrap();
        assert!(!a.contains_key("cores-v3.json"));
        assert_eq!(a, b);
        let out = t.path().join("out");
        write_new_tree(&out, &a).unwrap();
        assert!(
            write_new_tree(
                &out,
                &BTreeMap::from([("cores.json".into(), b"bad".to_vec())])
            )
            .is_err()
        );
        assert_eq!(fs::read(out.join("cores.json")).unwrap(), a["cores.json"]);
        // Exercise the public build path with a real source commit, including index hashes.
        for args in [
            vec!["init"],
            vec!["add", "."],
            vec![
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.org",
                "commit",
                "-m",
                "public fixture",
            ],
        ] {
            assert!(
                Command::new("git")
                    .args(args)
                    .current_dir(&r)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let first = t.path().join("snapshot-a");
        let second = t.path().join("snapshot-b");
        run(MetadataCommand::Build {
            out: first.clone(),
            root: Some(r.clone()),
        })
        .unwrap();
        run(MetadataCommand::Build {
            out: second.clone(),
            root: Some(r.clone()),
        })
        .unwrap();
        let mut paths = Vec::new();
        walk(&first, "", &mut paths).unwrap();
        for path in paths {
            assert_eq!(
                fs::read(first.join(&path)).unwrap(),
                fs::read(second.join(path)).unwrap()
            );
        }
        let index = parse_metadata_index(&fs::read(first.join("index.json")).unwrap()).unwrap();
        let mut actual = Vec::new();
        walk(&first, "", &mut actual).unwrap();
        actual.retain(|p| p != "index.json");
        assert_eq!(
            actual,
            index
                .files
                .iter()
                .map(|f| f.path.clone())
                .collect::<Vec<_>>()
        );
        for f in index.files {
            let bytes = fs::read(first.join(f.path)).unwrap();
            assert_eq!(digest(&bytes), f.sha256);
            assert_eq!(bytes.len() as u64, f.size);
        }

        let core = json!({
            "plugin_id": "unregistered.example",
            "display_name": "Unregistered",
            "family_name": "Minori",
            "version": "0.1.0-beta.3",
            "abi": "shinki.emu.native.c.v4",
            "platform": "windows-x86_64",
            "url": format!("{LEGACY_CORE_RELEASE_URL_PREFIX}core-reminori-0.1.0-beta.3/core.zip"),
            "sha256": digest(b"unregistered"),
            "size": 12,
            "license": "MIT",
            "release_tag": "core-reminori-0.1.0-beta.3"
        });
        let patch = json!({
            "id": "fvp-sakura-cn",
            "title": { "zh-CN": "测试补丁", "en": "Test patch" },
            "version": "1.0.0",
            "emulators": ["rfvp", "unregistered.example"],
            "source_url": "https://example.org/patch",
            "license": "MIT",
            "summary": { "zh-CN": "摘要", "en": "Summary" },
            "recipe": { "script": "fvp-sakura-cn.luau" },
            "releases": [{
                "release_id": "r2",
                "vn_id": "v1",
                "title": { "zh-CN": "盒装版", "en": "Boxed" },
                "edition": "boxed",
                "game_version": null,
                "fingerprints": [{ "path": "game.dat", "size": 1, "sha256": digest(b"x") }]
            }],
            "downloads": []
        });
        let rejected = t.path().join("rejected");
        for (path, value) in [
            (
                "compatibility/entries/v1/r2/unregistered.example/windows-x86_64-desktop.json",
                json!({
                    "vn_id":"v1","release_id":"r2","emulator":"unregistered.example",
                    "status":"flawed","platform":"windows","architecture":"x86_64",
                    "variant":"desktop","updated_at_unix_ms":0
                }),
            ),
            (
                "engines/presets/v1/r2/unregistered.example.json",
                json!({
                    "vn_id":"v1","release_id":"r2","emulator":"unregistered.example",
                    "summary":"A preset","configuration":{}
                }),
            ),
            (
                "engines/cores/unregistered.example/windows-x86_64/0.1.0-beta.3.json",
                core,
            ),
            ("patches/entries/fvp-sakura-cn.json", patch),
        ] {
            let path = r.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, pretty(&value).unwrap()).unwrap();
            let err = run(MetadataCommand::Build {
                out: rejected.clone(),
                root: Some(r.clone()),
            })
            .unwrap_err();
            assert!(
                err.to_string()
                    .contains("unknown core unregistered.example"),
                "{}: {err:#}",
                path.display()
            );
            assert!(!rejected.exists());
            fs::remove_file(path).unwrap();
        }
    }
    #[test]
    fn bundled_release_supports_multiple_works_by_vid_rid_pair() {
        let t = crate::temporary::directory().unwrap();
        let r = t.path().join("root");
        root(&r);
        for (vn_id, emulator) in [("v3144", "ethornell-rs"), ("v28806", "art3m1s-core")] {
            let entry: CompatibilityEntry = serde_json::from_value(json!({
                "vn_id": vn_id,
                "release_id": "r133624",
                "emulator": emulator,
                "status": "completable",
                "platform": "windows",
                "architecture": "x86_64",
                "variant": "desktop",
                "updated_at_unix_ms": 1
            }))
            .unwrap();
            let path = r.join(compat_path(&entry));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, pretty(&entry).unwrap()).unwrap();
            let preset: Preset = serde_json::from_value(json!({
                "vn_id": vn_id,
                "release_id": "r133624",
                "emulator": emulator,
                "summary": "Bundled work preset",
                "configuration": {}
            }))
            .unwrap();
            let preset_path = r.join(format!("engines/presets/{vn_id}/r133624/{emulator}.json"));
            fs::create_dir_all(preset_path.parent().unwrap()).unwrap();
            fs::write(preset_path, pretty(&preset).unwrap()).unwrap();
        }
        let files = collect(&r, 0, true).unwrap();
        let compat = parse_compatibility_database(&files["compatibility-v5.json"]).unwrap();
        assert_eq!(compat.entries.len(), 2);
        assert!(
            compat
                .entry(
                    "v3144",
                    "r133624",
                    "ethornell-rs",
                    "windows",
                    "x86_64",
                    "desktop"
                )
                .is_some()
        );
        assert!(
            compat
                .entry(
                    "v28806",
                    "r133624",
                    "art3m1s-core",
                    "windows",
                    "x86_64",
                    "desktop"
                )
                .is_some()
        );
        let presets = parse_preset_database(&files["presets.json"]).unwrap();
        assert_eq!(presets.entries.len(), 2);
        assert!(presets.preset("v3144", "r133624", "ethornell-rs").is_some());
        assert!(
            presets
                .preset("v28806", "r133624", "art3m1s-core")
                .is_some()
        );
    }
    #[test]
    fn invalid_or_unregistered_core_in_intake_publishes_nothing() {
        let t = crate::temporary::directory().unwrap();
        let ev = t.path().join("event.json");
        let out = t.path().join("out");
        for core in ["../shell", "reminori", "unregistered.example"] {
            event(&ev, "windows", core);
            assert!(
                intake(IntakeKind::Compatibility, DEFAULT_METADATA_REPO, &ev, &out).is_err(),
                "{core}"
            );
            assert!(!out.exists());
        }
    }
}
