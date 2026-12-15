//! Transaction payload for hosts with a document store. Opaque file handles
//! and executable bytes never enter the Manager's serialized state.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    #[serde(rename = "time")]
    pub last: Option<i64>,
    #[serde(rename = "duration")]
    pub total: i64,
    #[serde(rename = "sessions")]
    pub count: u32,
    pub history: Vec<PlaySessionRecord>,
}
impl History {
    pub fn stats(&self) -> PlayStats {
        PlayStats {
            total_duration_ms: self.total,
            last_played_unix_ms: self.last,
            session_count: self.count,
        }
    }
    pub fn start(&mut self, id: &str, game: &str, now: i64) {
        if self.history.iter().any(|s| s.session_id == id) {
            return;
        }
        self.recover(now);
        self.history
            .push(PlaySessionRecord::start(id.into(), game.into(), now));
        self.history.sort_by(|a, b| {
            b.start_unix_ms
                .cmp(&a.start_unix_ms)
                .then_with(|| a.session_id.cmp(&b.session_id))
        });
    }
    /// Called only under the exclusive game lease. A prior owner did not close.
    pub fn recover(&mut self, now: i64) {
        let mut stats = self.stats();
        for old in self.history.iter_mut().filter(|s| s.end_unix_ms.is_none()) {
            old.finish(now, PlaySessionEndReason::Crash);
            old.duration_ms = 0;
            stats.include(old);
        }
        self.last = stats.last_played_unix_ms;
        self.count = stats.session_count;
    }
    pub fn finish(
        &mut self,
        id: &str,
        now: i64,
        reason: PlaySessionEndReason,
    ) -> Result<(), String> {
        let mut stats = self.stats();
        let session = self
            .history
            .iter_mut()
            .find(|s| s.session_id == id)
            .ok_or("SHINKI_EMU_SESSION_UNKNOWN")?;
        if session.finish(now, reason) {
            stats.include(session);
            self.last = stats.last_played_unix_ms;
            self.count = stats.session_count;
            self.total = stats.total_duration_ms;
        }
        Ok(())
    }
}

