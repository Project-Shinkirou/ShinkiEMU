use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};

#[cfg(not(target_arch = "wasm32"))]
use crate::{CoverAsset, CoverFetcher, CoverPolicy, MetadataProvider};
use serde::Deserialize;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(not(target_arch = "wasm32"))]
use tokio::sync::Mutex;
use url::Url;

use crate::{
    LocalizedTitle, MetadataError, MetadataProviderId, MetadataRecord, MetadataRelease,
    MetadataSearchQuery, RemoteCover, is_vndb_vn_id,
};

pub const DEFAULT_NEXTMOE_BASE_URL: &str = "https://api.nextmoe.dev";
#[cfg(not(target_arch = "wasm32"))]
const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const USER_AGENT: &str = concat!("ShinkiEMU/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct NextmoeProviderConfig {
    pub base_url: String,
    pub timeout: Duration,
    pub minimum_request_delay: Duration,
}

impl Default for NextmoeProviderConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_NEXTMOE_BASE_URL.to_owned(),
            timeout: Duration::from_secs(20),
            minimum_request_delay: Duration::from_millis(350),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct NextmoeProvider {
    client: reqwest::Client,
    base_url: Url,
    covers: CoverFetcher,
    minimum_request_delay: Duration,
    last_request: Mutex<Option<Instant>>,
}

pub struct NextmoeWorkMatch {
    pub vndb_id: String,
    pub record: MetadataRecord,
    pub bangumi_subject_id: Option<u32>,
}

#[cfg(not(target_arch = "wasm32"))]
impl NextmoeProvider {
    pub fn new(config: NextmoeProviderConfig) -> Result<Self, MetadataError> {
        let base_url = Url::parse(config.base_url.trim_end_matches('/'))
            .map_err(|_| MetadataError::InvalidRequest("nextmoe-base-url"))?;
        if base_url.scheme() != "https" && base_url.scheme() != "http" {
            return Err(MetadataError::InvalidRequest("nextmoe-base-url"));
        }
        let client = shinki_emu_http::client_builder()
            .timeout(config.timeout)
            .user_agent(USER_AGENT)
            .build()
            .map_err(|error| MetadataError::Network(error.to_string()))?;
        let covers = CoverFetcher::new(CoverPolicy::default())?;
        Ok(Self {
            client,
            base_url,
            covers,
            minimum_request_delay: config.minimum_request_delay,
            last_request: Mutex::new(None),
        })
    }

    async fn pace(&self) {
        if self.minimum_request_delay.is_zero() {
            return;
        }
        let mut last = self.last_request.lock().await;
        if let Some(previous) = *last {
            let elapsed = previous.elapsed();
            if let Some(remaining) = self.minimum_request_delay.checked_sub(elapsed) {
                tokio::time::sleep(remaining).await;
            }
        }
        *last = Some(Instant::now());
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(&self, url: Url) -> Result<T, MetadataError> {
        self.pace().await;
        let mut response = self
            .client
            .get(url)
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|error| MetadataError::Network(error.to_string()))?;
        let status = response.status();
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(MetadataError::RateLimited);
        }
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(MetadataError::Unauthorized);
        }
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(MetadataError::NotFound("nextmoe".into()));
        }
        if status == reqwest::StatusCode::BAD_REQUEST {
            return Err(MetadataError::RequestRejected("nextmoe"));
        }
        if !status.is_success() {
            return Err(MetadataError::Upstream(format!(
                "nextmoe:http-{}",
                status.as_u16()
            )));
        }
        if response
            .content_length()
            .is_some_and(|length| length > MAX_RESPONSE_BYTES as u64)
        {
            return Err(MetadataError::ResponseBounds("nextmoe-content-length"));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|error| MetadataError::Network(error.to_string()))?
        {
            if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE_BYTES {
                return Err(MetadataError::ResponseBounds("nextmoe-bytes"));
            }
            bytes.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&bytes).map_err(|_| MetadataError::SchemaMismatch("nextmoe-v2"))
    }

    /// Resolve a catalog ID or exact upstream reference to a single VNDB work.
    pub async fn resolve_work(
        &self,
        source: MetadataProviderId,
        id: &str,
    ) -> Result<Option<NextmoeWorkMatch>, MetadataError> {
        let url=resolution_url(&self.base_url,source,id)?;
        let data:serde_json::Value=self.get_json(url).await?;
        parse_resolution(data,source,id)
    }
}

