//! HarmonyOS/OpenHarmony Manager HAP: stage the Rust cdylib and bundled
//! resources into `Platforms/OHOS`, build with hvigor, sign with the SDK's
//! hap-sign-tool and verify the signed archive.
use crate::signed_bundle::{self, Receipt, Selection};
use crate::{
    binary,
    build::BuildArtifact,
    core_inputs::{CoreInput, Inputs},
    cores::{Core, Inventory},
    dependencies,
    package::{self, atomic_directory, copy_entries, sha256},
};
use anyhow::{Context, Result, bail, ensure};
use object::{
    Object, ObjectSymbol,
    read::elf::{Dyn, ProgramHeader},
};
use sha2::{Digest, Sha256};
use shinki_emu_build::ohos::{MANAGER_LIBRARY as MANAGER, Target};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
};

const BUNDLE_NAME: &str = "org.shinkirou.shinkiemu";

const BUNDLED: &str = "resources/rawfile/bundled/";
const BUNDLE_RECEIPT: &str = "ohos.json";
const CORE_SCHEMA: &str = shinki_emu_metadata::CORE_PACKAGE_V2_SCHEMA;

pub(crate) fn cores<'a>(
    inv: &'a Inventory,
    triple: &str,
) -> impl Iterator<Item = (&'a Core, &'a str)> + use<'a> {
    let target = Target::from_rust_target(triple);
    inv.cores
        .iter()
        .filter_map(move |core| Some((core, core.ohos_hap.as_ref()?.library_for(target?)?)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NativeRole {
    Manager,
    Core,
    Dependency,
}

#[derive(Debug)]
struct NativeMember {
    path: PathBuf,
    role: NativeRole,
    sha256: String,
}

#[derive(Debug)]
struct StagedCore {
    manifest: package::CorePackage,
    commit: String,
    dependencies: BTreeSet<String>,
}

#[derive(Debug, Default)]
struct StagedHap {
    native: BTreeMap<String, NativeMember>,
    raw: BTreeMap<String, String>,
    cores: BTreeMap<String, StagedCore>,
    selection: Selection,
}

fn native_basename(name: &str) -> Result<()> {
    if name.contains('/') || !name.starts_with("lib") || !name.ends_with(".so") {
        bail!("OHOS native library must be a portable .so basename: {name}");
    }
    package::portable(name)
}

fn is_native_file(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .split('.')
        .skip(1)
        .any(|part| part.eq_ignore_ascii_case("so"))
}

impl StagedHap {
    fn add_native(&mut self, name: &str, path: &Path, role: NativeRole) -> Result<()> {
        self.add_native_file(name, path, role, None)
    }

    fn add_native_file(
        &mut self,
        name: &str,
        path: &Path,
        role: NativeRole,
        sha256_from_input: Option<&str>,
    ) -> Result<()> {
        native_basename(name)?;
        if let Some((existing, member)) = self
            .native
            .iter()
            .find(|(existing, _)| name.eq_ignore_ascii_case(existing))
        {
            if name != existing
                || role != NativeRole::Dependency
                || member.role != role
                || match sha256_from_input {
                    Some(hash) => member.sha256 != hash,
                    None => member.path != path && member.sha256 != sha256(path)?,
                }
            {
                bail!("conflicting OHOS HAP native library {name} ({existing})");
            }
        } else {
            let sha256 = match sha256_from_input {
                Some(hash) => hash.to_owned(),
                None => sha256(path)?,
            };
            if role != NativeRole::Dependency
                && self
                    .native
                    .values()
                    .any(|member| member.role != NativeRole::Dependency && member.sha256 == sha256)
            {
                bail!("OHOS HAP component {name} is not a distinct binary");
            }
            self.native.insert(
                name.into(),
                NativeMember {
                    path: path.into(),
                    role,
                    sha256,
                },
            );
        }
        Ok(())
    }

    fn add_closure(
        &mut self,
        inv: &Inventory,
        target: Target,
        artifact: &BuildArtifact,
    ) -> Result<()> {
        let search = package::search_dirs(inv, artifact)?;
        for (source, name) in binary::closure(&artifact.library, &search, target.rust_target())? {
            self.add_native(&name, &source, NativeRole::Dependency)?;
        }
        Ok(())
    }

    fn sealed(&self, target: Target, version: &str, commit: &str) -> Result<Receipt> {
        let cores = self
            .cores
            .values()
            .map(|staged| {
                let core = &staged.manifest;
                let mut entry = signed_bundle::Core {
                    package_id: core.plugin_id.clone(),
                    library: format!("libs/{}/{}", target.abi(), core.library),
                    sha256: self.native[&core.library].sha256.clone(),
                    manifest_sha256: String::new(),
                };
                entry.manifest_sha256 = self
                    .raw
                    .get(&entry.manifest())
                    .context("missing HAP core sidecar digest")?
                    .clone();
                Ok(entry)
            })
            .collect::<Result<Vec<_>>>()?;
        let receipt = Receipt::new(target.rust_target(), version, commit, self.selection, cores);
        receipt
            .validate(target.rust_target(), version, commit)
            .map_err(anyhow::Error::msg)?;
        Ok(receipt)
    }

    fn receipt(&self, target: Target, version: &str, commit: &str) -> serde_json::Value {
        let abi = target.abi();
        let bundled_cores: Vec<_> = self
            .cores
            .values()
            .map(|staged| {
                let core = &staged.manifest;
                let mut record = serde_json::json!({
                    "plugin_id": core.plugin_id,
                    "version": core.version,
                    "source_commit": staged.commit,
                    "abi": core.abi,
                    "library": format!("libs/{abi}/{}", core.library),
                    "sha256": self.native[&core.library].sha256,
                });
                if let Some(identity) = &core.identity {
                    record["identity"] = serde_json::json!(identity);
                }
                record
            })
            .collect();
        let native_libraries: BTreeMap<_, _> = self
            .native
            .iter()
            .map(|(name, member)| (format!("libs/{abi}/{name}"), &member.sha256))
            .collect();
        serde_json::json!({
            "target": target.rust_target(),
            "abi": abi,
            "local_qa": target.local_qa(),
            "version": version,
            "source_commit": commit,
            "bundled_cores": bundled_cores,
            "native_libraries": native_libraries,
        })
    }
}

/// Public password of the OpenHarmony SDK test keystore (`OpenHarmony.p12`).
/// The generated debug key lives in a copy of that test keystore.
const TEST_KEYSTORE_PASSWORD: &str = "123456";
const DEBUG_KEY_ALIAS: &str = "shinkiemu debug";
const PROFILE_KEY_ALIAS: &str = "openharmony application profile debug";
const APP_CA_KEY_ALIAS: &str = "openharmony application ca";
const APP_CA: &str = "C=CN,O=OpenHarmony,OU=OpenHarmony Team,CN=OpenHarmony Application CA";
const DEBUG_SUBJECT: &str = "C=CN,O=Project-Shinkirou,OU=ShinkiEMU,CN=ShinkiEMU OHOS Debug";

/// Packaging and signing tools beside a DevEco Studio or HarmonyOS CLI SDK.
pub(crate) struct Tools {
    sdk_home: PathBuf,
    node: PathBuf,
    hvigor: PathBuf,
    ohpm: PathBuf,
    java: PathBuf,
    sign_tool: PathBuf,
    test_pki: PathBuf,
    notices: [(PathBuf, &'static str); 2],
}

pub(crate) fn tools() -> Result<Tools> {
    let native = dependencies::ohos_sdk_native()?;
    let openharmony = native.parent().context("OHOS SDK layout")?;
    let sdk_home = openharmony
        .parent()
        .and_then(Path::parent)
        .context("OHOS SDK layout: expected <DevEco>/sdk/default/openharmony/native")?
        .to_owned();
    let deveco = sdk_home
        .parent()
        .context("DevEco Studio directory")?
        .to_owned();
    let exe = if cfg!(windows) { ".exe" } else { "" };
    let cli = std::env::var_os("SHINKI_EMU_OHOS_CLI_ROOT").map(PathBuf::from);
    if let Some(cli) = &cli {
        ensure!(
            dunce::canonicalize(cli.join("sdk"))? == dunce::canonicalize(&sdk_home)?,
            "HarmonyOS CLI and OHOS_SDK_NATIVE must use the same SDK"
        );
    }
    let node = match (&cli, cfg!(windows)) {
        (Some(cli), true) => cli.join("tool/node/node.exe"),
        (Some(cli), false) => cli.join("tool/node/bin/node"),
        (None, true) => deveco.join("tools/node/node.exe"),
        (None, false) => deveco.join("tools/node/bin/node"),
    };
    let jbr = deveco.join("jbr/bin").join(format!("java{exe}"));
    let java = if jbr.is_file() {
        jbr
    } else {
        PathBuf::from(std::env::var_os("JAVA_HOME").context(
            "hap-sign-tool needs Java: DevEco Studio's jbr is missing and JAVA_HOME is unset",
        )?)
        .join("bin")
        .join(format!("java{exe}"))
    };
    let lib = openharmony.join("toolchains/lib");
    let tools = Tools {
        sdk_home,
        node,
        hvigor: cli.as_ref().map_or_else(
            || deveco.join("tools/hvigor/bin/hvigorw.js"),
            |cli| cli.join("hvigor/bin/hvigorw.js"),
        ),
        ohpm: cli.as_ref().map_or_else(
            || deveco.join("tools/ohpm/bin/pm-cli.js"),
            |cli| cli.join("ohpm/bin/pm-cli.js"),
        ),
        java,
        sign_tool: lib.join("hap-sign-tool.jar"),
        test_pki: lib,
        notices: [
            (native.join("NOTICE.txt"), "licenses/ohos-sdk/NOTICE.txt"),
            (native.join("llvm/NOTICE"), "licenses/ohos-sdk/llvm-NOTICE"),
        ],
    };
    for path in [
        &tools.node,
        &tools.hvigor,
        &tools.ohpm,
        &tools.java,
        &tools.sign_tool,
        &tools.test_pki.join("OpenHarmony.p12"),
        &tools.test_pki.join("OpenHarmonyProfileDebug.pem"),
        &tools.test_pki.join("UnsgnedDebugProfileTemplate.json"),
    ]
    .into_iter()
    .chain(tools.notices.iter().map(|(path, _)| path))
    {
        if !path.is_file() {
            bail!(
                "DevEco Studio/OpenHarmony SDK file missing: {}",
                path.display()
            );
        }
    }
    Ok(tools)
}

fn hap_name(target: Target, version: &str) -> String {
    let qa = if target.local_qa() { "-local-qa" } else { "" };
    format!(
        "ShinkiEMU-{version}-ohos-{}{qa}-debug-test-signed.hap",
        target.abi()
    )
}

/// Build and test-sign the HAP from the Manager output and reviewed core inputs.
pub(crate) fn package(
    inv: &Inventory,
    target: Target,
    result: &BuildArtifact,
    version: &str,
    out: &Path,
    selection: Selection,
) -> Result<PathBuf> {
    let triple = target.rust_target();
    let commit = result
        .source_commit
        .as_deref()
        .context("OHOS Manager source commit")?;
    if result.component != "manager"
        || result.target != triple
        || result.product_version.as_deref() != Some(version)
    {
        bail!("expected OHOS Manager artifact for {triple}/{version}");
    }
    let inputs = load_core_inputs(inv, triple, selection)?;
    let tools = tools()?;
    let signing = signing_material(&tools)?;
    let project = inv.root.join("Platforms/OHOS");
    atomic_directory(out, |stage| {
        let (contents, mut record) =
            stage_inputs(inv, target, result, inputs, &tools, &project, selection)?;
        let unsigned = build_hap(&tools, target, &project, version)?;
        let name = hap_name(target, version);
        let hap = stage.join(&name);
        sign_hap(&tools, &signing, &unsigned, &hap)?;
        verify_hap(&tools, &signing, target, &hap, version, commit, &contents)?;
        record["hap"] = name.into();
        record["sha256"] = sha256(&hap)?.into();
        record["features"] = serde_json::json!(result.features);
        fs::write(
            stage.join(BUNDLE_RECEIPT),
            serde_json::to_vec_pretty(&record)?,
        )?;
        Ok(())
    })?;
    Ok(out.to_owned())
}

fn load_core_inputs<'a>(
    inv: &'a Inventory,
    triple: &str,
    selection: Selection,
) -> Result<Vec<(&'a str, CoreInput)>> {
    if !selection.includes_cores() {
        return Ok(Vec::new());
    }
    let inputs = Inputs::from_environment()?;
    cores(inv, triple)
        .map(|(core, basename)| Ok((basename, inputs.core(inv, core, triple)?)))
        .collect()
}

pub(crate) fn verify_receipt_roster(
    inv: &Inventory,
    triple: &str,
    version: &str,
    commit: &str,
    receipt: &serde_json::Value,
    selection: Selection,
) -> Result<()> {
    let target = Target::from_rust_target(triple).context("OHOS receipt target")?;
    let inputs = load_core_inputs(inv, triple, selection)?;
    verify_receipt(
        target,
        version,
        commit,
        receipt,
        inputs
            .iter()
            .map(|(basename, input)| (*basename, &input.manifest, input.commit.as_str())),
    )
}

/// Recheck the archive bound to the release record without producer inputs or the SDK.
pub(crate) fn verify_release_archive(
    inv: &Inventory,
    triple: &str,
    version: &str,
    commit: &str,
    selection: Selection,
    path: &Path,
    record: &serde_json::Value,
) -> Result<()> {
    let target = Target::from_rust_target(triple).context("OHOS receipt target")?;
    let roster: Receipt = serde_json::from_value(record["signed_roster"].clone())?;
    roster
        .validate(triple, version, commit)
        .map_err(anyhow::Error::msg)?;
    ensure!(
        roster.bundled_cores == selection,
        "unexpected signed OHOS bundle selection"
    );
    let expected: BTreeMap<_, _> = cores(inv, triple)
        .filter(|_| selection.includes_cores())
        .map(|(core, name)| (core.id.as_str(), name))
        .collect();
    ensure!(
        roster.cores.len() == expected.len(),
        "wrong signed HAP core roster size"
    );

    let mut archive = zip::ZipArchive::new(fs::File::open(path)?)?;
    ensure!(
        !archive.has_duplicate_names(),
        "duplicate signed HAP members"
    );
    let mut names = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_data(index)?;
        let name = entry.name()?;
        ensure!(
            !entry.is_symlink()
                && entry.enclosed_name().is_some()
                && !name.contains('\\')
                && names.insert(name.trim_end_matches('/').to_ascii_lowercase()),
            "unsafe signed HAP member: {name}"
        );
    }
    let read = |archive: &mut zip::ZipArchive<fs::File>, name: &str| -> Result<Vec<u8>> {
        let entry = archive.by_name(name)?;
        ensure!(
            entry.is_file() && entry.size() <= signed_bundle::MAX_BYTES,
            "invalid signed HAP member: {name}"
        );
        let mut bytes = Vec::new();
        entry
            .take(signed_bundle::MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= signed_bundle::MAX_BYTES,
            "oversized signed HAP member: {name}"
        );
        Ok(bytes)
    };
    let bytes = read(&mut archive, &format!("{BUNDLED}{}", signed_bundle::FILE))?;
    ensure!(
        serde_json::from_slice::<Receipt>(&bytes)? == roster
            && record["signed_roster_sha256"] == package::sha256_reader(bytes.as_slice())?,
        "signed HAP roster differs from the prepared record"
    );
    let package_receipt: serde_json::Value =
        serde_json::from_slice(&read(&mut archive, &format!("{BUNDLED}{BUNDLE_RECEIPT}"))?)?;
    for key in [
        "target",
        "version",
        "source_commit",
        "local_qa",
        "abi",
        "native_libraries",
        "bundled_cores",
    ] {
        ensure!(
            package_receipt[key] == record[key],
            "signed HAP receipt differs on {key}"
        );
    }
    let module: serde_json::Value = serde_json::from_slice(&read(&mut archive, "module.json")?)?;
    ensure!(
        module["app"]["bundleName"] == BUNDLE_NAME && module["app"]["versionName"] == version,
        "signed HAP bundle name or version differs from the build"
    );
    let mut contents = StagedHap {
        selection,
        ..StagedHap::default()
    };
    let mut producer_records = Vec::new();
    let records = package_receipt["bundled_cores"]
        .as_array()
        .context("HAP core records")?;
    for entry in &roster.cores {
        let id = &entry.package_id;
        let basename = expected
            .get(id.as_str())
            .context("unexpected HAP core package")?;
        ensure!(
            entry.library == format!("libs/{}/{basename}", target.abi()),
            "unexpected HAP core library"
        );
        let bytes = read(&mut archive, &format!("{BUNDLED}{}", entry.manifest()))?;
        ensure!(
            package::sha256_reader(bytes.as_slice())? == entry.manifest_sha256,
            "changed OHOS core sidecar: {id}"
        );
        let core: package::CorePackage = serde_json::from_slice(&bytes)?;
        let runtime = core
            .runtime
            .as_ref()
            .context("missing HAP runtime descriptor")?;
        entry
            .check_runtime(runtime, triple)
            .map_err(anyhow::Error::msg)?;
        let identity = inv.core(id)?.identity(&inv.root)?;
        shinki_emu_metadata::validate_core_version(&core.version, core.identity.as_ref())?;
        ensure!(
            core.schema == CORE_SCHEMA
                && core.plugin_id == *id
                && core.library == *basename
                && core.identity == identity
                && core.abi == shinki_emu_build::ABI,
            "wrong HAP core sidecar identity: {id}"
        );
        let producer = records
            .iter()
            .find(|record| record["plugin_id"] == *id)
            .context("missing HAP core record")?;
        let source = producer["source_commit"]
            .as_str()
            .context("missing HAP core producer commit")?;
        ensure!(
            source.len() == 40
                && source
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
                && core.version != "0.0.0-local",
            "invalid HAP core source revision"
        );
        if let Some(identity) = &identity {
            ensure!(
                source == identity.adapter.commit,
                "wrong HAP core producer revision"
            );
        } else {
            ensure!(
                read(
                    &mut archive,
                    &format!("{BUNDLED}cores/{id}/source-commit.txt")
                )? == source.as_bytes(),
                "wrong HAP core source marker"
            );
        }
        for file in &core.files {
            package::portable(&file.path)?;
            if file.path == core.library {
                ensure!(file.sha256 == entry.sha256, "wrong HAP core library digest");
            } else {
                let member = format!("{BUNDLED}cores/{id}/{}", file.path);
                ensure!(
                    package::sha256_reader(archive.by_name(&member)?)? == file.sha256,
                    "changed HAP core resource: {member}"
                );
            }
        }
        producer_records.push((*basename, core, source));
    }
    verify_receipt(
        target,
        version,
        commit,
        &package_receipt,
        producer_records
            .iter()
            .map(|(name, core, source)| (*name, core, *source)),
    )?;
    for (_, manifest, source) in producer_records {
        contents.cores.insert(
            manifest.plugin_id.clone(),
            StagedCore {
                manifest,
                commit: source.into(),
                dependencies: BTreeSet::new(),
            },
        );
    }
    let native = package_receipt["native_libraries"]
        .as_object()
        .context("missing HAP native roster")?;
    let native_prefix = format!("libs/{}/", target.abi());
    let core_prefix = format!("{BUNDLED}cores/");
    let mut needed = BTreeMap::new();
    for (name, hash) in native {
        let basename = name
            .strip_prefix(&native_prefix)
            .context("wrong HAP native ABI")?;
        let role = if basename == MANAGER {
            NativeRole::Manager
        } else if expected.values().any(|name| *name == basename) {
            NativeRole::Core
        } else {
            NativeRole::Dependency
        };
        contents.native.insert(
            basename.to_owned(),
            NativeMember {
                path: PathBuf::new(),
                role,
                sha256: hash.as_str().context("wrong HAP native hash")?.into(),
            },
        );
        needed.insert(
            basename,
            verify_native_member(&mut archive, target, basename, &contents.native[basename])?,
        );
    }
    for name in archive.file_names() {
        let name = name?;
        if name.to_ascii_lowercase().starts_with("libs/") && !name.ends_with('/') {
            ensure!(
                native.contains_key(name.as_ref()),
                "unexpected archived HAP library: {name}"
            );
        }
        if name.to_ascii_lowercase().starts_with(&core_prefix) {
            let path = name
                .strip_prefix(&core_prefix)
                .context("wrong HAP core resource path case")?;
            let id = path.split('/').next().unwrap_or_default();
            ensure!(
                path.is_empty() || expected.contains_key(id),
                "unexpected archived HAP core resource: {name}"
            );
        }
    }
    verify_native_closure(target, &contents, &needed, false)?;
    Ok(())
}

fn verify_receipt<'a>(
    target: Target,
    version: &str,
    commit: &str,
    receipt: &serde_json::Value,
    expected: impl Iterator<Item = (&'a str, &'a package::CorePackage, &'a str)>,
) -> Result<()> {
    let abi = target.abi();
    if receipt["target"] != target.rust_target()
        || receipt["version"] != version
        || receipt["source_commit"] != commit
        || receipt["local_qa"] != target.local_qa()
    {
        bail!("wrong target or product provenance in OHOS receipt");
    }
    let records = receipt["bundled_cores"]
        .as_array()
        .context("OHOS core receipt roster")?;
    let libraries = receipt["native_libraries"]
        .as_object()
        .context("OHOS native receipt roster")?;
    let prefix = format!("libs/{abi}/");
    if receipt["abi"] != abi || !libraries.contains_key(&format!("{prefix}{MANAGER}")) {
        bail!("missing Manager library or wrong ABI in the OHOS receipt");
    }
    for (path, hash) in libraries {
        native_basename(
            path.strip_prefix(&prefix)
                .context("wrong OHOS receipt library path")?,
        )?;
        if !hash.as_str().is_some_and(|value| {
            value.len() == 64
                && value
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        }) {
            bail!("invalid OHOS native library digest in receipt: {path}");
        }
    }
    let expected: BTreeMap<_, _> = expected
        .map(|(basename, core, commit)| (core.plugin_id.as_str(), (basename, core, commit)))
        .collect();
    if records.len() != expected.len() {
        bail!("wrong core roster size in OHOS receipt");
    }
    let mut seen = BTreeSet::new();
    for record in records {
        let id = record["plugin_id"]
            .as_str()
            .context("OHOS receipt plugin ID")?;
        let &(basename, core, source_commit) = expected
            .get(id)
            .context("unexpected core in OHOS receipt")?;
        let library = core
            .files
            .iter()
            .find(|file| file.path == core.library)
            .context("missing OHOS core library record")?;
        let path = format!("{prefix}{basename}");
        if !seen.insert(id)
            || record["version"] != core.version
            || record["identity"] != serde_json::to_value(&core.identity)?
            || record["source_commit"] != source_commit
            || record["abi"] != shinki_emu_build::ABI
            || record["sha256"] != library.sha256
            || record["library"] != path
            || libraries.get(&path) != Some(&record["sha256"])
        {
            bail!("wrong OHOS receipt for core {id}");
        }
        for dependency in core
            .files
            .iter()
            .filter(|file| file.path != core.library && is_native_file(&file.path))
        {
            native_basename(&dependency.path)?;
            let path = format!("{prefix}{}", dependency.path);
            if libraries.get(&path).and_then(serde_json::Value::as_str)
                != Some(dependency.sha256.as_str())
            {
                bail!(
                    "wrong OHOS receipt dependency for core {id}: {}",
                    dependency.path
                );
            }
        }
    }
    Ok(())
}

/// Replace the generated `entry/libs` and `rawfile/bundled` trees (both
/// ignored by Git) with this build's runtime closure and bundled files.
fn stage_inputs(
    inv: &Inventory,
    target: Target,
    result: &BuildArtifact,
    inputs: Vec<(&str, CoreInput)>,
    tools: &Tools,
    project: &Path,
    selection: Selection,
) -> Result<(StagedHap, serde_json::Value)> {
    let libs = project.join("entry/libs");
    let bundled = project.join("entry/src/main/resources/rawfile/bundled");
    for generated in [&libs, &bundled] {
        match fs::remove_dir_all(generated) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let mut contents = StagedHap {
        selection,
        ..StagedHap::default()
    };
    contents.add_native(MANAGER, &result.library, NativeRole::Manager)?;
    let temp = crate::temporary::directory()?;
    let mut entries = vec![(
        inv.root.join("THIRD_PARTY_NOTICES.md"),
        "THIRD_PARTY_NOTICES.md".to_owned(),
    )];
    entries.extend(
        tools
            .notices
            .iter()
            .map(|(path, name)| (path.clone(), (*name).to_owned())),
    );
    entries.extend(package::metadata_entries(inv, temp.path())?);
    entries.extend(package::licenses(inv, result, temp.path())?);
    for (basename, input) in inputs {
        stage_core_input(&mut contents, basename, input, temp.path(), &mut entries)?;
    }
    contents.add_closure(inv, target, result)?;
    let libs = libs.join(target.abi());
    fs::create_dir_all(&libs)?;
    let native: Vec<_> = contents
        .native
        .iter()
        .map(|(name, member)| (member.path.clone(), name.clone()))
        .collect();
    copy_entries(&native, &libs)?;

    let version = result
        .product_version
        .as_deref()
        .context("OHOS Manager version")?;
    let commit = result
        .source_commit
        .as_deref()
        .context("OHOS Manager source commit")?;
    let sealed = contents.sealed(target, version, commit)?;
    let sealed_path = temp.path().join(signed_bundle::FILE);
    fs::write(&sealed_path, serde_json::to_vec_pretty(&sealed)?)?;
    let sealed_hash = sha256(&sealed_path)?;
    contents
        .raw
        .insert(signed_bundle::FILE.into(), sealed_hash.clone());
    // The ArkTS shell reads the receipt directly from signed rawfiles.
    entries.push((sealed_path, signed_bundle::FILE.into()));
    let receipt = contents.receipt(target, version, commit);
    let receipt_path = temp.path().join(BUNDLE_RECEIPT);
    fs::write(&receipt_path, serde_json::to_vec_pretty(&receipt)?)?;
    entries.push((receipt_path, BUNDLE_RECEIPT.into()));
    fs::create_dir_all(&bundled)?;
    copy_entries(&entries, &bundled)?;
    for (source, name) in entries {
        if let std::collections::btree_map::Entry::Vacant(entry) = contents.raw.entry(name) {
            entry.insert(sha256(&source)?);
        }
    }
    // Read by ManagerBridge.ets `extractBundled`.
    let manifest = bundled.join("bundled.manifest");
    let mut names = contents
        .raw
        .keys()
        .filter(|name| name.as_str() != signed_bundle::FILE)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    names.push('\n');
    fs::write(&manifest, names)?;
    contents
        .raw
        .insert("bundled.manifest".into(), sha256(&manifest)?);
    let mut record = receipt;
    record["signed_roster"] = serde_json::to_value(sealed)?;
    record["signed_roster_sha256"] = sealed_hash.into();
    Ok((contents, record))
}

/// Project a verified producer package into the HAP's native and rawfile trees.
/// Keep the producer digests as the expected hashes for signed archive verification.
fn stage_core_input(
    contents: &mut StagedHap,
    basename: &str,
    input: CoreInput,
    scratch: &Path,
    entries: &mut Vec<(PathBuf, String)>,
) -> Result<()> {
    let CoreInput {
        mut manifest,
        commit,
        library,
        files,
    } = input;
    let id = &manifest.plugin_id;
    native_basename(&manifest.library)?;
    let source_name = std::mem::replace(&mut manifest.library, basename.to_owned());
    let mut files: BTreeMap<_, _> = files
        .into_iter()
        .map(|(source, name)| (name, source))
        .collect();
    let mut dependencies = BTreeSet::new();
    let mut has_library = false;
    for file in &mut manifest.files {
        if file.path == source_name {
            contents.add_native_file(basename, &library, NativeRole::Core, Some(&file.sha256))?;
            file.path = basename.to_owned();
            has_library = true;
            continue;
        }
        let source = files
            .remove(&file.path)
            .with_context(|| format!("missing OHOS core input file: {id}/{}", file.path))?;
        if is_native_file(&file.path) {
            // Only portable .so basenames can be loaded from the HAP linker namespace.
            contents.add_native_file(
                &file.path,
                &source,
                NativeRole::Dependency,
                Some(&file.sha256),
            )?;
            dependencies.insert(file.path.clone());
        } else {
            let raw = format!("cores/{id}/{}", file.path);
            contents.raw.insert(raw.clone(), file.sha256.clone());
            entries.push((source, raw));
        }
    }
    if !has_library {
        bail!("missing OHOS core input library record for {id}");
    }
    manifest
        .files
        .retain(|file| !dependencies.contains(&file.path));
    manifest.files.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    let directory = scratch.join(id);
    fs::create_dir(&directory)?;
    let path = directory.join("core.json");
    fs::write(&path, serde_json::to_vec_pretty(&manifest)?)?;
    contents
        .raw
        .insert(format!("cores/{id}/core.json"), sha256(&path)?);
    entries.push((path, format!("cores/{id}/core.json")));
    contents.cores.insert(
        id.clone(),
        StagedCore {
            manifest,
            commit,
            dependencies,
        },
    );
    Ok(())
}

fn build_hap(tools: &Tools, target: Target, project: &Path, version: &str) -> Result<PathBuf> {
    let output = project.join("entry/build/default/outputs/default");
    match fs::remove_dir_all(&output) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let hvigor_home = project
        .parent()
        .and_then(Path::parent)
        .context("repository root")?
        .join(".work/ohos")
        .join(target.rust_target())
        .join("hvigor-home");
    fs::create_dir_all(&hvigor_home)?;
    let node = |script: &Path| {
        let mut command = Command::new(&tools.node);
        command
            .arg(script)
            .current_dir(project)
            .env("DEVECO_SDK_HOME", &tools.sdk_home)
            .env("HVIGOR_USER_HOME", &hvigor_home)
            .env("SHINKI_EMU_OHOS_VERSION_NAME", version);
        command
    };
    dependencies::run(node(&tools.ohpm).args(["install", "--all"]))?;
    dependencies::run(
        node(&tools.hvigor)
            .args([
                "--mode",
                "module",
                "-p",
                "product=default",
                "-p",
                "buildMode=release",
            ])
            .args(["assembleHap", "--no-daemon"]),
    )?;
    // Only the top level: hvigor links symbol/ to its native cache.
    let mut haps = Vec::new();
    for entry in fs::read_dir(&output)? {
        let path = entry?.path();
        if path.is_file()
            && path
                .file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with("-unsigned.hap"))
        {
            package::plain(&path)?;
            haps.push(path);
        }
    }
    if haps.len() != 1 {
        bail!(
            "hvigor must produce exactly one unsigned HAP in {}",
            output.display()
        );
    }
    Ok(haps.remove(0))
}

/// Debug signing material derived from the OpenHarmony SDK test PKI, kept in
/// `SHINKI_EMU_OHOS_SIGNING_DIR` outside the checkout. Created once: a copy of
/// the SDK test keystore with a new ECC key, an app certificate issued by the
/// SDK's test application CA, and a debug provision profile for this bundle
/// signed by the SDK's profile-debug key.
fn signing_material(tools: &Tools) -> Result<PathBuf> {
    let directory = PathBuf::from(std::env::var_os("SHINKI_EMU_OHOS_SIGNING_DIR").context(
        "set SHINKI_EMU_OHOS_SIGNING_DIR to a directory outside the checkout for OHOS debug signing material",
    )?);
    let files = ["debug.p12", "app-cert.cer", "profile.p7b"];
    if files.iter().all(|name| directory.join(name).is_file()) {
        for name in files {
            package::plain(&directory.join(name))?;
        }
        return Ok(directory);
    }
    if files.iter().any(|name| directory.join(name).exists()) {
        bail!(
            "incomplete OHOS signing material in {}; remove it to regenerate",
            directory.display()
        );
    }
    fs::create_dir_all(&directory)?;
    let temp = tempfile::tempdir_in(&directory)?;
    let work = temp.path();
    fs::copy(
        tools.test_pki.join("OpenHarmony.p12"),
        work.join("debug.p12"),
    )?;
    // hap-sign-tool accepts CA certificates only from .cer files: split the
    // SDK chain (root CA, application CA, profile-debug certificate).
    let chain = fs::read_to_string(tools.test_pki.join("OpenHarmonyProfileDebug.pem"))?;
    let certificates = pem_certificates(&chain);
    if certificates.len() != 3 {
        bail!(
            "OpenHarmonyProfileDebug.pem must hold root CA, application CA and profile certificate"
        );
    }
    fs::write(work.join("root-ca.cer"), certificates[0])?;
    fs::write(work.join("sub-ca.cer"), certificates[1])?;
    let keystore = |command: &mut Command| {
        command
            .arg("-keystoreFile")
            .arg(work.join("debug.p12"))
            .args(["-keystorePwd", TEST_KEYSTORE_PASSWORD])
            .current_dir(work);
    };
    let mut command = sign_tool(tools);
    command.args(["generate-keypair", "-keyAlias", DEBUG_KEY_ALIAS, "-keyPwd"]);
    command.args([
        TEST_KEYSTORE_PASSWORD,
        "-keyAlg",
        "ECC",
        "-keySize",
        "NIST-P-256",
    ]);
    keystore(&mut command);
    dependencies::run(&mut command)?;
    let mut command = sign_tool(tools);
    command
        .args(["generate-app-cert", "-keyAlias", DEBUG_KEY_ALIAS])
        .args([
            "-keyPwd",
            TEST_KEYSTORE_PASSWORD,
            "-signAlg",
            "SHA256withECDSA",
        ])
        .args(["-issuer", APP_CA, "-issuerKeyAlias", APP_CA_KEY_ALIAS])
        .args([
            "-issuerKeyPwd",
            TEST_KEYSTORE_PASSWORD,
            "-subject",
            DEBUG_SUBJECT,
        ])
        .args(["-validity", "3650", "-rootCaCertFile", "root-ca.cer"])
        .args(["-subCaCertFile", "sub-ca.cer", "-outForm", "certChain"])
        .args(["-outFile", "app-cert.cer"]);
    keystore(&mut command);
    dependencies::run(&mut command)?;
    let app_chain = fs::read_to_string(work.join("app-cert.cer"))?;
    let leaf = pem_certificates(&app_chain)
        .first()
        .copied()
        .context("generated app certificate chain is empty")?;
    let mut profile: serde_json::Value = serde_json::from_slice(&fs::read(
        tools.test_pki.join("UnsgnedDebugProfileTemplate.json"),
    )?)?;
    let now = chrono::Utc::now().timestamp();
    profile["uuid"] = profile_uuid(leaf, now).into();
    profile["validity"] = serde_json::json!({
        "not-before": now,
        "not-after": now + 3650 * 86_400,
    });
    let bundle = profile["bundle-info"]
        .as_object_mut()
        .context("profile template bundle-info")?;
    bundle.insert("developer-id".into(), "Project-Shinkirou".into());
    bundle.insert("bundle-name".into(), BUNDLE_NAME.into());
    bundle.insert("development-certificate".into(), format!("{leaf}\n").into());
    // The template's device list names two OpenHarmony test devices; an
    // unrestricted debug profile is valid on any device that trusts the PKI.
    profile
        .as_object_mut()
        .context("profile template")?
        .remove("debug-info");
    fs::write(
        work.join("profile.json"),
        serde_json::to_vec_pretty(&profile)?,
    )?;
    let mut command = sign_tool(tools);
    command
        .args([
            "sign-profile",
            "-mode",
            "localSign",
            "-keyAlias",
            PROFILE_KEY_ALIAS,
        ])
        .args(["-keyPwd", TEST_KEYSTORE_PASSWORD, "-profileCertFile"])
        .arg(tools.test_pki.join("OpenHarmonyProfileDebug.pem"))
        .args(["-inFile", "profile.json", "-signAlg", "SHA256withECDSA"])
        .args(["-outFile", "profile.p7b"]);
    keystore(&mut command);
    dependencies::run(&mut command)?;
    dependencies::run(
        sign_tool(tools)
            .args(["verify-profile", "-inFile", "profile.p7b"])
            .current_dir(work),
    )?;
    for name in files {
        fs::rename(work.join(name), directory.join(name))?;
    }
    Ok(directory)
}

fn pem_certificates(text: &str) -> Vec<&str> {
    const END: &str = "-----END CERTIFICATE-----";
    let mut certificates = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN CERTIFICATE-----") {
        let Some(end) = rest[start..].find(END) else {
            break;
        };
        certificates.push(&rest[start..start + end + END.len()]);
        rest = &rest[start + end + END.len()..];
    }
    certificates
}

/// RFC 4122 version-4 layout over a digest of the certificate and creation time.
fn profile_uuid(leaf: &str, now: i64) -> String {
    use sha2::{Digest, Sha256};
    let mut bytes: [u8; 16] = Sha256::digest(format!("{leaf}{now}{}", std::process::id()))[..16]
        .try_into()
        .expect("SHA-256 digest is longer than a UUID");
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = hex::encode(bytes);
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn sign_tool(tools: &Tools) -> Command {
    let mut command = Command::new(&tools.java);
    command.arg("-jar").arg(&tools.sign_tool);
    command
}

fn sign_hap(tools: &Tools, signing: &Path, unsigned: &Path, hap: &Path) -> Result<()> {
    dependencies::run(
        sign_tool(tools)
            .args([
                "sign-app",
                "-mode",
                "localSign",
                "-keyAlias",
                DEBUG_KEY_ALIAS,
            ])
            .args(["-keyPwd", TEST_KEYSTORE_PASSWORD, "-appCertFile"])
            .arg(signing.join("app-cert.cer"))
            .arg("-profileFile")
            .arg(signing.join("profile.p7b"))
            .arg("-inFile")
            .arg(unsigned)
            .args(["-signAlg", "SHA256withECDSA", "-keystoreFile"])
            .arg(signing.join("debug.p12"))
            .args(["-keystorePwd", TEST_KEYSTORE_PASSWORD, "-signCode", "1"])
            .arg("-outFile")
            .arg(hap),
    )
}

fn verify_hap(
    tools: &Tools,
    signing: &Path,
    target: Target,
    hap: &Path,
    version: &str,
    commit: &str,
    contents: &StagedHap,
) -> Result<()> {
    let evidence = crate::temporary::directory()?;
    let chain = evidence.path().join("chain.cer");
    let profile = evidence.path().join("profile.p7b");
    dependencies::run(
        sign_tool(tools)
            .args(["verify-app", "-inFile"])
            .arg(hap)
            .arg("-outCertChain")
            .arg(&chain)
            .arg("-outProfile")
            .arg(&profile),
    )?;
    let certs = |path: &Path| -> Result<BTreeSet<String>> {
        Ok(pem_certificates(&fs::read_to_string(path)?)
            .into_iter()
            .map(|pem| pem.split_whitespace().collect())
            .collect())
    };
    let verified = certs(&chain)?;
    if verified.is_empty()
        || verified != certs(&signing.join("app-cert.cer"))?
        || fs::read(&profile)? != fs::read(signing.join("profile.p7b"))?
    {
        bail!("OHOS HAP signer or provision profile differs from the selected signing material");
    }
    verify_archive(target, fs::File::open(hap)?, version, commit, contents)
}

fn verify_archive(
    target: Target,
    hap: impl io::Read + io::Seek,
    version: &str,
    commit: &str,
    contents: &StagedHap,
) -> Result<()> {
    let native_prefix = format!("libs/{}/", target.abi());
    let mut archive = zip::ZipArchive::new(hap)?;
    if archive.has_duplicate_names() {
        bail!("duplicate signed HAP members in the ZIP central directory");
    }
    let mut seen = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_data(index)?;
        let name = entry.name()?;
        let path = name.strip_suffix('/').unwrap_or(&name);
        let folded = path.to_ascii_lowercase();
        if entry.is_symlink()
            || entry.enclosed_name().is_none()
            || name.contains('\\')
            || path.split('/').any(|part| matches!(part, "" | "." | ".."))
            || (folded.starts_with("libs/") && !name.starts_with("libs/"))
            || (folded.starts_with(BUNDLED) && !name.starts_with(BUNDLED))
            || !seen.insert(folded)
        {
            bail!("unsafe or duplicate signed HAP member {name}");
        }
        if let Some(path) = name.strip_prefix("libs/") {
            if entry.is_dir() && path.is_empty() {
                continue;
            }
            let Some(library) = name.strip_prefix(&native_prefix) else {
                bail!("signed HAP contains native libraries outside {native_prefix}");
            };
            if if entry.is_dir() {
                !library.is_empty()
            } else {
                !contents.native.contains_key(library)
            } {
                bail!("unexpected signed HAP native member {name}");
            }
        }
        if let Some(path) = name.strip_prefix(BUNDLED) {
            if entry.is_dir() {
                if !path.is_empty() && !contents.raw.keys().any(|name| name.starts_with(path)) {
                    bail!("unexpected signed HAP bundled directory {name}");
                }
            } else if !contents.raw.contains_key(path) {
                bail!("unexpected signed HAP bundled member {name}");
            }
        }
    }
    for (path, sha256) in &contents.raw {
        let name = format!("{BUNDLED}{path}");
        if package::sha256_reader(archive.by_name(&name)?)? != *sha256 {
            bail!("signed HAP content differs from the staged resource: {name}");
        }
    }
    let module: serde_json::Value = serde_json::from_reader(archive.by_name("module.json")?)?;
    if module["app"]["bundleName"] != BUNDLE_NAME || module["app"]["versionName"] != version {
        bail!("signed HAP bundle name or version differs from the build");
    }
    let receipt: serde_json::Value =
        serde_json::from_reader(archive.by_name(&format!("{BUNDLED}{BUNDLE_RECEIPT}"))?)?;
    if receipt != contents.receipt(target, version, commit) {
        bail!("wrong target, product provenance or roster in signed HAP receipt");
    }
    let sealed: Receipt = {
        let entry = archive.by_name(&format!("{BUNDLED}{}", signed_bundle::FILE))?;
        ensure!(
            entry.is_file() && entry.size() <= signed_bundle::MAX_BYTES,
            "invalid signed HAP receipt"
        );
        serde_json::from_reader(entry.take(signed_bundle::MAX_BYTES + 1))?
    };
    ensure!(
        sealed == contents.sealed(target, version, commit)?,
        "signed HAP core roster differs from the staged receipt"
    );
    let mut libraries = BTreeSet::new();
    for (id, staged) in &contents.cores {
        let expected = &staged.manifest;
        let prefix = format!("cores/{id}/");
        let path = format!("{prefix}core.json");
        let core: package::CorePackage =
            serde_json::from_reader(archive.by_name(&format!("{BUNDLED}{path}"))?)?;
        if !contents.raw.contains_key(&path)
            || core.schema != CORE_SCHEMA
            || core.plugin_id != *id
            || core.library != expected.library
            || core.version != expected.version
            || core.identity != expected.identity
            || core.recognition != expected.recognition
            || core.runtime != expected.runtime
            || core.files.len() != expected.files.len()
            || core.abi != shinki_emu_build::ABI
            || !libraries.insert(expected.library.as_str())
            || contents
                .native
                .get(&core.library)
                .is_none_or(|member| member.role != NativeRole::Core)
        {
            bail!("wrong identity, provenance or ABI for signed HAP core {id}");
        }
        let runtime = core
            .runtime
            .as_ref()
            .context("missing HAP runtime descriptor")?;
        runtime.validate()?;
        ensure!(
            runtime.target == target.rust_target(),
            "wrong HAP runtime target"
        );
        let mut paths = BTreeSet::new();
        for file in &core.files {
            let expected = if file.path == core.library {
                Some(&contents.native[&core.library].sha256)
            } else {
                contents.raw.get(&format!("{prefix}{}", file.path))
            };
            if !paths.insert(file.path.as_str()) || expected != Some(&file.sha256) {
                bail!(
                    "wrong staged hash or duplicate core file: {prefix}{}",
                    file.path
                );
            }
        }
        if !paths.contains(core.library.as_str()) {
            bail!("signed HAP core {id} must record its library");
        }
        let product_source = contents.raw.get(&format!("{prefix}source-commit.txt"));
        let has_product_record = paths.contains("source-commit.txt");
        let valid_source = if core.identity.is_none() {
            has_product_record
                && product_source == Some(&hex::encode(Sha256::digest(staged.commit.as_bytes())))
        } else {
            !has_product_record && product_source.is_none()
        };
        if !valid_source {
            bail!("wrong source commit payload for signed HAP core {id}");
        }
    }
    if contents
        .native
        .get(MANAGER)
        .is_none_or(|member| member.role != NativeRole::Manager)
        || libraries.len()
            != contents
                .native
                .values()
                .filter(|member| member.role == NativeRole::Core)
                .count()
    {
        bail!("incomplete OHOS HAP component roster");
    }
    let mut needed = BTreeMap::new();
    for (name, member) in &contents.native {
        needed.insert(
            name.as_str(),
            verify_native_member(&mut archive, target, name, member)?,
        );
    }
    verify_native_closure(target, contents, &needed, true)
}

fn verify_native_closure(
    target: Target,
    contents: &StagedHap,
    needed: &BTreeMap<&str, BTreeSet<String>>,
    review_core_dependencies: bool,
) -> Result<()> {
    fn visit<'a>(
        name: &'a str,
        target: Target,
        contents: &StagedHap,
        needed: &'a BTreeMap<&str, BTreeSet<String>>,
        visiting: &mut BTreeSet<&'a str>,
        done: &mut BTreeSet<&'a str>,
    ) -> Result<()> {
        if !done.contains(name) {
            if !visiting.insert(name) {
                bail!("cyclic OHOS HAP native dependency at {name}");
            }
            for dep in &needed[name] {
                if binary::system(dep, target.rust_target()) {
                    continue;
                }
                match contents.native.get(dep) {
                    Some(member) if member.role == NativeRole::Dependency => {}
                    Some(_) => bail!("{name} must not depend on HAP component {dep}"),
                    None => bail!("{name} is missing HAP dependency {dep}"),
                }
                visit(dep, target, contents, needed, visiting, done)?;
            }
            visiting.remove(name);
            done.insert(name);
        }
        Ok(())
    }
    let mut visiting = BTreeSet::new();
    let mut used = BTreeSet::new();
    visit(MANAGER, target, contents, needed, &mut visiting, &mut used)?;
    used.remove(MANAGER);
    for core in contents.cores.values() {
        let name = core.manifest.library.as_str();
        let mut closure = BTreeSet::new();
        visit(name, target, contents, needed, &mut visiting, &mut closure)?;
        closure.remove(name);
        if review_core_dependencies
            && (closure.len() != core.dependencies.len()
                || closure
                    .iter()
                    .any(|name| !core.dependencies.contains(*name)))
        {
            bail!("{name} does not match its OHOS core input dependency closure");
        }
        used.extend(closure);
    }
    if used.len() + contents.cores.len() + 1 != contents.native.len() {
        bail!("OHOS HAP contains an unused native dependency");
    }
    Ok(())
}

