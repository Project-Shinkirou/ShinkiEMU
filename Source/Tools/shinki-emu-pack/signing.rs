use anyhow::{Context, Result, ensure};
use clap::Args;
use std::{
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Args, Default)]
#[group(id = "ohos_signing", multiple = true)]
pub struct OhosOptions {
    #[arg(long = "ohos-sign-tool", requires_all = ["ohos_java", "ohos_keystore", "ohos_keystore_pwd", "ohos_key_alias", "ohos_key_pwd", "ohos_cert", "ohos_profile"])]
    pub tool: Option<PathBuf>,
    #[arg(long, requires = "tool")]
    ohos_java: Option<PathBuf>,
    #[arg(long, requires = "tool")]
    ohos_keystore: Option<PathBuf>,
    #[arg(long, requires = "tool")]
    ohos_keystore_pwd: Option<String>,
    #[arg(long, requires = "tool")]
    ohos_key_alias: Option<String>,
    #[arg(long, requires = "tool")]
    ohos_key_pwd: Option<String>,
    #[arg(long, requires = "tool")]
    ohos_cert: Option<PathBuf>,
    #[arg(long, requires = "tool")]
    ohos_profile: Option<PathBuf>,
}

pub struct OhosSigning<'a> {
    tool: &'a Path,
    java: &'a Path,
    keystore: &'a Path,
    keystore_pwd: &'a str,
    key_alias: &'a str,
    key_pwd: &'a str,
    cert: &'a Path,
    profile: &'a Path,
}

impl OhosOptions {
    pub fn config(&self) -> Result<Option<OhosSigning<'_>>> {
        self.tool
            .as_deref()
            .map(|tool| {
                Ok(OhosSigning {
                    tool,
                    java: self.ohos_java.as_deref().context("missing OHOS Java")?,
                    keystore: self
                        .ohos_keystore
                        .as_deref()
                        .context("missing OHOS keystore")?,
                    keystore_pwd: self
                        .ohos_keystore_pwd
                        .as_deref()
                        .context("missing OHOS keystore password")?,
                    key_alias: self
                        .ohos_key_alias
                        .as_deref()
                        .context("missing OHOS key alias")?,
                    key_pwd: self
                        .ohos_key_pwd
                        .as_deref()
                        .context("missing OHOS key password")?,
                    cert: self
                        .ohos_cert
                        .as_deref()
                        .context("missing OHOS certificate")?,
                    profile: self
                        .ohos_profile
                        .as_deref()
                        .context("missing OHOS profile")?,
                })
            })
            .transpose()
    }
}

impl OhosSigning<'_> {
    pub fn sign(&self, input: &Path, output: &Path) -> Result<()> {
        let status = Command::new(self.java)
            .arg("-jar")
            .arg(self.tool)
            .args([
                "sign-app",
                "-mode",
                "localSign",
                "-keyAlias",
                self.key_alias,
                "-keyPwd",
                self.key_pwd,
            ])
            .arg("-appCertFile")
            .arg(self.cert)
            .arg("-profileFile")
            .arg(self.profile)
            .arg("-inFile")
            .arg(input)
            .args(["-signAlg", "SHA256withECDSA", "-keystoreFile"])
            .arg(self.keystore)
            .args([
                "-keystorePwd",
                self.keystore_pwd,
                "-signCode",
                "1",
                "-outFile",
            ])
            .arg(output)
            .output()
            .context("starting OHOS hap-sign-tool")?;
        ensure!(
            status.status.success(),
            "OHOS hap-sign-tool sign-app failed ({})",
            status.status
        );
        let evidence = tempfile::tempdir()?;
        let status = Command::new(self.java)
            .arg("-jar")
            .arg(self.tool)
            .args(["verify-app", "-inFile"])
            .arg(output)
            .arg("-outCertChain")
            .arg(evidence.path().join("chain.cer"))
            .arg("-outProfile")
            .arg(evidence.path().join("profile.p7b"))
            .status()
            .context("starting OHOS hap-sign-tool verification")?;
        ensure!(
            status.success(),
            "OHOS hap-sign-tool verify-app failed ({status})"
        );
        Ok(())
    }
}

pub fn codesign(path: &Path, identity: &str, app: bool) -> Result<()> {
    let status = Command::new("codesign")
        .args(["--force", "--timestamp=none", "--sign", identity])
        .arg(path)
        .status()
        .context("starting codesign")?;
    ensure!(status.success(), "codesign failed for {}", path.display());
    let mut verify = Command::new("codesign");
    verify.args(["--verify", "--strict"]);
    if app {
        verify.arg("--deep");
    }
    ensure!(
        verify.arg(path).status()?.success(),
        "codesign verification failed for {}",
        path.display()
    );
    Ok(())
}

pub fn sign_existing_frameworks(app: &Path, identity: &str) -> Result<()> {
    let frameworks = app.join("Frameworks");
    if frameworks.is_dir() {
        for entry in walkdir::WalkDir::new(frameworks)
            .min_depth(1)
            .contents_first(true)
        {
            let entry = entry?;
            if entry.file_type().is_dir()
                && entry
                    .path()
                    .extension()
                    .is_some_and(|suffix| suffix == "framework")
            {
                codesign(entry.path(), identity, false)?;
            }
        }
    }
    Ok(())
}
