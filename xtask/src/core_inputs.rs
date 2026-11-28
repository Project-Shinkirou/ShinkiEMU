//! Authenticated offline inputs from the core producers. The lock is supplied
//! separately from the staged artifacts; producer receipts never grant trust.
use crate::{
    cores::{Core, Inventory},
    package::{self, CorePackage},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lock {
    schema: String,
    receipts: BTreeMap<String, String>,
}

pub(crate) struct Inputs {
    root: PathBuf,
    lock: Lock,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Origin {
    repo: String,
    commit: String,
    target: String,
    manifest_sha256: String,
}

pub(crate) struct CoreInput {
    pub manifest: CorePackage,
    pub commit: String,
    pub library: PathBuf,
    pub files: Vec<(PathBuf, String)>,
}

impl Inputs {
    pub(crate) fn configured() -> Result<bool> {
        let artifacts = env::var_os("SHINKI_EMU_CORE_INPUTS").is_some();
        let lock = env::var_os("SHINKI_EMU_CORE_INPUT_LOCK").is_some();
        ensure!(
            artifacts == lock,
            "set both SHINKI_EMU_CORE_INPUTS and SHINKI_EMU_CORE_INPUT_LOCK"
        );
        Ok(artifacts)
    }

    pub(crate) fn from_environment() -> Result<Self> {
        let root = env::var_os("SHINKI_EMU_CORE_INPUTS")
            .context("set SHINKI_EMU_CORE_INPUTS to the staged core artifacts")?;
        let lock = env::var_os("SHINKI_EMU_CORE_INPUT_LOCK")
            .context("set SHINKI_EMU_CORE_INPUT_LOCK to the reviewed artifact digest lock")?;
        Self::open(root.into(), Path::new(&lock))
    }

    pub(crate) fn open(root: PathBuf, lock: &Path) -> Result<Self> {
        let lock: Lock = read_json(lock)?;
        ensure!(
            lock.schema == "shinki.emu.core-input-lock.v1",
            "unknown core input lock schema"
        );
        Ok(Self { root, lock })
    }

    pub(crate) fn receipt<T: DeserializeOwned>(&self, relative: &str) -> Result<(PathBuf, T)> {
        package::portable(relative)?;
        let expected = self
            .lock
            .receipts
            .get(relative)
            .with_context(|| format!("missing reviewed digest for {relative}"))?;
        let path = self.root.join(relative);
        let receipt = verified_json(&path, expected)?;
        Ok((path, receipt))
    }

    pub(crate) fn core(&self, inv: &Inventory, core: &Core, target: &str) -> Result<CoreInput> {
        let id = &core.id;
        let (receipt, origin): (_, Origin) = self.receipt(&format!("{target}/{id}/origin.json"))?;
        ensure!(origin.target == target, "wrong producer target for {id}");
        ensure!(
            origin.commit.len() == 40
                && origin
                    .commit
                    .bytes()
                    .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')),
            "invalid source revision for {id}"
        );
        let expected = core.identity(&inv.root)?;
        if let Some(identity) = &expected {
            ensure!(
                origin.repo == identity.adapter.repo && origin.commit == identity.adapter.commit,
                "unexpected producer origin for {id}"
            );
        } else {
            ensure!(
                core.attribution.is_none(),
                "missing source identity for {id}"
            );
            let name = id.replace('.', "-");
            ensure!(
                origin.repo == format!("https://github.com/Project-Shinkirou/{name}"),
                "unexpected first-party producer repository for {id}"
            );
        }

        let dir = receipt.parent().context("producer receipt directory")?;
        let manifest: CorePackage = verified_json(&dir.join("core.json"), &origin.manifest_sha256)?;
        ensure!(
            manifest.schema == "shinki.emu.core_package.v1"
                && manifest.abi == shinki_emu_build::ABI
                && manifest.plugin_id == *id
                && manifest.identity == expected,
            "wrong native input manifest for {id}/{target}"
        );
        shinki_emu_metadata::validate_core_version(&manifest.version, manifest.identity.as_ref())?;
        package::portable(&manifest.library)?;
        ensure!(
            !manifest.library.contains('/'),
            "expected a library basename for {id}"
        );
        let library = dir.join(&manifest.library);
        let mut paths = BTreeSet::from(["core.json".to_owned(), "origin.json".to_owned()]);
        let mut files = Vec::with_capacity(manifest.files.len());
        let mut has_library = false;
        let mut has_license = false;
        let mut has_source_commit = false;
        for file in &manifest.files {
            package::portable(&file.path)?;
            ensure!(
                paths.insert(file.path.to_ascii_lowercase()),
                "duplicate producer file for {id}: {}",
                file.path
            );
            let source = dir.join(&file.path);
            ensure!(
                package::sha256(&source)? == file.sha256,
                "producer payload hash differs for {id}: {}",
                file.path
            );
            if file.path == manifest.library {
                has_library = true;
            } else {
                if file.path.starts_with("licenses/") {
                    has_license = true;
                }
                if file.path == "source-commit.txt" {
                    ensure!(
                        expected.is_none(),
                        "external core {id} has a first-party marker"
                    );
                    ensure!(
                        read_small(&source)?.as_slice() == origin.commit.as_bytes(),
                        "core source marker differs from its producer revision"
                    );
                    has_source_commit = true;
                }
                files.push((source, file.path.clone()));
            }
        }
        ensure!(
            has_library && has_license,
            "missing library or notices for {id}"
        );
        ensure!(
            has_source_commit || expected.is_some(),
            "missing source marker for {id}"
        );
        Ok(CoreInput {
            manifest,
            commit: origin.commit,
            library,
            files,
        })
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    package::plain(path)?;
    serde_json::from_slice(&read_small(path)?)
        .with_context(|| format!("reading {}", path.display()))
}

fn verified_json<T: DeserializeOwned>(path: &Path, expected: &str) -> Result<T> {
    package::plain(path)?;
    let bytes = read_small(path)?;
    ensure!(
        package::sha256_reader(bytes.as_slice())? == expected,
        "unexpected receipt digest: {}",
        path.display()
    );
    serde_json::from_slice(&bytes).with_context(|| format!("reading {}", path.display()))
}

fn read_small(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read as _;
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= LIMIT,
        "oversized input receipt: {}",
        path.display()
    );
    Ok(bytes)
}
