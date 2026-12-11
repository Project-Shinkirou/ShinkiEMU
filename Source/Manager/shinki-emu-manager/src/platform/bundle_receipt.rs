use serde::Deserialize;
use sha2::{Digest, Sha256};
use shinki_emu_metadata::{CoreIdentity, CoreRecognition, RuntimeDescriptor};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[path = "../../../../../build/signed_bundle.rs"]
mod wire;

#[cfg(target_os = "ios")]
pub(super) use wire::FILE;
#[cfg(target_env = "ohos")]
pub(super) use wire::MAX_BYTES as RECEIPT_MAX_BYTES;
pub(super) use wire::Receipt;
use wire::{Core, MAX_BYTES};

/// An installed native core verified against the application's signed roster.
#[derive(Clone, Debug)]
pub struct VerifiedBundledCore {
    pub package_id: String,
    pub manifest_dir: PathBuf,
    pub library: PathBuf,
    pub runtime: RuntimeDescriptor,
    pub version: String,
    pub identity: Option<CoreIdentity>,
    pub recognition: CoreRecognition,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    schema: String,
    plugin_id: String,
    library: String,
    abi: String,
    version: String,
    identity: Option<CoreIdentity>,
    #[serde(default)]
    recognition: CoreRecognition,
    runtime: RuntimeDescriptor,
    files: Vec<File>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    path: String,
    sha256: String,
}

pub(super) fn plain_file(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let mut full = root.to_owned();
    if !fs::symlink_metadata(root).is_ok_and(|meta| meta.is_dir()) {
        return Err(invalid("missing trusted bundle directory"));
    }
    let mut components = relative.split('/').peekable();
    while let Some(component) = components.next() {
        if component.is_empty()
            || matches!(component, "." | "..")
            || component.contains(['\\', ':'])
        {
            return Err(invalid(format!("unsafe bundle path {relative}")));
        }
        full.push(component);
        let meta = fs::symlink_metadata(&full)
            .map_err(|error| invalid(format!("{}: {error}", full.display())))?;
        if !(if components.peek().is_some() {
            meta.is_dir()
        } else {
            meta.is_file()
        }) {
            return Err(invalid(format!(
                "unexpected bundle member type: {}",
                full.display()
            )));
        }
    }
    Ok(full)
}

pub(super) fn read_small(mut reader: impl Read) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(invalid)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid("oversized bundle receipt or sidecar"));
    }
    Ok(bytes)
}

pub(super) fn digest(mut reader: impl Read) -> Result<String, String> {
    let mut hash = Sha256::new();
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = reader.read(&mut buffer).map_err(invalid)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hex::encode(hash.finalize()))
}

#[cfg(any(target_os = "ios", target_env = "ohos"))]
pub(super) fn parse_receipt(bytes: &[u8]) -> Result<Receipt, String> {
    let receipt: Receipt = serde_json::from_slice(bytes).map_err(invalid)?;
    receipt
        .validate(
            env!("SHINKI_EMU_BUILD_TARGET"),
            env!("SHINKI_EMU_PRODUCT_VERSION"),
            env!("SHINKI_EMU_COMPILED_SOURCE_COMMIT"),
        )
        .map_err(invalid)?;
    Ok(receipt)
}

pub(super) fn verify_sidecar(
    root: &Path,
    sealed: &Core,
    library: PathBuf,
    target: &str,
) -> Result<VerifiedBundledCore, String> {
    let path = plain_file(root, &sealed.manifest())?;
    let bytes = read_small(fs::File::open(&path).map_err(invalid)?)?;
    let basename = library
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| invalid("missing library name"))?;
    let core = parse_sidecar(&bytes, sealed, basename, target)?;
    if let Some(source) = core
        .files
        .iter()
        .find(|file| file.path == "source-commit.txt")
    {
        let path = plain_file(
            root,
            &format!("cores/{}/source-commit.txt", sealed.package_id),
        )?;
        let bytes = read_small(fs::File::open(path).map_err(invalid)?)?;
        if bytes.len() != 40
            || !bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            || digest(bytes.as_slice())? != source.sha256
        {
            return Err(invalid("wrong signed core source marker"));
        }
    }
    Ok(VerifiedBundledCore {
        package_id: core.plugin_id,
        manifest_dir: path
            .parent()
            .expect("derived core manifest path")
            .to_owned(),
        library,
        runtime: core.runtime,
        version: core.version,
        identity: core.identity,
        recognition: core.recognition,
    })
}

