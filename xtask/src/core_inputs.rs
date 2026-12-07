//! Authenticated offline inputs for Android KiriKiri Java hosts.
//! The lock is supplied separately from the staged artifacts; receipts alone never grant trust.
use crate::package;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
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
            .context("set SHINKI_EMU_CORE_INPUTS to the staged host artifacts")?;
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
