use super::{DownloadPackage, RemoteAsset, release_url_allowed};
use sha2::{Digest, Sha256};
use std::{io::Write, path::PathBuf, time::Duration};

const MAX_PACKAGE_BYTES: u64 = 1024 * 1024 * 1024;

impl DownloadPackage {
    pub(super) fn from_asset(asset: &RemoteAsset) -> Option<Self> {
        let size = asset
            .size
            .filter(|size| (1..=MAX_PACKAGE_BYTES).contains(size))?;
        let digest = asset.digest.as_deref()?.strip_prefix("sha256:")?;
        let mut sha256 = [0; 32];
        hex::decode_to_slice(digest, &mut sha256).ok()?;
        if !asset
            .name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._+".contains(&byte))
        {
            return None;
        }
        Some(Self {
            name: asset.name.clone(),
            url: asset.browser_download_url.clone(),
            size,
            sha256,
        })
    }
}

fn download_error(error: impl std::fmt::Display) -> String {
    format!("SHINKI_EMU_MANAGER_UPDATE_DOWNLOAD: {error}")
}

pub struct DownloadedPackage {
    directory: tempfile::TempDir,
    path: PathBuf,
}

impl DownloadedPackage {
    pub fn open(self, open_path: impl FnOnce(&std::path::Path) -> Result<(), String>) -> Result<(), String> {
        let destination: &std::path::Path = if self
            .path
            .extension()
            .is_some_and(|extension| extension == "dmg")
        {
            &self.path
        } else {
            self.directory.path()
        };
        open_path(destination)?;
        // The OS opens the file asynchronously and can outlive this process.
        let _ = self.directory.keep();
        Ok(())
    }
}

async fn transfer(package: DownloadPackage) -> Result<DownloadedPackage, String> {
    if !release_url_allowed(&package.url) {
        return Err(download_error("invalid asset URL"));
    }
    let client = shinki_emu_http::client_builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .timeout(Duration::from_secs(15 * 60))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            let url = attempt.url();
            if attempt.previous().len() < 5
                && url.scheme() == "https"
                && url.port().is_none()
                && url.username().is_empty()
                && url.password().is_none()
                && matches!(
                    url.host_str(),
                    Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
                )
            {
                attempt.follow()
            } else {
                attempt.error("invalid release asset redirect")
            }
        }))
        .build()
        .map_err(|error| download_error(error.without_url()))?;
    let mut response = client
        .get(&package.url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|error| download_error(error.without_url()))?;
    if response
        .content_length()
        .is_some_and(|size| size != package.size)
    {
        return Err(download_error("asset size differs from release metadata"));
    }
    let directory = tempfile::Builder::new()
        .prefix("shinkiemu-update-")
        .tempdir()
        .map_err(download_error)?;
    let path = directory.path().join(&package.name);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(download_error)?;
    let mut total = 0;
    let mut digest = Sha256::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| download_error(error.without_url()))?
    {
        total += chunk.len() as u64;
        if total > package.size {
            return Err(download_error("asset exceeds declared size"));
        }
        file.write_all(&chunk).map_err(download_error)?;
        digest.update(&chunk);
    }
    if total != package.size || <[u8; 32]>::from(digest.finalize()) != package.sha256 {
        return Err(download_error("asset size or SHA-256 verification failed"));
    }
    #[cfg(target_os = "linux")]
    if path
        .extension()
        .is_some_and(|extension| extension == "AppImage")
    {
        use std::os::unix::fs::PermissionsExt;
        file.set_permissions(std::fs::Permissions::from_mode(0o700))
            .map_err(download_error)?;
    }
    file.sync_all().map_err(download_error)?;
    drop(file);
    Ok(DownloadedPackage { directory, path })
}

pub struct DownloadJob {
    result: crossbeam_channel::Receiver<Result<DownloadedPackage, String>>,
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
}

impl Drop for DownloadJob {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            let _ = cancel.send(());
        }
    }
}

impl DownloadJob {
    pub fn start(package: DownloadPackage, wake: std::sync::Arc<dyn Fn() + Send + Sync + 'static>) -> Result<Self, String> {
        let (sender, result) = crossbeam_channel::bounded(1);
        let (cancel, cancelled) = tokio::sync::oneshot::channel();
        std::thread::Builder::new()
            .name("manager-update-download".into())
            .spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(download_error)
                    .and_then(|runtime| {
                        runtime.block_on(async {
                            tokio::select! {
                                biased;
                                _ = cancelled => Err(download_error("cancelled")),
                                result = transfer(package) => result,
                            }
                        })
                    });
                let _ = sender.send(result);
                wake();
            })
            .map_err(download_error)?;
        Ok(Self {
            result,
            cancel: Some(cancel),
        })
    }

    pub fn poll(&self) -> Option<Result<DownloadedPackage, String>> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(crossbeam_channel::TryRecvError::Empty) => None,
            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                Some(Err(download_error("worker stopped")))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "downloads the public Windows package to verify GitHub's release redirect"]
    fn downloads_and_verifies_public_windows_zip() {
        let name = "ShinkiEMU-Manager-0.4.2-windows-x86_64.zip";
        let package = DownloadPackage::from_asset(&RemoteAsset {
            name: name.into(),
            browser_download_url: format!(
                "https://github.com/Project-Shinkirou/ShinkiEMU/releases/download/0.4.2/{name}"
            ),
            size: Some(58_412_659),
            digest: Some(
                "sha256:0143695ab9af14e8fca7ad873bcd47f6b4ed3366db529f921202b91267fcc7fd".into(),
            ),
        })
        .unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let downloaded = runtime.block_on(transfer(package)).unwrap();
        assert!(downloaded.path.is_file());
    }
}