fn parse_sidecar(
    bytes: &[u8],
    sealed: &Core,
    basename: &str,
    target: &str,
) -> Result<Sidecar, String> {
    if digest(bytes)? != sealed.manifest_sha256 {
        return Err(invalid(format!(
            "wrong sidecar digest for {}",
            sealed.package_id
        )));
    }
    let core: Sidecar = serde_json::from_slice(bytes).map_err(invalid)?;
    if core.schema != shinki_emu_metadata::CORE_PACKAGE_V2_SCHEMA
        || core.abi != shinki_emu_probe::family::INDEPENDENT_FAMILY_ABI_FINGERPRINT
        || core.plugin_id != sealed.package_id
        || core.library != basename
        || !core
            .files
            .iter()
            .any(|file| file.path == core.library && file.sha256 == sealed.sha256)
        || core
            .files
            .iter()
            .any(|file| file.path == "source-commit.txt")
            != core.identity.is_none()
    {
        return Err(invalid(format!(
            "wrong sidecar identity, library or ABI for {}",
            sealed.package_id
        )));
    }
    shinki_emu_metadata::validate_core_version(&core.version, core.identity.as_ref())
        .map_err(invalid)?;
    sealed
        .check_runtime(&core.runtime, target)
        .map_err(invalid)?;
    Ok(core)
}

pub(super) fn invalid(error: impl std::fmt::Display) -> String {
    format!("SHINKI_EMU_SIGNED_CORE_BUNDLE: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TARGET: &str = "aarch64-unknown-linux-ohos";
    const VERSION: &str = "1.2.3";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn empty_receipt_is_explicit_and_bound_to_the_manager() {
        let receipt = Receipt::new(TARGET, VERSION, COMMIT, wire::Selection::None, vec![]);
        assert!(receipt.validate(TARGET, VERSION, COMMIT).is_ok());
        assert!(
            receipt
                .validate("aarch64-apple-ios", VERSION, COMMIT)
                .is_err()
        );
        assert!(receipt.validate(TARGET, "2.0.0", COMMIT).is_err());
        assert!(receipt.validate(TARGET, VERSION, &"b".repeat(40)).is_err());
        let missing = Receipt::new(TARGET, VERSION, COMMIT, wire::Selection::Configured, vec![]);
        assert!(missing.validate(TARGET, VERSION, COMMIT).is_err());
    }

    #[test]
    fn trusted_roster_exposes_sidecar_without_executing_image() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let package_id = "demo";
        let basename = "libshinki_emu_demo.so";
        let image = b"native fixture not opened by the sidecar parser";
        let directory = root.join("cores").join(package_id);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("source-commit.txt"), COMMIT).unwrap();
        let sha256 = digest(image.as_slice()).unwrap();
        let mut sidecar = json!({
            "schema": shinki_emu_metadata::CORE_PACKAGE_V2_SCHEMA,
            "plugin_id": package_id, "version": VERSION, "library": basename,
            "abi": shinki_emu_probe::family::INDEPENDENT_FAMILY_ABI_FINGERPRINT,
            "runtime": {"display_name":"Demo", "target": TARGET, "android_context":"optional",
                "implementations":[{"plugin_id":"demo.actual", "family_id":"fvp"}]},
            "files": [{"path": basename, "sha256": sha256},
                {"path":"source-commit.txt", "sha256": digest(COMMIT.as_bytes()).unwrap()}],
        });
        let bytes = serde_json::to_vec(&sidecar).unwrap();
        let entry = Core {
            package_id: package_id.into(),
            library: format!("libs/arm64-v8a/{basename}"),
            sha256,
            manifest_sha256: digest(bytes.as_slice()).unwrap(),
        };
        fs::write(directory.join("core.json"), bytes).unwrap();
        let roster = Receipt::new(
            TARGET,
            VERSION,
            COMMIT,
            wire::Selection::Configured,
            vec![entry.clone()],
        );
        roster.validate(TARGET, VERSION, COMMIT).unwrap();
        let library = root.join(basename);
        let verified = verify_sidecar(root, &entry, library.clone(), TARGET).unwrap();
        assert_eq!(verified.package_id, package_id);
        assert_eq!(verified.runtime.implementations[0].plugin_id, "demo.actual");
        assert_eq!(verified.manifest_dir, directory);
        assert_eq!(verified.library, library);
        assert_eq!(verified.version, VERSION);
        assert!(verified.identity.is_none());
        assert!(verified.recognition.is_empty());
        assert!(verify_sidecar(root, &entry, library.clone(), "aarch64-apple-ios").is_err());
        sidecar["runtime"]["implementations"][0]["plugin_id"] = json!("demo.replaced");
        fs::write(
            directory.join("core.json"),
            serde_json::to_vec(&sidecar).unwrap(),
        )
        .unwrap();
        assert!(
            verify_sidecar(root, &entry, library, TARGET)
                .unwrap_err()
                .contains("sidecar digest")
        );
    }
}
