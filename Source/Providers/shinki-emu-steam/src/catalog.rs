use crate::{Error, Session, timed};
use prost::Message;
use std::collections::{BTreeMap, BTreeSet};
use steamroom::{
    client::msg::ClientMsg,
    depot::{AppId, PackageId},
    generated::{self, CMsgClientPicsProductInfoRequest, CMsgClientPicsProductInfoResponse},
    messages::{EMsg, header::PacketHeader},
    types::key_value::{KeyValue, KvValue, parse_binary_kv},
};

const LIBRARY_BATCH_SIZE: usize = 50;

#[derive(Clone, Default)]
pub struct Game {
    pub app_id: u32,
    pub name: String,
    pub platforms: Vec<String>,
    pub languages: Vec<String>,
    pub depots: Vec<Depot>,
    pub branches: Vec<Branch>,
    pub(crate) branch_hashes: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default)]
pub struct Branch {
    pub name: String,
    pub password_required: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Depot {
    pub depot_id: u32,
    pub source_app_id: u32,
    pub name: String,
    pub platform: String,
    pub language: String,
    pub manifests: BTreeMap<String, u64>,
    pub sizes: BTreeMap<String, u64>,
    pub(crate) encrypted_manifests: BTreeMap<String, String>,
}

fn children(node: Option<&KeyValue>) -> impl Iterator<Item = (&String, &KeyValue)> {
    node.and_then(|node| match &node.value {
        KvValue::Children(map) => Some(map.iter()),
        _ => None,
    })
    .into_iter()
    .flatten()
}
fn text(node: Option<&KeyValue>) -> String {
    node.and_then(KeyValue::as_str)
        .unwrap_or_default()
        .to_owned()
}
fn number(node: Option<&KeyValue>) -> Option<u64> {
    node.and_then(|node| {
        node.as_str()
            .and_then(|s| s.parse().ok())
            .or_else(|| node.as_i32().and_then(|n| n.try_into().ok()))
            .or_else(|| node.as_u64())
    })
}
fn parse_app(data: &[u8]) -> Result<KeyValue, Error> {
    let candidates = std::iter::once(data).chain(data.get(4..));
    for candidate in candidates {
        if let Ok(text) = std::str::from_utf8(candidate)
            && let Ok(kv) = KeyValue::from_text(text.trim_end_matches('\0'))
        {
            return Ok(kv);
        }
        if let Ok(kv) = KeyValue::from_binary(candidate) {
            return Ok(kv);
        }
    }
    Err(Error::Metadata)
}

pub(crate) fn parse_game(app_id: u32, kv: &KeyValue) -> Game {
    let common = kv.get("common");
    let depots = kv.get("depots");
    let mut game = Game {
        app_id,
        name: text(common.and_then(|v| v.get("name"))),
        platforms: text(common.and_then(|v| v.get("oslist")))
            .split(',')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
        languages: children(common.and_then(|v| v.get("supported_languages")))
            .map(|(name, _)| name.clone())
            .collect(),
        depots: Vec::new(),
        branches: children(depots.and_then(|v| v.get("branches")))
            .map(|(name, branch)| Branch {
                name: name.clone(),
                password_required: number(branch.get("pwdrequired")) == Some(1),
            })
            .collect(),
        branch_hashes: BTreeMap::new(),
    };
    for (id, depot) in children(depots) {
        let Ok(depot_id) = id.parse() else {
            continue;
        };
        let config = depot.get("config");
        let mut entry = Depot {
            depot_id,
            source_app_id: number(depot.get("depotfromapp"))
                .and_then(|n| n.try_into().ok())
                .unwrap_or(app_id),
            name: text(depot.get("name")),
            platform: text(config.and_then(|v| v.get("oslist"))),
            language: text(config.and_then(|v| v.get("language"))),
            ..Default::default()
        };
        for (branch, manifest) in children(depot.get("manifests")) {
            if let Some(gid) = number(manifest.get("gid")).or_else(|| number(Some(manifest))) {
                entry.manifests.insert(branch.clone(), gid);
            }
            if let Some(size) = number(manifest.get("size")) {
                entry.sizes.insert(branch.clone(), size);
            }
        }
        for (branch, manifest) in children(depot.get("encryptedmanifests")) {
            let gid = text(
                manifest
                    .get("encrypted_gid_2")
                    .or_else(|| manifest.get("encrypted_gid")),
            );
            if !gid.is_empty() {
                entry.encrypted_manifests.insert(branch.clone(), gid);
            }
        }
        game.depots.push(entry);
    }
    if !game.branches.iter().any(|branch| branch.name == "public") {
        game.branches.insert(
            0,
            Branch {
                name: "public".into(),
                password_required: false,
            },
        );
    }
    game
}

fn collect_owned_app_ids(
    requested: &[u32],
    replies: Vec<CMsgClientPicsProductInfoResponse>,
    app_ids: &mut BTreeSet<u32>,
) -> usize {
    let mut unread: BTreeSet<_> = requested.iter().copied().collect();
    for package in replies.into_iter().flat_map(|reply| reply.packages) {
        let Some(id) = package.packageid.filter(|id| unread.contains(id)) else {
            continue;
        };
        let Some(data) = package.buffer.as_deref().and_then(|bytes| bytes.get(4..)) else {
            continue;
        };
        // The package buffer starts with a version word, then a binary KV
        // root. A stream terminator may follow that root.
        let Ok(kv) = parse_binary_kv(data) else {
            continue;
        };
        if kv.key != id.to_string() || !matches!(&kv.value, KvValue::Children(_)) {
            continue;
        }
        unread.remove(&id);
        app_ids.extend(
            children(kv.get("appids"))
                .filter_map(|(_, value)| number(Some(value)))
                .filter_map(|id| u32::try_from(id).ok())
                .filter(|id| *id != 0),
        );
    }
    requested.len() - unread.len()
}

fn collect_library_games(
    requested: &[u32],
    replies: Vec<CMsgClientPicsProductInfoResponse>,
    games: &mut Vec<Game>,
) -> usize {
    let mut unread: BTreeSet<_> = requested.iter().copied().collect();
    for app in replies.into_iter().flat_map(|reply| reply.apps) {
        let Some(id) = app.appid.filter(|id| unread.contains(id)) else {
            continue;
        };
        let Some(data) = app.buffer.as_deref() else {
            continue;
        };
        let Ok(kv) = parse_app(data) else { continue };
        let Some(common) = kv.get("common") else {
            continue;
        };
        unread.remove(&id);
        if text(common.get("type")).eq_ignore_ascii_case("game") {
            games.push(parse_game(id, &kv));
        }
    }
    requested.len() - unread.len()
}

impl Session {
    pub(crate) async fn send_request(&self, emsg: EMsg, body: &[u8]) -> Result<(), Error> {
        let mut msg = ClientMsg::with_body(emsg, body);
        {
            let wire = self.wire.lock().unwrap_or_else(|e| e.into_inner());
            msg.header.steamid = wire.steam_id;
            msg.header.client_sessionid = wire.session_id;
        }
        timed(self.client.send_msg(&msg)).await
    }

