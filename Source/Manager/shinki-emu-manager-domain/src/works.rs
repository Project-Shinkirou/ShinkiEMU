//! Primary work matching, identity and display rules for every Manager host.
use shinki_emu_manager_ui_slint::{MatchViewModel, SelectedGameViewModel};
use shinki_emu_metadata::{
    CompatibilityDatabase, MetadataProviderId, MetadataRecord, MetadataSearchQuery, PresetDatabase,
    unique_exact_match,
};

pub fn primary(setting: &str) -> MetadataProviderId {
    match setting {
        "nextmoe" => MetadataProviderId::Nextmoe,
        "vndb" => MetadataProviderId::Vndb,
        _ => match shinki_emu_manager_ui_slint::i18n::current() {
            shinki_emu_manager_ui_slint::i18n::Locale::ZhCn => MetadataProviderId::Nextmoe,
            shinki_emu_manager_ui_slint::i18n::Locale::En
            | shinki_emu_manager_ui_slint::i18n::Locale::Ja => MetadataProviderId::Vndb,
        },
    }
}
pub fn query_for_title(title: &str) -> MetadataSearchQuery {
    MetadataSearchQuery {
        title: title.trim().into(),
        aliases: vec![],
        developer: None,
        release_date: None,
        limit: 10,
    }
}
pub fn valid_auto_link_candidate(provider: MetadataProviderId, record: &MetadataRecord) -> bool {
    if record.provider != provider || record.remote_id.len() > 256 {
        return false;
    }
    let valid_id = match provider {
        MetadataProviderId::Vndb => record.remote_id.strip_prefix('v').is_some_and(|digits| {
            !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit())
        }),
        MetadataProviderId::Nextmoe => {
            !record.remote_id.is_empty()
                && record.remote_id.len() <= 32
                && record.remote_id.bytes().all(|byte| byte.is_ascii_digit())
        }
        MetadataProviderId::Bangumi => false,
    };
    valid_id
        && std::iter::once(&record.title)
            .chain(&record.alternate_titles)
            .any(|title| !title.trim().is_empty())
}

pub fn match_records(
    query: &str,
    provider: MetadataProviderId,
    records: &mut Vec<MetadataRecord>,
) -> Result<Option<String>, String> {
    let returned = records.len();
    records.retain(|record| valid_auto_link_candidate(provider, record));
    if returned != 0 && records.is_empty() {
        return Err("SHINKI_EMU_METADATA_RESPONSE_IDENTITY_MISMATCH".into());
    }
    // Ten results at most. Collapse repeated works in place while
    // keeping titles that can disambiguate an exact match.
    let mut index = 1;
    while index < records.len() {
        if let Some(first) = records[..index]
            .iter()
            .position(|record| record.remote_id == records[index].remote_id)
        {
            let duplicate = records.remove(index);
            let original = &mut records[first];
            original.alternate_titles.push(duplicate.title);
            original.alternate_titles.extend(duplicate.alternate_titles);
        } else {
            index += 1;
        }
    }

    let matched = match records.as_slice() {
        [record] => Some(record.remote_id.clone()),
        _ => unique_exact_match(query, records).map(|index| records[index].remote_id.clone()),
    };

    Ok(matched)
}
pub fn sole_release(
    compatibility: &CompatibilityDatabase,
    presets: &PresetDatabase,
    vn_id: &str,
) -> Option<String> {
    let mut only: Option<&str> = None;
    for release_id in compatibility
        .entries
        .iter()
        .filter(|entry| entry.vn_id == vn_id)
        .map(|entry| entry.release_id.as_str())
        .chain(
            presets
                .entries
                .iter()
                .filter(|preset| preset.vn_id == vn_id)
                .map(|preset| preset.release_id.as_str()),
        )
    {
        match only {
            None => only = Some(release_id),
            Some(prev) if prev == release_id => {}
            Some(_) => return None,
        }
    }
    only.map(str::to_owned)
}
pub fn details(metadata: Option<&MetadataRecord>) -> SelectedGameViewModel {
    let joined = |values: &[String]| values.join(", ");
    SelectedGameViewModel {
        developer: metadata
            .map(|record| joined(&record.developers))
            .unwrap_or_default(),
        release_date: metadata
            .and_then(|record| record.release_date.clone())
            .unwrap_or_default(),
        platforms: metadata
            .map(|record| joined(&record.platforms))
            .unwrap_or_default(),
        description: metadata
            .and_then(|record| record.description.clone())
            .unwrap_or_default(),
        tags: metadata
            .map(|record| joined(&record.tags))
            .unwrap_or_default(),
        aliases: metadata
            .map(|record| joined(&record.alternate_titles))
            .unwrap_or_default(),
        ..Default::default()
    }
}
pub fn candidate(candidate_id: &str, record: &MetadataRecord, locale: &str) -> MatchViewModel {
    MatchViewModel {
        id: candidate_id.into(),
        provider: record.provider.as_str().into(),
        title: record
            .localized_title(locale)
            .unwrap_or(&record.title)
            .to_owned(),
        aliases: record.alternate_titles.join(" / "),
        release_date: record.release_date.clone().unwrap_or_default(),
        developer: record.developers.join(" / "),
    }
}