pub fn resolution_url(base:&Url,source:MetadataProviderId,id:&str)->Result<Url,MetadataError>{
        let valid = match source {
            MetadataProviderId::Vndb => is_vndb_vn_id(id),
            MetadataProviderId::Nextmoe => is_nextmoe_id(id),
            MetadataProviderId::Bangumi => bangumi_subject(id).is_some(),
        };
        if !valid {
            return Err(MetadataError::InvalidRemoteId(id.into()));
        }
        let catalog_id = source == MetadataProviderId::Nextmoe;
        let path = if catalog_id {
            format!("/v2/catalog/works/{id}")
        } else {
            "/v2/catalog/works".into()
        };
        let mut url = base
            .join(&path)
            .map_err(|_| MetadataError::InvalidRequest("nextmoe-work-url"))?;
        url.query_pairs_mut()
            .append_pair("view", "full")
            .append_pair("include", "refs")
            .append_pair("nsfw", "true");

        if !catalog_id{url.query_pairs_mut().append_pair("refs",&format!("{}:{id}",source.as_str()));}
        Ok(url)
}
pub fn parse_resolution(data:serde_json::Value,source:MetadataProviderId,id:&str)->Result<Option<NextmoeWorkMatch>,MetadataError>{
        let work = if source==MetadataProviderId::Nextmoe{
            let work: NextmoeWork = serde_json::from_value(data).map_err(|_|MetadataError::SchemaMismatch("nextmoe-v2"))?;
            if work.id != id {
                return Err(MetadataError::SchemaMismatch("nextmoe-work-id"));
            }
            work
        } else {

            let list: NextmoeListResponse<NextmoeWork> = serde_json::from_value(data).map_err(|_|MetadataError::SchemaMismatch("nextmoe-v2"))?;
            let mut exact = list.items.into_iter().filter(|work| {
                work.refs
                    .iter()
                    .any(|item| item.source == source.as_str() && item.external_id == id)
            });
            let Some(work) = exact.next() else {
                return Ok(None);
            };
            if exact.next().is_some() {
                return Err(MetadataError::SchemaMismatch("nextmoe-ambiguous-work"));
            }
            work
        };
        resolve_work_refs(work, source, id)
}

fn bangumi_subject(id: &str) -> Option<u32> {
    if !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    id.parse::<u32>().ok().filter(|id| *id > 0)
}

fn resolve_work_refs(
    work: NextmoeWork,
    source: MetadataProviderId,
    id: &str,
) -> Result<Option<NextmoeWorkMatch>, MetadataError> {
    let vndb_id = {
        let works: BTreeSet<_> = work
            .refs
            .iter()
            .filter(|item| item.source == "vndb" && is_vndb_vn_id(&item.external_id))
            .map(|item| item.external_id.as_str())
            .collect();
        let mut works = works.into_iter();
        let Some(vndb_id) = works.next() else {
            return Ok(None);
        };
        if works.next().is_some() {
            return Err(MetadataError::SchemaMismatch("nextmoe-ambiguous-vndb"));
        }
        vndb_id.to_owned()
    };
    let bangumi: BTreeSet<_> = work
        .refs
        .iter()
        .filter(|item| item.source == "bangumi")
        .filter_map(|item| bangumi_subject(&item.external_id))
        .collect();
    let bangumi_subject_id = if source == MetadataProviderId::Bangumi {
        bangumi_subject(id).filter(|id| bangumi.contains(id))
    } else {
        (bangumi.len() == 1)
            .then(|| bangumi.first().copied())
            .flatten()
    };
    let record = work_to_record(work).ok_or(MetadataError::SchemaMismatch("nextmoe-v2"))?;
    Ok(Some(NextmoeWorkMatch {
        vndb_id,
        record,
        bangumi_subject_id,
    }))
}

