//! HarmonyOS/OpenHarmony base Manager HAP: stage the Rust cdylib, runtime
//! closure, metadata and 0-core `bundle-cores.json` into `Platforms/OHOS`,
//! build with hvigor, sign with `hap-sign-tool` and verify the base archive.
//! Native cores are assembled onto this base HAP by `shinki-pack`.
#[cfg(test)]
use crate::cores::Core;
use crate::{
    binary,
    build::BuildArtifact,
    cores::Inventory,
    dependencies,
    package::{self, atomic_directory, copy_entries},
    signed_bundle::{self, Receipt, Selection},
};
use anyhow::{Context, Result, bail, ensure};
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
const TEST_KEYSTORE_PASSWORD: &str = "123456";
const DEBUG_KEY_ALIAS: &str = "shinkiemu debug";
const PROFILE_KEY_ALIAS: &str = "openharmony application profile debug";
const APP_CA_KEY_ALIAS: &str = "openharmony application ca";
const APP_CA: &str = "C=CN,O=OpenHarmony,OU=OpenHarmony Team,CN=OpenHarmony Application CA";
const DEBUG_SUBJECT: &str = "C=CN,O=Project-Shinkirou,OU=ShinkiEMU,CN=ShinkiEMU OHOS Debug";

#[cfg(test)]
pub(crate) fn cores<'a>(
    inv: &'a Inventory,
    triple: &str,
) -> impl Iterator<Item = (&'a Core, &'a str)> + use<'a> {
    let target = Target::from_rust_target(triple);
    inv.cores
        .iter()
        .filter_map(move |core| Some((core, core.ohos_hap.as_ref()?.library_for(target?)?)))
}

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

pub(crate) fn hap_name(target: Target, version: &str) -> String {
    let qa = if target.local_qa() { "-local-qa" } else { "" };
    format!(
        "ShinkiEMU-{version}-ohos-{}{qa}-debug-test-signed.hap",
        target.abi()
    )
}

/// Build and test-sign the 0-core base HAP from the Manager build output.
pub(crate) fn package(
    inv: &Inventory,
    target: Target,
    result: &BuildArtifact,
    version: &str,
    out: &Path,
) -> Result<PathBuf> {
    let triple = target.rust_target();
    let commit = result
        .source_commit
        .as_deref()
        .context("OHOS Manager source commit")?;
    ensure!(
        result.component == "manager"
            && result.target == triple
            && result.product_version.as_deref() == Some(version),
        "expected OHOS Manager artifact for {triple}/{version}"
    );
    let tools = tools()?;
    let signing = signing_material(&tools)?;
    let project = inv.root.join("Platforms/OHOS");
    atomic_directory(out, |stage| {
        stage_base_inputs(inv, target, result, &tools, &project, version, commit)?;
        let unsigned = build_hap(&tools, target, &project, version)?;
        let hap = stage.join(hap_name(target, version));
        sign_hap(&tools, &signing, &unsigned, &hap)?;
        verify_signature(&tools, &signing, &hap)?;
        verify_archive(&hap, triple, version, commit)?;
        Ok(())
    })?;
    Ok(out.to_owned())
}

