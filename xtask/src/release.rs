use crate::{
    cli::BundledCores,
    cores::{Inventory, Target},
    package,
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};
const ANDROID_SECONDARY: &str = "x86_64-linux-android";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, clap::ValueEnum)]
pub enum Scope {
    #[default]
    All,
    NoIos,
    WindowsAndroid,
}

impl Scope {
    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::NoIos => "no-ios",
            Self::WindowsAndroid => "windows-android",
        }
    }

    pub fn includes(self, platform: &str) -> bool {
        match self {
            Self::All => true,
            Self::NoIos => platform != "ios",
            Self::WindowsAndroid => matches!(platform, "windows" | "android"),
        }
    }

    fn release_row(self, target: &Target) -> bool {
        !target.is_local_qa()
            && self.includes(&target.platform)
            && target.triple != ANDROID_SECONDARY
            && (!target.triple.contains("apple-ios")
                || crate::apple::ios_frameworks::device(&target.triple))
    }

    fn local_manager(self, inv: &Inventory) -> bool {
        inv.targets.iter().any(|target| {
            self.includes(&target.platform)
                && target.manager_local_build
                && target.manager_supported
        })
    }
}

fn release_targets(inv: &Inventory, scope: Scope) -> Result<Vec<&Target>> {
    let mut targets = Vec::new();
    for target in &inv.targets {
        if scope.release_row(target) && inv.blocked("manager", &target.triple)?.is_none() {
            targets.push(target);
        }
    }
    if targets.is_empty() {
        bail!("manager has no release targets in scope {}", scope.name());
    }
    Ok(targets)
}

/// Manager release identity and location of its prepared assets.
struct Identity<'a> {
    tag: String,
    commit: String,
    root: PathBuf,
    version: &'a str,
    prerelease: bool,
}

pub(crate) fn require_manager(inv: &Inventory, component: &str) -> Result<()> {
    if component == "manager" {
        return Ok(());
    }
    let core = inv.core(component)?;
    let repo = if core.attribution.is_some() {
        core.adapter_source(&inv.root)?
            .with_context(|| format!("no owner repository is configured for core {component}"))?
            .repo
    } else {
        format!(
            "https://github.com/Project-Shinkirou/{}",
            core.id.replace('.', "-")
        )
    };
    bail!("core {component} is built and released by {repo}; use that repository");
}

pub fn resolve_version(inv: &Inventory, component: &str, supplied: &str) -> Result<String> {
    require_manager(inv, component)?;
    manager_version(supplied)?;
    Ok(supplied.to_owned())
}

fn manager_version(supplied: &str) -> Result<semver::Version> {
    semver::Version::parse(supplied)
        .context("Manager requires an explicit product --version (SemVer)")
}

pub(crate) fn dry_run(
    inv: &Inventory,
    version: &str,
    scope: Scope,
    bundled_cores: BundledCores,
) -> Result<()> {
    let targets = release_targets(inv, scope)?;
    let id = identity(inv, version)?;
    println!(
        "{}",
        serde_json::to_string(&json!({
            "component":"manager", "version":id.version, "release_tag":id.tag,
            "source_commit":id.commit, "prerelease":id.prerelease,
            "release_scope":scope.name(), "local_manager":scope.local_manager(inv),
            "bundled_cores":bundled_cores.name(),
            "targets":targets.iter().map(|target| target.triple.as_str()).collect::<Vec<_>>(),
        }))?
    );
    Ok(())
}

fn identity<'a>(inv: &Inventory, version: &'a str) -> Result<Identity<'a>> {
    let prerelease = !manager_version(version)?.pre.is_empty();
    let tag = version.to_owned();
    package::portable(&tag)?;
    let commit = crate::build::source_commit(inv)?;
    Ok(Identity {
        root: inv.root.join(".work/release").join(&tag),
        tag,
        commit,
        version,
        prerelease,
    })
}