    pub(crate) async fn receive(&self, expected: EMsg) -> Result<Vec<bytes::Bytes>, Error> {
        timed(async {
            loop {
                let incoming = self.client.recv_msg().await?;
                if incoming.emsg == EMsg::CLIENT_LOGGED_OFF {
                    return Err(steamroom::Error::Connection(
                        steamroom::error::ConnectionError::LogonFailed(
                            steamroom::enums::EResultError::InvalidPassword,
                        ),
                    ));
                }
                if incoming.emsg == expected {
                    return Ok(vec![incoming.body]);
                }
                if incoming.emsg == EMsg::MULTI {
                    let mut matches = Vec::new();
                    for packet in steamroom::client::multi::unpack_multi(&incoming.body)? {
                        if let Ok(PacketHeader::Protobuf { header, body }) =
                            PacketHeader::parse(&packet)
                            && header.emsg == expected
                        {
                            matches.push(body);
                        }
                    }
                    if !matches.is_empty() {
                        return Ok(matches);
                    }
                }
            }
        })
        .await
    }

    async fn product_info(
        &self,
        request: CMsgClientPicsProductInfoRequest,
    ) -> Result<Vec<CMsgClientPicsProductInfoResponse>, Error> {
        self.send_request(
            EMsg::CLIENT_PICS_PRODUCT_INFO_REQUEST,
            &request.encode_to_vec(),
        )
        .await?;
        let mut responses = Vec::new();
        loop {
            let mut pending = false;
            for body in self
                .receive(EMsg::CLIENT_PICS_PRODUCT_INFO_RESPONSE)
                .await?
            {
                let response = CMsgClientPicsProductInfoResponse::decode(&*body)
                    .map_err(|_| Error::Metadata)?;
                pending = response.response_pending.unwrap_or(false);
                responses.push(response);
            }
            if !pending {
                return Ok(responses);
            }
        }
    }

    pub async fn game(&self, app_id: u32) -> Result<Game, Error> {
        let kv = self.app_kv(app_id).await?;
        let mut game = parse_game(app_id, &kv);
        // Shared depots inherit their manifests from another app.
        for depot in &mut game.depots {
            if depot.source_app_id != app_id {
                let source = parse_game(
                    depot.source_app_id,
                    &self.app_kv(depot.source_app_id).await?,
                );
                if let Some(shared) = source
                    .depots
                    .into_iter()
                    .find(|d| d.depot_id == depot.depot_id)
                {
                    depot.manifests = shared.manifests;
                    depot.sizes = shared.sizes;
                    depot.encrypted_manifests = shared.encrypted_manifests;
                }
            }
        }
        Ok(game)
    }