fn stage_base_inputs(
    inv: &Inventory,
    target: Target,
    result: &BuildArtifact,
    tools: &Tools,
    project: &Path,
    version: &str,
    commit: &str,
) -> Result<()> {
    let libs = project.join("entry/libs");
    let bundled = project.join("entry/src/main/resources/rawfile/bundled");
    for generated in [&libs, &bundled] {
        match fs::remove_dir_all(generated) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let mut native = BTreeMap::from([(MANAGER.to_owned(), result.library.clone())]);
    let search = package::search_dirs(inv, result)?;
    for (source, name) in binary::closure(&result.library, &search, target.rust_target())? {
        native.entry(name).or_insert(source);
    }
    let abi_libs = libs.join(target.abi());
    fs::create_dir_all(&abi_libs)?;
    let native_entries: Vec<_> = native
        .into_iter()
        .map(|(name, path)| (path, name))
        .collect();
    copy_entries(&native_entries, &abi_libs)?;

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

    let receipt = Receipt::new(
        target.rust_target(),
        version,
        commit,
        Selection::None,
        Vec::new(),
    );
    receipt
        .validate(target.rust_target(), version, commit)
        .map_err(anyhow::Error::msg)?;
    let receipt_path = temp.path().join(signed_bundle::FILE);
    fs::write(&receipt_path, serde_json::to_vec_pretty(&receipt)?)?;
    entries.push((receipt_path, signed_bundle::FILE.into()));

    fs::create_dir_all(&bundled)?;
    copy_entries(&entries, &bundled)?;

    // Read by ManagerBridge.ets `extractBundled`.
    let mut manifest_names: Vec<_> = entries
        .iter()
        .map(|(_, name)| name.as_str())
        .filter(|name| *name != signed_bundle::FILE)
        .collect();
    manifest_names.sort_unstable();
    let mut manifest = manifest_names.join("\n");
    manifest.push('\n');
    fs::write(bundled.join("bundled.manifest"), manifest)?;
    Ok(())
}

/// Verify a base OHOS HAP archive against `module.json` and `bundle-cores.json`.
pub(crate) fn verify_archive(path: &Path, triple: &str, version: &str, commit: &str) -> Result<()> {
    let target = Target::from_rust_target(triple).context("OHOS target triple")?;
    let mut archive = zip::ZipArchive::new(fs::File::open(path)?)?;
    ensure!(!archive.has_duplicate_names(), "duplicate HAP members");
    let mut names = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index_data(index)?;
        let name = entry.name()?;
        ensure!(
            !entry.is_symlink()
                && entry.enclosed_name().is_some()
                && !name.contains('\\')
                && names.insert(name.trim_end_matches('/').to_ascii_lowercase()),
            "unsafe HAP member: {name}"
        );
    }
    let read_small = |archive: &mut zip::ZipArchive<fs::File>, name: &str| -> Result<Vec<u8>> {
        let entry = archive
            .by_name(name)
            .with_context(|| format!("missing HAP member: {name}"))?;
        ensure!(
            entry.is_file() && entry.size() <= signed_bundle::MAX_BYTES,
            "invalid HAP member: {name}"
        );
        let mut bytes = Vec::new();
        entry
            .take(signed_bundle::MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() as u64 <= signed_bundle::MAX_BYTES,
            "oversized HAP member: {name}"
        );
        Ok(bytes)
    };
    let module: serde_json::Value = serde_json::from_slice(&read_small(&mut archive, "module.json")?)?;
    ensure!(
        module["app"]["bundleName"] == BUNDLE_NAME && module["app"]["versionName"] == version,
        "HAP bundle name or version differs from the build"
    );
    let receipt: Receipt = serde_json::from_slice(&read_small(
        &mut archive,
        &format!("{BUNDLED}{}", signed_bundle::FILE),
    )?)?;
    receipt
        .validate(triple, version, commit)
        .map_err(anyhow::Error::msg)?;
    ensure!(
        receipt.bundled_cores == Selection::None && receipt.cores.is_empty(),
        "base OHOS release HAP must not contain bundled cores"
    );
    let manager_lib = format!("libs/{}/{MANAGER}", target.abi());
    {
        let entry = archive
            .by_name(&manager_lib)
            .with_context(|| format!("missing HAP Manager library {manager_lib}"))?;
        ensure!(entry.is_file() && entry.size() > 0, "empty Manager library");
    }
    let core_prefix = format!("{BUNDLED}cores/");
    for name in archive.file_names() {
        let name = name?;
        ensure!(
            !name.to_ascii_lowercase().starts_with(&core_prefix),
            "unexpected core resource in base HAP: {name}"
        );
    }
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
    ensure!(
        haps.len() == 1,
        "hvigor must produce exactly one unsigned HAP in {}",
        output.display()
    );
    Ok(haps.remove(0))
}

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
    ensure!(
        !files.iter().any(|name| directory.join(name).exists()),
        "incomplete OHOS signing material in {}; remove it to regenerate",
        directory.display()
    );
    fs::create_dir_all(&directory)?;
    let temp = tempfile::tempdir_in(&directory)?;
    let work = temp.path();
    fs::copy(
        tools.test_pki.join("OpenHarmony.p12"),
        work.join("debug.p12"),
    )?;
    let chain = fs::read_to_string(tools.test_pki.join("OpenHarmonyProfileDebug.pem"))?;
    let certificates = pem_certificates(&chain);
    ensure!(
        certificates.len() == 3,
        "OpenHarmonyProfileDebug.pem must hold root CA, application CA and profile certificate"
    );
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
    command.args([
        "generate-keypair",
        "-keyAlias",
        DEBUG_KEY_ALIAS,
        "-keyPwd",
        TEST_KEYSTORE_PASSWORD,
        "-keyAlg",
        "ECC",
        "-keySize",
        "NIST-P-256",
    ]);
    keystore(&mut command);
    dependencies::run(&mut command)?;

    let mut command = sign_tool(tools);
    command.args([
        "generate-app-cert",
        "-keyAlias",
        DEBUG_KEY_ALIAS,
        "-keyPwd",
        TEST_KEYSTORE_PASSWORD,
        "-signAlg",
        "SHA256withECDSA",
        "-issuer",
        APP_CA,
        "-issuerKeyAlias",
        APP_CA_KEY_ALIAS,
        "-issuerKeyPwd",
        TEST_KEYSTORE_PASSWORD,
        "-subject",
        DEBUG_SUBJECT,
        "-validity",
        "3650",
        "-rootCaCertFile",
        "root-ca.cer",
        "-subCaCertFile",
        "sub-ca.cer",
        "-outForm",
        "certChain",
        "-outFile",
        "app-cert.cer",
    ]);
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
            "-keyPwd",
            TEST_KEYSTORE_PASSWORD,
            "-profileCertFile",
        ])
        .arg(tools.test_pki.join("OpenHarmonyProfileDebug.pem"))
        .args([
            "-inFile",
            "profile.json",
            "-signAlg",
            "SHA256withECDSA",
            "-outFile",
            "profile.p7b",
        ]);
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
                "-keyPwd",
                TEST_KEYSTORE_PASSWORD,
                "-appCertFile",
            ])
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

