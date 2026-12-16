use bangumi_api::{
    common::model::BangumiClient,
    module::{
        collection::model::CollectionSubjectUpdate,
        subject::model::{
            Subject, SubjectSearch, SubjectSearchFilter, SubjectSearchSort, SubjectType,
        },
    },
};

use crate::{
    BangumiPlayUpdate, CoverAsset, CoverFetcher, CoverPolicy, LocalizedTitle, MetadataError,
    MetadataProvider, MetadataProviderId, MetadataRecord, MetadataRelease, MetadataSearchQuery,
    RemoteCover,
};

const BANGUMI_BASE_URL: &str = "https://api.bgm.tv";
const SHINKI_EMU_USER_AGENT: &str = concat!(
    "ShinkiEMU/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Project-Shinkirou/ShinkiEMU)"
);

#[derive(Debug, Clone)]
pub struct BangumiProviderConfig {
    pub access_token: Option<String>,
    pub timeout: std::time::Duration,
}

pub struct BangumiProvider {
    client: BangumiClient,
    cover_fetcher: CoverFetcher,
}

impl BangumiProvider {
    pub fn new(config: BangumiProviderConfig) -> Result<Self, MetadataError> {
        let http = reqwest12::Client::builder()
            .use_rustls_tls()
            .redirect(reqwest12::redirect::Policy::none())
            .timeout(config.timeout)
            .build()
            .map_err(|error| MetadataError::Network(error.to_string()))?;
        let mut client = BangumiClient::new(
            BANGUMI_BASE_URL.into(),
            Some(SHINKI_EMU_USER_AGENT.into()),
            config.access_token,
        );
        client.client = http;
        Ok(Self {
            client,
            cover_fetcher: CoverFetcher::new(CoverPolicy::default())?,
        })
    }

    pub async fn sync_play_status(&self, update: &BangumiPlayUpdate) -> Result<(), MetadataError> {
        let body = update.collection_body()?;
        if self.client.access_token.is_none() {
            return Err(MetadataError::Unauthorized);
        }
        let payload: CollectionSubjectUpdate = serde_json::from_value(body)
            .map_err(|_| MetadataError::InvalidRequest("bangumi_play_update"))?;
        self.client
            .post_collection_subject(update.subject_id, Some(payload))
            .await
            .map_err(map_bangumi_error)
    }
}

impl MetadataProvider for BangumiProvider {
    fn provider_id(&self) -> MetadataProviderId {
        MetadataProviderId::Bangumi
    }

