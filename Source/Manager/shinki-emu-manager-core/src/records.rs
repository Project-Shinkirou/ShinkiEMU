//! Portable records shared by storage adapters and the library controller.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GameRecord {
    pub game_id: String,
    pub title: String,
    pub user_title: Option<String>,
    pub location: String,
    pub family_id: Option<String>,
    pub content_fingerprint: Option<String>,
    pub added_at_unix_ms: i64,
}

impl GameRecord {
    pub fn display_title(&self) -> &str {
        self.user_title.as_deref().unwrap_or(&self.title)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct PlayStats {
    pub total_duration_ms: i64,
    pub last_played_unix_ms: Option<i64>,
    pub session_count: u32,
}

impl GameRecord {
    pub fn scanned(
        game_id: String,
        title: String,
        location: String,
        added_at_unix_ms: i64,
    ) -> Self {
        Self {
            game_id,
            title,
            location,
            added_at_unix_ms,
            user_title: None,
            family_id: None,
            content_fingerprint: None,
        }
    }
}
