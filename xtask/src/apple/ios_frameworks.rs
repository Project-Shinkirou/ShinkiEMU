use crate::{
    binary,
    build::{self, BuildArtifact},
    core_inputs::{CoreInput, Inputs},
    cores::{Core, Inventory},
    package::{self, CorePackage, FileRecord},
};
use anyhow::{Context, Result, bail, ensure};
use object::{Object, ObjectKind, macho, read::macho::MachHeader};
use serde::{Deserialize, Serialize};
use shinki_emu_metadata::CoreIdentity;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Seek},
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) const TARGETS: [&str; 3] = [
    "aarch64-apple-ios",
    "aarch64-apple-ios-sim",
    "x86_64-apple-ios",
];
const APP_ID: &str = "org.shinkirou.shinkiemu";
pub(crate) const MANIFEST: &str = "ios.json";
const SCHEMA: &str = "shinki.emu.ios_package.v2";
const CORE_SCHEMA: &str = "shinki.emu.core_package.v1";
const SOURCE_COMMIT: &str = "source-commit.txt";

pub(crate) fn target_supported(target: &str) -> bool {
    TARGETS.contains(&target)
}

pub(crate) fn device(target: &str) -> bool {
    target == TARGETS[0]
}

pub(crate) fn validate_inventory(inv: &Inventory) -> Result<()> {
    let has_manager = inv
        .targets
        .iter()
        .any(|target| target.manager_supported && target_supported(&target.triple));
    ensure!(
        !has_manager || inv.cores.iter().any(|core| core.ios_framework),
        "iOS Manager requires at least one declared Framework"
    );
    Ok(())
}

pub(crate) fn require_native_host() -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("iOS Framework packaging requires native macOS and Xcode");
    }
    Ok(())
}

fn install_name(id: &str) -> String {
    format!("@rpath/{id}.framework/{id}")
}

pub(super) fn sign(path: &Path, app: bool) -> Result<()> {
    super::checked(
        Command::new("codesign")
            .args(["--force", "--timestamp=none", "--sign", "-"])
            .arg(path),
    )?;
    let mut verify = Command::new("codesign");
    verify.args(["--verify", "--strict"]);
    if app {
        verify.arg("--deep");
    }
    super::checked(verify.arg(path))
}