    async fn search(
        &self,
        query: &MetadataSearchQuery,
    ) -> Result<Vec<MetadataRecord>, MetadataError> {
        query.validate()?;
        let response = self
            .client
            .search_subjects(
                Some(u32::from(query.limit)),
                Some(0),
                Some(SubjectSearch {
                    keyword: query.title.clone(),
                    sort: Some(SubjectSearchSort::Match),
                    filter: Some(SubjectSearchFilter {
                        r#type: vec![SubjectType::Game],
                        meta_tags: Vec::new(),
                        tag: Vec::new(),
                        air_date: Vec::new(),
                        rating: Vec::new(),
                        rank: Vec::new(),
                        nsfw: false,
                    }),
                }),
            )
            .await
            .map_err(map_bangumi_error)?;
        Ok(response
            .data
            .unwrap_or_default()
            .into_iter()
            .filter(|subject| matches!(&subject.r#type, SubjectType::Game))
            .map(convert_record)
            .collect())
    }

    async fn fetch_by_id(&self, remote_id: &str) -> Result<MetadataRecord, MetadataError> {
        let subject_id = remote_id
            .parse::<u32>()
            .ok()
            .filter(|id| *id > 0)
            .ok_or_else(|| MetadataError::InvalidRemoteId(remote_id.to_owned()))?;
        let subject = self
            .client
            .get_subject(subject_id)
            .await
            .map_err(map_bangumi_error)?;
        if !matches!(subject.r#type, SubjectType::Game) {
            return Err(MetadataError::SchemaMismatch("bangumi-subject-not-game"));
        }
        Ok(convert_record(subject))
    }

    async fn fetch_cover(
        &self,
        record: &MetadataRecord,
        allow_sensitive: bool,
    ) -> Result<CoverAsset, MetadataError> {
        if record.provider != MetadataProviderId::Bangumi {
            return Err(MetadataError::InvalidRequest("provider"));
        }
        self.cover_fetcher.fetch(record, allow_sensitive).await
    }

    /// Bangumi is used only for progress tracking and is not authoritative for
    /// releases or compatibility. Releases therefore stay empty here.
    async fn fetch_releases(
        &self,
        _remote_id: &str,
    ) -> Result<Vec<MetadataRelease>, MetadataError> {
        Ok(Vec::new())
    }
}

fn convert_record(subject: Subject) -> MetadataRecord {
    let mut alternate_titles = Vec::new();
    if !subject.name_cn.is_empty() && subject.name_cn != subject.name {
        alternate_titles.push(subject.name_cn.clone());
    }
    // Bangumi labels name_cn as Chinese. `name` is the untagged original.
    let localized_titles = if subject.name_cn.trim().is_empty() {
        Vec::new()
    } else {
        vec![LocalizedTitle {
            language: "zh".into(),
            title: subject.name_cn,
            official: false,
            main: false,
        }]
    };
    let developers = subject
        .infobox
        .iter()
        .filter(|item| matches!(item.key.as_str(), "开发" | "发行" | "品牌" | "Developer"))
        .flat_map(|item| infobox_strings(&item.value))
        .collect();
    let mut tags = subject
        .tags
        .into_iter()
        .map(|tag| tag.name)
        .collect::<Vec<_>>();
    tags.extend(subject.meta_tags);
    tags.sort();
    tags.dedup();
    MetadataRecord {
        provider: MetadataProviderId::Bangumi,
        remote_id: subject.id.to_string(),
        title: subject.name,
        localized_titles,
        description: (!subject.summary.trim().is_empty()).then_some(subject.summary),
        alternate_titles,
        tags,
        developers,
        release_date: subject.date,
        platforms: if subject.platform.is_empty() {
            Vec::new()
        } else {
            vec![subject.platform]
        },
        engine: None,
        cover: Some(RemoteCover {
            url: subject.images.medium,
            width: None,
            height: None,
            sexual: None,
            violence: None,
        }),
        sensitive: subject.nsfw,
    }
}

fn infobox_strings(value: &serde_json::Value) -> Vec<String> {
    match value {
        serde_json::Value::String(value) => vec![value.clone()],
        serde_json::Value::Array(values) => values.iter().flat_map(infobox_strings).collect(),
        serde_json::Value::Object(value) => value
            .get("v")
            .or_else(|| value.get("value"))
            .map(infobox_strings)
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn map_bangumi_error(error: impl std::fmt::Display) -> MetadataError {
    let message = error.to_string();
    if message.contains("429") {
        MetadataError::RateLimited
    } else if message.contains("401") || message.contains("403") {
        MetadataError::Unauthorized
    } else if message.contains("decode") || message.contains("missing field") {
        MetadataError::SchemaMismatch("bangumi-v0")
    } else {
        MetadataError::Upstream(format!("bangumi:{message}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BangumiPlayStatus;

    #[test]
    fn progress_request_round_trips_through_the_sdk() {
        for status in [
            BangumiPlayStatus::Wish,
            BangumiPlayStatus::Doing,
            BangumiPlayStatus::Collect,
            BangumiPlayStatus::OnHold,
            BangumiPlayStatus::Dropped,
        ] {
            let update = BangumiPlayUpdate {
                subject_id: 7,
                status,
                rating: Some(9),
                note: Some("test".into()),
                private: true,
            };
            let body = update.collection_body().unwrap();
            let payload: CollectionSubjectUpdate = serde_json::from_value(body.clone()).unwrap();
            let serialized = serde_json::to_value(payload).unwrap();
            for (key, value) in body.as_object().unwrap() {
                assert_eq!(&serialized[key], value)
            }
        }
    }

    #[test]
    fn subject_name_cn_is_chinese_and_original_stays_untagged() {
        let mut subject: Subject = serde_json::from_value(serde_json::json!({
            "id": 17, "type": 4, "name": "原題", "name_cn": "中文作品名",
            "summary": "", "series": false, "nsfw": false, "locked": false,
            "platform": "PC", "images": {"large": "", "common": "", "medium": "", "small": "", "grid": ""},
            "infobox": [], "volumes": 0, "eps": 0, "collection": {},
            "rating": {"rank": 0, "total": 0, "score": 0, "count": {
                "1": 0, "2": 0, "3": 0, "4": 0, "5": 0, "6": 0, "7": 0, "8": 0, "9": 0, "10": 0
            }},
            "meta_tags": [], "tags": []
        }))
        .unwrap();
        let record = convert_record(subject.clone());
        assert_eq!(record.title, "原題");
        assert_eq!(record.localized_title("zh-CN"), Some("中文作品名"));
        assert_eq!(record.localized_title("ja"), None);
        assert_eq!(record.localized_title("en"), None);
        assert_eq!(record.alternate_titles, ["中文作品名"]);

        subject.name_cn.clear();
        assert_eq!(convert_record(subject).localized_title("zh-CN"), None);
    }

    #[test]
    fn play_update_validation_rejects_fake_progress_or_invalid_rating() {
        let update = BangumiPlayUpdate {
            subject_id: 1,
            status: BangumiPlayStatus::Doing,
            rating: Some(11),
            note: None,
            private: true,
        };
        assert!(update.validate().is_err());
    }

    #[test]
    fn extracts_bounded_infobox_values_without_summary_payload() {
        let value = serde_json::json!([{ "v": "Key" }, { "value": "VisualArts" }]);
        assert_eq!(infobox_strings(&value), vec!["Key", "VisualArts"]);
    }
}
