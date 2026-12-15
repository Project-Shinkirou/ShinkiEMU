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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlaySessionEndReason {
    Leave,
    Finished,
    Shutdown,
    Crash,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlaySessionRecord {
    pub session_id: String,
    pub game_id: String,
    pub start_unix_ms: i64,
    pub end_unix_ms: Option<i64>,
    pub duration_ms: i64,
    pub ended_by: Option<PlaySessionEndReason>,
}

impl PlaySessionRecord {
    pub fn start(session_id: String, game_id: String, start_unix_ms: i64) -> Self {
        Self {
            session_id,
            game_id,
            start_unix_ms,
            end_unix_ms: None,
            duration_ms: 0,
            ended_by: None,
        }
    }
    pub fn finish(&mut self, end: i64, reason: PlaySessionEndReason) -> bool {
        if self.end_unix_ms.is_some() {
            return false;
        }
        self.end_unix_ms = Some(end);
        self.duration_ms = end.saturating_sub(self.start_unix_ms).max(0);
        self.ended_by = Some(reason);
        true
    }
}
impl PlayStats {
    pub fn include(&mut self, session: &PlaySessionRecord) {
        self.session_count = self.session_count.saturating_add(1);
        self.last_played_unix_ms = self.last_played_unix_ms.max(Some(session.start_unix_ms));
        self.total_duration_ms = self.total_duration_ms.saturating_add(session.duration_ms);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn close_once_even_after_clock_adjustment() {
        let mut s = PlaySessionRecord::start("play".into(), "game".into(), 500);
        assert!(s.finish(450, PlaySessionEndReason::Finished));
        assert!(!s.finish(1000, PlaySessionEndReason::Shutdown));
        let mut stats = PlayStats::default();
        stats.include(&s);
        assert_eq!(stats.total_duration_ms, 0);
        assert_eq!(stats.session_count, 1);
        assert_eq!(stats.last_played_unix_ms, Some(500));
    }
}

pub(crate) fn is_safe_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b':'))
}
