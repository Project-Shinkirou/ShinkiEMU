use anyhow::{Context, Result, bail, ensure};
use clap::{Args, Parser, Subcommand};
use serde::{Deserialize, Serialize};
use shinki_emu_metadata::{CoreIdentity, CoreRecognition, RuntimeDescriptor};
use signed_bundle::{Core, Receipt, Selection};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

mod archive;
mod native;
#[path = "../../../build/signed_bundle.rs"]
mod signed_bundle;
mod signing;

const APP: &str = "Payload/ShinkiEMU.app";
const RAW: &str = "resources/rawfile/bundled";
const MANIFEST: &str = "bundled.manifest";
const NATIVE_DEPENDENCIES: &str = "native-dependencies.json";

#[derive(Parser)]
#[command(about = "Assemble native cores into a ShinkiEMU mobile base package")]
struct Cli {
    #[command(subcommand)]
    command: Action,
}

#[derive(Subcommand)]
enum Action {
    Inspect { bundle: PathBuf },
    Assemble(Box<Assemble>),
    Verify { bundle: PathBuf },
}

#[derive(Args)]
struct Assemble {
    #[arg(long)]
    base: PathBuf,
    #[arg(long)]
    core: Vec<PathBuf>,
    #[arg(long)]
    out: PathBuf,
    #[arg(long)]
    replace: bool,
    #[arg(long)]
    codesign_identity: Option<String>,
    #[command(flatten)]
    ohos: signing::OhosOptions,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Platform {
    Ios,
    Ohos,
}

impl Platform {
    fn root(self) -> &'static str {
        match self {
            Self::Ios => APP,
            Self::Ohos => RAW,
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Ios => "ipa",
            Self::Ohos => "hap",
        }
    }

