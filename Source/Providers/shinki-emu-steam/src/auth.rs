use crate::{Error, Session};
use bytes::Bytes;
use prost::Message;
use shinki_emu_store::{LoginUpdate, SecretStore, StoredLogin};
use std::{
    future::Future,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex},
    time::Duration,
};
use steamroom::{
    client::{Ready, SteamClient},
    connection::{CmServer, Protocol},
    generated::CMsgClientLicenseList,
    messages::{EMsg, header::PacketHeader},
    transport::{Transport, websocket::WebSocketTransport},
};
use steamroom_client::login::{
    ApprovedAuth, CredentialsLoginFlow, GuardType, LoginError, PreparedLoginBuilder,
};
use tokio::sync::mpsc;

pub enum LoginMethod {
    Credentials {
        account: String,
        password: zeroize::Zeroizing<String>,
    },
    Qr,
    Imported(StoredLogin),
    Restore(StoredLogin),
}

/// Small side-channel: steamroom 0.3 can discard unrelated messages, including
/// licenses bundled with the logon response. Capture only licenses and session
/// identity before its parser consumes the packet; never capture auth payloads.
#[derive(Default)]
pub(crate) struct WireState {
    pub licenses: Option<Vec<(u32, u64)>>,
    pub steam_id: Option<u64>,
    pub session_id: Option<i32>,
}

struct LicenseTransport {
    inner: WebSocketTransport,
    wire: Arc<Mutex<WireState>>,
}

impl Transport for LicenseTransport {
    fn send(
        &self,
        data: &[u8],
    ) -> Pin<Box<dyn Future<Output = Result<(), steamroom::Error>> + Send + '_>> {
        self.inner.send(data)
    }
    fn recv(&self) -> Pin<Box<dyn Future<Output = Result<Bytes, steamroom::Error>> + Send + '_>> {
        Box::pin(async move {
            let packet = self.inner.recv().await?;
            capture(&packet, &self.wire, 0);
            Ok(packet)
        })
    }
}

fn capture(packet: &[u8], wire: &Mutex<WireState>, depth: usize) {
    if depth > 4 {
        return;
    }
    let Ok(PacketHeader::Protobuf { header, body }) = PacketHeader::parse(packet) else {
        return;
    };
    if header.emsg == EMsg::MULTI {
        if let Ok(messages) = steamroom::client::multi::unpack_multi(&body) {
            for message in messages {
                capture(&message, wire, depth + 1);
            }
        }
    } else if header.emsg == EMsg::CLIENT_LICENSE_LIST {
        if let Ok(list) = CMsgClientLicenseList::decode(&*body)
            && list.eresult == Some(1)
        {
            wire.lock().unwrap_or_else(|e| e.into_inner()).licenses = Some(
                list.licenses
                    .into_iter()
                    .filter_map(|l| l.package_id.map(|id| (id, l.access_token.unwrap_or(0))))
                    .collect(),
            );
        }
    } else if header.emsg == EMsg::CLIENT_LOG_ON_RESPONSE
        && let Ok(header) = header.decode_header()
    {
        let mut state = wire.lock().unwrap_or_else(|e| e.into_inner());
        state.steam_id = header.steamid;
        state.session_id = header.client_sessionid;
    }
}

async fn connect() -> Result<(SteamClient<Ready>, Arc<Mutex<WireState>>), Error> {
    let servers = tokio::time::timeout(Duration::from_secs(30), CmServer::fetch())
        .await
        .map_err(|_| Error::Timeout)?
        .map_err(Error::from)?;
    let mut last_error = Error::Network;
    for server in servers
        .iter()
        .filter(|s| s.protocol == Protocol::WebSocket)
        .take(5)
    {
        let transport = match tokio::time::timeout(
            Duration::from_secs(15),
            WebSocketTransport::connect(server),
        )
        .await
        {
            Ok(Ok(transport)) => transport,
            Ok(Err(error)) => {
                last_error = error.into();
                continue;
            }
            Err(_) => {
                last_error = Error::Timeout;
                continue;
            }
        };
        let wire = Arc::new(Mutex::new(WireState::default()));
        let (client, _) = SteamClient::connect_ws(LicenseTransport {
            inner: transport,
            wire: wire.clone(),
        })
        .await?;
        return Ok((client.prepare().await?, wire));
    }
    Err(last_error)
}

fn login_error(error: LoginError) -> Error {
    match error {
        LoginError::InvalidPassword => Error::InvalidPassword,
        LoginError::InvalidGuardCode => Error::InvalidGuardCode,
        LoginError::LogonFailed(_) => Error::SessionExpired,
        _ => Error::Network,
    }
}

/// Prefer the mobile authenticator when Steam offers both code mechanisms.
pub fn guard_kind(kinds: &[GuardType]) -> Result<GuardType, Error> {
    if kinds.contains(&GuardType::DeviceCode) {
        Ok(GuardType::DeviceCode)
    } else if kinds.contains(&GuardType::EmailCode) {
        Ok(GuardType::EmailCode)
    } else {
        Err(Error::Metadata)
    }
}