/// Package one target and record the asset for publication.
pub(crate) fn prepare(
    inv: &Inventory,
    target: &str,
    version: &str,
    scope: Scope,
    bundled_cores: BundledCores,
) -> Result<()> {
    let spec = inv.target(target)?;
    if !scope.release_row(spec) {
        bail!(
            "manager/{target} is not a release row in scope {}",
            scope.name()
        );
    }
    let id = identity(inv, version)?;
    if let Some(reason) = inv.blocked("manager", target)? {
        println!("manager/{target}: blocked: {reason}; artifact=null");
        return Ok(());
    }
    let root = id.root.join(target);
    let record_path = root.join("release.json");
    let selection = bundled_cores.selection(target);
    let device = crate::apple::ios_frameworks::device(target);
    let platform = if target.contains("android") {
        "android-universal".to_owned()
    } else if device {
        format!("ios-{}-device-sideload", spec.architecture)
    } else if spec.platform == "ios" {
        format!("ios-{}-{}-test", spec.architecture, spec.variant)
    } else if spec.platform == "ohos" {
        format!("ohos-{}-debug-test-signed", spec.architecture)
    } else {
        format!("{}-{}", spec.platform, spec.architecture)
    };
    let extension = if target.ends_with("ohos") {
        "hap"
    } else if target.contains("android") {
        "apk"
    } else if device {
        "ipa"
    } else {
        "zip"
    };
    let filename = format!("ShinkiEMU-Manager-{version}-{platform}.{extension}");
    package::atomic_directory(&root, |work| {
        let staged = work.join("package");
        let package_dir =
            package::package(inv, target, "manager", version, &staged, bundled_cores)?;
        let ios = crate::apple::ios_frameworks::target_supported(target)
            .then(|| {
                crate::apple::ios_frameworks::read_manifest(
                    inv,
                    &package_dir,
                    target,
                    version,
                    &id.commit,
                    selection,
                )
            })
            .transpose()?;
        let archive = work.join(&filename);
        let mut ohos = None;
        let mut android_signing = None;
        if device {
            fs::rename(
                package_dir.join(crate::apple::ios_frameworks::device_filename(
                    target, version,
                )),
                &archive,
            )?;
        } else if extension != "zip" {
            let (metadata, key) = if target.ends_with("ohos") {
                ("ohos.json", "hap")
            } else {
                ("android.json", "apk")
            };
            let package: Value = serde_json::from_slice(&fs::read(package_dir.join(metadata))?)?;
            let name = package[key].as_str().context("mobile package filename")?;
            fs::copy(package_dir.join(name), &archive)?;
            if key == "hap" {
                ohos = Some(package);
            } else {
                android_signing = package["signing"].as_str().map(str::to_owned);
            }
        } else {
            package::zip_entries(&package::tree(&package_dir)?, &archive)?;
        }
        if let Some(manifest) = &ios {
            manifest.verify_release_archive(&archive)?;
        }
        fs::remove_dir_all(&staged)?;
        let sha256 = package::sha256(&archive)?;
        let mut record = json!({
            "component": "manager", "version": version, "target": target, "platform": platform,
            "source_commit": id.commit,
            "release_scope": scope.name(),
            "bundled_cores": bundled_cores.name(),
            "archive": {"name": filename, "sha256": sha256, "size": fs::metadata(&archive)?.len()},
        });
        if let Some(signing) = android_signing {
            record["android_signing"] = json!(signing);
        }
        if let Some(ios) = ios {
            record["ios"] = serde_json::to_value(ios)?;
        }
        if let Some(ohos) = ohos {
            if ohos["source_commit"] != id.commit
                || ohos["version"] != version
                || ohos["target"] != target
                || ohos["sha256"] != sha256
            {
                bail!("signed HAP and OHOS package receipt disagree");
            }
            crate::ohos::verify_receipt_roster(inv, target, version, &id.commit, &ohos, selection)?;
            crate::ohos::verify_release_archive(
                inv, target, version, &id.commit, selection, &archive, &ohos,
            )?;
            record["ohos"] = ohos;
        }
        fs::write(
            work.join("release.json"),
            serde_json::to_vec_pretty(&record)?,
        )?;
        Ok(())
    })?;
    println!("{}", record_path.display());
    Ok(())
}

