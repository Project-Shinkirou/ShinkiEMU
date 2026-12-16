//! Admission rules for the native HTTP client and browser-provided downloads.
use crate::{PatchError, PatchErrorKind};
pub const MAX_DOWNLOAD_BYTES: u64 = 1024 * 1024 * 1024;

fn failure(kind: PatchErrorKind, message: &'static str) -> PatchError {
    PatchError::new(kind, message)
}
pub(crate) fn https(url: &url::Url) -> bool {
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some()
}

/// Apply the production URL/digest/size policy without touching disk or network.
pub(crate) fn validate_request(url: &str, sha256: &str, size: u64) -> Result<(), PatchError> {
    validate(url, sha256, size).map(|_| ())
}

pub(crate) fn validate(url: &str, sha256: &str, size: u64) -> Result<url::Url, PatchError> {
    if size == 0 || size > MAX_DOWNLOAD_BYTES {
        return Err(failure(
            PatchErrorKind::Bounds,
            "download size must be between 1 byte and 1GiB",
        ));
    }
    if sha256.len() != 64 || !sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(failure(
            PatchErrorKind::InvalidRequest,
            "download requires a SHA-256 digest",
        ));
    }
    let url = url::Url::parse(url)
        .map_err(|_| failure(PatchErrorKind::InvalidRequest, "invalid download URL"))?;
    if !https(&url) {
        return Err(failure(
            PatchErrorKind::InvalidRequest,
            "download URL must use HTTPS without credentials",
        ));
    }
    Ok(url)
}