use MetadataProviderId::{Nextmoe, Vndb};
use serde_json::{Value, json};
use shinki_emu_metadata::{
    MetadataLicenseManifest, MetadataRelease, ReleaseUse, cover_url, is_vndb_vn_id, kana, nextmoe,
};
use url::Url;

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Work {
    pub record: Option<MetadataRecord>,
    pub secondary: Option<MetadataRecord>,
    pub bangumi: Option<u32>,
    pub vn: Option<String>,
    pub releases: Vec<MetadataRelease>,
    pub pinned: Option<String>,
    pub attempted: bool,
    pub matches: Vec<MetadataRecord>,
}

impl Work {
    pub fn read(game: &Value) -> Self {
        serde_json::from_value(game["metadata"].clone()).unwrap_or_default()
    }
    pub fn prioritize(&mut self, preferred: MetadataProviderId) {
        if self
            .secondary
            .as_ref()
            .is_some_and(|r| r.provider == preferred)
        {
            std::mem::swap(&mut self.record, &mut self.secondary)
        }
    }
    pub fn posters(&self, allow: bool) -> Vec<String> {
        poster_records(self.record.iter().chain(self.secondary.iter()), allow)
            .into_iter()
            .filter_map(|m| cover_url(m, allow).ok().map(|url| url.to_string()))
            .collect()
    }
    pub async fn resolve<F, Fut>(mut self, request: &Value, mut send: F) -> Result<Value, String>
    where
        F: FnMut(Value) -> Fut,
        Fut: std::future::Future<Output = Result<Vec<u8>, String>>,
    {
        let source = if request["provider"] == "nextmoe" {
            Nextmoe
        } else {
            Vndb
        };
        let id = request["value"]
            .as_str()
            .ok_or("SHINKI_EMU_METADATA_REMOTE_ID_INVALID")?;
        let url = nextmoe::resolution_url(
            &Url::parse(nextmoe::DEFAULT_NEXTMOE_BASE_URL).map_err(|e| e.to_string())?,
            source,
            id,
        )
        .map_err(|e| e.to_string())?;
        let response=send(json!({"url":url.as_str(),"body":null,"delay":nextmoe::NextmoeProviderConfig::default().minimum_request_delay.as_millis()})).await;
        let related = response.and_then(|bytes| {
            let data = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            nextmoe::parse_resolution(data, source, id).map_err(|e| e.to_string())
        });
        let (vn, related) = resolve_identity(source, id, related)?;
        let bytes = send(Request::Fetch(Vndb, &vn).request()?).await?;
        let mut rows = kana::parse_works(&bytes).map_err(|e| e.to_string())?;
        if rows.len() != 1 {
            return Err("SHINKI_EMU_METADATA_NOT_FOUND".into());
        }
        let record = rows.remove(0);
        check_identity(&record, &vn)?;
        let mut previous = self
            .record
            .iter()
            .chain(self.secondary.iter())
            .map(|r| (r.provider.as_str(), r.remote_id.clone()))
            .collect::<Vec<_>>();
        if let Some(id) = self.bangumi {
            previous.push(("bangumi", id.to_string()))
        }
        let mut incoming = vec![("vndb", vn.clone())];
        if let Some(m) = &related {
            incoming.push(("nextmoe", m.record.remote_id.clone()));
            if let Some(id) = m.bangumi_subject_id {
                incoming.push(("bangumi", id.to_string()))
            }
        }
        let existing = previous
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect::<Vec<_>>();
        let incoming = incoming
            .iter()
            .map(|(k, v)| (*k, v.as_str()))
            .collect::<Vec<_>>();
        let (_, reset) = association(&existing, &incoming, &vn)?;
        if reset {
            self.pinned = None;
            self.releases.clear()
        }
        self.vn = Some(vn);
        self.record = Some(record);
        self.bangumi = related.as_ref().and_then(|m| m.bangumi_subject_id);
        self.secondary = related.map(|m| m.record);
        self.prioritize(source);
        self.attempted = true;
        self.matches.clear();
        Ok(json!({"metadata":self}))
    }
    pub fn plan(&self, action: &str, value: &str, preferred: &str) -> Result<Value, String> {
        let provider = primary(preferred);
        let op = match action {
            "unlink" => return Ok(json!({"metadata":Self{attempted:true,..Default::default()}})),
            "pin" => {
                if !value.is_empty() && !self.releases.iter().any(|r| r.release_id == value) {
                    return Err("SHINKI_EMU_METADATA_NOT_FOUND".into());
                }
                let mut work = self.clone();
                work.pinned = (!value.is_empty()).then(|| value.into());
                return Ok(json!({"metadata":work}));
            }
            "auto" if self.attempted || self.record.is_some() => return Ok(Value::Null),
            "auto" => Request::Search(provider, value, true),
            "search" if is_vndb_vn_id(value.trim()) => Request::Fetch(Vndb, value.trim()),
            "search" => Request::Search(Vndb, value, false),
            "accept" => {
                let row = self
                    .matches
                    .iter()
                    .find(|r| candidate_id(r) == value)
                    .ok_or("SHINKI_EMU_METADATA_MATCH_NOT_PENDING")?;
                Request::Fetch(row.provider, &row.remote_id)
            }
            "refresh" => {
                let r = self
                    .record
                    .as_ref()
                    .ok_or("SHINKI_EMU_METADATA_NOT_LINKED")?;
                Request::Fetch(r.provider, &r.remote_id)
            }
            "releases" => {
                Request::Releases(self.vn.as_deref().ok_or("SHINKI_EMU_METADATA_NOT_LINKED")?)
            }
            _ => return Err("SHINKI_EMU_METADATA_INVALID_REQUEST".into()),
        };
        op.request()
    }
    pub fn response(mut self, request: &Value, bytes: &[u8]) -> Result<Value, String> {
        let get = |k: &str| request[k].as_str().unwrap_or_default();
        let provider = if get("provider") == "nextmoe" {
            Nextmoe
        } else {
            Vndb
        };
        let key = get("value");
        match get("op") {
            "search" => {
                let mut results = if provider == Nextmoe {
                    nextmoe::parse_search(bytes)
                } else {
                    kana::parse_works(bytes)
                }
                .map_err(|e| e.to_string())?;
                let matched = match_records(key, provider, &mut results)?;
                if request["automatic"] == true {
                    self.attempted = true;
                    if let Some(id) = matched {
                        return Request::Fetch(provider, &id).request();
                    }
                }
                self.matches = results;
            }
            "releases" => {
                if self.vn.as_deref() != Some(key) {
                    return Err("SHINKI_EMU_METADATA_MATCH_GAME_MISMATCH".into());
                }
                self.releases = kana::parse_releases(bytes).map_err(|e| e.to_string())?;
            }
            _ => return Err("SHINKI_EMU_METADATA_INVALID_REQUEST".into()),
        }
        Ok(json!({"metadata":self}))
    }
}