pub fn settings(game: &Value) -> Value {
    game.get("settings")
        .filter(|s| s.is_object())
        .cloned()
        .unwrap_or_else(|| {
            let mut settings = json!({});
            for key in ["gbk", "silent"] {
                if game[key].is_boolean() {
                    settings[key] = game[key].clone();
                }
            }
            settings
        })
}
pub fn work_settings(game: &Value) -> Result<WorkSettings, String> {
    let work = match game.get("work") {
        Some(value) => serde_json::from_value::<WorkSettings>(value.clone())
            .map_err(|_| "SHINKI_EMU_SETTINGS_INVALID")?,
        None => WorkSettings::default(),
    };
    work.validate()?;
    Ok(work)
}
pub fn setting_change(
    game: &Value,
    change: &Value,
    global: &InputMapping,
) -> Result<Value, String> {
    let mut work = work_settings(game)?;
    let field = change[1].as_str().unwrap_or_default();
    match change[0].as_str() {
        Some("render") => {
            let size = |i: usize| {
                change[i]
                    .as_u64()
                    .and_then(|n| u32::try_from(n).ok())
                    .unwrap_or_default()
            };
            work.render = RenderPreference::from_choice(field, size(2), size(3))?;
        }
        Some("plugin") => work.emulator_id = Some(field.into()),
        Some("override") => {
            work.input_mapping = change[1]
                .as_bool()
                .ok_or("invalid override")?
                .then(|| global.clone())
        }
        Some("bind") => lifecycle::bind(
            work.input_mapping
                .as_mut()
                .ok_or("SHINKI_EMU_INPUT_OVERRIDE_DISABLED")?,
            field,
            change[2].as_str().ok_or("invalid binding")?,
        )?,
        Some("field" | "reset") => {
            let mut values = settings(game);
            if field.is_empty() {
                return Err("SHINKI_EMU_CONFIG_FIELD_UNKNOWN".into());
            }
            if change[0] == "reset" {
                values.as_object_mut().unwrap().remove(field);
            } else {
                values[field] = json!(
                    change[2]
                        .as_str()
                        .and_then(|s| s.parse::<bool>().ok())
                        .ok_or("invalid field")?
                );
            }
            return Ok(json!({"settings":values}));
        }
        _ => return Err("SHINKI_EMU_SETTINGS_INVALID".into()),
    }
    work.validate()?;
    Ok(json!({"work":work}))
}
pub fn prepare_launch(
    game: &Value,
    hits: &[EngineDetection],
    installed: &[RuntimeRelease],
) -> Result<Value, String> {
    if hits.is_empty() {
        return Err("SHINKI_EMU_FAMILY_PROBE_REQUIRED".into());
    }
    let work = work_settings(game)?;
    let choices = lifecycle::installed_choices(hits, installed);
    let candidate = lifecycle::resolve_installed(
        &choices,
        installed,
        work.emulator_id.as_deref(),
        game["family"].as_str(),
    )
    .ok_or("SHINKI_EMU_CORE_MISSING")?;
    let package = installed
        .iter()
        .find(|r| {
            r.runtime
                .implementations
                .iter()
                .any(|i| i.plugin_id == candidate.plugin_id)
        })
        .ok_or("SHINKI_EMU_CORE_MISSING")?;
    let family = package
        .runtime
        .implementations
        .iter()
        .find(|i| i.plugin_id == candidate.plugin_id)
        .map(|i| i.family_id.as_str());
    lifecycle::check_binding(candidate, Some(&candidate.plugin_id), family, true, true)?;
    Ok(
        json!({"package":package.plugin_id,"plugin":candidate.plugin_id,"family":candidate.family_id,"settings":settings(game)}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_stats_survive_recovery_and_repeat_close() {
        let mut h: History =
            serde_json::from_value(json!({"sessions":4,"time":7,"duration":12})).unwrap();
        h.start("a", "g", 10);
        h.start("b", "g", 25);
        h.finish("b", 55, PlaySessionEndReason::Finished).unwrap();
        h.finish("b", 80, PlaySessionEndReason::Finished).unwrap();
        assert_eq!((h.count, h.total, h.last), (6, 42, Some(25)));
        assert_eq!(h.history[1].ended_by, Some(PlaySessionEndReason::Crash));
        assert_eq!(h.history[1].duration_ms, 0);
        assert_eq!(settings(&json!({"gbk":true})), json!({"gbk":true}));
    }
}

#[derive(Deserialize)]
pub struct ScanHit {
    path: String,
    hits: Vec<EngineDetection>,
    ids: Vec<String>,
}
/// Convert probe results to storage patches. Only the host can resolve
/// directory references, so carry the relative path separately from metadata.
pub fn import_rows(
    root: &str,
    now: i64,
    items: Vec<ScanHit>,
    mut new_id: impl FnMut() -> String,
) -> Vec<Value> {
    let mut rows = Vec::new();
    for ScanHit {
        path,
        hits,
        mut ids,
    } in items
    {
        if needs_record(&ids, &hits) {
            ids.push(new_id())
        }
        let title = if path.is_empty() {
            root
        } else {
            path.rsplit('/').next().unwrap_or(root)
        };
        let location = if path.is_empty() {
            root.into()
        } else {
            format!("{root}/{path}")
        };
        for id in ids {
            let record = GameRecord::scanned(id, title.into(), location.clone(), now);
            rows.push(json!({"path":path,"id":record.game_id,"name":record.title,"relative":record.location,"added":record.added_at_unix_ms,"hits":hits}));
        }
    }
    rows
}

/// Save paths are relative to a single game. Validate recovered writes as well
/// as new requests, before the host creates a directory or file.
pub fn validate_save_path(path: &str) -> Result<(), String> {
    if path.split('/').any(|part| {
        matches!(part, "" | "." | ".." | "__proto__") || part.contains(['\\', ':', '\0'])
    }) {
        Err("Invalid path".into())
    } else {
        Ok(())
    }
}
/// After a crash the stream may have committed before its journal was
/// cleared. A matching destination already satisfies the pending operation.
pub fn needs_save_write(
    base: Option<&str>,
    current: Option<&str>,
    desired: Option<&str>,
) -> Result<bool, String> {
    if current == desired {
        return Ok(false);
    }
    if current != base {
        return Err("File changed outside Manager".into());
    }
    Ok(true)
}
#[cfg(test)]
mod journal_tests {
    use super::*;
    #[test]
    fn retry_never_overwrites_external_changes() {
        for path in [
            "",
            "../slot",
            "/save",
            r"X:\Save",
            "a//b",
            "a/./b",
            "__proto__",
            "a\0",
        ] {
            assert!(validate_save_path(path).is_err());
        }
        assert!(validate_save_path("UserData/存档.dat").is_ok());
        assert!(needs_save_write(None, None, Some("new")).unwrap());
        assert!(!needs_save_write(Some("old"), Some("new"), Some("new")).unwrap());
        assert!(!needs_save_write(Some("old"), None, None).unwrap());
        assert!(needs_save_write(Some("old"), Some("outside"), None).is_err());
    }
}

pub fn session_change(
    game: &Value,
    id: &str,
    now: i64,
    event: &str,
    launch: &Value,
) -> Result<Value, String> {
    let mut state: History = serde_json::from_value(game.clone()).map_err(|e| e.to_string())?;
    match event {
        "recover" => state.recover(now),
        "started" => state.start(id, game["id"].as_str().ok_or("missing game")?, now),
        "closed" => state.finish(id, now, PlaySessionEndReason::Finished)?,
        "error" => state.finish(id, now, PlaySessionEndReason::Crash)?,
        _ => return Err("unknown session event".into()),
    }
    let mut patch = json!(state);
    if event == "started" {
        let mut settings = work_settings(game)?;
        settings.emulator_id = launch["plugin"].as_str().map(str::to_owned);
        settings.validate()?;
        patch["work"] = json!(settings);
        patch["family"] = launch["family"].clone();
    }
    Ok(patch)
}
#[cfg(all(test, not(target_arch = "wasm32")))]
mod parity {
    use super::*;
    use shinki_emu_manager_core::Library;
    #[test]
    fn sqlite_and_documents_observe_identical_history() {
        let mut db = Library::in_memory().unwrap();
        db.add_game(&GameRecord::scanned(
            "game".into(),
            "Title".into(),
            "path".into(),
            1,
        ))
        .unwrap();
        let mut doc = History::default();
        for (start, end) in [(15, Some(120)), (160, None), (300, Some(220))] {
            let id = db.start_play_session("game", start).unwrap();
            doc.start(&id, "game", start);
            assert_eq!(doc.stats(), db.play_stats("game").unwrap());
            if let Some(end) = end {
                for _ in 0..2 {
                    db.end_play_session(&id, end, PlaySessionEndReason::Finished)
                        .unwrap();
                    doc.finish(&id, end, PlaySessionEndReason::Finished)
                        .unwrap();
                }
            } else {
                db.settle_abandoned_sessions(180).unwrap();
                doc.recover(180);
            }
            assert_eq!(doc.stats(), db.play_stats("game").unwrap());
            assert_eq!(doc.history, db.session_history("game").unwrap());
        }
    }
}