#[cfg(not(target_arch = "wasm32"))]
impl MetadataProvider for NextmoeProvider {
    fn provider_id(&self) -> MetadataProviderId {
        MetadataProviderId::Nextmoe
    }

    async fn search(
        &self,
        query: &MetadataSearchQuery,
    ) -> Result<Vec<MetadataRecord>, MetadataError> {
        let url = search_url(&self.base_url, query)?;
        let list: NextmoeListResponse<NextmoeWork> = self.get_json(url).await?;
        Ok(list.items.into_iter().filter_map(work_to_record).collect())
    }

    async fn fetch_by_id(&self, remote_id: &str) -> Result<MetadataRecord, MetadataError> {
        if !is_nextmoe_id(remote_id) {
            return Err(MetadataError::InvalidRemoteId(remote_id.to_owned()));
        }
        let mut url = self
            .base_url
            .join(&format!("/v2/catalog/works/{remote_id}"))
            .map_err(|_| MetadataError::InvalidRequest("nextmoe-work-url"))?;
        url.query_pairs_mut().append_pair("view", "full");
        let work: NextmoeWork = self.get_json(url).await?;
        work_to_record(work).ok_or(MetadataError::SchemaMismatch("nextmoe-v2"))
    }

    async fn fetch_cover(
        &self,
        record: &MetadataRecord,
        allow_sensitive: bool,
    ) -> Result<CoverAsset, MetadataError> {
        self.covers.fetch(record, allow_sensitive).await
    }

    async fn fetch_releases(&self, remote_id: &str) -> Result<Vec<MetadataRelease>, MetadataError> {
        if !is_nextmoe_id(remote_id) {
            return Err(MetadataError::InvalidRemoteId(remote_id.to_owned()));
        }
        let mut url = self
            .base_url
            .join(&format!("/v2/catalog/works/{remote_id}/releases"))
            .map_err(|_| MetadataError::InvalidRequest("nextmoe-releases-url"))?;
        url.query_pairs_mut().append_pair("limit", "50");
        let list: NextmoeListResponse<NextmoeRelease> = self.get_json(url).await?;
        Ok(release_rows(list))
    }
}