async fn finish(
    approved: ApprovedAuth,
    store: &dyn SecretStore,
) -> Result<(SteamClient<steamroom::client::LoggedIn>, String), Error> {
    let tokens = approved.tokens();
    let saved = StoredLogin {
        account: tokens.account_name.clone().ok_or(Error::Metadata)?,
        secret: tokens.refresh_token.clone(),
    };
    let client = approved.finish().await.map_err(login_error)?;
    store.save("steam", &saved)?;
    Ok((client, saved.account.clone()))
}

pub async fn login(
    method: LoginMethod,
    store: &dyn SecretStore,
    codes: &mut mpsc::Receiver<String>,
    notify: impl Fn(LoginUpdate),
) -> Result<Session, Error> {
    notify(LoginUpdate::Connecting);
    let (ready, mut wire) = connect().await?;
    let builder = PreparedLoginBuilder::new(ready).device_name("ShinkiEMU");
    let (client, account) = match method {
        LoginMethod::Imported(saved) => {
            let client = builder
                .with_refresh_token(saved.account.clone(), saved.secret.clone())
                .login()
                .await
                .map_err(login_error)?;
            store.save("steam", &saved)?;
            (client, saved.account.clone())
        }
        LoginMethod::Restore(saved) => {
            let result = builder
                .with_refresh_token(saved.account.clone(), saved.secret.clone())
                .login()
                .await
                .map_err(login_error);
            match result {
                Ok(client) => (client, saved.account.clone()),
                Err(Error::SessionExpired) => {
                    let fresh = replacement_import(&saved, import_local().ok())
                        .ok_or(Error::SessionExpired)?;
                    let (ready, new_wire) = connect().await?;
                    let client = PreparedLoginBuilder::new(ready)
                        .device_name("ShinkiEMU")
                        .with_refresh_token(fresh.account.clone(), fresh.secret.clone())
                        .login()
                        .await
                        .map_err(login_error)?;
                    store.save("steam", &fresh)?;
                    wire = new_wire;
                    (client, fresh.account.clone())
                }
                Err(error) => return Err(error),
            }
        }
        LoginMethod::Qr => {
            let flow = builder.with_qr().begin().await.map_err(login_error)?;
            notify(LoginUpdate::QrCode(flow.challenge_url().to_owned()));
            finish(flow.wait_for_scan().await.map_err(login_error)?, store).await?
        }
        LoginMethod::Credentials { account, password } => {
            let flow = builder
                .with_credentials(account, password.as_str())
                .begin()
                .await
                .map_err(login_error)?;
            match flow {
                CredentialsLoginFlow::Approved(approved) => finish(approved, store).await?,
                CredentialsLoginFlow::NeedsMobileConfirm(challenge) => {
                    notify(LoginUpdate::MobileConfirmation);
                    finish(
                        challenge
                            .wait_for_confirmation()
                            .await
                            .map_err(login_error)?,
                        store,
                    )
                    .await?
                }
                CredentialsLoginFlow::NeedsGuardCode(mut challenge) => {
                    let kind = guard_kind(challenge.allowed_kinds())?;
                    notify(if kind == GuardType::DeviceCode {
                        LoginUpdate::MobileCode
                    } else {
                        LoginUpdate::EmailCode
                    });
                    loop {
                        let code = zeroize::Zeroizing::new(
                            codes.recv().await.ok_or(Error::SessionExpired)?,
                        );
                        match challenge.submit_code(&code, kind).await {
                            Ok(approved) => break finish(approved, store).await?,
                            Err((retry, LoginError::InvalidGuardCode)) => {
                                challenge = retry;
                                notify(LoginUpdate::InvalidCode);
                            }
                            Err((_, error)) => return Err(login_error(error)),
                        }
                    }
                }
                _ => return Err(Error::Metadata),
            }
        }
    };
    notify(LoginUpdate::SignedIn(account.clone()));
    let heart = client.clone();
    let heartbeat = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(20));
        loop {
            interval.tick().await;
            if heart.send_heartbeat().await.is_err() {
                break;
            }
        }
    });
    Ok(Session {
        client,
        wire,
        owned: tokio::sync::Mutex::new(None),
        heartbeat,
        account_name: account,
    })
}

#[cfg(any(windows, test))]
fn steam_dir_from_candidates(
    registry_path: Option<PathBuf>,
    program_files_x86: Option<PathBuf>,
) -> Option<PathBuf> {
    registry_path
        .into_iter()
        .chain(program_files_x86.map(|path| path.join("Steam")))
        .find(|path| path.join("config").join("loginusers.vdf").is_file())
}