fn asset_name(asset: &Value) -> Result<&str> {
    let name = asset["name"].as_str().context("release asset name")?;
    package::portable(name)?;
    if name.contains('/') {
        bail!("{name}: release asset name must be a filename");
    }
    Ok(name)
}

fn verify_asset(directory: &Path, asset: &Value) -> Result<PathBuf> {
    let name = asset_name(asset)?;
    let expected = asset["sha256"].as_str().context("release asset SHA256")?;
    let path = directory.join(name);
    if package::sha256(&path)? != expected
        || asset["size"].as_u64() != Some(fs::metadata(&path)?.len())
    {
        bail!("{name}: release asset hash differs from prepared record");
    }
    Ok(path)
}

fn verify_records(
    inv: &Inventory,
    id: &Identity<'_>,
    scope: Scope,
    bundled_cores: BundledCores,
) -> Result<()> {
    for t in release_targets(inv, scope)? {
        let ios = crate::apple::ios_frameworks::device(&t.triple);
        let directory = id.root.join(&t.triple);
        let path = directory.join("release.json");
        let record: Value = serde_json::from_slice(
            &fs::read(&path)
                .with_context(|| format!("reading prepared record {}", path.display()))?,
        )?;
        if record["component"] != "manager"
            || record["version"] != id.version
            || record["target"] != t.triple
            || record["release_scope"] != scope.name()
            || record["bundled_cores"] != bundled_cores.name()
        {
            bail!("{} is not a package for this release", path.display());
        }
        if record["source_commit"] != id.commit {
            bail!(
                "{} was not prepared from product commit {}",
                path.display(),
                id.commit
            );
        }
        let archive = verify_asset(&directory, &record["archive"])?;
        if ios {
            let manifest: crate::apple::ios_frameworks::Manifest =
                serde_json::from_value(record["ios"].clone())
                    .context("iOS release requires the exact-head Framework manifest")?;
            manifest.validate(
                inv,
                &t.triple,
                id.version,
                &id.commit,
                bundled_cores.selection(&t.triple),
            )?;
            manifest.verify_release_archive(&archive)?;
        }
        if t.platform == "ohos" {
            if record["ohos"]["sha256"] != record["archive"]["sha256"] {
                bail!("signed HAP and OHOS release receipt disagree");
            }
            crate::ohos::verify_release_archive(
                inv,
                &t.triple,
                id.version,
                &id.commit,
                bundled_cores.selection(&t.triple),
                &archive,
                &record["ohos"],
            )?;
        }
        if t.platform == "android" && record["android_signing"] != "release" {
            bail!("manager/{} requires a release-signed Android APK", t.triple);
        }
    }
    Ok(())
}