fn validate_image(path: &Path, target: &str, framework_id: Option<&str>) -> Result<()> {
    package::plain(path)?;
    let bytes = fs::read(path)?;
    let object::File::MachO64(image) = object::File::parse(bytes.as_slice())? else {
        bail!("expected a thin Mach-O64 image");
    };
    let arch = if target.starts_with("aarch64") {
        object::Architecture::Aarch64
    } else {
        object::Architecture::X86_64
    };
    let platform = if device(target) {
        macho::PLATFORM_IOS
    } else {
        macho::PLATFORM_IOSSIMULATOR
    };
    ensure!(
        image.architecture() == arch,
        "wrong Mach-O architecture for {target}"
    );
    let kind = if framework_id.is_some() {
        ObjectKind::Dynamic
    } else {
        ObjectKind::Executable
    };
    ensure!(image.kind() == kind, "wrong Mach-O image type");

    let expected_name = framework_id.map(install_name);
    let endian = image.endian();
    let mut commands = image
        .macho_header()
        .load_commands(endian, image.data(), 0)?;
    let (mut target_found, mut name_found) = (false, false);
    while let Some(command) = commands.next()? {
        if let Some((version, _)) = command.build_version(endian)? {
            ensure!(
                !target_found
                    && version.platform.get(endian) == platform
                    && version.minos.get(endian) <= macho::Version::new(16, 0, 0),
                "wrong Mach-O platform or deployment target for {target}"
            );
            target_found = true;
        }
        if command.cmd() == macho::LC_ID_DYLIB {
            let id: &macho::DylibCommand<_> = command.data()?;
            ensure!(
                !name_found
                    && expected_name.as_deref().map(str::as_bytes)
                        == Some(command.string(endian, id.dylib.name)?),
                "wrong Framework install name"
            );
            name_found = true;
        }
        if let Some(dependency) = command.dylib()? {
            let name = std::str::from_utf8(command.string(endian, dependency.dylib.name)?)?;
            ensure!(
                binary::system(name, target),
                "non-system dylib dependency {name}; iOS Frameworks must link private dependencies into their own image"
            );
        }
    }
    ensure!(
        target_found && name_found == framework_id.is_some(),
        "missing required Mach-O load command"
    );
    if framework_id.is_some() {
        for export in image.exports()? {
            let export = export?;
            if export.name() == object::NameOrOrdinal::Name(b"_shinki_emu_query".as_slice())
                && matches!(export.target(), object::ExportTarget::Address { .. })
            {
                return Ok(());
            }
        }
        bail!("Framework does not export shinki_emu_query");
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Framework {
    version: String,
    source_commit: String,
    identity: Option<CoreIdentity>,
    sha256: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Manifest {
    schema: String,
    source_commit: String,
    version: String,
    target: String,
    distribution: String,
    frameworks: BTreeMap<String, Framework>,
}

fn distribution(target: &str) -> &'static str {
    if device(target) {
        "ad-hoc-device-sideload"
    } else {
        "ad-hoc-simulator-test"
    }
}

fn lower_hex(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn framework_plist(
    id: &str,
    target: &str,
    version: &str,
    identity: Option<&CoreIdentity>,
    source_commit: &str,
) -> Result<String> {
    let platform = if device(target) {
        "iPhoneOS"
    } else {
        "iPhoneSimulator"
    };
    // External identities are not SemVer. Their release sequence supplies the
    // numeric Apple version; the exact version is recorded for both core kinds.
    let short_version = if let Some(identity) = identity {
        format!("{}.0.0", identity.release_sequence)
    } else {
        let parsed = semver::Version::parse(version)?;
        format!("{}.{}.{}", parsed.major, parsed.minor, parsed.patch)
    };
    let bundle_id = id.replace('_', "-");
    Ok(format!(
        concat!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict>",
            "<key>CFBundleExecutable</key><string>{}</string><key>CFBundleName</key><string>{}</string>",
            "<key>CFBundleIdentifier</key><string>{}.core.{}</string><key>CFBundlePackageType</key><string>FMWK</string>",
            "<key>CFBundleShortVersionString</key><string>{}</string><key>CFBundleVersion</key><string>1</string>",
            "<key>ShinkiEMUCoreVersion</key><string>{}</string><key>ShinkiEMUCoreSourceCommit</key><string>{}</string>",
            "<key>CFBundleSupportedPlatforms</key><array><string>{}</string></array>",
            "<key>MinimumOSVersion</key><string>16.0</string></dict></plist>"
        ),
        id, id, APP_ID, bundle_id, short_version, version, source_commit, platform
    ))
}

fn library_record(manifest: &CorePackage) -> Result<&FileRecord> {
    manifest
        .files
        .iter()
        .find(|file| file.path == manifest.library)
        .context("missing Framework executable record")
}

fn verify_archived_core<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    base: &str,
    id: &str,
    record: &Framework,
) -> Result<()> {
    let sidecar = zip.by_name(&format!("{base}/core.json"))?;
    ensure!(
        sidecar.is_file() && !sidecar.is_symlink() && sidecar.size() <= 1024 * 1024,
        "invalid archived iOS core sidecar for {id}"
    );
    let sidecar: CorePackage = serde_json::from_reader(sidecar)?;
    let first_party = record.identity.is_none();
    let file_count = if first_party { 2 } else { 1 };
    ensure!(
        sidecar.schema == CORE_SCHEMA
            && sidecar.abi == shinki_emu_build::ABI
            && sidecar.plugin_id == id
            && sidecar.library == id
            && sidecar.version == record.version
            && sidecar.identity == record.identity
            && sidecar.files.len() == file_count
            && library_record(&sidecar)?.sha256 == record.sha256,
        "archived iOS core sidecar differs from the manifest: {id}"
    );
    if first_party {
        let source = sidecar
            .files
            .iter()
            .find(|file| file.path == SOURCE_COMMIT)
            .context("missing iOS core source record")?;
        let commit = zip.by_name(&format!("{base}/{SOURCE_COMMIT}"))?;
        ensure!(
            commit.is_file()
                && !commit.is_symlink()
                && commit.size() == 40
                && source.sha256 == package::sha256_reader(record.source_commit.as_bytes())?
                && package::sha256_reader(commit)? == source.sha256,
            "archived iOS core source marker differs from the manifest: {id}"
        );
    }
    Ok(())
}

impl Manifest {
    pub(crate) fn validate(
        &self,
        inv: &Inventory,
        target: &str,
        version: &str,
        commit: &str,
    ) -> Result<()> {
        ensure!(
            self.distribution == distribution(target),
            "iOS package does not match its distribution channel"
        );
        self.validate_build(inv, target, version, commit)
    }

    fn validate_build(
        &self,
        inv: &Inventory,
        target: &str,
        version: &str,
        commit: &str,
    ) -> Result<()> {
        ensure!(
            target_supported(target)
                && self.schema == SCHEMA
                && self.source_commit == commit
                && self.version == version
                && self.target == target,
            "iOS package does not match the exact-head test row {version}/{target}/{commit}"
        );
        let mut expected = inv.cores.iter().filter(|core| core.ios_framework);
        ensure!(
            self.frameworks.len() == expected.clone().count()
                && expected.all(|core| self.frameworks.contains_key(&core.id)),
            "missing or unexpected iOS Frameworks in manifest"
        );
        for (id, entry) in &self.frameworks {
            let identity = inv.core(id)?.identity(&inv.root)?;
            shinki_emu_metadata::validate_core_version(&entry.version, identity.as_ref())
                .with_context(|| format!("invalid iOS Framework version for {id}"))?;
            let source_matches = if let Some(identity) = &identity {
                entry.source_commit == identity.adapter.commit
            } else {
                entry.version != "0.0.0-local"
            };
            ensure!(
                entry.identity == identity
                    && source_matches
                    && lower_hex(&entry.source_commit, 40)
                    && lower_hex(&entry.sha256, 64),
                "invalid iOS Framework identity, source commit or hash for {id}"
            );
        }
        Ok(())
    }

    pub(crate) fn verify_release_archive(&self, path: &Path) -> Result<()> {
        let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
        if device(&self.target) {
            self.verify_app(&mut zip, "Payload/ShinkiEMU.app")
        } else {
            self.verify_manifest_entry(&mut zip, MANIFEST)?;
            self.verify_app(&mut zip, "ShinkiEMU-simulator-test.app")
        }
    }

    fn verify_manifest_entry<R: Read + Seek>(
        &self,
        zip: &mut zip::ZipArchive<R>,
        path: &str,
    ) -> Result<()> {
        let entry = zip.by_name(path)?;
        ensure!(
            entry.is_file() && !entry.is_symlink() && entry.size() <= 64 * 1024,
            "invalid iOS package manifest entry {path}"
        );
        ensure!(
            serde_json::from_reader::<_, Self>(entry)? == *self,
            "archived iOS manifest differs from release record"
        );
        Ok(())
    }

    fn verify_app<R: Read + Seek>(&self, zip: &mut zip::ZipArchive<R>, app: &str) -> Result<()> {
        self.verify_manifest_entry(zip, &format!("{app}/{MANIFEST}"))?;
        let exists = |zip: &mut zip::ZipArchive<R>, name: &str| -> Result<()> {
            let entry = zip
                .by_name(name)
                .with_context(|| format!("missing iOS bundle entry {name}"))?;
            ensure!(
                entry.is_file() && !entry.is_symlink() && entry.size() > 0,
                "invalid iOS bundle entry {name}"
            );
            Ok(())
        };
        exists(zip, &format!("{app}/shinki-emu-manager"))?;
        exists(zip, &format!("{app}/_CodeSignature/CodeResources"))?;
        let profile = format!("{app}/embedded.mobileprovision");
        ensure!(
            !zip.file_names()
                .any(|path| path.is_ok_and(|path| path.eq_ignore_ascii_case(&profile))),
            "the iOS archive must not ship a provisioning profile"
        );
        let prefix = format!("{app}/Frameworks/");
        let mut actual = BTreeSet::new();
        for path in zip.file_names() {
            let path = path?;
            if let Some(leaf) = path
                .strip_prefix(&prefix)
                .and_then(|path| path.split('/').next())
                && !leaf.is_empty()
            {
                actual.insert(leaf.to_owned());
            }
        }
        let expected: BTreeSet<_> = self
            .frameworks
            .keys()
            .map(|id| format!("{id}.framework"))
            .collect();
        ensure!(
            actual == expected,
            "archived iOS Framework inventory differs from the manifest"
        );
        for (id, record) in &self.frameworks {
            let framework = format!("{app}/Frameworks/{id}.framework");
            let plist = framework_plist(
                id,
                &self.target,
                &record.version,
                record.identity.as_ref(),
                &record.source_commit,
            )?;
            let matches = {
                let archived = zip.by_name(&format!("{framework}/Info.plist"))?;
                archived.is_file()
                    && !archived.is_symlink()
                    && archived.size() == plist.len() as u64
                    && package::sha256_reader(archived)?
                        == package::sha256_reader(plist.as_bytes())?
            };
            ensure!(
                matches,
                "archived iOS Framework plist differs from the manifest: {id}"
            );
            exists(zip, &format!("{framework}/_CodeSignature/CodeResources"))?;
            verify_archived_core(zip, &format!("{app}/cores/{id}"), id, record)?;
            let image = zip
                .by_name(&format!("{framework}/{id}"))
                .with_context(|| format!("missing iOS Framework executable {id}"))?;
            ensure!(
                image.is_file()
                    && !image.is_symlink()
                    && image.size() > 0
                    && package::sha256_reader(image)? == record.sha256,
                "archived iOS Framework does not match the manifest: {id}"
            );
        }
        Ok(())
    }
}

pub(crate) fn device_filename(target: &str, version: &str) -> String {
    format!("ShinkiEMU-{version}-{target}-device-sideload.ipa")
}

pub(crate) fn read_manifest(
    inv: &Inventory,
    dir: &Path,
    target: &str,
    version: &str,
    commit: &str,
) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_slice(
        &fs::read(dir.join(MANIFEST)).context("missing packaged iOS manifest")?,
    )?;
    manifest.validate(inv, target, version, commit)?;
    Ok(manifest)
}