pub fn search_url(base: &Url, query: &MetadataSearchQuery) -> Result<Url, MetadataError> {
    query.validate()?;
    let mut url = base
        .join("/v2/catalog/works")
        .map_err(|_| MetadataError::InvalidRequest("nextmoe-search-url"))?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("q", query.title.trim());
        pairs.append_pair("limit", &query.limit.to_string());
        pairs.append_pair("view", "full");
    }
    Ok(url)
}
fn release_rows(list: NextmoeListResponse<NextmoeRelease>) -> Vec<MetadataRelease> {
    let mut seen = BTreeSet::new();
    let mut releases = Vec::new();
    for item in list.items {
        let release_id = item
            .refs
            .iter()
            .find(|r| r.source == "vndb" && is_vndb_release_id(&r.external_id))
            .map(|r| r.external_id.clone())
            .unwrap_or_else(|| format!("nextmoe:{}", item.id));
        if !seen.insert(release_id.clone()) {
            continue;
        }
        let mut platforms = item.platforms;
        if platforms.is_empty()
            && let Some(platform) = item.platform
            && !platform.trim().is_empty()
        {
            platforms.push(platform);
        }
        releases.push(MetadataRelease {
            release_id,
            title: item.title.filter(|value| !value.trim().is_empty()),
            released: item.date.filter(|value| !value.trim().is_empty()),
            platforms,
            ..MetadataRelease::default()
        });
    }
    releases
}
pub fn parse_search(bytes: &[u8]) -> Result<Vec<MetadataRecord>, MetadataError> {
    let list: NextmoeListResponse<NextmoeWork> =
        serde_json::from_slice(bytes).map_err(|_| MetadataError::SchemaMismatch("nextmoe-v2"))?;
    Ok(list.items.into_iter().filter_map(work_to_record).collect())
}
pub fn parse_work(
    bytes: &[u8],
    id: &str,
) -> Result<(MetadataRecord, Option<String>), MetadataError> {
    let work: NextmoeWork =
        serde_json::from_slice(bytes).map_err(|_| MetadataError::SchemaMismatch("nextmoe-v2"))?;
    if work.id != id {
        return Err(MetadataError::SchemaMismatch("nextmoe-work-id"));
    }
    let vndb = work
        .refs
        .iter()
        .filter(|r| r.source == "vndb" && is_vndb_vn_id(&r.external_id))
        .map(|r| r.external_id.clone())
        .collect::<BTreeSet<_>>();
    let vn = if vndb.len() == 1 {
        vndb.into_iter().next()
    } else {
        None
    };
    Ok((
        work_to_record(work).ok_or(MetadataError::SchemaMismatch("nextmoe-v2"))?,
        vn,
    ))
}
pub fn parse_releases(bytes: &[u8]) -> Result<Vec<MetadataRelease>, MetadataError> {
    Ok(release_rows(serde_json::from_slice(bytes).map_err(
        |_| MetadataError::SchemaMismatch("nextmoe-v2"),
    )?))
}
pub fn is_nextmoe_id(value: &str) -> bool {
    !value.is_empty() && value.len() <= 32 && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_vndb_release_id(value: &str) -> bool {
    value
        .strip_prefix('r')
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

fn work_to_record(work: NextmoeWork) -> Option<MetadataRecord> {
    if !is_nextmoe_id(&work.id) {
        return None;
    }

    let mut localized_titles = Vec::new();
    let mut alt_seen = BTreeSet::new();
    let mut alternate_titles = Vec::new();

    for (lang, entry) in &work.localized {
        let value = entry.value.trim();
        if !value.is_empty() {
            localized_titles.push(LocalizedTitle {
                language: lang.clone(),
                title: value.to_owned(),
                official: !entry.is_machine,
                main: work.olang.as_deref() == Some(lang.as_str()),
            });
            if alt_seen.insert(value.to_owned()) {
                alternate_titles.push(value.to_owned());
            }
        }
    }

    for item in &work.titles {
        let title = item.title.trim();
        if title.is_empty() {
            continue;
        }
        if !item.lang.trim().is_empty()
            && !localized_titles
                .iter()
                .any(|existing| existing.language == item.lang && existing.title == title)
        {
            localized_titles.push(LocalizedTitle {
                language: item.lang.clone(),
                title: title.to_owned(),
                official: item.title_kind.as_deref() == Some("official") && !item.is_machine,
                main: work.olang.as_deref() == Some(item.lang.as_str()),
            });
        }
        if alt_seen.insert(title.to_owned()) {
            alternate_titles.push(title.to_owned());
        }
    }

    let title = work
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| localized_titles.first().map(|entry| entry.title.as_str()))?
        .to_owned();

    alternate_titles.retain(|value| value != &title);

    let description = pick_intro(&work.intros);

    let mut dev_seen = BTreeSet::new();
    let mut developers = Vec::new();
    for company in &work.companies {
        let name = company.display_name.trim();
        if !name.is_empty() && dev_seen.insert(name.to_owned()) {
            developers.push(name.to_owned());
        }
    }

    let mut tag_seen = BTreeSet::new();
    let mut tags = Vec::new();
    for tag in &work.tags {
        if tag.spoiler.as_deref().unwrap_or("none") != "none" {
            continue;
        }
        let name = tag.display_name.trim();
        if !name.is_empty() && tag_seen.insert(name.to_owned()) {
            tags.push(name.to_owned());
            if tags.len() >= 16 {
                break;
            }
        }
    }

    let mut plat_seen = BTreeSet::new();
    let mut platforms = Vec::new();
    for release in &work.releases {
        for platform in &release.platforms {
            let p = platform.trim();
            if !p.is_empty() && plat_seen.insert(p.to_owned()) {
                platforms.push(p.to_owned());
            }
        }
        if let Some(platform) = release.platform.as_deref().map(str::trim)
            && !platform.is_empty()
            && plat_seen.insert(platform.to_owned())
        {
            platforms.push(platform.to_owned());
        }
    }

    let engine = work
        .engines
        .first()
        .map(|e| e.display_name.trim().to_owned())
        .filter(|value| !value.is_empty());

    let chosen_cover = work.cover.as_ref().or(work.cover_sfw.as_ref());
    let sexual_score = chosen_cover
        .and_then(|c| c.sexual.as_deref())
        .and_then(parse_sensitivity_score);
    let violence_score = chosen_cover
        .and_then(|c| c.violence.as_deref())
        .and_then(parse_sensitivity_score);

    let sensitive = work.content_limit.as_deref() == Some("nsfw")
        || work.content_rating.as_deref() == Some("r18")
        || sexual_score.is_some_and(|score| score >= 1.5)
        || violence_score.is_some_and(|score| score >= 1.5);

    let cover = chosen_cover
        .filter(|c| !c.url.trim().is_empty())
        .map(|c| RemoteCover {
            url: c.url.clone(),
            width: c.width,
            height: c.height,
            sexual: sexual_score,
            violence: violence_score,
        });

    Some(MetadataRecord {
        provider: MetadataProviderId::Nextmoe,
        remote_id: work.id,
        title,
        localized_titles,
        description,
        alternate_titles,
        tags,
        developers,
        release_date: work.release_date.filter(|value| !value.trim().is_empty()),
        platforms,
        engine,
        cover,
        sensitive,
    })
}

fn pick_intro(intros: &[NextmoeIntro]) -> Option<String> {
    let preferred_langs = ["zh-Hans", "zh-CN", "zh", "zh-Hant", "ja", "en"];
    for lang in preferred_langs {
        if let Some(found) = intros
            .iter()
            .find(|intro| intro.lang.eq_ignore_ascii_case(lang) && !intro.value.trim().is_empty())
        {
            return Some(found.value.trim().to_owned());
        }
    }
    intros
        .iter()
        .find(|intro| !intro.value.trim().is_empty())
        .map(|intro| intro.value.trim().to_owned())
}

fn parse_sensitivity_score(label: &str) -> Option<f32> {
    match label.to_ascii_lowercase().as_str() {
        "safe" | "none" => Some(0.0),
        "suggestive" | "tame" | "mild" => Some(1.0),
        "explicit" | "brutal" | "nsfw" => Some(2.0),
        _ => None,
    }
}

#[derive(Debug, Deserialize)]
struct NextmoeListResponse<T> {
    #[serde(default = "Vec::new")]
    items: Vec<T>,
}

#[derive(Debug, Deserialize)]
struct NextmoeWork {
    id: String,
    #[serde(default)]
    refs: Vec<NextmoeRef>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    olang: Option<String>,
    #[serde(default)]
    content_rating: Option<String>,
    #[serde(default)]
    content_limit: Option<String>,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    localized: BTreeMap<String, NextmoeLocalizedValue>,
    #[serde(default)]
    titles: Vec<NextmoeTitle>,
    #[serde(default)]
    cover: Option<NextmoeCover>,
    #[serde(default)]
    cover_sfw: Option<NextmoeCover>,
    #[serde(default)]
    companies: Vec<NextmoeCompany>,
    #[serde(default)]
    tags: Vec<NextmoeTag>,
    #[serde(default)]
    intros: Vec<NextmoeIntro>,
    #[serde(default)]
    engines: Vec<NextmoeEngine>,
    #[serde(default)]
    releases: Vec<NextmoeRelease>,
}

#[derive(Debug, Deserialize)]
struct NextmoeLocalizedValue {
    value: String,
    #[serde(default)]
    is_machine: bool,
}

#[derive(Debug, Deserialize)]
struct NextmoeTitle {
    #[serde(default)]
    lang: String,
    title: String,
    #[serde(default)]
    title_kind: Option<String>,
    #[serde(default)]
    is_machine: bool,
}

#[derive(Debug, Deserialize)]
struct NextmoeCover {
    url: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    sexual: Option<String>,
    #[serde(default)]
    violence: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NextmoeCompany {
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct NextmoeTag {
    display_name: String,
    #[serde(default)]
    spoiler: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NextmoeIntro {
    #[serde(default)]
    lang: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct NextmoeEngine {
    display_name: String,
}

#[derive(Debug, Deserialize)]
struct NextmoeRelease {
    id: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    platform: Option<String>,
    #[serde(default)]
    platforms: Vec<String>,
    #[serde(default)]
    refs: Vec<NextmoeRef>,
}

#[derive(Debug, Deserialize)]
struct NextmoeRef {
    source: String,
    external_id: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_nextmoe_numeric_ids() {
        assert!(is_nextmoe_id("86"));
        assert!(is_nextmoe_id("123456"));
        assert!(!is_nextmoe_id(""));
        assert!(!is_nextmoe_id("v86"));
        assert!(!is_nextmoe_id("86/path"));
    }

    #[test]
    fn nextmoe_release_keeps_vndb_reference_without_inventing_details() {
        let releases = parse_releases(
            br#"{"items":[{"id":"42","platform":"win","refs":[{"source":"vndb","external_id":"r19"}]}]}"#,
        )
        .unwrap();
        assert_eq!(releases[0].release_id, "r19");
        assert_eq!(releases[0].platforms, ["win"]);
        assert_eq!(releases[0].official, None);
        assert_eq!(releases[0].patch, None);
        assert!(releases[0].languages.is_empty());
        assert!(releases[0].steam_app_ids.is_empty());
    }

    #[test]
    fn work_references_keep_vndb_works_separate_from_releases() {
        let work: NextmoeWork = serde_json::from_str(
            r#"{
            "id":"86","display_name":"Fixture",
            "refs":[{"source":"vndb","external_id":"r7"},
                    {"source":"vndb","external_id":"v4"},
                    {"source":"bangumi","external_id":"13"}]
        }"#,
        )
        .unwrap();
        let found = resolve_work_refs(work, MetadataProviderId::Nextmoe, "86")
            .unwrap()
            .unwrap();
        assert_eq!(found.vndb_id, "v4");
        assert_eq!(found.record.remote_id, "86");
        assert_eq!(found.bangumi_subject_id, Some(13));
    }

    #[test]
    fn parses_nextmoe_work_with_localized_titles_and_chinese_intro() {
        let sample = r#"{
            "id": "86",
            "display_name": "クラナド",
            "olang": "ja",
            "content_rating": "all_ages",
            "content_limit": "sfw",
            "release_date": "2004-04-28",
            "localized": {
                "en": { "value": "CLANNAD", "is_machine": false },
                "ja": { "value": "クラナド", "is_machine": false },
                "zh-Hans": { "value": "CLANNAD | 克兰纳德", "is_machine": false }
            },
            "titles": [
                { "lang": "", "title": "团子大家族", "title_kind": "alias", "is_machine": false }
            ],
            "cover": {
                "url": "https://image.kungal.iloveren.link/70/80/sample.webp",
                "width": 300,
                "height": 510,
                "sexual": "suggestive",
                "violence": null
            },
            "companies": [
                { "display_name": "Key" }
            ],
            "tags": [
                { "display_name": "催泪", "spoiler": "none" },
                { "display_name": "剧透标签", "spoiler": "major" }
            ],
            "intros": [
                { "lang": "en", "value": "English intro" },
                { "lang": "zh-Hans", "value": "中文简介" }
            ],
            "engines": [
                { "display_name": "RealLive" }
            ],
            "releases": [
                { "id": "161663", "platforms": ["win"] }
            ]
        }"#;
        let work: NextmoeWork = serde_json::from_str(sample).expect("parse sample work");
        let record = work_to_record(work).expect("convert to MetadataRecord");
        assert_eq!(record.provider, MetadataProviderId::Nextmoe);
        assert_eq!(record.remote_id, "86");
        assert_eq!(record.title, "クラナド");
        assert_eq!(record.localized_title("zh-CN"), Some("CLANNAD | 克兰纳德"));
        assert_eq!(record.localized_title("en"), Some("CLANNAD"));
        assert_eq!(record.description.as_deref(), Some("中文简介"));
        assert_eq!(record.developers, vec!["Key"]);
        assert_eq!(record.tags, vec!["催泪"]);
        assert_eq!(record.engine.as_deref(), Some("RealLive"));
        assert_eq!(record.platforms, vec!["win"]);
        assert!(!record.sensitive);
        assert!(record.alternate_titles.contains(&"团子大家族".to_owned()));
    }
}
