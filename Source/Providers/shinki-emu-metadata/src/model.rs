use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MetadataProviderId {
    Vndb,
    Bangumi,
    Nextmoe,
}

impl MetadataProviderId {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vndb => "vndb",
            Self::Bangumi => "bangumi",
            Self::Nextmoe => "nextmoe",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MetadataSearchQuery {
    pub title: String,
    pub aliases: Vec<String>,
    pub developer: Option<String>,
    pub release_date: Option<String>,
    pub limit: u8,
}

impl MetadataSearchQuery {
    pub fn validate(&self) -> Result<(), MetadataError> {
        if self.title.trim().is_empty() || self.title.chars().count() > 256 {
            return Err(MetadataError::InvalidRequest("title"));
        }
        if !(1..=20).contains(&self.limit)
            || self.aliases.len() > 16
            || self.aliases.iter().any(|value| value.chars().count() > 256)
            || self
                .developer
                .as_ref()
                .is_some_and(|value| value.chars().count() > 256)
        {
            return Err(MetadataError::InvalidRequest("bounds"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MetadataRecord {
    pub provider: MetadataProviderId,
    pub remote_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub localized_titles: Vec<LocalizedTitle>,
    #[serde(default)]
    pub description: Option<String>,
    pub alternate_titles: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub developers: Vec<String>,
    pub release_date: Option<String>,
    pub platforms: Vec<String>,
    pub engine: Option<String>,
    pub cover: Option<RemoteCover>,
    pub sensitive: bool,
}

/// A title with an explicit provider language tag, in provider order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LocalizedTitle {
    pub language: String,
    pub title: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default)]
    pub main: bool,
}

impl MetadataRecord {
    /// Select a title for the UI locale without assigning languages to aliases.
    pub fn localized_title(&self, locale: &str) -> Option<&str> {
        let mut best = None;
        for entry in &self.localized_titles {
            let language = &entry.language;
            let specificity = if language.eq_ignore_ascii_case(locale) {
                2
            } else if locale == "zh-CN" && language.eq_ignore_ascii_case("zh-Hans") {
                1
            } else if locale == "zh-CN" && language.eq_ignore_ascii_case("zh") {
                0
            } else {
                continue;
            };
            let rank = (specificity, entry.main, entry.official);
            if !entry.title.trim().is_empty() && best.is_none_or(|(previous, _)| rank > previous) {
                best = Some((rank, entry.title.as_str()));
            }
        }
        best.map(|(_, title)| title)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct RemoteCover {
    pub url: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub sexual: Option<f32>,
    pub violence: Option<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverAsset {
    pub bytes: Vec<u8>,
    pub sha256: String,
    pub media_type: String,
    pub width: u32,
    pub height: u32,
}

/// A concrete release / version of a visual novel, keyed by VNDB release id
/// (`rID`). Used to disambiguate a local installation down to a specific
/// game version so compatibility can be reported per-version.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MetadataRelease {
    /// VNDB release id (`rID`, e.g. "r123").
    pub release_id: String,
    /// Release title, if any (often identical to the VN title).
    pub title: Option<String>,
    /// Release date in ISO 8601 `YYYY-MM-DD` form, if known.
    pub released: Option<String>,
    /// Target platforms (e.g. "win", "linux").
    pub platforms: Vec<String>,
    /// Exact provider language tags, including zh-Hans and zh-Hant.
    #[serde(default)]
    pub languages: Vec<String>,
    /// Only language entries explicitly marked as machine translations.
    #[serde(default)]
    pub mtl_languages: Vec<String>,
    /// Independent flags. A patch may itself be official.
    pub official: Option<bool>,
    pub patch: Option<bool>,
    /// VNDB assigns trial, partial or complete separately for each VN in a release.
    pub release_type: Option<String>,
    #[serde(default)]
    pub vn_ids: Vec<String>,
    #[serde(default)]
    pub steam_app_ids: Vec<u32>,
    #[serde(default)]
    pub producers: Vec<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MatchEvidence {
    pub kind: String,
    pub local_value: String,
    pub remote_value: String,
    pub score_millis: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MatchAssessment {
    pub matcher_version: String,
    pub score_millis: u16,
    pub evidence: Vec<MatchEvidence>,
    pub requires_confirmation: bool,
    pub auto_link_eligible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BangumiPlayStatus {
    Wish,
    Doing,
    Collect,
    OnHold,
    Dropped,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BangumiPlayUpdate {
    pub subject_id: u32,
    pub status: BangumiPlayStatus,
    pub rating: Option<u8>,
    pub note: Option<String>,
    pub private: bool,
}

impl BangumiPlayUpdate {
    /// Portable request for the collection endpoint. Both the desktop SDK and
    /// the browser transport serialize this same private progress update.
    pub fn collection_body(&self) -> Result<serde_json::Value, MetadataError> {
        self.validate()?;
        use BangumiPlayStatus::*;
        let code = match self.status {
            Wish => 1,
            Collect => 2,
            Doing => 3,
            OnHold => 4,
            Dropped => 5,
        };
        let mut body = serde_json::json!({"type":code,"private":self.private});
        if let Some(r) = self.rating {
            body["rate"] = r.into()
        }
        if let Some(note) = &self.note {
            body["comment"] = note.clone().into()
        }
        Ok(body)
    }

    pub fn validate(&self) -> Result<(), MetadataError> {
        if self.subject_id == 0
            || self
                .rating
                .is_some_and(|rating| !(1..=10).contains(&rating))
            || self
                .note
                .as_ref()
                .is_some_and(|note| note.chars().count() > 1024)
        {
            return Err(MetadataError::InvalidRequest("bangumi_play_update"));
        }
        Ok(())
    }
}

#[derive(Debug, Error)]
pub enum MetadataError {
    #[error("SHINKI_EMU_METADATA_INVALID_REQUEST: {0}")]
    InvalidRequest(&'static str),
    #[error("SHINKI_EMU_METADATA_LICENSE_BLOCKED: {0}")]
    LicenseBlocked(&'static str),
    #[error("SHINKI_EMU_METADATA_REMOTE_ID: {0}")]
    InvalidRemoteId(String),
    #[error("SHINKI_EMU_METADATA_NOT_FOUND: {0}")]
    NotFound(String),
    #[error("SHINKI_EMU_METADATA_RATE_LIMITED")]
    RateLimited,
    #[error("SHINKI_EMU_METADATA_UNAUTHORIZED")]
    Unauthorized,
    #[error("SHINKI_EMU_METADATA_REQUEST_REJECTED: {0}")]
    RequestRejected(&'static str),
    #[error("SHINKI_EMU_METADATA_SCHEMA_MISMATCH: {0}")]
    SchemaMismatch(&'static str),
    #[error("SHINKI_EMU_METADATA_NETWORK: {0}")]
    Network(String),
    #[error("SHINKI_EMU_METADATA_RESPONSE_BOUNDS: {0}")]
    ResponseBounds(&'static str),
    #[error("SHINKI_EMU_METADATA_COVER_BLOCKED: {0}")]
    CoverBlocked(&'static str),
    #[error("SHINKI_EMU_METADATA_UPSTREAM: {0}")]
    Upstream(String),
    #[error("SHINKI_EMU_METADATA_DUPLICATE: {0}")]
    Duplicate(String),
    #[error("SHINKI_EMU_METADATA_HASH_MISMATCH: {0}")]
    HashMismatch(String),
}
