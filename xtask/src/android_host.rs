//! APK Java/AIDL/JAR inputs, independent of the Android core builds.
use super::{FileRecord, sha256, tree};
use crate::{core_inputs::Inputs, cores::Inventory};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

const HOSTS: &[(&str, &str)] = &[
    (
        "kirikiroid2-web",
        "org.shinkirou.krkr.AndroidActivityAdapter",
    ),
    ("krkr2", "org.shinkirou.krk2.AndroidActivityAdapter"),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Host {
    repo: String,
    commit: String,
    activity_class: String,
    files: Vec<FileRecord>,
}

pub(super) fn inputs(
    inv: &Inventory,
    targets: &[(&str, &str)],
    scratch: &Path,
) -> Result<Vec<(PathBuf, String)>> {
    let supply = Inputs::from_environment()?;
    stage_inputs(inv, targets, scratch, &supply)
}

fn stage_inputs(
    inv: &Inventory,
    targets: &[(&str, &str)],
    scratch: &Path,
    supply: &Inputs,
) -> Result<Vec<(PathBuf, String)>> {
    let mut inputs = Vec::new();
    let mut classes = Vec::with_capacity(HOSTS.len());
    for &(id, class) in HOSTS {
        let core = inv.core(id)?;
        if !targets.iter().any(|(triple, _)| {
            core.supported_targets
                .iter()
                .any(|supported| supported == triple)
        }) {
            continue;
        }
        if core.android_dynamic.is_none() {
            bail!("Android host {id} has no dynamic admission policy");
        }
        let origin = core
            .android_host_source(&inv.root)?
            .context("missing Android host source pin")?;
        let (receipt, host): (_, Host) = supply.receipt(&format!("android-host/{id}/host.json"))?;
        ensure!(
            (
                host.repo.as_str(),
                host.commit.as_str(),
                host.activity_class.as_str()
            ) == (origin.repo.as_str(), origin.commit.as_str(), class),
            "{id}: Android host origin or Java adapter class differs from the current contract"
        );
        let root = receipt.parent().context("Android host receipt parent")?;
        let files = files(root)?;
        let java = format!("java/{}.java", class.replace('.', "/"));
        if !files.iter().any(|(_, name)| name == &java) {
            bail!("Android host {id} lacks its declared Activity adapter: {class}");
        }
        classes.push(class);
        let notices = tree(&root.join("licenses"))?;
        if notices.is_empty() {
            bail!("{id} Android host lacks Java licenses");
        }
        let scoped_notices: Vec<_> = notices
            .iter()
            .map(|(path, name)| (path.clone(), format!("licenses/{name}")))
            .collect();
        verify_files(&host.files, files.iter().chain(&scoped_notices))?;
        inputs.extend(
            notices
                .into_iter()
                .map(|(path, name)| (path, format!("assets/licenses/{id}/android-java/{name}"))),
        );
        inputs.extend(
            files
                .into_iter()
                .map(|(path, name)| (path, format!("android-host/{id}/{name}"))),
        );
    }
    let registry = scratch.join("AndroidActivityAdapters.java");
    fs::write(&registry, activity_registry(&classes))?;
    inputs.push((
        registry,
        "android-host/_registry/java/org/shinkirou/shinkiemu/AndroidActivityAdapters.java".into(),
    ));
    Ok(inputs)
}

fn verify_files<'a>(
    manifest: &[FileRecord],
    files: impl Iterator<Item = &'a (PathBuf, String)>,
) -> Result<()> {
    let mut expected = std::collections::BTreeMap::new();
    for record in manifest {
        super::portable(&record.path)?;
        ensure!(
            expected
                .insert(record.path.as_str(), &record.sha256)
                .is_none(),
            "duplicate Android host receipt path: {}",
            record.path
        );
    }
    for (source, path) in files {
        let digest = expected
            .remove(path.as_str())
            .with_context(|| format!("Android host receipt does not declare {path}"))?;
        ensure!(
            &sha256(source)? == digest,
            "Android host input changed: {path}"
        );
    }
    ensure!(
        expected.is_empty(),
        "Android host receipt lists missing files"
    );
    Ok(())
}

/// Generate only a composition root. Java type checking enforces the adapter contract.
fn activity_registry(classes: &[&str]) -> String {
    use std::fmt::Write as _;
    let mut source = String::from(concat!(
        "package org.shinkirou.shinkiemu;\n",
        "final class AndroidActivityAdapters {\n",
        "    static AndroidActivityAdapter[] create() {\n",
        "        return new AndroidActivityAdapter[] {\n",
    ));
    for class in classes {
        writeln!(source, "            new {class}(),").expect("writing to a String");
    }
    source.push_str("        };\n    }\n}\n");
    source
}