pub(crate) fn build_device_closure(inv: &Inventory, version: &str) -> Result<Manifest> {
    let target = TARGETS[0];
    let inputs = Inputs::from_environment()?;
    let manager = build::package_artifact(inv, target, "manager", version)?;
    validate_image(&manager.library, target, None)
        .context("validating the iOS Manager executable")?;
    let commit = manager.source_commit.context("iOS Manager source commit")?;
    let mut frameworks = BTreeMap::new();
    for core in inv.cores.iter().filter(|core| core.ios_framework) {
        let input = load_framework(&inputs, inv, core, target)?;
        let sha256 = library_record(&input.manifest)?.sha256.clone();
        let entry = Framework {
            version: input.manifest.version,
            source_commit: input.commit,
            identity: input.manifest.identity,
            sha256,
        };
        frameworks.insert(core.id.clone(), entry);
    }
    let manifest = Manifest {
        schema: SCHEMA.into(),
        source_commit: commit.clone(),
        version: version.into(),
        target: target.into(),
        distribution: "unsigned-device-build".into(),
        frameworks,
    };
    manifest.validate_build(inv, target, version, &commit)?;
    Ok(manifest)
}

fn load_framework(
    inputs: &Inputs,
    inv: &Inventory,
    core: &Core,
    target: &str,
) -> Result<CoreInput> {
    let input = inputs.core(inv, core, target)?;
    validate_image(&input.library, target, Some(&core.id))
        .with_context(|| format!("validating iOS Framework {}/{target}", core.id))?;
    Ok(input)
}

