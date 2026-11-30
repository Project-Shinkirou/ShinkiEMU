use crate::{
    cores::{Inventory, Target},
    dependencies, package,
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
const API: &str = "https://api.github.com/repos/Project-Shinkirou/ShinkiEMU";
const ANDROID_SECONDARY: &str = "x86_64-linux-android";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, clap::ValueEnum)]
pub enum Scope {
    #[default]
    All,
    WindowsAndroid,
}

impl Scope {
    fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::WindowsAndroid => "windows-android",
        }
    }

    pub fn includes(self, platform: &str) -> bool {
        self == Self::All || matches!(platform, "windows" | "android")
    }

    fn release_row(self, target: &Target) -> bool {
        !target.is_local_qa()
            && self.includes(&target.platform)
            && target.triple != ANDROID_SECONDARY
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

struct GitHub {
    client: reqwest::blocking::Client,
    token: String,
}
impl GitHub {
    fn new() -> Result<Self> {
        let token = env::var("GH_TOKEN")
            .or_else(|_| env::var("GITHUB_TOKEN"))
            .context("--publish requires GH_TOKEN or GITHUB_TOKEN")?;
        if token.trim().is_empty() {
            bail!("empty GitHub credential");
        }
        Ok(Self {
            client: dependencies::client()?,
            token,
        })
    }
    fn request(&self, method: reqwest::Method, url: &str) -> reqwest::blocking::RequestBuilder {
        self.client
            .request(method, url)
            .bearer_auth(&self.token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
    }
    fn get_optional(&self, url: &str) -> Result<Option<Value>> {
        let r = self.request(reqwest::Method::GET, url).send()?;
        if r.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        Ok(Some(r.error_for_status()?.json()?))
    }
    fn post(&self, path: &str, value: &Value) -> Result<Value> {
        Ok(self
            .request(reqwest::Method::POST, &format!("{API}/{path}"))
            .json(value)
            .send()?
            .error_for_status()?
            .json()?)
    }
    /// Upload into the draft, replacing a same-name asset an interrupted run left.
    fn upload(&self, release: &Value, path: &Path) -> Result<()> {
        let name = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("asset filename")?;
        package::portable(name)?;
        let size = fs::metadata(path)?.len();
        let id = release["id"].as_u64().context("release id")?;
        let assets = self
            .get_optional(&format!("{API}/releases/{id}/assets?per_page=100"))?
            .context("release asset list")?;
        for existing in assets
            .as_array()
            .context("assets")?
            .iter()
            .filter(|a| a["name"] == name)
        {
            let asset = existing["id"].as_u64().context("asset id")?;
            self.request(
                reqwest::Method::DELETE,
                &format!("{API}/releases/assets/{asset}"),
            )
            .send()?
            .error_for_status()?;
        }
        let base = release["upload_url"]
            .as_str()
            .context("upload URL")?
            .split('{')
            .next()
            .unwrap();
        let asset: Value = self
            .request(reqwest::Method::POST, base)
            .query(&[("name", name)])
            .header("Content-Type", "application/zip")
            .header("Content-Length", size)
            .body(fs::File::open(path)?)
            .send()?
            .error_for_status()?
            .json()?;
        if asset["size"].as_u64() != Some(size) {
            bail!("GitHub stored {name} with a different size than the local file");
        }
        Ok(())
    }
    /// The commit an existing tag names, peeling annotated tags.
    fn tag_commit(&self, tag: &str) -> Result<Option<String>> {
        let Some(reference) = self.get_optional(&format!("{API}/git/ref/tags/{tag}"))? else {
            return Ok(None);
        };
        let mut object = reference["object"].clone();
        while object["type"] == "tag" {
            let sha = object["sha"].as_str().context("tag object SHA")?;
            object = self
                .get_optional(&format!("{API}/git/tags/{sha}"))?
                .context("annotated tag object missing")?["object"]
                .clone();
        }
        if object["type"] != "commit" {
            bail!("tag {tag} does not name a commit");
        }
        Ok(Some(
            object["sha"].as_str().context("tag commit SHA")?.to_owned(),
        ))
    }
    /// Every release carrying `tag`, drafts included: `releases/tags/{tag}` returns
    /// published releases only.
    fn releases_for_tag(&self, tag: &str) -> Result<Vec<Value>> {
        let mut found = Vec::new();
        for page in 1.. {
            let list = self
                .get_optional(&format!("{API}/releases?per_page=100&page={page}"))?
                .context("release list")?;
            let list = list.as_array().context("releases")?;
            found.extend(list.iter().filter(|r| r["tag_name"] == tag).cloned());
            if list.len() < 100 {
                break;
            }
        }
        Ok(found)
    }
}

/// The draft this run may reuse, or `None` to create one. GitHub publishes a
/// release at an existing tag regardless of `target_commitish`, so a tag at another
/// commit, a published release and a draft opened from another commit are refused.
fn release_target(
    releases: &[Value],
    tag_commit: Option<&str>,
    commit: &str,
) -> Result<Option<Value>> {
    if releases.iter().any(|r| r["draft"] != true) {
        bail!("release tag already published; refusing to modify published assets");
    }
    if let Some(tagged) = tag_commit.filter(|tagged| *tagged != commit) {
        bail!(
            "the tag already names commit {tagged}, not this run's commit {commit}; refusing to publish these artifacts under it"
        );
    }
    match releases {
        [] => Ok(None),
        [draft] if draft["target_commitish"] == commit => Ok(Some(draft.clone())),
        [draft] => bail!(
            "the draft release targets {}, not this run's commit {commit}; delete the draft and publish again",
            draft["target_commitish"]
        ),
        _ => bail!("several draft releases carry this tag; delete the extras and publish again"),
    }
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

pub(crate) fn dry_run(inv: &Inventory, version: &str, scope: Scope) -> Result<()> {
    let targets = release_targets(inv, scope)?;
    let id = identity(inv, version)?;
    println!(
        "{}",
        serde_json::to_string(&json!({
            "component":"manager", "version":id.version, "release_tag":id.tag,
            "source_commit":id.commit, "core_source":null, "identity":null,
            "release_scope":scope.name(), "local_manager":scope.local_manager(inv),
            "targets":targets.iter().map(|target| target.triple.as_str()).collect::<Vec<_>>(),
        }))?
    );
    Ok(())
}

fn identity<'a>(inv: &Inventory, version: &'a str) -> Result<Identity<'a>> {
    let prerelease = !manager_version(version)?.pre.is_empty();
    let tag = format!("manager-v{version}");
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
pub(crate) fn prepare(inv: &Inventory, target: &str, version: &str, scope: Scope) -> Result<()> {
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
    let filename = format!("shinki-emu-manager-manager-{version}-{platform}.{extension}");
    package::atomic_directory(&root, |work| {
        let staged = work.join("package");
        let package_dir = package::package(inv, target, "manager", version, &staged)?;
        let ios = crate::apple::ios_frameworks::target_supported(target)
            .then(|| {
                crate::apple::ios_frameworks::read_manifest(
                    inv,
                    &package_dir,
                    target,
                    version,
                    &id.commit,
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
            "archive": {"name": filename, "sha256": sha256, "size": fs::metadata(&archive)?.len()},
        });
        if let Some(signing) = android_signing {
            record["android_signing"] = json!(signing);
        }
        if let Some(ios) = ios {
            record["ios"] = serde_json::to_value(ios)?;
        }
        if let Some(mut ohos) = ohos {
            if ohos["source_commit"] != id.commit
                || ohos["version"] != version
                || ohos["target"] != target
                || ohos["sha256"] != sha256
            {
                bail!("signed HAP and OHOS package receipt disagree");
            }
            crate::ohos::verify_receipt_roster(inv, target, version, &id.commit, &ohos)?;
            record["bundled_cores"] = ohos["bundled_cores"].take();
            record["native_libraries"] = ohos["native_libraries"].take();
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

/// Bind maintainer-reviewed redistribution materials to the exact binary set.
fn redistribution_assets(
    root: &Path,
    source_commit: &str,
    records: &[(PathBuf, Value)],
) -> Result<Vec<PathBuf>> {
    let receipt = root.join("redistribution.json");
    let review: Value = serde_json::from_slice(&fs::read(&receipt).with_context(|| {
        format!(
            "{}: publication requires reviewed redistribution materials",
            receipt.display()
        )
    })?)
    .with_context(|| format!("reading {}", receipt.display()))?;
    let packages = review["packages"]
        .as_object()
        .context("reviewed packages")?;
    if review["source_commit"] != source_commit || packages.len() != records.len() {
        bail!(
            "{} does not match the prepared release binaries",
            receipt.display()
        );
    }
    for (_, record) in records {
        let name = asset_name(&record["archive"])?;
        if packages.get(name) != Some(&record["archive"]["sha256"]) {
            bail!("{name}: binary archive is not covered by the redistribution review");
        }
    }
    if asset_name(&review["archive"])? != "redistribution.zip" {
        bail!("{} must identify redistribution.zip", receipt.display());
    }
    let archive = verify_asset(root, &review["archive"])?;
    let mut zip = zip::ZipArchive::new(fs::File::open(&archive)?)?;
    let index = zip
        .by_name("SOURCE.md")
        .context("redistribution.zip requires SOURCE.md")?;
    if !index.is_file() || index.size() == 0 {
        bail!("redistribution.zip requires a nonempty SOURCE.md");
    }
    let attachments = review["attachments"]
        .as_array()
        .context("redistribution attachments (may be empty)")?;
    let mut assets = Vec::with_capacity(1 + attachments.len());
    assets.push(archive);
    for attachment in attachments {
        let name = asset_name(attachment)?;
        if !name.starts_with("redistribution-") || !name.ends_with(".zip") {
            bail!("redistribution attachment must be named redistribution-*.zip: {name}");
        }
        let path = verify_asset(root, attachment)?;
        if assets
            .iter()
            .any(|asset| asset.file_name() == path.file_name())
        {
            bail!("duplicate redistribution attachment: {name}");
        }
        assets.push(path);
    }
    Ok(assets)
}

struct PreparedRelease {
    records: Vec<(PathBuf, Value)>,
    blocked: Vec<String>,
}

fn collect_records(inv: &Inventory, id: &Identity<'_>, scope: Scope) -> Result<PreparedRelease> {
    let require_all = scope == Scope::WindowsAndroid || scope.local_manager(inv);
    let mut records = Vec::new();
    let mut blocked = Vec::new();
    for t in &inv.targets {
        if !scope.release_row(t) {
            continue;
        }
        if let Some(reason) = inv.blocked("manager", &t.triple)? {
            blocked.push(format!("- {}: {reason} (artifact=null)", t.triple));
            continue;
        }
        let ios = crate::apple::ios_frameworks::target_supported(&t.triple);
        let directory = id.root.join(&t.triple);
        let path = directory.join("release.json");
        if !path.is_file() {
            if require_all || ios {
                bail!(
                    "manager release requires a prepared package for {} in scope {}",
                    t.triple,
                    scope.name()
                );
            }
            blocked.push(format!(
                "- {}: no successful build/package in this release run (artifact=null)",
                t.triple
            ));
            continue;
        }
        let record: Value = serde_json::from_slice(&fs::read(&path)?)?;
        if record["component"] != "manager"
            || record["version"] != id.version
            || record["target"] != t.triple
            || record["release_scope"] != scope.name()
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
            manifest.validate(inv, &t.triple, id.version, &id.commit)?;
            manifest.verify_release_archive(&archive)?;
        }
        if t.platform == "android" && record["android_signing"] != "release" {
            bail!("manager/{} requires a release-signed Android APK", t.triple);
        }
        records.push((directory, record));
    }
    if records.is_empty() {
        bail!("zero publishable artifacts; no Release created");
    }
    Ok(PreparedRelease { records, blocked })
}

/// Publish the prepared Manager packages as one GitHub Release.
pub(crate) fn publish(inv: &Inventory, version: &str, scope: Scope) -> Result<()> {
    let id = identity(inv, version)?;
    let local_manager = scope.local_manager(inv);
    let tag = id.tag.as_str();
    let PreparedRelease { records, blocked } = collect_records(inv, &id, scope)?;
    let redistribution = redistribution_assets(&id.root, &id.commit, &records)?;
    let artifacts = records
        .iter()
        .map(|(_, r)| {
            format!(
                "- {}: `{}` ({}, {} bytes)",
                r["target"].as_str().unwrap_or(""),
                r["archive"]["name"].as_str().unwrap_or(""),
                r["archive"]["sha256"].as_str().unwrap_or(""),
                r["archive"]["size"]
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let gh = GitHub::new()?;
    let name = format!("manager {version}");
    let notes = format!(
        "{name}\n\nArtifacts:\n{artifacts}\n\nBlocked platforms:\n{}",
        blocked.join("\n")
    );
    let mut notes = if local_manager {
        format!("{notes}\nThe experimental OHOS HAP is signed with the OpenHarmony SDK test PKI.\n")
    } else {
        notes
    };
    notes.push_str("\nRedistribution materials: `redistribution.zip` (start with `SOURCE.md`).\n");
    if records
        .iter()
        .any(|(_, record)| record["target"] == "aarch64-apple-ios")
    {
        notes.push_str(
            "\nThe iOS device IPA must be re-signed and sideloaded with your own signing identity and provisioning profile. Re-sign the app and all embedded Frameworks; the IPA does not contain a publisher provisioning profile.\n\niOS 真机 IPA 不含发布方描述文件。请用自己的签名身份和描述文件重签应用及内置 Framework 后侧载。\n\niOS 実機用 IPA には配布元のプロファイルは含まれません。アプリと内蔵フレームワークを自身の署名で再署名してからサイドロードしてください。\n",
        );
    }
    if records
        .iter()
        .any(|(_, record)| record["platform"] == "android-universal")
    {
        notes.push_str(
            "\nAndroid requires Android 9 (API 28) or later. The APK uses the new ShinkiEMU signing key. If you have a version signed with the previous key, back up your data before uninstalling it and installing this APK. Android cannot upgrade it in place. Install separately released cores from the official catalog.\n\nAndroid 需要 Android 9（API 28）或更新版本。若已安装旧签名版，请先备份数据，再卸载旧版并安装本包；Android 不允许跨签名直接升级。核心从官方目录单独安装。\n\nAndroid 9（API 28）以降が必要です。旧署名版は上書き更新できません。データをバックアップし、旧版をアンインストールしてからこの APK をインストールしてください。コアは公式カタログから別途インストールしてください。\n",
        );
    }
    let existing = release_target(
        &gh.releases_for_tag(tag)?,
        gh.tag_commit(tag)?.as_deref(),
        &id.commit,
    )?;
    // A new draft records the run's commit; publishing it creates the tag there.
    let release = match existing {
        Some(draft) => {
            let assets = draft["assets"].as_array().context("draft assets")?;
            for asset in assets {
                let name = asset["name"].as_str().context("draft asset name")?;
                if !redistribution
                    .iter()
                    .any(|path| path.file_name().and_then(|part| part.to_str()) == Some(name))
                    && !records
                        .iter()
                        .any(|(_, record)| record["archive"]["name"] == name)
                {
                    bail!("draft {tag} already has an unreviewed asset: {name}");
                }
            }
            draft
        }
        None => gh.post(
            "releases",
            &json!({
                "tag_name":tag, "target_commitish":id.commit, "name":name, "body":notes,
                "draft":true, "prerelease":id.prerelease,
            }),
        )?,
    };
    let release_id = release["id"].as_u64().context("release id")?;
    for (directory, record) in &records {
        gh.upload(&release, &directory.join(asset_name(&record["archive"])?))?;
    }
    for asset in redistribution {
        gh.upload(&release, &asset)?;
    }
    gh.request(
        reqwest::Method::PATCH,
        &format!("{API}/releases/{release_id}"),
    )
    .json(&json!({"draft":false,"body":notes}))
    .send()?
    .error_for_status()?;
    Ok(())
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
    fn publishing_reuses_only_a_draft_at_the_run_commit() {
        let commit = "1".repeat(40);
        let other = "2".repeat(40);
        let draft =
            |at: &str| json!({"tag_name":"manager-v1.0.0","draft":true,"target_commitish":at});
        // No release or tag yet: create a draft that GitHub tags at the commit on publish.
        assert!(release_target(&[], None, &commit).unwrap().is_none());
        // An existing tag is valid only when it names this exact commit.
        assert!(
            release_target(&[], Some(&commit), &commit)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            release_target(&[draft(&commit)], None, &commit).unwrap(),
            Some(draft(&commit))
        );
        // GitHub would keep an existing tag at its commit and ignore target_commitish.
        assert!(release_target(&[], Some(&other), &commit).is_err());
        assert!(release_target(&[draft(&other)], None, &commit).is_err());
        assert!(release_target(&[draft(&commit), draft(&commit)], None, &commit).is_err());
        let published =
            json!({"tag_name":"manager-v1.0.0","draft":false,"target_commitish":commit});
        assert!(release_target(&[published], Some(&commit), &commit).is_err());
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
        let error = prepare(&inv, qa, "1.0.0", Scope::All).unwrap_err();
        assert!(error.to_string().contains("not a release row"), "{error}");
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
                        &archive,
                    ),
                )
            } else {
                fs::write(&archive, b"test release asset").unwrap();
                None
            };
            fs::write(
                dir.join("release.json"),
                serde_json::to_vec(&json!({
                    "component": "manager",
                    "version": id.version,
                    "target": target.triple,
                    "release_scope": "all",
                    "source_commit": id.commit,
                    "android_signing": (target.platform == "android").then_some("release"),
                    "ios": ios,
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
        let target_count = targets.len();
        let qa = shinki_emu_build::ohos::Target::X64.rust_target();
        let qa_dir = id.root.join(qa);
        fs::create_dir(&qa_dir).unwrap();
        fs::write(qa_dir.join("release.json"), b"untrusted local QA record").unwrap();
        let prepared = collect_records(&inv, &id, Scope::All).unwrap();
        assert_eq!(prepared.records.len(), target_count);
        assert!(prepared.blocked.iter().all(|row| !row.contains(qa)));
        let mut record: Value = serde_json::from_slice(&fs::read(&android).unwrap()).unwrap();
        let different_digit = if id.commit.starts_with('0') { "1" } else { "0" };
        record["source_commit"] = json!(different_digit.repeat(40));
        fs::write(&android, serde_json::to_vec(&record).unwrap()).unwrap();
        let Err(error) = collect_records(&inv, &id, Scope::All) else {
            panic!("all-platform publication accepted a record from another commit");
        };
        assert!(
            error
                .to_string()
                .contains("was not prepared from product commit"),
            "{error}"
        );

        record["source_commit"] = json!(id.commit);
        record["android_signing"] = json!("debug");
        fs::write(&android, serde_json::to_vec(&record).unwrap()).unwrap();
        let Err(error) = collect_records(&inv, &id, Scope::All) else {
            panic!("all-platform publication accepted a debug Android record");
        };
        assert!(
            error
                .to_string()
                .contains("requires a release-signed Android APK"),
            "{error}"
        );
    }

    #[test]
    fn redistribution_material_must_match_every_published_package() {
        let out = tempfile::tempdir().unwrap();
        let root = out.path();
        let commit = "1".repeat(40);
        let arm_hash = "2".repeat(64);
        let x64_hash = "3".repeat(64);
        let packages = [
            (
                root.to_owned(),
                json!({"archive":{"name":"core-arm.zip","sha256":arm_hash}}),
            ),
            (
                root.to_owned(),
                json!({"archive":{"name":"core-x64.zip","sha256":x64_hash}}),
            ),
        ];
        assert!(redistribution_assets(root, &commit, &packages).is_err());

        let index = root.join("SOURCE.md");
        fs::write(&index, "Matching source and rebuild instructions").unwrap();
        let archive = root.join("redistribution.zip");
        package::zip_entries(&[(index, "SOURCE.md".to_owned())], &archive).unwrap();
        let attachment = root.join("redistribution-arm-sources.zip");
        fs::copy(&archive, &attachment).unwrap();
        let mut review = json!({
            "source_commit": commit,
            "packages": {"core-arm.zip": arm_hash, "core-x64.zip": x64_hash},
            "archive": {
                "name": "redistribution.zip",
                "sha256": package::sha256(&archive).unwrap(),
                "size": fs::metadata(&archive).unwrap().len(),
            },
            "attachments": [{
                "name": "redistribution-arm-sources.zip",
                "sha256": package::sha256(&attachment).unwrap(),
                "size": fs::metadata(&attachment).unwrap().len(),
            }],
        });
        let write_review = |review: &Value| {
            fs::write(
                root.join("redistribution.json"),
                serde_json::to_vec(review).unwrap(),
            )
            .unwrap();
        };
        write_review(&review);
        assert_eq!(
            redistribution_assets(root, &commit, &packages).unwrap(),
            [archive, attachment.clone()]
        );
        review["packages"]["core-x64.zip"] = json!(arm_hash);
        write_review(&review);
        assert!(redistribution_assets(root, &commit, &packages).is_err());
        review["packages"]["core-x64.zip"] = json!(x64_hash);
        write_review(&review);
        fs::write(&attachment, b"changed after review").unwrap();
        assert!(redistribution_assets(root, &commit, &packages).is_err());
    }
}
