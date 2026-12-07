//! Base iOS `.ipa` / simulator `.app` staging and verification.
//! Native cores are assembled onto this base package by `shinki-pack`.
use crate::{
    binary,
    build::BuildArtifact,
    package,
    signed_bundle::{self, Receipt, Selection},
};
use anyhow::{Context, Result, bail, ensure};
use object::{Object, ObjectKind, macho, read::macho::MachHeader};
use std::{
    fs,
    io::{Read, Seek},
    path::Path,
    process::Command,
};

pub(crate) const TARGETS: [&str; 3] = [
    "aarch64-apple-ios",
    "aarch64-apple-ios-sim",
    "x86_64-apple-ios",
];

pub(crate) fn target_supported(target: &str) -> bool {
    TARGETS.contains(&target)
}

pub(crate) fn device(target: &str) -> bool {
    target == TARGETS[0]
}

pub(crate) fn require_native_host() -> Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("iOS packaging requires native macOS and Xcode");
    }
    Ok(())
}

pub(crate) fn device_filename(target: &str, version: &str) -> String {
    format!("ShinkiEMU-{version}-{target}-device-sideload.ipa")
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

fn validate_manager_image(path: &Path, target: &str) -> Result<()> {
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
        image.architecture() == arch && image.kind() == ObjectKind::Executable,
        "wrong Mach-O architecture or type for {target}"
    );
    let endian = image.endian();
    let mut commands = image
        .macho_header()
        .load_commands(endian, image.data(), 0)?;
    let mut target_found = false;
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
        if let Some(dependency) = command.dylib()? {
            let name = std::str::from_utf8(command.string(endian, dependency.dylib.name)?)?;
            ensure!(
                binary::system(name, target),
                "non-system dylib dependency {name} in iOS Manager"
            );
        }
    }
    ensure!(target_found, "missing Mach-O LC_BUILD_VERSION for {target}");
    Ok(())
}

/// Stage the 0-core base iOS app bundle receipt and empty `Frameworks/` directory.
pub(crate) fn stage_base(manager: &BuildArtifact, stage: &Path, version: &str) -> Result<()> {
    let target = &manager.target;
    let commit = manager
        .source_commit
        .as_deref()
        .context("iOS Manager source commit")?;
    validate_manager_image(&manager.library, target)
        .context("validating the iOS Manager executable")?;
    fs::create_dir(stage.join("Frameworks"))?;
    let receipt = Receipt::new(target, version, commit, Selection::None, Vec::new());
    receipt
        .validate(target, version, commit)
        .map_err(anyhow::Error::msg)?;
    fs::write(
        stage.join(signed_bundle::FILE),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    Ok(())
}

/// Verify a base iOS `.ipa` (device) or simulator `.zip` against `bundle-cores.json`.
pub(crate) fn verify_archive(path: &Path, target: &str, version: &str, commit: &str) -> Result<()> {
    ensure!(target_supported(target), "unsupported iOS target {target}");
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    ensure!(!zip.has_duplicate_names(), "duplicate entries in iOS archive");
    let app = if device(target) {
        "Payload/ShinkiEMU.app"
    } else {
        "ShinkiEMU-simulator-test.app"
    };
    verify_app(&mut zip, app, target, version, commit)
}

fn verify_app<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    app: &str,
    target: &str,
    version: &str,
    commit: &str,
) -> Result<()> {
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
    let receipt_bytes = {
        let entry = zip
            .by_name(&format!("{app}/{}", signed_bundle::FILE))
            .context("missing iOS bundle-cores.json")?;
        ensure!(
            entry.is_file() && !entry.is_symlink() && entry.size() <= signed_bundle::MAX_BYTES,
            "invalid iOS bundle-cores.json"
        );
        let mut bytes = Vec::new();
        entry
            .take(signed_bundle::MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= signed_bundle::MAX_BYTES,
            "oversized iOS bundle-cores.json"
        );
        bytes
    };
    let receipt: Receipt = serde_json::from_slice(&receipt_bytes)?;
    receipt
        .validate(target, version, commit)
        .map_err(anyhow::Error::msg)?;
    ensure!(
        receipt.bundled_cores == Selection::None && receipt.cores.is_empty(),
        "base iOS release package must not contain bundled cores"
    );

    let profile = format!("{app}/embedded.mobileprovision");
    let app_prefix = format!("{}/", app.to_ascii_lowercase());
    let framework_prefix = format!("{app_prefix}frameworks/");
    for path in zip.file_names() {
        let path = path?;
        let folded = path.to_ascii_lowercase();
        ensure!(
            !folded.eq(&profile.to_ascii_lowercase()),
            "the iOS archive must not ship a provisioning profile"
        );
        ensure!(
            !folded
                .strip_prefix(&app_prefix)
                .is_some_and(|leaf| !leaf.contains('/') && leaf.ends_with(".dylib")),
            "loose dylib in signed iOS bundle: {path}"
        );
        ensure!(
            !folded
                .strip_prefix(&framework_prefix)
                .is_some_and(|rest| !rest.is_empty()),
            "unexpected framework in base iOS package: {path}"
        );
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn put(path: &Path, contents: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }

    pub(crate) fn release_archive_fixture(
        target: &str,
        version: &str,
        commit: &str,
        archive: &Path,
    ) {
        let temp = crate::temporary::directory().unwrap();
        let app = temp.path().join("Payload/ShinkiEMU.app");
        let receipt = Receipt::new(target, version, commit, Selection::None, Vec::new());
        put(&app.join("shinki-emu-manager"), b"executable");
        put(&app.join("_CodeSignature/CodeResources"), b"codesig");
        put(
            &app.join(signed_bundle::FILE),
            &serde_json::to_vec_pretty(&receipt).unwrap(),
        );
        package::zip_entries(&package::tree(temp.path()).unwrap(), archive).unwrap();
    }

    #[test]
    fn base_ipa_verification_accepts_valid_archive_and_rejects_profile_or_frameworks() {
        let temp = crate::temporary::directory().unwrap();
        let commit = "0".repeat(40);
        let ipa = temp.path().join("base.ipa");
        release_archive_fixture("aarch64-apple-ios", "1.0.0", &commit, &ipa);
        verify_archive(&ipa, "aarch64-apple-ios", "1.0.0", &commit).unwrap();
        assert!(verify_archive(&ipa, "aarch64-apple-ios", "1.0.1", &commit).is_err());

        let with_profile = temp.path().join("profile-stage");
        let app = with_profile.join("Payload/ShinkiEMU.app");
        let receipt = Receipt::new("aarch64-apple-ios", "1.0.0", &commit, Selection::None, vec![]);
        put(&app.join("shinki-emu-manager"), b"executable");
        put(&app.join("_CodeSignature/CodeResources"), b"codesig");
        put(&app.join("embedded.mobileprovision"), b"profile");
        put(
            &app.join(signed_bundle::FILE),
            &serde_json::to_vec(&receipt).unwrap(),
        );
        let bad_ipa = temp.path().join("bad-profile.ipa");
        package::zip_entries(&package::tree(&with_profile).unwrap(), &bad_ipa).unwrap();
        assert!(
            verify_archive(&bad_ipa, "aarch64-apple-ios", "1.0.0", &commit)
                .unwrap_err()
                .to_string()
                .contains("provisioning profile")
        );
    }
}