pub fn candidate_id(record: &MetadataRecord) -> String {
    format!("{}:{}", record.provider.as_str(), record.remote_id)
}
enum Request<'a> {
    Search(MetadataProviderId, &'a str, bool),
    Fetch(MetadataProviderId, &'a str),
    Releases(&'a str),
}
impl Request<'_> {
    fn request(&self) -> Result<Value, String> {
        let (provider, op, value, automatic) = match *self {
            Self::Search(p, title, auto) => (p, "search", title.trim(), auto),
            Self::Fetch(p, id) => (p, "fetch", id, false),
            Self::Releases(id) => (Vndb, "releases", id, false),
        };
        let query = query_for_title(value);
        if op == "search" {
            query.validate().map_err(|e| e.to_string())?
        }
        let (url, body, delay) = match provider {
            Nextmoe => {
                let base =
                    Url::parse(nextmoe::DEFAULT_NEXTMOE_BASE_URL).map_err(|e| e.to_string())?;
                let url = if op == "search" {
                    nextmoe::search_url(&base, &query)
                        .map_err(|e| e.to_string())?
                        .to_string()
                } else {
                    nextmoe::resolution_url(&base, provider, value)
                        .map_err(|e| e.to_string())?
                        .to_string()
                };
                (
                    url,
                    Value::Null,
                    nextmoe::NextmoeProviderConfig::default()
                        .minimum_request_delay
                        .as_millis(),
                )
            }
            Vndb => {
                MetadataLicenseManifest {
                    release_use: ReleaseUse::NonCommercial,
                    vndb_commercial_license_id: None,
                }
                .permit_vndb()
                .map_err(|e| e.to_string())?;
                if op != "search" && !is_vndb_vn_id(value) {
                    return Err("SHINKI_EMU_METADATA_REMOTE_ID".into());
                }
                let (endpoint, body) = match op {
                    "search" => (
                        "vn",
                        kana::work_query(json!(["search", "=", value]), Some(query.limit)),
                    ),
                    "fetch" => ("vn", kana::work_query(json!(["id", "=", value]), None)),
                    _ => (
                        "release",
                        json!({"filters":kana::release_filter(value),"fields":"id,title,alttitle,released,platforms","sort":"released","reverse":true,"results":100}),
                    ),
                };
                (format!("https://api.vndb.org/kana/{endpoint}"), body, 1000)
            }
            _ => return Err("SHINKI_EMU_METADATA_INVALID_REQUEST".into()),
        };
        Ok(
            json!({"url":url,"body":body,"delay":delay,"op":op,"provider":provider,"value":value,"automatic":automatic}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambiguous_search_requires_selection_and_explicit_unlink_survives_reopen() {
        let mut doc = Work::default();
        let query = doc.plan("auto", "Test", "vndb").unwrap();
        let result = doc
            .response(
                &query,
                br#"{"results":[{"id":"v1","title":"Test 1"},{"id":"v2","title":"Test 2"}]}"#,
            )
            .unwrap();
        doc = Work::read(&result);
        assert_eq!(doc.matches.len(), 2);
        let fetch = doc.plan("accept", "vndb:v1", "auto").unwrap();
        assert!(
            pollster::block_on(doc.clone().resolve(&fetch, |_| std::future::ready(Ok(
                br#"{"results":[{"id":"v2","title":"Test 2"}]}"#.to_vec()
            ))))
            .is_err()
        );
        let next=pollster::block_on(doc.resolve(&fetch,|_|std::future::ready(Ok(br#"{"results":[{"id":"v1","title":"Test","image":{"url":"https://t.vndb.org/cv/01/a.jpg","sexual":2,"violence":0}}]}"#.to_vec())))).unwrap();
        let linked = Work::read(&next);
        assert!(linked.posters(false).is_empty());
        assert!(!linked.posters(true).is_empty());
        let unlinked = Work::read(&linked.plan("unlink", "", "auto").unwrap());
        assert!(unlinked.plan("auto", "Test", "vndb").unwrap().is_null());
    }
    #[test]
    fn nextmoe_links_unique_ref_and_rejects_untrusted_image_host() {
        let result=pollster::block_on(Work::default().resolve(&json!({"provider":"nextmoe","op":"fetch","value":"42"}),|req|{
            let data=if req["body"].is_null(){json!({"id":"42","display_name":"Example","refs":[{"source":"vndb","external_id":"v8"}],"cover":{"url":"https://example.org/x.png"}})}else{json!({"results":[{"id":"v8","title":"Example"}]})};
            std::future::ready(Ok(data.to_string().into_bytes()))
        })).unwrap();
        let work = Work::read(&result);
        assert_eq!(work.vn.as_deref(), Some("v8"));
        assert!(work.posters(true).is_empty());
    }
}

use super::human_relative;
use shinki_emu_manager_ui_slint::{CompatViewModel, tr};
use shinki_emu_metadata::CompatibilityEntry;
/// The release a game is matched by: the pinned rID, otherwise the only rID
/// recorded for its vID. `None` when undecided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompatibilityMatch<'a> {
    NotLinked,
    ReleaseUndecided,
    NoEmulator { release_id: String },
    Found(&'a CompatibilityEntry),
    NoRecord { release_id: String },
}

pub fn compat_view(
    matched: CompatibilityMatch,
    emulator_label: String,
    report_url: String,
    now_ms: i64,
) -> CompatViewModel {
    let mut view = CompatViewModel {
        emulator_label,
        report_url,
        ..CompatViewModel::default()
    };
    match matched {
        CompatibilityMatch::NotLinked => view.hint = tr!("先关联 VNDB 作品").into(),
        CompatibilityMatch::ReleaseUndecided => view.hint = tr!("选择发行版本以查看兼容性").into(),
        CompatibilityMatch::NoEmulator { release_id }
        | CompatibilityMatch::NoRecord { release_id } => view.release_id = release_id,
        CompatibilityMatch::Found(entry) => {
            view.status = entry.status.as_str().into();
            view.notes = entry.notes.clone().unwrap_or_default();
            view.updated = human_relative(entry.updated_at_unix_ms, now_ms);
            view.release_id.clone_from(&entry.release_id);
        }
    }
    view
}

pub fn resolve_identity(
    source: MetadataProviderId,
    id: &str,
    related: Result<Option<nextmoe::NextmoeWorkMatch>, String>,
) -> Result<(String, Option<nextmoe::NextmoeWorkMatch>), String> {
    let related = match related {
        Ok(value) => value,
        Err(_) if source == Vndb => None,
        Err(error) => return Err(error),
    };
    let vn = match &related {
        Some(m) => m.vndb_id.clone(),
        None if source == Vndb && is_vndb_vn_id(id) => id.into(),
        None => return Err("SHINKI_EMU_METADATA_VNDB_MAPPING_REQUIRED".into()),
    };
    if !is_vndb_vn_id(&vn) || source == Vndb && id != vn {
        return Err("SHINKI_EMU_METADATA_RESPONSE_IDENTITY_MISMATCH".into());
    }
    Ok((vn, related))
}
pub fn check_identity(record: &MetadataRecord, vn: &str) -> Result<(), String> {
    if record.provider != Vndb || record.remote_id != vn {
        return Err("SHINKI_EMU_METADATA_RESPONSE_IDENTITY_MISMATCH".into());
    }
    Ok(())
}
pub fn poster_records<'a>(
    records: impl Iterator<Item = &'a MetadataRecord>,
    allow: bool,
) -> Vec<&'a MetadataRecord> {
    let mut records: Vec<_> = records
        .filter(|m| m.cover.is_some() && (!m.sensitive || allow))
        .collect();
    records.sort_by_key(|r| r.provider != Nextmoe);
    records
}

/// Return (different work, clear pinned release). Refuse ambiguous relinks.
pub fn association(
    previous: &[(&str, &str)],
    incoming: &[(&str, &str)],
    vn: &str,
) -> Result<(bool, bool), String> {
    let old = previous
        .iter()
        .find(|(k, _)| *k == "vndb")
        .map(|(_, id)| *id);
    let different = old.is_some_and(|id| id != vn);
    if !different
        && previous.iter().any(|(k, id)| {
            match incoming.iter().find(|(provider, _)| k == provider) {
                Some((_, new)) => new != id,
                None => old.is_none(),
            }
        })
    {
        return Err("SHINKI_EMU_METADATA_ASSOCIATION_CONFLICT".into());
    }
    Ok((different, different || previous.is_empty()))
}

pub fn bangumi_update(
    subject_id: u32,
    status: &str,
    rating: i32,
    note: &str,
) -> Result<shinki_emu_metadata::BangumiPlayUpdate, String> {
    use shinki_emu_metadata::{BangumiPlayStatus, BangumiPlayUpdate};
    let status_value = match status {
        "wish" => BangumiPlayStatus::Wish,
        "doing" => BangumiPlayStatus::Doing,
        "collect" => BangumiPlayStatus::Collect,
        "on_hold" => BangumiPlayStatus::OnHold,
        "dropped" => BangumiPlayStatus::Dropped,
        _ => return Err("SHINKI_EMU_BANGUMI_PLAY_STATUS_INVALID".into()),
    };
    let rating = if rating == 0 {
        None
    } else {
        Some(u8::try_from(rating).map_err(|_| "SHINKI_EMU_BANGUMI_RATING_INVALID")?)
    };
    let update = BangumiPlayUpdate {
        subject_id,
        status: status_value,
        rating,
        note: (!note.trim().is_empty()).then(|| note.trim().into()),
        private: true,
    };
    update.validate().map_err(|error| error.to_string())?;
    Ok(update)
}

pub fn bangumi_token(token: &str) -> Result<&str, String> {
    let token = token.trim();
    if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("SHINKI_EMU_BANGUMI_TOKEN_REQUIRED".into());
    }
    Ok(token)
}
#[cfg(test)]
mod collection_tests {
    use super::*;
    #[test]
    fn private_progress_is_the_same_for_both_transports() {
        for (status, code) in [
            ("wish", 1),
            ("collect", 2),
            ("doing", 3),
            ("on_hold", 4),
            ("dropped", 5),
        ] {
            let value = bangumi_update(17, status, 0, " ")
                .unwrap()
                .collection_body()
                .unwrap();
            assert_eq!(value, serde_json::json!({"type":code,"private":true}));
        }
        assert!(bangumi_update(17, "collect", 11, "").is_err());
        assert!(bangumi_update(0, "collect", 5, "").is_err());
        assert!(bangumi_token("bad\nheader").is_err());
    }
}