pub(crate) fn stage(
    inv: &Inventory,
    manager: &BuildArtifact,
    stage: &Path,
    version: &str,
) -> Result<()> {
    let inputs = Inputs::from_environment()?;
    let target = &manager.target;
    let commit = manager
        .source_commit
        .as_deref()
        .context("iOS Manager source commit")?;
    validate_image(&manager.library, target, None)
        .context("validating the iOS Manager executable")?;
    let frameworks = stage.join("Frameworks");
    fs::create_dir(&frameworks)?;
    let mut records = BTreeMap::new();
    for core in inv.cores.iter().filter(|core| core.ios_framework) {
        let input = load_framework(&inputs, inv, core, target)?;
        let record = stage_framework(core, target, stage, input)
            .with_context(|| format!("staging iOS Framework {}/{target}", core.id))?;
        records.insert(core.id.clone(), record);
    }
    let manifest = Manifest {
        schema: SCHEMA.into(),
        source_commit: commit.into(),
        version: version.into(),
        target: target.clone(),
        distribution: distribution(target).into(),
        frameworks: records,
    };
    manifest.validate(inv, target, version, commit)?;
    fs::write(stage.join(MANIFEST), serde_json::to_vec_pretty(&manifest)?)?;
    Ok(())
}

fn stage_framework(core: &Core, target: &str, stage: &Path, input: CoreInput) -> Result<Framework> {
    let id = &core.id;
    let CoreInput {
        manifest: mut sidecar,
        commit,
        library,
        files,
    } = input;

    let framework = stage.join("Frameworks").join(format!("{id}.framework"));
    fs::create_dir(&framework)?;
    let executable = framework.join(id);
    fs::copy(library, &executable)?;
    copy_framework_payload(core, stage, files)?;
    fs::write(
        framework.join("Info.plist"),
        framework_plist(
            id,
            target,
            &sidecar.version,
            sidecar.identity.as_ref(),
            &commit,
        )?,
    )?;
    sign(&framework, false)?;

    // Bind the delivered image to its receipt before recipient-side re-signing.
    let dir = stage.join("cores").join(id);
    fs::create_dir_all(&dir)?;
    let sha256 = package::sha256(&executable)?;
    // Keep the producer metadata and source record, rebasing only the executable
    // to its Framework name and hashing it after codesign.
    sidecar
        .files
        .retain(|file| file.path == sidecar.library || file.path == SOURCE_COMMIT);
    let image = sidecar
        .files
        .iter_mut()
        .find(|file| file.path == sidecar.library)
        .context("missing Framework executable record")?;
    image.path.clone_from(id);
    image.sha256.clone_from(&sha256);
    sidecar.library.clone_from(id);
    fs::write(dir.join("core.json"), serde_json::to_vec_pretty(&sidecar)?)?;
    Ok(Framework {
        version: sidecar.version,
        source_commit: commit,
        identity: sidecar.identity,
        sha256,
    })
}