fn verify_native_member(
    archive: &mut zip::ZipArchive<impl io::Read + io::Seek>,
    target: Target,
    library: &str,
    member: &NativeMember,
) -> Result<BTreeSet<String>> {
    let name = format!("libs/{}/{library}", target.abi());
    let mut entry = archive.by_name(&name)?;
    if entry.compression() != zip::CompressionMethod::Stored
        || entry
            .data_start()
            .is_none_or(|offset| offset % target.page_size() != 0)
    {
        bail!(
            "{name} must be stored uncompressed on a {}-byte page boundary",
            target.page_size()
        );
    }
    let mut bytes = Vec::new();
    entry.read_to_end(&mut bytes)?;
    if hex::encode(Sha256::digest(&bytes)) != member.sha256 {
        bail!("signed HAP content differs from the staged library: {name}");
    }
    verify_native(target, &bytes, library, member.role)
}

fn verify_native(
    target: Target,
    bytes: &[u8],
    name: &str,
    role: NativeRole,
) -> Result<BTreeSet<String>> {
    let expected = || {
        format!(
            "{name} is not a loadable {} ELF64 shared library",
            target.abi()
        )
    };
    let object::File::Elf64(file) = object::File::parse(bytes).with_context(expected)? else {
        bail!("{}", expected());
    };
    let segment_types = || {
        file.elf_program_headers()
            .iter()
            .map(|header| header.p_type(file.endian()))
    };
    if file.architecture() != target.architecture()
        || !file.is_little_endian()
        || file.kind() != object::ObjectKind::Dynamic
        || !segment_types().any(|kind| kind == object::elf::PT_LOAD)
        || !segment_types().any(|kind| kind == object::elf::PT_DYNAMIC)
        || segment_types().any(|kind| kind == object::elf::PT_INTERP)
    {
        bail!("{}", expected());
    }
    let endian = file.endian();
    let mut loads = file
        .elf_program_headers()
        .iter()
        .filter(|header| header.p_type(endian) == object::elf::PT_LOAD);
    if !loads.all(|load| {
        load.p_align(endian) >= target.page_size()
            && load.p_offset(endian) % target.page_size()
                == load.p_vaddr(endian) % target.page_size()
            && load.p_filesz(endian) <= load.p_memsz(endian)
            && load.data(endian, bytes).is_ok()
    }) {
        bail!("{name} has invalid ELF load segment alignment or bounds");
    }
    match role {
        NativeRole::Core => {
            if !file.dynamic_symbols().any(|symbol| {
                symbol.is_global()
                    && symbol.kind() == object::SymbolKind::Text
                    && symbol.is_definition()
                    && symbol.name_bytes() == Ok(b"shinki_emu_query".as_slice())
            }) {
                bail!("{name} does not export shinki_emu_query");
            }
        }
        _ if file.dynamic_symbols().chain(file.symbols()).any(|symbol| {
            symbol.is_definition() && symbol.name_bytes() == Ok(b"shinki_emu_query".as_slice())
        }) =>
        {
            bail!("{name} is not a core and must not define a core query");
        }
        _ => {}
    }
    let mut dynamic = file
        .elf_program_headers()
        .iter()
        .filter(|header| header.p_type(endian) == object::elf::PT_DYNAMIC);
    let entries = dynamic
        .next()
        .expect("validated PT_DYNAMIC")
        .dynamic(endian, bytes)?
        .context("missing ELF dynamic table")?;
    if dynamic.next().is_some() {
        bail!("{name} has more than one ELF dynamic table");
    }
    let entries = &entries[..entries
        .iter()
        .position(|entry| entry.tag(endian) == object::elf::DT_NULL)
        .context("ELF dynamic table lacks DT_NULL")?];
    if entries.iter().any(|entry| {
        matches!(
            entry.tag(endian),
            object::elf::DT_RPATH | object::elf::DT_RUNPATH
        )
    }) {
        bail!("{name} must use the app linker namespace, not ELF RPATH/RUNPATH");
    }
    let mut needed = BTreeSet::new();
    if entries.iter().any(|entry| {
        matches!(
            entry.tag(endian),
            object::elf::DT_NEEDED | object::elf::DT_SONAME
        )
    }) {
        let field = |tag| {
            entries
                .iter()
                .find(|entry| entry.tag(endian) == tag)
                .map(|entry| entry.d_val(endian))
                .context("missing ELF dynamic string table")
        };
        let address = field(object::elf::DT_STRTAB)?;
        let size = field(object::elf::DT_STRSZ)?;
        let mut data = None;
        for load in file
            .elf_program_headers()
            .iter()
            .filter(|header| header.p_type(endian) == object::elf::PT_LOAD)
        {
            data = load
                .data_range(endian, bytes, address, size)
                .map_err(|_| anyhow::anyhow!("invalid ELF load segment range"))?;
            if data.is_some() {
                break;
            }
        }
        let strings = object::read::StringTable::new(
            data.context("ELF dynamic strings are not in a loadable segment")?,
            0,
            size,
        );
        for entry in entries {
            match entry.tag(endian) {
                object::elf::DT_NEEDED => {
                    let dep = std::str::from_utf8(entry.string(endian, strings)?)?;
                    native_basename(dep)?;
                    needed.insert(dep.to_owned());
                }
                object::elf::DT_SONAME if entry.string(endian, strings)? != name.as_bytes() => {
                    bail!("{name} has a different ELF SONAME");
                }
                _ => {}
            }
        }
    }
    Ok(needed)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use shinki_emu_metadata::{AdapterIdentity, CoreIdentity, UpstreamIdentity, UpstreamRefKind};
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;

    const ONE: (&str, &str) = ("test.alpha", "libshinki_emu_alpha.so");
    const TWO: (&str, &str) = ("test.beta", "libshinki_emu_beta.so");
    const DEP: &str = "libshinki_emu_fixture_dep.so";
    const VERSION: &str = "1.0.0";
    const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
    const CORE_VERSION: &str = "2.1.0";
    const CORE_COMMIT: &str = "0123456789012345678901234567890123456789";
    const FORK_COMMIT: &str = "abcdef0123456789abcdef0123456789abcdef01";

    // The verifier inspects ELF headers and the dynamic symbol table. Build
    // only those fields so the fixture runs on hosts without an OHOS SDK.
    fn elf(target: Target, exports_query: bool) -> Vec<u8> {
        const HEADERS: usize = 64;
        const PROGRAM_LEN: usize = 56;
        const STRINGS: usize = HEADERS + 2 * PROGRAM_LEN;
        const SYMBOLS: usize = 200;
        const DYNAMIC: u64 = 256;
        const SECTIONS: usize = 288;
        const SECTION_LEN: usize = 64;
        let mut bytes = vec![0; SECTIONS + 3 * SECTION_LEN];
        bytes[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
        let machine = match target {
            Target::Arm64 => object::elf::EM_AARCH64,
            Target::X64 => object::elf::EM_X86_64,
        };
        bytes[16..18].copy_from_slice(&object::elf::ET_DYN.0.to_le_bytes());
        bytes[18..20].copy_from_slice(&machine.0.to_le_bytes());
        bytes[20..24].copy_from_slice(&1_u32.to_le_bytes());
        bytes[32..40].copy_from_slice(&(HEADERS as u64).to_le_bytes());
        bytes[40..48].copy_from_slice(&(SECTIONS as u64).to_le_bytes());
        bytes[52..54].copy_from_slice(&(HEADERS as u16).to_le_bytes());
        bytes[54..56].copy_from_slice(&(PROGRAM_LEN as u16).to_le_bytes());
        bytes[56..58].copy_from_slice(&2_u16.to_le_bytes());
        bytes[58..60].copy_from_slice(&(SECTION_LEN as u16).to_le_bytes());
        bytes[60..62].copy_from_slice(&3_u16.to_le_bytes());
        // The string table also serves as shstrtab; section names are unused.
        bytes[62..64].copy_from_slice(&1_u16.to_le_bytes());
        bytes[HEADERS..][..4].copy_from_slice(&object::elf::PT_LOAD.0.to_le_bytes());
        bytes[HEADERS + 48..][..8].copy_from_slice(&target.page_size().to_le_bytes());
        bytes[HEADERS + PROGRAM_LEN..][..4]
            .copy_from_slice(&object::elf::PT_DYNAMIC.0.to_le_bytes());
        bytes[HEADERS + PROGRAM_LEN + 8..][..8].copy_from_slice(&DYNAMIC.to_le_bytes());
        bytes[HEADERS + PROGRAM_LEN + 16..][..8].copy_from_slice(&DYNAMIC.to_le_bytes());
        bytes[HEADERS + PROGRAM_LEN + 32..][..8].copy_from_slice(&16_u64.to_le_bytes());
        let names = b"\0shinki_emu_query\0";
        bytes[STRINGS..][..names.len()].copy_from_slice(names);
        let strtab = &mut bytes[SECTIONS + SECTION_LEN..][..SECTION_LEN];
        strtab[4..8].copy_from_slice(&object::elf::SHT_STRTAB.0.to_le_bytes());
        strtab[24..32].copy_from_slice(&(STRINGS as u64).to_le_bytes());
        strtab[32..40].copy_from_slice(&(names.len() as u64).to_le_bytes());
        let symtab = &mut bytes[SECTIONS + 2 * SECTION_LEN..][..SECTION_LEN];
        symtab[4..8].copy_from_slice(&object::elf::SHT_DYNSYM.0.to_le_bytes());
        symtab[24..32].copy_from_slice(&(SYMBOLS as u64).to_le_bytes());
        symtab[32..40].copy_from_slice(&(if exports_query { 48_u64 } else { 24 }).to_le_bytes());
        symtab[40..44].copy_from_slice(&1_u32.to_le_bytes());
        symtab[56..64].copy_from_slice(&24_u64.to_le_bytes());
        if exports_query {
            let symbol = &mut bytes[SYMBOLS + 24..][..24];
            symbol[0..4].copy_from_slice(&1_u32.to_le_bytes());
            symbol[4] = (object::elf::STB_GLOBAL.0 << 4) | object::elf::STT_FUNC.0;
            symbol[6..8].copy_from_slice(&1_u16.to_le_bytes());
        }
        bytes
    }

    fn digest(bytes: &[u8]) -> String {
        hex::encode(Sha256::digest(bytes))
    }

    type Members = Vec<(String, Vec<u8>)>;

    fn fixture_core(
        directory: &Path,
        scratch: &Path,
        (id, name): (&str, &str),
        deps: &[&str],
        identity: Option<&CoreIdentity>,
        target: Target,
    ) -> Result<CoreInput> {
        let root = scratch.join("inputs").join(id);
        let library = directory.join(name);
        let (version, commit) = match identity {
            Some(identity) => (identity.version(), identity.adapter.commit.clone()),
            None => (CORE_VERSION.into(), CORE_COMMIT.into()),
        };
        let mut files: Vec<_> = deps
            .iter()
            .map(|&dep| (directory.join(dep), dep.to_owned()))
            .collect();
        for (name, data) in [
            ("licenses/LICENSE", b"synthetic fixture license".as_slice()),
            ("Resources/fonts/OFL.txt", b"synthetic resource".as_slice()),
        ] {
            let path = root.join(name);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(&path, data)?;
            files.push((path, name.into()));
        }
        if identity.is_none() {
            let path = root.join("source-commit.txt");
            fs::write(&path, &commit)?;
            files.push((path, "source-commit.txt".into()));
        }
        let mut records = vec![package::FileRecord {
            path: name.into(),
            sha256: sha256(&library)?,
        }];
        for (source, name) in &files {
            records.push(package::FileRecord {
                path: name.clone(),
                sha256: sha256(source)?,
            });
        }
        Ok(CoreInput {
            manifest: package::CorePackage {
                schema: CORE_SCHEMA.into(),
                plugin_id: id.into(),
                library: name.into(),
                version,
                identity: identity.cloned(),
                recognition: Default::default(),
                runtime: Some(shinki_emu_metadata::RuntimeDescriptor {
                    display_name: "Fixture".into(),
                    target: target.rust_target().into(),
                    android_context: shinki_emu_metadata::AndroidContext::Optional,
                    implementations: vec![shinki_emu_metadata::CoreImplementation {
                        plugin_id: id.into(),
                        family_id: "fvp".into(),
                    }],
                }),
                abi: shinki_emu_build::ABI.into(),
                files: records,
            },
            commit,
            library,
            files,
        })
    }

    fn fixture(
        target: Target,
        directory: &Path,
        roster: &[(&str, &str)],
        deps: &[&str],
        external: Option<(&str, &CoreIdentity)>,
    ) -> Result<(StagedHap, Members)> {
        let scratch = crate::temporary::directory()?;
        let mut contents = StagedHap::default();
        contents.add_native(MANAGER, &directory.join(MANAGER), NativeRole::Manager)?;
        let mut entries = Vec::new();
        for &(id, name) in roster {
            let identity = external
                .filter(|(external_id, _)| *external_id == id)
                .map(|(_, identity)| identity);
            let input = fixture_core(
                directory,
                scratch.path(),
                (id, name),
                deps,
                identity,
                target,
            )?;
            stage_core_input(&mut contents, name, input, scratch.path(), &mut entries)?;
        }
        let mut members = Vec::new();
        for (basename, member) in &contents.native {
            members.push((
                format!("libs/{}/{basename}", target.abi()),
                fs::read(&member.path)?,
            ));
        }
        let module = serde_json::json!({
            "app": {"bundleName": BUNDLE_NAME, "versionName": VERSION, "versionCode": 1},
            "module": {"name": "entry", "type": "entry", "packageName": "entry"},
        });
        members.push(("module.json".into(), serde_json::to_vec(&module)?));
        let mut raw = BTreeMap::from([
            ("metadata/index.json".to_owned(), b"{}".to_vec()),
            (
                BUNDLE_RECEIPT.into(),
                serde_json::to_vec(&contents.receipt(target, VERSION, COMMIT))?,
            ),
        ]);
        for (source, name) in entries {
            raw.insert(name, fs::read(source)?);
        }
        let extraction_list = raw
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        raw.insert("bundled.manifest".to_owned(), extraction_list.into_bytes());
        for (name, data) in raw {
            contents
                .raw
                .entry(name.clone())
                .or_insert_with(|| digest(&data));
            members.push((format!("{BUNDLED}{name}"), data));
        }
        let sealed = serde_json::to_vec(&contents.sealed(target, VERSION, COMMIT)?)?;
        contents
            .raw
            .insert(signed_bundle::FILE.into(), digest(&sealed));
        members.push((format!("{BUNDLED}{}", signed_bundle::FILE), sealed));
        Ok((contents, members))
    }

    fn archive(
        target: Target,
        members: &Members,
        options: Option<(&str, SimpleFileOptions)>,
    ) -> Result<Vec<u8>> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let stored =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (path, bytes) in members {
            let default = if path.starts_with("libs/") {
                stored.with_alignment(target.page_size() as u16)
            } else {
                stored
            };
            writer.start_file(
                path,
                options
                    .filter(|(name, _)| *name == path)
                    .map_or(default, |(_, opts)| opts),
            )?;
            writer.write_all(bytes)?;
        }
        Ok(writer.finish()?.into_inner())
    }

    pub(crate) fn empty_release_fixture(
        path: &Path,
        version: &str,
        commit: &str,
    ) -> Result<serde_json::Value> {
        let target = Target::Arm64;
        let temp = crate::temporary::directory()?;
        let manager = temp.path().join(MANAGER);
        fs::write(&manager, elf(target, false))?;
        let mut contents = StagedHap {
            selection: Selection::None,
            ..StagedHap::default()
        };
        contents.add_native(MANAGER, &manager, NativeRole::Manager)?;
        let sealed = contents.sealed(target, version, commit)?;
        let sealed_bytes = serde_json::to_vec(&sealed)?;
        let mut record = contents.receipt(target, version, commit);
        let members = vec![
            (
                format!("libs/{}/{MANAGER}", target.abi()),
                fs::read(manager)?,
            ),
            (
                format!("{BUNDLED}{BUNDLE_RECEIPT}"),
                serde_json::to_vec(&record)?,
            ),
            (
                format!("{BUNDLED}{}", signed_bundle::FILE),
                sealed_bytes.clone(),
            ),
            (
                "module.json".into(),
                serde_json::to_vec(&serde_json::json!({
                    "app":{"bundleName":BUNDLE_NAME,"versionName":version}
                }))?,
            ),
        ];
        fs::write(path, archive(target, &members, None)?)?;
        record["signed_roster"] = serde_json::to_value(sealed)?;
        record["signed_roster_sha256"] = digest(&sealed_bytes).into();
        record["sha256"] = sha256(path)?.into();
        Ok(record)
    }

    #[test]
    fn ohos_empty_release_has_no_core_or_unrecorded_native_member() -> Result<()> {
        let target = Target::Arm64;
        let inv = Inventory::load(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
        let temp = crate::temporary::directory()?;
        let path = temp.path().join("empty.hap");
        let record = empty_release_fixture(&path, VERSION, COMMIT)?;
        let check = |selection| {
            verify_release_archive(
                &inv,
                target.rust_target(),
                VERSION,
                COMMIT,
                selection,
                &path,
                &record,
            )
        };
        check(Selection::None)?;
        assert!(check(Selection::Configured).is_err());
        let mut zip = zip::ZipArchive::new(fs::File::open(&path)?)?;
        let mut members = Vec::new();
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index)?;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            members.push((entry.name()?.into_owned(), bytes));
        }
        drop(zip);
        members.push((
            format!("libs/{}/{}", target.abi(), ONE.1),
            elf(target, true),
        ));
        fs::write(&path, archive(target, &members, None)?)?;
        assert!(
            check(Selection::None)
                .unwrap_err()
                .to_string()
                .contains("unexpected archived HAP library")
        );
        Ok(())
    }

    #[test]
    fn ohos_configured_release_verifies_the_sealed_sidecar() -> Result<()> {
        let target = Target::X64;
        let inv = Inventory::load(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())?;
        let roster: Vec<_> = cores(&inv, target.rust_target())
            .map(|(core, name)| (core.id.as_str(), name))
            .collect();
        assert_eq!(roster.len(), 1);
        let temp = crate::temporary::directory()?;
        fs::write(temp.path().join(MANAGER), elf(target, false))?;
        fs::write(temp.path().join(roster[0].1), elf(target, true))?;
        let (staged, mut members) = fixture(target, temp.path(), &roster, &[], None)?;
        let mut record = staged.receipt(target, VERSION, COMMIT);
        record["signed_roster"] = serde_json::to_value(staged.sealed(target, VERSION, COMMIT)?)?;
        record["signed_roster_sha256"] = staged.raw[signed_bundle::FILE].clone().into();
        let path = temp.path().join("configured.hap");
        fs::write(&path, archive(target, &members, None)?)?;
        let check = || {
            verify_release_archive(
                &inv,
                target.rust_target(),
                VERSION,
                COMMIT,
                Selection::Configured,
                &path,
                &record,
            )
        };
        check()?;
        let path_in_hap = format!("{BUNDLED}cores/{}/core.json", roster[0].0);
        let (_, bytes) = members
            .iter_mut()
            .find(|(name, _)| *name == path_in_hap)
            .unwrap();
        let mut sidecar: serde_json::Value = serde_json::from_slice(bytes)?;
        sidecar["runtime"]["display_name"] = "Tampered".into();
        *bytes = serde_json::to_vec(&sidecar)?;
        fs::write(&path, archive(target, &members, None)?)?;
        assert!(
            check()
                .unwrap_err()
                .to_string()
                .contains("changed OHOS core sidecar")
        );
        Ok(())
    }

    #[test]
    fn ohos_hap_checks_identity_abi_alignment_roles_and_digests() -> Result<()> {
        for (target, other) in [(Target::Arm64, Target::X64), (Target::X64, Target::Arm64)] {
            let dir = crate::temporary::directory()?;
            let manager = elf(target, false);
            let alpha = elf(target, true);
            let mut beta = alpha.clone();
            beta.push(1);
            for (name, bytes) in [(MANAGER, &manager), (ONE.1, &alpha), (TWO.1, &beta)] {
                fs::write(dir.path().join(name), bytes)?;
            }
            let (single, members) = fixture(target, dir.path(), &[ONE], &[], None)?;
            verify_archive(
                target,
                Cursor::new(archive(target, &members, None)?),
                VERSION,
                COMMIT,
                &single,
            )?;
            let (mut staged, members) = fixture(target, dir.path(), &[ONE, TWO], &[], None)?;
            let good = archive(target, &members, None)?;
            let verify = |target, data, expected: &StagedHap| {
                verify_archive(target, Cursor::new(data), VERSION, COMMIT, expected)
            };
            verify(target, good.clone(), &staged)?;
            assert!(
                verify(other, good, &staged)
                    .unwrap_err()
                    .to_string()
                    .contains("outside libs/")
            );
            let name = format!("libs/{}/{}", target.abi(), TWO.1);

            let path = dir.path().join(TWO.1);
            assert!(staged.add_native(ONE.1, &path, NativeRole::Core).is_err());
            assert!(
                staged
                    .add_native("libshinki_emu_copy.so", &path, NativeRole::Core)
                    .is_err()
            );

            let bad = |members: &Members, reason: &str| -> Result<()> {
                let error = verify(target, archive(target, members, None)?, &staged).unwrap_err();
                assert!(error.to_string().contains(reason), "{error:#}");
                Ok(())
            };
            for extra in [
                format!("libs/{}/{}", target.abi(), DEP),
                format!("{BUNDLED}cores/test.unknown/core.json"),
                format!("libs/{}/{}", other.abi(), DEP),
            ] {
                let reason = if extra.contains(other.abi()) {
                    "outside libs/"
                } else {
                    "unexpected"
                };
                let mut members = members.clone();
                members.push((extra, beta.clone()));
                bad(&members, reason)?;
            }
            let mut duplicate = members.clone();
            let alias = name.replace(TWO.1, &TWO.1.to_ascii_uppercase());
            duplicate.push((alias.clone(), beta.clone()));
            bad(&duplicate, "duplicate")?;
            // Rewrite the same-length alias in both ZIP headers to exercise an
            // exact duplicate; the ZIP writer itself rejects duplicate names.
            let mut exact_duplicate = archive(target, &duplicate, None)?;
            while let Some(i) = exact_duplicate
                .windows(alias.len())
                .position(|bytes| bytes == alias.as_bytes())
            {
                exact_duplicate[i..i + alias.len()].copy_from_slice(name.as_bytes());
            }
            assert!(verify(target, exact_duplicate, &staged).is_err());

            for missing in [&name, &format!("{BUNDLED}cores/{}/core.json", TWO.0)] {
                let mut missing_members = members.clone();
                missing_members.retain(|(path, _)| path != missing);
                assert!(verify(target, archive(target, &missing_members, None)?, &staged).is_err());
            }
            for (changed, reason) in [
                (name.clone(), "staged library"),
                (format!("libs/{}/{MANAGER}", target.abi()), "staged library"),
                (format!("{BUNDLED}cores/{}/core.json", TWO.0), "core.json"),
                (
                    format!("{BUNDLED}cores/{}/source-commit.txt", TWO.0),
                    "source-commit.txt",
                ),
                (
                    format!("{BUNDLED}cores/{}/licenses/LICENSE", TWO.0),
                    "licenses/LICENSE",
                ),
            ] {
                let mut changed_members = members.clone();
                changed_members
                    .iter_mut()
                    .find(|(path, _)| *path == changed)
                    .unwrap()
                    .1[0] ^= 1;
                bad(&changed_members, reason)?;
            }
            let stored = zip::CompressionMethod::Stored;
            for (alignment, compression) in [
                (1, stored),
                (target.page_size() as u16, zip::CompressionMethod::Deflated),
            ] {
                let opts = SimpleFileOptions::default()
                    .with_alignment(alignment)
                    .compression_method(compression);
                let error = verify(
                    target,
                    archive(target, &members, Some((&name, opts)))?,
                    &staged,
                )
                .unwrap_err();
                assert!(error.to_string().contains("stored uncompressed"));
            }
            for (bytes, reason) in [
                (b"not ELF".to_vec(), "not a loadable"),
                (elf(other, true), "not a loadable"),
                (manager.clone(), "does not export"),
            ] {
                let error = verify_native(target, &bytes, TWO.1, NativeRole::Core).unwrap_err();
                assert!(error.to_string().contains(reason), "{error:#}");
            }
            assert!(verify_native(target, &alpha, MANAGER, NativeRole::Manager).is_err());
            assert!(verify_native(target, &alpha, DEP, NativeRole::Dependency).is_err());
            let core = staged.cores.get_mut(TWO.0).unwrap();
            core.manifest.abi = "shinki.emu.native.c.v2".into();
            assert!(verify(target, archive(target, &members, None)?, &staged).is_err());
        }
        Ok(())
    }

    fn replace_raw(staged: &mut StagedHap, members: &mut Members, path: &str, data: Vec<u8>) {
        let member = format!("{BUNDLED}{path}");
        let bytes = &mut members
            .iter_mut()
            .find(|(name, _)| *name == member)
            .unwrap()
            .1;
        staged.raw.insert(path.into(), digest(&data));
        *bytes = data;
    }

    #[test]
    fn ohos_receipt_and_hap_bind_provenance_to_each_artifact() -> Result<()> {
        let target = Target::Arm64;
        let external = ("rfvp", "libshinki_emu_rfvp.so");
        let locked = CoreIdentity {
            upstream: UpstreamIdentity {
                repo: "https://github.com/fixture/rfvp".into(),
                ref_kind: UpstreamRefKind::Tag,
                ref_name: "v1.2".into(),
                commit: "2".repeat(40),
            },
            adapter: AdapterIdentity {
                repo: "https://github.com/Project-Shinkirou/rfvp".into(),
                branch: "shinki-emu".into(),
                commit: FORK_COMMIT.into(),
            },
            release_sequence: 1,
        };
        locked.validate()?;
        let mut swapped = locked.clone();
        swapped.adapter.repo = "https://github.com/Project-Shinkirou/other".into();
        swapped.validate()?;

        let roster = [ONE, external];
        let directory = crate::temporary::directory()?;
        fs::write(directory.path().join(MANAGER), elf(target, false))?;
        for (index, &(_, name)) in roster.iter().enumerate() {
            let mut bytes = elf(target, true);
            bytes.extend(index.to_le_bytes());
            fs::write(directory.path().join(name), bytes)?;
        }
        let (mut staged, mut members) = fixture(
            target,
            directory.path(),
            &roster,
            &[],
            Some((external.0, &locked)),
        )?;
        let verify = |staged: &StagedHap, members: &Members| {
            verify_archive(
                target,
                Cursor::new(archive(target, members, None)?),
                VERSION,
                COMMIT,
                staged,
            )
        };
        verify(&staged, &members)?;

        let good_receipt = staged.receipt(target, VERSION, COMMIT);
        let verify_roster = |staged: &StagedHap, receipt: &serde_json::Value| {
            verify_receipt(
                target,
                VERSION,
                COMMIT,
                receipt,
                staged.cores.values().map(|core| {
                    (
                        core.manifest.library.as_str(),
                        &core.manifest,
                        core.commit.as_str(),
                    )
                }),
            )
        };
        verify_roster(&staged, &good_receipt)?;
        let mut receipt = good_receipt.clone();
        let records = receipt["bundled_cores"].as_array().unwrap();
        let first_party = records
            .iter()
            .find(|record| record["plugin_id"] == ONE.0)
            .unwrap();
        assert_eq!(first_party["version"], CORE_VERSION);
        assert_eq!(first_party["source_commit"], CORE_COMMIT);
        assert!(first_party["identity"].is_null());
        let index = records
            .iter()
            .position(|record| record["plugin_id"] == external.0)
            .unwrap();
        let external_record = &mut receipt["bundled_cores"][index];
        assert_eq!(external_record["version"], locked.version());
        assert_eq!(external_record["source_commit"], FORK_COMMIT);
        assert_eq!(external_record["identity"], serde_json::to_value(&locked)?);

        // A valid foreign identity and its version cannot replace a reviewed input.
        external_record["identity"] = serde_json::to_value(&swapped)?;
        external_record["version"] = swapped.version().into();
        let error = verify_roster(&staged, &receipt).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("wrong OHOS receipt for core rfvp")
        );
        replace_raw(
            &mut staged,
            &mut members,
            BUNDLE_RECEIPT,
            serde_json::to_vec(&receipt)?,
        );
        let error = verify(&staged, &members).unwrap_err();
        assert!(error.to_string().contains("signed HAP receipt"));

        for wrong in [COMMIT, CORE_COMMIT] {
            let mut receipt = good_receipt.clone();
            receipt["bundled_cores"][index]["source_commit"] = wrong.into();
            assert!(verify_roster(&staged, &receipt).is_err());
            replace_raw(
                &mut staged,
                &mut members,
                BUNDLE_RECEIPT,
                serde_json::to_vec(&receipt)?,
            );
            let error = verify(&staged, &members).unwrap_err();
            assert!(error.to_string().contains("signed HAP receipt"));
        }
        let mut receipt = good_receipt.clone();
        let native = format!("libs/{}/{}", target.abi(), external.1);
        receipt["bundled_cores"][index]["sha256"] = "a".repeat(64).into();
        receipt["native_libraries"][&native] = "a".repeat(64).into();
        assert!(verify_roster(&staged, &receipt).is_err());

        for (field, wrong) in [
            ("source_commit", "a".repeat(40)),
            ("target", Target::X64.rust_target().into()),
        ] {
            let mut receipt = good_receipt.clone();
            receipt[field] = wrong.into();
            assert!(verify_roster(&staged, &receipt).is_err());
            replace_raw(
                &mut staged,
                &mut members,
                BUNDLE_RECEIPT,
                serde_json::to_vec(&receipt)?,
            );
            let error = verify(&staged, &members).unwrap_err();
            assert!(error.to_string().contains("signed HAP receipt"));
        }
        replace_raw(
            &mut staged,
            &mut members,
            BUNDLE_RECEIPT,
            serde_json::to_vec(&good_receipt)?,
        );
        let path = format!("cores/{}/core.json", external.0);
        let member = format!("{BUNDLED}{path}");
        let bytes = &members.iter().find(|(name, _)| *name == member).unwrap().1;
        let mut manifest: package::CorePackage = serde_json::from_slice(bytes)?;
        manifest.version = swapped.version();
        manifest.identity = Some(swapped);
        replace_raw(
            &mut staged,
            &mut members,
            &path,
            serde_json::to_vec(&manifest)?,
        );
        let error = verify(&staged, &members).unwrap_err();
        assert!(
            error.to_string().contains("signed HAP core roster"),
            "{error}"
        );
        let forged = serde_json::to_vec(&staged.sealed(target, VERSION, COMMIT)?)?;
        replace_raw(&mut staged, &mut members, signed_bundle::FILE, forged);
        let error = verify(&staged, &members).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("wrong identity, provenance or ABI")
        );

        let (mut staged, mut members) = fixture(
            target,
            directory.path(),
            &roster,
            &[],
            Some((external.0, &locked)),
        )?;
        let source_path = format!("cores/{}/source-commit.txt", ONE.0);
        let manifest_path = format!("cores/{}/core.json", ONE.0);
        let member = format!("{BUNDLED}{manifest_path}");
        let bytes = &members.iter().find(|(name, _)| *name == member).unwrap().1;
        let mut manifest: package::CorePackage = serde_json::from_slice(bytes)?;
        manifest
            .files
            .iter_mut()
            .find(|file| file.path == "source-commit.txt")
            .unwrap()
            .sha256 = digest(COMMIT.as_bytes());
        replace_raw(
            &mut staged,
            &mut members,
            &source_path,
            COMMIT.as_bytes().to_vec(),
        );
        replace_raw(
            &mut staged,
            &mut members,
            &manifest_path,
            serde_json::to_vec(&manifest)?,
        );
        let forged = serde_json::to_vec(&staged.sealed(target, VERSION, COMMIT)?)?;
        replace_raw(&mut staged, &mut members, signed_bundle::FILE, forged);
        let error = verify(&staged, &members).unwrap_err();
        assert!(error.to_string().contains("wrong source commit payload"));
        Ok(())
    }

    #[test]
    fn ohos_core_input_separates_native_closure_from_resources() -> Result<()> {
        let target = Target::X64;
        let directory = crate::temporary::directory()?;
        for (name, payload) in [
            (MANAGER, b"manager".as_slice()),
            (ONE.1, b"core".as_slice()),
            (DEP, b"dependency".as_slice()),
        ] {
            fs::write(directory.path().join(name), payload)?;
        }
        let mut staged = StagedHap::default();
        staged.add_native(
            MANAGER,
            &directory.path().join(MANAGER),
            NativeRole::Manager,
        )?;
        let mut entries = Vec::new();
        let basename = "libshinki_emu_core_alpha.so";
        let input = fixture_core(
            directory.path(),
            directory.path(),
            ONE,
            &[DEP],
            None,
            target,
        )?;
        stage_core_input(&mut staged, basename, input, directory.path(), &mut entries)?;
        assert_eq!(staged.native[basename].path, directory.path().join(ONE.1));
        assert_eq!(staged.native[DEP].role, NativeRole::Dependency);
        let prefix = format!("cores/{}/", ONE.0);
        let paths: BTreeSet<_> = entries
            .iter()
            .map(|(_, path)| path.strip_prefix(&prefix).unwrap())
            .collect();
        assert_eq!(
            paths,
            BTreeSet::from([
                "Resources/fonts/OFL.txt",
                "core.json",
                "licenses/LICENSE",
                "source-commit.txt",
            ])
        );
        let sidecar: package::CorePackage =
            serde_json::from_slice(&fs::read(directory.path().join(ONE.0).join("core.json"))?)?;
        assert_eq!(sidecar.library, basename);
        assert_eq!(sidecar.version, CORE_VERSION);
        assert_eq!(
            sidecar
                .files
                .iter()
                .map(|file| file.path.as_str())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([
                basename,
                "Resources/fonts/OFL.txt",
                "licenses/LICENSE",
                "source-commit.txt",
            ])
        );

        // The Manager has the same dependency, but each producer must supply its own closure.
        let needed = BTreeMap::from([
            (MANAGER, BTreeSet::from([DEP.to_owned()])),
            (basename, BTreeSet::from([DEP.to_owned()])),
            (DEP, BTreeSet::new()),
        ]);
        verify_native_closure(target, &staged, &needed, true)?;
        staged.cores.get_mut(ONE.0).unwrap().dependencies.clear();
        let error = verify_native_closure(target, &staged, &needed, true).unwrap_err();
        assert!(error.to_string().contains("core input dependency closure"));
        Ok(())
    }

    #[test]
    #[ignore = "requires the OpenHarmony SDK and a local fixture output directory"]
    fn ohos_signed_multicore_hap() -> Result<()> {
        let output = PathBuf::from(
            std::env::var_os("SHINKI_EMU_OHOS_FIXTURE_DIR")
                .context("set SHINKI_EMU_OHOS_FIXTURE_DIR outside the checkout")?,
        );
        fs::create_dir_all(&output)?;
        let scratch = crate::temporary::directory()?;
        let tools = tools()?;
        let signing = signing_material(&tools)?;
        let sdk = dependencies::ohos_sdk_native()?;
        let clang = sdk
            .join("llvm/bin")
            .join(if cfg!(windows) { "clang.exe" } else { "clang" });
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let source = root.join("tests/fixtures/ohos_hap.c");
        let includes =
            shinki_emu_build::corekit_root().join("Source/FamilyApi/shinki-emu-abi/include");
        for target in Target::ALL {
            let directory = scratch.path().join(target.abi());
            fs::create_dir(&directory)?;
            for (name, define) in [
                (DEP, "-DFIXTURE_DEPENDENCY"),
                (MANAGER, "-DFIXTURE_MANAGER"),
                (ONE.1, ""),
                (TWO.1, ""),
            ] {
                let mut command = Command::new(&clang);
                command
                    .arg(format!("--target={}", target.llvm_target()))
                    .arg(format!("--sysroot={}", sdk.join("sysroot").display()))
                    .args(["-fPIC", "-nostdlib", "-shared", "-O2", "-Wl,--no-undefined"])
                    .arg(format!("-Wl,-z,max-page-size={}", target.page_size()))
                    .arg(format!("-Wl,-soname,{name}"))
                    .arg("-I")
                    .arg(&includes)
                    .arg(&source);
                if !define.is_empty() {
                    command.arg(define);
                } else {
                    let id = if name == ONE.1 { ONE.0 } else { TWO.0 };
                    command
                        .arg(format!("-DFIXTURE_ID=\"{id}\""))
                        .arg(format!("-DFIXTURE_VERSION=\"{CORE_VERSION}\""));
                }
                if name != DEP {
                    command.arg(directory.join(DEP));
                }
                dependencies::run(command.arg("-o").arg(directory.join(name)))?;
            }
            let (mut staged, members) = fixture(target, &directory, &[ONE, TWO], &[DEP], None)?;
            for basename in [MANAGER, ONE.1, TWO.1] {
                let closure = binary::closure(
                    &directory.join(basename),
                    std::slice::from_ref(&directory),
                    target.rust_target(),
                )?;
                assert_eq!(closure.len(), 1);
                for (path, name) in closure {
                    assert_eq!(name, DEP);
                    staged.add_native(&name, &path, NativeRole::Dependency)?;
                }
            }
            let (no_dep, incomplete) = fixture(target, &directory, &[ONE, TWO], &[], None)?;
            let error = verify_archive(
                target,
                Cursor::new(archive(target, &incomplete, None)?),
                VERSION,
                COMMIT,
                &no_dep,
            )
            .unwrap_err();
            assert!(
                error.to_string().contains("missing HAP dependency"),
                "{error:#}"
            );
            let dep_copy = directory.join("copy.so");
            fs::copy(directory.join(DEP), &dep_copy)?;
            staged.add_native(DEP, &dep_copy, NativeRole::Dependency)?;
            fs::write(&dep_copy, b"different dependency")?;
            assert!(
                staged
                    .add_native(DEP, &dep_copy, NativeRole::Dependency)
                    .is_err()
            );
            let unsigned = directory.join("unsigned.hap");
            fs::write(&unsigned, archive(target, &members, None)?)?;
            let signed = output.join(format!("synthetic-{}.hap", target.abi()));
            sign_hap(&tools, &signing, &unsigned, &signed)?;
            verify_hap(&tools, &signing, target, &signed, VERSION, COMMIT, &staged)?;
            eprintln!(
                "verified signed {} fixture: {}",
                target.abi(),
                sha256(&signed)?
            );
        }
        Ok(())
    }
}