    fn detect(root: &Path) -> Result<Self> {
        let ios = root.join(APP).join(signed_bundle::FILE).is_file();
        let ohos = root.join(RAW).join(signed_bundle::FILE).is_file()
            && root.join("module.json").is_file();
        match (ios, ohos) {
            (true, false) => Ok(Self::Ios),
            (false, true) => Ok(Self::Ohos),
            _ => bail!("missing or ambiguous mobile bundle layout"),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sidecar {
    schema: String,
    plugin_id: String,
    library: String,
    abi: String,
    version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    identity: Option<CoreIdentity>,
    #[serde(default)]
    recognition: CoreRecognition,
    runtime: RuntimeDescriptor,
    files: Vec<FileRecord>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileRecord {
    path: String,
    sha256: String,
}

impl Sidecar {
    fn validate(&self, target: &str) -> Result<()> {
        ensure!(
            self.schema == shinki_emu_metadata::CORE_PACKAGE_V2_SCHEMA,
            "wrong core package schema"
        );
        ensure!(self.abi == shinki_emu_build::ABI, "wrong core ABI");
        ensure!(
            shinki_emu_metadata::is_core_id(&self.plugin_id)
                && self.plugin_id.as_bytes()[0].is_ascii_alphanumeric(),
            "invalid core ID"
        );
        ensure!(
            self.runtime.target == target,
            "wrong core target: {}",
            self.runtime.target
        );
        self.runtime.validate()?;
        shinki_emu_metadata::validate_core_version(&self.version, self.identity.as_ref())?;
        archive::safe_path(&self.library)?;
        ensure!(!self.library.contains('/'), "expected a library basename");
        let mut paths = archive::Paths::default();
        paths.insert("core.json", false)?;
        ensure!(self.files.len() < 8192, "too many core files");
        for record in &self.files {
            paths.insert(&record.path, false)?;
        }
        ensure!(
            self.files.iter().any(|file| file.path == self.library),
            "missing library file record"
        );
        ensure!(
            self.files
                .iter()
                .any(|file| file.path == "source-commit.txt")
                == self.identity.is_none(),
            "first-party cores require a source-commit.txt record"
        );
        Ok(())
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Action::Inspect { bundle } => {
            let tree = archive::unpack(&bundle, false)?;
            let (platform, receipt) = read_bundle(tree.path())?;
            let mut json = serde_json::to_value(receipt)?;
            json["platform"] = match platform {
                Platform::Ios => "ios",
                Platform::Ohos => "ohos",
            }
            .into();
            println!("{}", serde_json::to_string_pretty(&json)?);
        }
        Action::Assemble(args) => assemble(&args)?,
        Action::Verify { bundle } => {
            let tree = archive::unpack(&bundle, false)?;
            verify_tree(tree.path())?;
            println!("Verified {}", bundle.display());
        }
    }
    Ok(())
}

fn read_bundle(root: &Path) -> Result<(Platform, Receipt)> {
    let platform = Platform::detect(root)?;
    let receipt: Receipt =
        archive::read_json(&root.join(platform.root()).join(signed_bundle::FILE))?;
    receipt
        .validate(&receipt.target, &receipt.version, &receipt.source_commit)
        .map_err(anyhow::Error::msg)?;
    semver::Version::parse(&receipt.version).context("invalid Manager version")?;
    native::target(platform, &receipt.target)?;
    Ok((platform, receipt))
}

fn assemble(args: &Assemble) -> Result<()> {
    ensure!(args.replace || !args.out.exists(), "output already exists");
    let tree = archive::unpack(&args.base, false)?;
    let root = tree.path();
    let (platform, base) = read_bundle(root)?;
    ensure!(
        base.bundled_cores == Selection::None,
        "expected a zero-core Manager base"
    );
    ensure!(
        args.out.extension().and_then(|ext| ext.to_str()) == Some(platform.extension()),
        "output extension does not match bundle"
    );
    ensure!(
        args.codesign_identity.is_none() || platform == Platform::Ios,
        "codesign requires an IPA"
    );
    ensure!(
        args.ohos.tool.is_none() || platform == Platform::Ohos,
        "OHOS signing requires a HAP"
    );
    ensure!(
        args.codesign_identity.is_none() || cfg!(target_os = "macos"),
        "codesign requires macOS"
    );
    let target = native::target(platform, &base.target)?;
    archive::clean_signatures(root, platform)?;
    if let Some(identity) = &args.codesign_identity {
        signing::sign_existing_frameworks(&root.join(APP), identity)?;
    }
    let mut ids = BTreeSet::new();
    let mut cores = Vec::new();
    for input in &args.core {
        let unpacked = if input.is_dir() {
            None
        } else {
            Some(archive::unpack(input, true)?)
        };
        let source = unpacked.as_ref().map_or(input.as_path(), |dir| dir.path());
        cores.push(
            stage_core(
                root,
                platform,
                &base.target,
                target,
                source,
                &mut ids,
                args.codesign_identity.as_deref(),
            )
            .with_context(|| format!("staging {}", input.display()))?,
        );
    }
    cores.sort_by(|a, b| a.package_id.cmp(&b.package_id));
    let selection = if cores.is_empty() {
        Selection::None
    } else {
        Selection::Configured
    };
    let receipt = Receipt::new(
        &base.target,
        &base.version,
        &base.source_commit,
        selection,
        cores,
    );
    let bundled = root.join(platform.root());
    fs::write(
        bundled.join(signed_bundle::FILE),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    if platform == Platform::Ohos {
        fs::write(bundled.join(MANIFEST), rawfile_manifest(&bundled)?)?;
    }
    if let Some(identity) = &args.codesign_identity {
        signing::codesign(&root.join(APP), identity, true)?;
    }
    verify_tree(root)?;
    let parent = args
        .out
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut output = tempfile::NamedTempFile::new_in(parent)?;
    if let Some(signing) = args.ohos.config()? {
        let signing_dir = tempfile::tempdir_in(parent)?;
        let unsigned = signing_dir.path().join("unsigned.hap");
        archive::pack(root, platform, &mut fs::File::create_new(&unsigned)?)?;
        let hap = signing_dir.path().join("signed.hap");
        signing.sign(&unsigned, &hap)?;
        verify_tree(archive::unpack(&hap, false)?.path())?;
        std::io::copy(&mut fs::File::open(hap)?, output.as_file_mut())?;
    } else {
        archive::pack(root, platform, output.as_file_mut())?;
    }
    output.as_file().sync_all()?;
    if args.replace {
        output.persist(&args.out)?;
    } else {
        output.persist_noclobber(&args.out)?;
    }
    Ok(())
}

fn stage_core(
    root: &Path,
    platform: Platform,
    triple: &str,
    target: native::Target,
    source: &Path,
    ids: &mut BTreeSet<String>,
    identity: Option<&str>,
) -> Result<Core> {
    let mut sidecar: Sidecar = archive::read_json(&archive::plain_file(source, "core.json")?)?;
    sidecar.validate(triple)?;
    if platform == Platform::Ohos {
        ensure!(
            !sidecar
                .files
                .iter()
                .any(|file| file.path.eq_ignore_ascii_case(NATIVE_DEPENDENCIES)),
            "reserved OHOS payload path {NATIVE_DEPENDENCIES}"
        );
    }
    let id = &sidecar.plugin_id;
    ensure!(
        ids.insert(id.to_ascii_lowercase()),
        "duplicate plugin_id {id}"
    );
    let native_name = match platform {
        Platform::Ios => id.clone(),
        Platform::Ohos => sidecar.library.clone(),
    };
    let library = target.library(id, &native_name)?;
    let app = root.join(platform.root());
    let sidecar_dir = app.join("cores").join(id);
    fs::create_dir_all(sidecar_dir.parent().context("invalid sidecar directory")?)?;
    fs::create_dir(&sidecar_dir)?;
    let library_path = if platform == Platform::Ios {
        app.join(&library)
    } else {
        root.join(&library)
    };
    let framework = app.join("Frameworks").join(format!("{id}.framework"));
    let mut files = Vec::new();
    let mut dependencies = BTreeMap::new();
    for mut file in sidecar.files {
        let input = archive::plain_file(source, &file.path)?;
        let primary = file.path == sidecar.library;
        if primary {
            target.validate_image(&input, true)?;
            archive::copy_checked(
                &input,
                &library_path,
                &file.sha256,
                platform == Platform::Ohos,
            )?;
            file.path = native_name.clone();
        } else if platform == Platform::Ohos && file.path.to_ascii_lowercase().ends_with(".so") {
            target.validate_image(&input, false)?;
            let name = file
                .path
                .rsplit('/')
                .next()
                .context("missing dependency basename")?;
            archive::copy_checked(
                &input,
                &root.join(target.library(id, name)?),
                &file.sha256,
                true,
            )?;
            dependencies.insert(name.to_owned(), file.sha256);
            continue;
        } else {
            ensure!(
                !archive::signature_path(&file.path),
                "signature member in core payload"
            );
            archive::copy_checked(&input, &sidecar_dir.join(&file.path), &file.sha256, false)?;
        }
        files.push(file);
    }
    if platform == Platform::Ios {
        archive::set_executable(&library_path)?;
        native::write_plist(&framework, id, triple)?;
        if let Some(identity) = identity {
            signing::codesign(&framework, identity, false)?;
        }
    }
    if !dependencies.is_empty() {
        // The Manager sidecar keeps only the primary library and rawfiles.
        // Bind the relocated dependency hashes through a regular rawfile record.
        let path = sidecar_dir.join(NATIVE_DEPENDENCIES);
        serde_json::to_writer_pretty(fs::File::create_new(&path)?, &dependencies)?;
        files.push(FileRecord {
            path: NATIVE_DEPENDENCIES.into(),
            sha256: archive::digest(&path)?,
        });
    }
    let sha256 = archive::digest(&library_path)?;
    files
        .iter_mut()
        .find(|file| file.path == native_name)
        .context("missing staged library record")?
        .sha256 = sha256.clone();
    sidecar.library = native_name;
    sidecar.files = files;
    sidecar.validate(triple)?;
    let manifest_path = sidecar_dir.join("core.json");
    fs::write(&manifest_path, serde_json::to_vec_pretty(&sidecar)?)?;
    Ok(Core {
        package_id: sidecar.plugin_id,
        library,
        sha256,
        manifest_sha256: archive::digest(&manifest_path)?,
    })
}

fn verify_tree(root: &Path) -> Result<()> {
    let (platform, receipt) = read_bundle(root)?;
    let target = native::target(platform, &receipt.target)?;
    let bundled = root.join(platform.root());
    if platform == Platform::Ohos
        && (receipt.bundled_cores.includes_cores() || bundled.join(MANIFEST).exists())
    {
        ensure!(
            fs::read(bundled.join(MANIFEST))? == rawfile_manifest(&bundled)?.as_bytes(),
            "incorrect bundled.manifest"
        );
    }
    if platform == Platform::Ios {
        ensure!(
            !archive::files(root)?.iter().any(|name| name
                .rsplit('/')
                .next()
                .is_some_and(|leaf| leaf.eq_ignore_ascii_case("embedded.mobileprovision"))),
            "unexpected provisioning profile"
        );
    }
    for sealed in &receipt.cores {
        let path = archive::plain_file(&bundled, &sealed.manifest())?;
        let library_root = if platform == Platform::Ios {
            &bundled
        } else {
            root
        };
        let library = archive::plain_file(library_root, &sealed.library)?;
        ensure!(
            archive::digest(&path)? == sealed.manifest_sha256,
            "wrong sidecar digest for {}",
            sealed.package_id
        );
        let core: Sidecar = archive::read_json(&path)?;
        core.validate(&receipt.target)?;
        sealed
            .check_runtime(&core.runtime, &receipt.target)
            .map_err(anyhow::Error::msg)?;
        ensure!(
            core.plugin_id == sealed.package_id
                && sealed.library == target.library(&core.plugin_id, &core.library)?
                && (platform != Platform::Ios || core.library == core.plugin_id),
            "wrong bundled core identity or library path"
        );
        target.validate_image(&library, true)?;
        let sidecar_dir = path.parent().context("missing sidecar directory")?;
        for file in &core.files {
            let member = if file.path == core.library {
                ensure!(
                    file.sha256 == sealed.sha256,
                    "library digest disagrees with receipt"
                );
                library.clone()
            } else {
                archive::plain_file(sidecar_dir, &file.path)?
            };
            ensure!(
                archive::digest(&member)? == file.sha256,
                "wrong file digest: {}",
                member.display()
            );
            if platform == Platform::Ohos && file.path == NATIVE_DEPENDENCIES {
                let dependencies: BTreeMap<String, String> = archive::read_json(&member)?;
                for (name, digest) in dependencies {
                    let dependency =
                        archive::plain_file(root, &target.library(&core.plugin_id, &name)?)?;
                    ensure!(
                        archive::digest(&dependency)? == digest,
                        "wrong native dependency digest: {}",
                        dependency.display()
                    );
                    target.validate_image(&dependency, false)?;
                }
            }
            if file.path == "source-commit.txt" {
                let bytes = archive::read_small(&member)?;
                ensure!(
                    bytes.len() == 40
                        && bytes
                            .iter()
                            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')),
                    "invalid core source commit"
                );
            }
        }
    }
    Ok(())
}

fn rawfile_manifest(root: &Path) -> Result<String> {
    let mut output = String::new();
    for path in archive::files(root)? {
        if path != signed_bundle::FILE && path != MANIFEST {
            output.push_str(&path);
            output.push('\n');
        }
    }
    Ok(output)
}

#[cfg(test)]
mod tests;