fn copy_framework_payload(
    core: &Core,
    stage: &Path,
    mut files: Vec<(PathBuf, String)>,
) -> Result<()> {
    let id = &core.id;
    let notices = format!("licenses/frameworks/{id}");
    let sidecar = format!("cores/{id}");
    let mut resources = format!("Frameworks/{id}.framework");
    let subdir = core.ios_resource_subdir.as_deref();
    if let Some(subdir) = subdir {
        resources.push('/');
        resources.push_str(subdir);
    }
    for (_, path) in &mut files {
        let root = if path == SOURCE_COMMIT {
            &sidecar
        } else if path.starts_with("licenses/") {
            &notices
        } else {
            let top = subdir.unwrap_or(path).split('/').next().unwrap();
            ensure!(
                ![id.as_str(), "Info.plist", "_CodeSignature"]
                    .iter()
                    .any(|name| top.eq_ignore_ascii_case(name)),
                "iOS Framework resource collides with bundle metadata: {path}"
            );
            &resources
        };
        *path = format!("{root}/{path}");
    }
    package::copy_entries(&files, stage)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn manifest_for(inv: &Inventory, target: &str, version: &str, commit: &str) -> Manifest {
        Manifest {
            schema: SCHEMA.into(),
            source_commit: commit.into(),
            version: version.into(),
            target: target.into(),
            distribution: distribution(target).into(),
            frameworks: inv
                .cores
                .iter()
                .filter(|core| core.ios_framework)
                .map(|core| {
                    let id = core.id.as_str();
                    let identity = core.identity(&inv.root).unwrap();
                    let version = identity
                        .as_ref()
                        .map_or_else(|| "1.2.3-beta.4".into(), CoreIdentity::version);
                    let source_commit = identity.as_ref().map_or_else(
                        || "c".repeat(40),
                        |identity| identity.adapter.commit.clone(),
                    );
                    let sha256 = package::sha256_reader(id.as_bytes()).unwrap();
                    (
                        id.into(),
                        Framework {
                            version,
                            source_commit,
                            identity,
                            sha256,
                        },
                    )
                })
                .collect(),
        }
    }

    fn inventory() -> Inventory {
        Inventory::load(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()).unwrap()
    }

    #[test]
    fn release_manifest_rejects_missing_framework_and_wrong_head() {
        let mut inv = inventory();
        let mut manifest = manifest_for(&inv, TARGETS[0], "0.1.0", &"a".repeat(40));
        manifest
            .validate(&inv, TARGETS[0], "0.1.0", &"a".repeat(40))
            .unwrap();
        manifest.distribution = "unsigned-device-build".into();
        assert!(
            manifest
                .validate(&inv, TARGETS[0], "0.1.0", &"a".repeat(40))
                .is_err()
        );
        manifest.distribution = distribution(TARGETS[0]).into();
        assert!(
            manifest
                .validate(&inv, TARGETS[0], "0.1.0", &"b".repeat(40))
                .is_err()
        );
        let (missing, _) = manifest.frameworks.pop_first().unwrap();
        assert!(
            manifest
                .validate(&inv, TARGETS[0], "0.1.0", &"a".repeat(40))
                .is_err()
        );
        inv.cores.retain(|core| core.id != missing);
        manifest
            .validate(&inv, TARGETS[0], "0.1.0", &"a".repeat(40))
            .unwrap();
    }

    fn put(path: &Path, contents: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    // Test archive verification only; actual code signing runs before archival.
    fn stage_app_fixture(app: &Path, manifest: &Manifest) {
        put(&app.join(MANIFEST), &serde_json::to_vec(manifest).unwrap());
        put(&app.join("shinki-emu-manager"), b"manager");
        put(&app.join("_CodeSignature/CodeResources"), b"app seal");
        for (id, record) in &manifest.frameworks {
            let dir = app.join("Frameworks").join(format!("{id}.framework"));
            put(
                &dir.join("Info.plist"),
                framework_plist(
                    id,
                    &manifest.target,
                    &record.version,
                    record.identity.as_ref(),
                    &record.source_commit,
                )
                .unwrap()
                .as_bytes(),
            );
            put(&dir.join("_CodeSignature/CodeResources"), b"framework seal");
            put(&dir.join(id), id.as_bytes());
            let dir = app.join("cores").join(id);
            let mut files = vec![FileRecord {
                path: id.clone(),
                sha256: record.sha256.clone(),
            }];
            if record.identity.is_none() {
                fs::create_dir_all(&dir).unwrap();
                files.push(
                    package::write_product_source_commit(&dir, &record.source_commit).unwrap(),
                );
            }
            let sidecar = CorePackage {
                schema: CORE_SCHEMA.into(),
                plugin_id: id.clone(),
                library: id.clone(),
                version: record.version.clone(),
                identity: record.identity.clone(),
                recognition: Default::default(),
                abi: shinki_emu_build::ABI.into(),
                files,
            };
            put(
                &dir.join("core.json"),
                &serde_json::to_vec(&sidecar).unwrap(),
            );
        }
    }

    pub(crate) fn release_archive_fixture(
        inv: &Inventory,
        target: &str,
        version: &str,
        commit: &str,
        out: &Path,
    ) -> Manifest {
        let manifest = manifest_for(inv, target, version, commit);
        let temp = crate::temporary::directory().unwrap();
        let stage = temp.path().join("stage");
        if device(target) {
            stage_app_fixture(&stage.join("Payload/ShinkiEMU.app"), &manifest);
        } else {
            put(
                &stage.join(MANIFEST),
                &serde_json::to_vec(&manifest).unwrap(),
            );
            stage_app_fixture(&stage.join("ShinkiEMU-simulator-test.app"), &manifest);
        }
        package::zip_entries(&package::tree(&stage).unwrap(), out).unwrap();
        manifest
    }

    #[test]
    fn sideload_ipa_rejects_publisher_provisioning_profile() {
        let manifest = manifest_for(&inventory(), TARGETS[0], "0.1.0", &"a".repeat(40));
        let temp = crate::temporary::directory().unwrap();
        let stage = temp.path().join("sideload");
        let app = stage.join("Payload/ShinkiEMU.app");
        stage_app_fixture(&app, &manifest);
        let archive = |name| {
            let out = temp.path().join(name);
            package::zip_entries(&package::tree(&stage).unwrap(), &out).unwrap();
            out
        };
        manifest
            .verify_release_archive(&archive("sideload.ipa"))
            .unwrap();
        put(&app.join("embedded.mobileprovision"), b"publisher profile");
        let error = manifest
            .verify_release_archive(&archive("profile.ipa"))
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("must not ship a provisioning profile"),
            "{error}"
        );
    }

    #[test]
    fn archived_framework_inventory_and_content_are_verified() {
        let manifest = manifest_for(&inventory(), TARGETS[2], "0.1.0", &"a".repeat(40));
        let temp = crate::temporary::directory().unwrap();
        let root = temp.path();
        let stage = root.join("stage");
        let app = stage.join("ShinkiEMU-simulator-test.app");
        put(
            &stage.join(MANIFEST),
            &serde_json::to_vec(&manifest).unwrap(),
        );
        stage_app_fixture(&app, &manifest);
        let archive = |name| {
            let out = root.join(name);
            package::zip_entries(&package::tree(&stage).unwrap(), &out).unwrap();
            out
        };
        manifest
            .verify_release_archive(&archive("complete.zip"))
            .unwrap();
        let id = manifest
            .frameworks
            .iter()
            .find(|(_, record)| record.identity.is_none())
            .unwrap()
            .0;
        let source = app.join("cores").join(id).join(SOURCE_COMMIT);
        put(&source, "d".repeat(40).as_bytes());
        assert!(
            manifest
                .verify_release_archive(&archive("wrong-source.zip"))
                .is_err()
        );
        put(&source, manifest.frameworks[id].source_commit.as_bytes());
        let image = app.join("Frameworks/krkr2.framework/krkr2");
        put(&image, b"wrong framework");
        assert!(
            manifest
                .verify_release_archive(&archive("changed.zip"))
                .is_err()
        );
        fs::remove_file(image).unwrap();
        assert!(
            manifest
                .verify_release_archive(&archive("missing.zip"))
                .is_err()
        );
    }

    #[test]
    fn framework_payload_keeps_producer_resource_and_notice_paths() {
        let inv = inventory();
        let core = inv.core("krkr2").unwrap();
        let temp = crate::temporary::directory().unwrap();
        let root = temp.path();
        let resource = root.join("resource");
        let notice = root.join("notice");
        put(&resource, b"game data");
        put(&notice, b"exact producer notice");
        let stage = root.join("app");
        copy_framework_payload(
            core,
            &stage,
            vec![
                (resource, "Resources/data/core.bin".into()),
                (notice, "licenses/native/NOTICE".into()),
            ],
        )
        .unwrap();
        assert_eq!(
            fs::read(stage.join("Frameworks/krkr2.framework/cores/krkr2/Resources/data/core.bin"))
                .unwrap(),
            b"game data"
        );
        assert_eq!(
            fs::read(stage.join("licenses/frameworks/krkr2/licenses/native/NOTICE")).unwrap(),
            b"exact producer notice"
        );
    }
}