    async fn app_kv(&self, app_id: u32) -> Result<KeyValue, Error> {
        let responses = self.app_products(&[app_id]).await?;
        let data = responses
            .into_iter()
            .flat_map(|r| r.apps)
            .find(|a| a.appid == Some(app_id))
            .and_then(|a| a.buffer)
            .ok_or(Error::Metadata)?;
        parse_app(&data)
    }

    async fn app_products(
        &self,
        app_ids: &[u32],
    ) -> Result<Vec<CMsgClientPicsProductInfoResponse>, Error> {
        let ids: Vec<_> = app_ids.iter().copied().map(AppId).collect();
        let tokens: BTreeMap<_, _> = timed(self.client.pics_get_access_tokens(&ids))
            .await?
            .into_iter()
            .map(|token| (token.app_id.0, token.token))
            .collect();
        self.product_info(CMsgClientPicsProductInfoRequest {
            apps: app_ids
                .iter()
                .map(
                    |&app_id| generated::c_msg_client_pics_product_info_request::AppInfo {
                        appid: Some(app_id),
                        access_token: Some(tokens.get(&app_id).copied().unwrap_or(0)),
                        ..Default::default()
                    },
                )
                .collect(),
            meta_data_only: Some(false),
            ..Default::default()
        })
        .await
    }

    /// Enumerate the account's licenses in bounded batches using the Steam session.
    pub async fn owned_games(&self) -> Result<Vec<Game>, Error> {
        if self
            .wire
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .licenses
            .is_none()
        {
            self.receive(EMsg::CLIENT_LICENSE_LIST).await?;
        }
        let licenses = self
            .wire
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .licenses
            .clone()
            .ok_or(Error::Metadata)?;
        let mut packages = BTreeMap::new();
        for (package, token) in licenses {
            let slot = packages.entry(package).or_insert(0);
            if *slot == 0 {
                *slot = token;
            }
        }
        let package_ids: Vec<_> = packages.keys().copied().collect();
        let mut app_ids = BTreeSet::new();
        let mut packages_read = 0;
        for batch in package_ids.chunks(LIBRARY_BATCH_SIZE) {
            let missing: Vec<_> = batch
                .iter()
                .copied()
                .filter(|id| packages[id] == 0)
                .map(PackageId)
                .collect();
            let tokens: BTreeMap<_, _> = if missing.is_empty() {
                BTreeMap::new()
            } else {
                timed(self.client.pics_get_package_access_tokens(&missing))
                    .await?
                    .into_iter()
                    .map(|(id, token)| (id.0, token))
                    .collect()
            };
            let responses = self
                .product_info(CMsgClientPicsProductInfoRequest {
                    packages: batch
                        .iter()
                        .map(
                            |id| generated::c_msg_client_pics_product_info_request::PackageInfo {
                                packageid: Some(*id),
                                access_token: Some(tokens.get(id).copied().unwrap_or(packages[id])),
                            },
                        )
                        .collect(),
                    meta_data_only: Some(false),
                    ..Default::default()
                })
                .await?;
            packages_read += collect_owned_app_ids(batch, responses, &mut app_ids);
        }
        let app_ids: Vec<_> = app_ids.into_iter().collect();
        let mut games = Vec::new();
        let mut apps_read = 0;
        for batch in app_ids.chunks(LIBRARY_BATCH_SIZE) {
            apps_read += collect_library_games(batch, self.app_products(batch).await?, &mut games);
        }
        if packages_read < package_ids.len() || apps_read < app_ids.len() {
            tracing::warn!(
                event = "shinki.emu.steam.catalog_incomplete",
                packages_requested = package_ids.len(),
                packages_read,
                apps_requested = app_ids.len(),
                apps_read,
            );
        }
        if (!package_ids.is_empty() && packages_read == 0)
            || (!app_ids.is_empty() && apps_read == 0)
        {
            return Err(Error::Metadata);
        }
        games.sort_by_cached_key(|game| game.name.to_lowercase());
        Ok(games)
    }

