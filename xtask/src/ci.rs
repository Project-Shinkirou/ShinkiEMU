use crate::apple::ios_frameworks;
use crate::{build, cores::Inventory, package};
use anyhow::{Context, Result};
use serde::Serialize;
use std::{fs, io::Write, path::Path};
#[derive(Serialize)]
struct Report<'a> {
    schema: &'static str,
    component: &'a str,
    target: &'a str,
    status: &'static str,
    reason: Option<String>,
    artifact: Option<std::path::PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ios: Option<crate::apple::ios_frameworks::Manifest>,
}
pub fn run(inv: &Inventory, target: &str, component: &str, path: &Path) -> Result<()> {
    crate::release::require_manager(inv, component)?;
    let mut blocked = inv.blocked(component, target)?.map(str::to_owned);
    if target.contains("ohos")
        && std::env::var_os("OHOS_SDK_NATIVE").is_none()
        && let Some(reason) = blocked.as_mut()
    {
        reason.push_str(" Missing prerequisite: OHOS_SDK_NATIVE.");
    }
    let mut report = Report {
        schema: "shinki.emu.ci.v1",
        component,
        target,
        status: "blocked",
        reason: blocked.clone(),
        artifact: None,
        ios: None,
    };
    let result = if blocked.is_some() {
        Ok(())
    } else {
        (|| -> Result<()> {
            let version = build::default_product_version()?;
            let mobile = ios_frameworks::target_supported(target)
                || target.ends_with("linux-android")
                || target.ends_with("linux-ohos");
            if mobile && !crate::core_inputs::Inputs::configured()? {
                build::package_artifact(inv, target, component, &version)?;
                if target == "aarch64-linux-android" {
                    build::package_artifact(inv, "x86_64-linux-android", component, &version)?;
                }
                report.status = "built";
                report.reason = Some(
                    "Manager compiled; assembly requires reviewed core-repository artifacts".into(),
                );
                return Ok(());
            }
            if ios_frameworks::device(target) {
                report.ios = Some(ios_frameworks::build_device_closure(inv, &version)?);
                report.status = "built";
                report.reason = Some(
                    "Unsigned device build and native closure only; no installable IPA".into(),
                );
                return Ok(());
            }
            let out = inv.root.join(".work/ci").join(target).join(component);
            let staged = package::package(inv, target, component, &version, &out)?;
            if ios_frameworks::target_supported(target) {
                report.ios = Some(ios_frameworks::read_manifest(
                    inv,
                    &staged,
                    target,
                    &version,
                    &build::source_commit(inv)?,
                )?);
            }
            report.status = "built";
            if target.ends_with("android") || target.ends_with("ohos") {
                let (file, key) = if target.ends_with("android") {
                    ("android.json", "apk")
                } else {
                    ("ohos.json", "hap")
                };
                let record: serde_json::Value =
                    serde_json::from_slice(&fs::read(staged.join(file))?)?;
                let name = record[key].as_str().context("mobile package filename")?;
                package::portable(name)?;
                report.artifact = Some(staged.join(name));
            } else {
                report.artifact = Some(archive_package(&staged, &out)?);
            }
            if let Some(manifest) = &report.ios {
                manifest.verify_release_archive(
                    report
                        .artifact
                        .as_deref()
                        .context("missing iOS package artifact")?,
                )?;
            }
            Ok(())
        })()
    };
    if let Err(e) = &result {
        report.status = "failed";
        report.reason = Some(format!("{e:#}"));
        report.artifact = None;
        report.ios = None;
    }
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, serde_json::to_vec_pretty(&report)?)?;
    if let Some(summary) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(summary)?;
        writeln!(
            f,
            "### {component} / {target}\n\n**{}**\n\n{}\n\nArtifact: {}\n",
            report.status,
            report.reason.as_deref().unwrap_or(""),
            report
                .artifact
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "null".into())
        )?;
    }
    println!("{}", serde_json::to_string(&report)?);
    result
}

fn archive_package(staged: &Path, out: &Path) -> Result<std::path::PathBuf> {
    let mut name = out
        .file_name()
        .context("CI package output name")?
        .to_os_string();
    name.push(".zip");
    let archive = out.with_file_name(name);
    package::zip_entries(&package::tree(staged)?, &archive)?;
    Ok(archive)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn manager_target_archives_keep_independent_contents() {
        let temp = crate::temporary::directory().unwrap();
        let mut artifacts = Vec::new();
        for (target, contents) in [
            ("x86_64-pc-windows-msvc", b"windows manager".as_slice()),
            ("x86_64-unknown-linux-gnu", b"linux manager".as_slice()),
        ] {
            let staged = temp.path().join(target).join("manager");
            fs::create_dir_all(&staged).unwrap();
            fs::write(staged.join("shinki-emu-manager"), contents).unwrap();
            artifacts.push((archive_package(&staged, &staged).unwrap(), contents));
        }
        for (artifact, expected) in artifacts {
            let mut archive = zip::ZipArchive::new(fs::File::open(artifact).unwrap()).unwrap();
            let mut actual = Vec::new();
            archive
                .by_name("shinki-emu-manager")
                .unwrap()
                .read_to_end(&mut actual)
                .unwrap();
            assert_eq!(actual, expected);
        }
    }
}