pub(crate) fn verify(
    inv: &Inventory,
    version: &str,
    scope: Scope,
    bundled_cores: BundledCores,
) -> Result<()> {
    verify_records(inv, &identity(inv, version)?, scope, bundled_cores)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_version_rejects_core_builds_with_the_owner_repository() {
        let inv = Inventory::load(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()).unwrap();
        for (core, owner) in [
            (
                "siglus_rs",
                "https://github.com/Project-Shinkirou/siglus_rs",
            ),
            (
                "shinki.emu.musica",
                "https://github.com/Project-Shinkirou/shinki-emu-musica",
            ),
        ] {
            let error = resolve_version(&inv, core, "1.0.0").unwrap_err();
            assert!(error.to_string().contains(owner), "{error}");
        }
    }

    #[test]
    fn scoped_manager_release_uses_one_android_row_and_all_keeps_local_ohos() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let inv = Inventory::load(root).unwrap();
        let targets = |scope| {
            release_targets(&inv, scope)
                .unwrap()
                .into_iter()
                .map(|target| target.triple.as_str())
                .collect::<Vec<_>>()
        };
        let scope = Scope::WindowsAndroid;
        let primary = "aarch64-linux-android";
        assert_eq!(targets(scope), ["x86_64-pc-windows-msvc", primary]);
        assert!(!scope.local_manager(&inv));
        assert!(Scope::default().local_manager(&inv));
        assert!(targets(Scope::default()).contains(&"aarch64-unknown-linux-ohos"));
        assert_eq!(
            targets(Scope::NoIos),
            targets(Scope::All)
                .into_iter()
                .filter(|target| !target.ends_with("apple-ios"))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn private_ohos_qa_is_excluded_from_release() {
        let inv = Inventory::load(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()).unwrap();
        let qa = shinki_emu_build::ohos::Target::X64.rust_target();
        assert!(
            release_targets(&inv, Scope::All)
                .unwrap()
                .iter()
                .all(|target| target.triple != qa)
        );
        let error = prepare(&inv, qa, "1.0.0", Scope::All, BundledCores::None).unwrap_err();
        assert!(error.to_string().contains("not a release row"), "{error}");
        for simulator in ["x86_64-apple-ios", "aarch64-apple-ios-sim"] {
            assert!(prepare(&inv, simulator, "1.0.0", Scope::All, BundledCores::None).is_err());
        }
    }

    #[test]
    fn all_platform_manager_requires_same_commit_and_publishable_packages() {
        let inv = Inventory::load(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()).unwrap();
        let out = tempfile::tempdir().unwrap();
        let mut id = identity(&inv, "1.0.0").unwrap();
        id.root = out.path().to_owned();
        let targets = release_targets(&inv, Scope::All).unwrap();
        let android = id.root.join("aarch64-linux-android/release.json");
        for target in &targets {
            let dir = id.root.join(&target.triple);
            fs::create_dir(&dir).unwrap();
            let archive = dir.join("asset");
            let ios = if target.platform == "ios" {
                Some(
                    crate::apple::ios_frameworks::tests::release_archive_fixture(
                        &inv,
                        &target.triple,
                        id.version,
                        &id.commit,
                        crate::signed_bundle::Selection::None,
                        &archive,
                    ),
                )
            } else {
                fs::write(&archive, b"test release asset").unwrap();
                None
            };
            let ohos = if target.platform == "ohos" {
                fs::remove_file(&archive).unwrap();
                Some(
                    crate::ohos::tests::empty_release_fixture(&archive, id.version, &id.commit)
                        .unwrap(),
                )
            } else {
                None
            };
            fs::write(
                dir.join("release.json"),
                serde_json::to_vec(&json!({
                    "component": "manager",
                    "version": id.version,
                    "target": target.triple,
                    "release_scope": "all",
                    "bundled_cores": "none",
                    "source_commit": id.commit,
                    "android_signing": (target.platform == "android").then_some("release"),
                    "ios": ios,
                    "ohos": ohos,
                    "archive": {
                        "name": "asset",
                        "sha256": package::sha256(&archive).unwrap(),
                        "size": fs::metadata(&archive).unwrap().len(),
                    },
                }))
                .unwrap(),
            )
            .unwrap();
        }
        for qa in [
            shinki_emu_build::ohos::Target::X64.rust_target(),
            "x86_64-apple-ios",
            "aarch64-apple-ios-sim",
        ] {
            let qa_dir = id.root.join(qa);
            fs::create_dir(&qa_dir).unwrap();
            fs::write(qa_dir.join("release.json"), b"untrusted local QA record").unwrap();
        }
        verify_records(&inv, &id, Scope::All, BundledCores::None).unwrap();
        assert!(verify_records(&inv, &id, Scope::All, BundledCores::Configured).is_err());
        let mut record: Value = serde_json::from_slice(&fs::read(&android).unwrap()).unwrap();
        let different_digit = if id.commit.starts_with('0') { "1" } else { "0" };
        record["source_commit"] = json!(different_digit.repeat(40));
        fs::write(&android, serde_json::to_vec(&record).unwrap()).unwrap();
        let error = verify_records(&inv, &id, Scope::All, BundledCores::None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("was not prepared from product commit"),
            "{error}"
        );

        record["source_commit"] = json!(id.commit);
        record["android_signing"] = json!("debug");
        fs::write(&android, serde_json::to_vec(&record).unwrap()).unwrap();
        let error = verify_records(&inv, &id, Scope::All, BundledCores::None).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("requires a release-signed Android APK"),
            "{error}"
        );
    }
}