    pub async fn unlock_branch(
        &self,
        game: &mut Game,
        branch: &str,
        password: &str,
    ) -> Result<(), Error> {
        if password.is_empty() {
            return Ok(());
        }
        let request = generated::CMsgClientCheckAppBetaPassword {
            app_id: Some(game.app_id),
            betapassword: Some(password.into()),
            ..Default::default()
        };
        self.send_request(EMsg(5450), &request.encode_to_vec())
            .await?;
        let replies = self.receive(EMsg(5451)).await?;
        let response = generated::CMsgClientCheckAppBetaPasswordResponse::decode(&*replies[0])
            .map_err(|_| Error::Metadata)?;
        if response.eresult != Some(1) {
            return Err(Error::AccessDenied);
        }
        let hash = response
            .betapasswords
            .iter()
            .find(|p| p.betaname.as_deref() == Some(branch))
            .and_then(|p| p.betapassword.as_deref())
            .ok_or(Error::AccessDenied)?;
        let key =
            zeroize::Zeroizing::new(steamroom::util::hex::decode(hash).ok_or(Error::Metadata)?);
        for depot in &mut game.depots {
            if let Some(encrypted) = depot.encrypted_manifests.get(branch) {
                let data = steamroom::util::hex::decode(encrypted).ok_or(Error::Metadata)?;
                let decrypted = steamroom::crypto::symmetric_decrypt_ecb(&data, &key)
                    .map_err(|_| Error::AccessDenied)?;
                let gid = u64::from_le_bytes(
                    decrypted
                        .get(..8)
                        .ok_or(Error::Metadata)?
                        .try_into()
                        .map_err(|_| Error::Metadata)?,
                );
                depot.manifests.insert(branch.into(), gid);
            }
        }
        game.branch_hashes.insert(branch.into(), hash.into());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use steamroom::generated::c_msg_client_pics_product_info_response::{AppInfo, PackageInfo};

    const PREFIXED_APPINFO: &[u8] =
        b"\x01\x00\x00\x00\"appinfo\" { \"common\" { \"name\" \"fixture\" } }\0";

    #[test]
    fn package_stream_end_and_unavailable_records_preserve_owned_apps() {
        let package = b"\x01\0\0\0\0\x34\x32\0\0appids\0\x020\0\xE0\x01\0\0\x08\x08\x08";
        let response = CMsgClientPicsProductInfoResponse {
            packages: vec![
                PackageInfo {
                    packageid: Some(42),
                    buffer: Some(package.to_vec()),
                    ..Default::default()
                },
                PackageInfo {
                    packageid: Some(44),
                    buffer: Some(package.to_vec()),
                    ..Default::default()
                },
            ],
            unknown_packageids: vec![43],
            ..Default::default()
        };
        let mut app_ids = BTreeSet::new();
        assert_eq!(
            collect_owned_app_ids(&[42, 43, 44], vec![response], &mut app_ids),
            1
        );
        assert_eq!(app_ids, BTreeSet::from([480]));
    }

    #[test]
    fn unavailable_and_non_game_app_records_do_not_hide_owned_games() {
        let response = CMsgClientPicsProductInfoResponse {
            apps: vec![
                AppInfo {
                    appid: Some(480),
                    buffer: Some(
                        br#""appinfo" { "common" { "name" "Test game" "type" "Game" } }"#.to_vec(),
                    ),
                    ..Default::default()
                },
                AppInfo {
                    appid: Some(481),
                    missing_token: Some(true),
                    ..Default::default()
                },
                AppInfo {
                    appid: Some(482),
                    buffer: Some(
                        br#""appinfo" { "common" { "name" "Test DLC" "type" "DLC" } }"#.to_vec(),
                    ),
                    ..Default::default()
                },
            ],
            unknown_appids: vec![483],
            ..Default::default()
        };
        let mut games = Vec::new();
        assert_eq!(
            collect_library_games(&[480, 481, 482, 483], vec![response], &mut games),
            2
        );
        let [game] = games.as_slice() else {
            panic!("expected the available game")
        };
        assert_eq!((game.app_id, game.name.as_str()), (480, "Test game"));
    }

    #[test]
    fn parse_app_accepts_protocol_version_prefix() {
        let kv = parse_app(PREFIXED_APPINFO).expect("prefixed appinfo fixture");
        assert_eq!(
            text(kv.get("common").and_then(|v| v.get("name"))),
            "fixture"
        );
    }

    #[test]
    fn catalog_preserves_shared_language_depots_and_nonpublic_branches() {
        let kv = KeyValue::from_text(r#""appinfo" { "common" { "name" "VN" "oslist" "windows,linux" "supported_languages" { "japanese" { "supported" "true" } } } "depots" { "11" { "name" "Windows" "config" { "oslist" "windows" } "manifests" { "public" { "gid" "123" "size" "45" } } } "12" { "depotfromapp" "99" "config" { "language" "japanese" } } "branches" { "beta" { "pwdrequired" "1" } } } }"#).unwrap();
        let game = parse_game(10, &kv);
        assert_eq!(game.depots[0].manifests["public"], 123);
        assert_eq!(game.depots[0].sizes["public"], 45);
        assert_eq!(game.depots[1].source_app_id, 99);
        assert_eq!(game.depots[1].language, "japanese");
        assert!(
            game.branches
                .iter()
                .any(|b| b.name == "beta" && b.password_required)
        );
        assert_eq!(game.platforms, ["windows", "linux"]);
    }
}