fn verify_signature(tools: &Tools, signing: &Path, hap: &Path) -> Result<()> {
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
    ensure!(
        !verified.is_empty()
            && verified == certs(&signing.join("app-cert.cer"))?
            && fs::read(&profile)? == fs::read(signing.join("profile.p7b"))?,
        "OHOS HAP signer or provision profile differs from the selected signing material"
    );
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn put(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    pub(crate) fn empty_release_fixture(archive: &Path, version: &str, commit: &str) -> Result<()> {
        let target = Target::Arm64;
        let temp = crate::temporary::directory()?;
        let receipt = Receipt::new(
            target.rust_target(),
            version,
            commit,
            Selection::None,
            Vec::new(),
        );
        put(
            &temp.path().join("module.json"),
            &serde_json::to_vec(&serde_json::json!({
                "app": {"bundleName": BUNDLE_NAME, "versionName": version}
            }))?,
        );
        put(
            &temp.path().join(format!("libs/{}/{MANAGER}", target.abi())),
            b"manager-elf",
        );
        put(
            &temp
                .path()
                .join(format!("{BUNDLED}{}", signed_bundle::FILE)),
            &serde_json::to_vec_pretty(&receipt)?,
        );
        package::zip_entries(&package::tree(temp.path())?, archive)
    }

    #[test]
    fn base_hap_verification_accepts_valid_archive_and_rejects_mismatched_version() -> Result<()> {
        let temp = crate::temporary::directory()?;
        let commit = "a".repeat(40);
        let hap = temp.path().join("base.hap");
        empty_release_fixture(&hap, "1.0.0", &commit)?;
        verify_archive(&hap, Target::Arm64.rust_target(), "1.0.0", &commit)?;
        assert!(verify_archive(&hap, Target::Arm64.rust_target(), "1.0.1", &commit).is_err());
        Ok(())
    }
}