#[cfg(windows)]
fn registry_steam_path() -> Option<PathBuf> {
    use std::ffi::CString;
    use std::ptr;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExA(
            hkey: isize,
            subkey: *const u8,
            options: u32,
            access: u32,
            result: *mut isize,
        ) -> i32;
        fn RegQueryValueExA(
            key: isize,
            value: *const u8,
            reserved: *mut u32,
            kind: *mut u32,
            data: *mut u8,
            size: *mut u32,
        ) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x80000001u32 as isize;
    const KEY_READ: u32 = 0x20019;
    const ERROR_SUCCESS: i32 = 0;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    let subkey = CString::new(r"Software\Valve\Steam").ok()?;
    let value = CString::new("SteamPath").ok()?;
    let mut key = 0;
    if unsafe {
        RegOpenKeyExA(
            HKEY_CURRENT_USER,
            subkey.as_ptr().cast(),
            0,
            KEY_READ,
            &mut key,
        )
    } != ERROR_SUCCESS
    {
        return None;
    }
    let mut data = [0u8; 1024];
    let mut size = data.len() as u32;
    let mut kind = 0;
    let result = unsafe {
        RegQueryValueExA(
            key,
            value.as_ptr().cast(),
            ptr::null_mut(),
            &mut kind,
            data.as_mut_ptr(),
            &mut size,
        )
    };
    unsafe { RegCloseKey(key) };
    if result != ERROR_SUCCESS || !matches!(kind, REG_SZ | REG_EXPAND_SZ) || size == 0 {
        return None;
    }
    let end = data[..size as usize]
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(size as usize);
    String::from_utf8(data[..end].to_vec())
        .ok()
        .map(PathBuf::from)
}

#[cfg(windows)]
fn steam_dir() -> Option<PathBuf> {
    let program_files_x86 = std::env::var_os("PROGRAMFILES(X86)")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(r"C:\Program Files (x86)")));
    steam_dir_from_candidates(registry_steam_path(), program_files_x86)
}

#[cfg(not(windows))]
fn steam_dir() -> Option<PathBuf> {
    steamroom_client::steam_creds::steam_dir()
}

pub fn import_local() -> Result<StoredLogin, Error> {
    #[cfg(any(target_os = "windows", target_os = "linux", target_os = "macos"))]
    {
        let dir = steam_dir().ok_or(Error::NoLocalLogin)?;
        let account =
            steamroom_client::steam_creds::detect_username(&dir).ok_or(Error::NoLocalLogin)?;
        let cached =
            steamroom_client::steam_creds::extract_token(&account).ok_or(Error::NoLocalLogin)?;
        Ok(StoredLogin {
            account: cached.account_name,
            secret: cached.refresh_token,
        })
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        Err(Error::ImportUnsupported)
    }
}

fn replacement_import(saved: &StoredLogin, imported: Option<StoredLogin>) -> Option<StoredLogin> {
    imported.filter(|fresh| {
        fresh.account.eq_ignore_ascii_case(&saved.account) && fresh.secret != saved.secret
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expired_restore_retries_only_a_changed_token_for_the_same_account() {
        let login = |account: &str, secret: &str| StoredLogin {
            account: account.into(),
            secret: secret.into(),
        };
        let saved = login("player", "old");
        assert!(replacement_import(&saved, Some(login("Player", "new"))).is_some());
        assert!(replacement_import(&saved, Some(login("player", "old"))).is_none());
        assert!(replacement_import(&saved, Some(login("someone-else", "new"))).is_none());
        assert!(replacement_import(&saved, None).is_none());
    }
    #[test]
    fn guard_challenge_uses_supported_mobile_or_email_mechanism() {
        assert_eq!(
            guard_kind(&[GuardType::EmailCode]).unwrap(),
            GuardType::EmailCode
        );
        assert_eq!(
            guard_kind(&[GuardType::EmailCode, GuardType::DeviceCode]).unwrap(),
            GuardType::DeviceCode
        );
        assert!(guard_kind(&[GuardType::DeviceConfirmation]).is_err());
    }
    #[test]
    fn steam_dir_finds_program_files_fixture() {
        let root = tempfile::tempdir().unwrap();
        let program_files = root.path().join("Program Files (x86)");
        let steam = program_files.join("Steam");
        std::fs::create_dir_all(steam.join("config")).unwrap();
        std::fs::write(steam.join("config").join("loginusers.vdf"), b"fixture").unwrap();
        assert_eq!(
            steam_dir_from_candidates(None, Some(program_files)),
            Some(steam)
        );
    }

    #[test]
    fn steam_dir_prefers_registry_fixture() {
        let root = tempfile::tempdir().unwrap();
        let registry = root.path().join("registry-steam");
        let standard = root.path().join("Program Files (x86)");
        for path in [&registry, &standard.join("Steam")] {
            std::fs::create_dir_all(path.join("config")).unwrap();
            std::fs::write(path.join("config").join("loginusers.vdf"), b"fixture").unwrap();
        }
        assert_eq!(
            steam_dir_from_candidates(Some(registry.clone()), Some(standard)),
            Some(registry)
        );
    }
}