fn files(root: &Path) -> Result<Vec<(PathBuf, String)>> {
    let mut inputs = Vec::new();
    let java = tree(&root.join("java"))?;
    if !java.iter().any(|(_, name)| name.ends_with(".java")) {
        bail!("Android host input has no Java sources");
    }
    for (source, name) in java {
        if !name.ends_with(".java") && !name.ends_with(".aidl") {
            bail!("unexpected Android host source {name}");
        }
        inputs.push((source, format!("java/{name}")));
    }
    let libs = root.join("libs");
    match fs::symlink_metadata(&libs) {
        Ok(_) => {
            for (source, name) in tree(&libs)? {
                if name.contains('/') || !name.ends_with(".jar") {
                    bail!("unexpected Android host compile dependency {name}");
                }
                inputs.push((source, format!("libs/{name}")));
            }
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    Ok(inputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_host_stages_verified_adapters_in_lifecycle_order() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let inv = Inventory::load(root).unwrap();
        let scratch = crate::temporary::directory().unwrap();
        let assets = scratch.path().join("artifacts");
        let mut receipts = std::collections::BTreeMap::new();
        for &(id, class) in HOSTS {
            let origin = inv
                .core(id)
                .unwrap()
                .android_host_source(root)
                .unwrap()
                .unwrap();
            let host = assets.join("android-host").join(id);
            let java = format!("java/{}.java", class.replace('.', "/"));
            let files = [
                (java.as_str(), "class AndroidActivityAdapter {}"),
                ("licenses/LICENSE", "test license"),
            ];
            let mut declared = Vec::new();
            for (relative, bytes) in files {
                let path = host.join(relative);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(&path, bytes).unwrap();
                declared
                    .push(serde_json::json!({"path":relative, "sha256":sha256(&path).unwrap()}));
            }
            let receipt = host.join("host.json");
            fs::write(&receipt, serde_json::to_vec(&serde_json::json!({
                "repo":origin.repo, "commit":origin.commit, "activity_class":class, "files":declared
            })).unwrap()).unwrap();
            receipts.insert(
                format!("android-host/{id}/host.json"),
                sha256(&receipt).unwrap(),
            );
        }
        let lock = scratch.path().join("review.json");
        fs::write(
            &lock,
            serde_json::to_vec(&serde_json::json!({
                "schema":"shinki.emu.core-input-lock.v1", "receipts":receipts
            }))
            .unwrap(),
        )
        .unwrap();
        let supply = Inputs::open(assets.clone(), &lock).unwrap();
        let entries = stage_inputs(
            &inv,
            &super::super::ANDROID_TARGETS,
            scratch.path(),
            &supply,
        )
        .unwrap();

        let input = |target: &str| {
            let (source, _) = entries
                .iter()
                .find(|(_, name)| name == target)
                .unwrap_or_else(|| panic!("missing host input {target}"));
            source
        };
        for path in [
            "android-host/kirikiroid2-web/java/org/shinkirou/krkr/AndroidActivityAdapter.java",
            "assets/licenses/kirikiroid2-web/android-java/LICENSE",
            "android-host/krkr2/java/org/shinkirou/krk2/AndroidActivityAdapter.java",
            "assets/licenses/krkr2/android-java/LICENSE",
        ] {
            assert!(fs::metadata(input(path)).unwrap().len() > 0, "{path}");
        }

        let registry = fs::read_to_string(input(
            "android-host/_registry/java/org/shinkirou/shinkiemu/AndroidActivityAdapters.java",
        ))
        .unwrap();
        let kiri_web = registry
            .find("new org.shinkirou.krkr.AndroidActivityAdapter()")
            .unwrap();
        let krkr2 = registry
            .find("new org.shinkirou.krk2.AndroidActivityAdapter()")
            .unwrap();
        assert!(kiri_web < krkr2);
        fs::write(
            assets.join("android-host/krkr2/licenses/LICENSE"),
            "modified",
        )
        .unwrap();
        assert!(
            stage_inputs(
                &inv,
                &super::super::ANDROID_TARGETS,
                scratch.path(),
                &supply
            )
            .unwrap_err()
            .to_string()
            .contains("input changed")
        );
    }

    #[test]
    fn android_host_rejects_native_files_in_java_input_tree() {
        let temp = crate::temporary::directory().unwrap();
        let root = temp.path();
        fs::create_dir(root.join("java")).unwrap();
        fs::write(root.join("java/Host.java"), "class Host {}").unwrap();
        fs::write(root.join("java/Service.aidl"), "interface Service {}").unwrap();
        fs::create_dir(root.join("libs")).unwrap();
        fs::write(root.join("libs/shared.jar"), b"fixture JAR").unwrap();
        let staged: Vec<_> = files(root)
            .unwrap()
            .into_iter()
            .map(|(_, target)| target)
            .collect();
        assert_eq!(
            staged,
            ["java/Host.java", "java/Service.aidl", "libs/shared.jar"]
        );
        fs::write(root.join("libs/native.so"), b"unexpected").unwrap();
        assert!(files(root).is_err());
    }
}
