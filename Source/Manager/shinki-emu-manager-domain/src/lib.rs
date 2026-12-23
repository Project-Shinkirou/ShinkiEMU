//! Manager decisions shared by filesystem and browser hosts.
mod import;
pub use import::{ImportBatch, ScanSummary, import_progress, needs_record};
pub mod cores;
mod navigation;
pub use navigation::LibraryController;
use shinki_emu_manager_ui_slint::GameCardViewModel;
use shinki_emu_metadata::{
    CoreIdentity, CoreImplementation, MetadataRecord, RuntimeDescriptor, RuntimeRelease,
    target_platform,
};
use shinki_emu_probe::{detection::EngineDetection, engine_families};
use std::{cmp::Ordering, collections::BTreeMap};
pub fn matches_target(entry: &RuntimeRelease, target: &str) -> bool {
    (entry.runtime.target == target
        || (target == "wasm32-unknown-unknown"
            && entry.runtime.target == "wasm32-unknown-emscripten"))
        && target_platform(&entry.runtime.target) == Some(entry.platform.as_str())
        && entry.abi == shinki_emu_probe::INDEPENDENT_FAMILY_ABI_FINGERPRINT
        && entry
            .runtime
            .implementations
            .iter()
            .any(|item| engine_families::label(&item.family_id).is_some())
}

pub fn release_order(
    left: (&str, Option<&CoreIdentity>),
    right: (&str, Option<&CoreIdentity>),
) -> Ordering {
    match (left.1, right.1) {
        (Some(left), Some(right)) => left.release_sequence.cmp(&right.release_sequence),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => match (
            semver::Version::parse(left.0),
            semver::Version::parse(right.0),
        ) {
            (Ok(left), Ok(right)) => left.cmp_precedence(&right),
            _ => Ordering::Equal,
        },
    }
}

pub fn order_releases(left: &RuntimeRelease, right: &RuntimeRelease) -> Ordering {
    release_order(
        (&left.version, left.identity.as_ref()),
        (&right.version, right.identity.as_ref()),
    )
    .then_with(|| left.version.cmp(&right.version))
}

pub fn latest_releases<'a>(
    entries: &'a [RuntimeRelease],
    target: &str,
) -> BTreeMap<&'a str, &'a RuntimeRelease> {
    let mut latest = BTreeMap::<&str, &RuntimeRelease>::new();
    for entry in entries.iter().filter(|entry| matches_target(entry, target)) {
        latest
            .entry(entry.plugin_id.as_str())
            .and_modify(|previous| {
                if order_releases(entry, previous).is_gt() {
                    *previous = entry;
                }
            })
            .or_insert(entry);
    }
    latest
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub plugin_id: String,
    pub family_id: String,
}

pub fn choices<'a>(
    implementations: impl Iterator<Item = (&'a RuntimeDescriptor, &'a CoreImplementation)>,
    detections: &[EngineDetection],
) -> Vec<Candidate> {
    let mut choices: Vec<_> = implementations
        .filter_map(|(runtime, entry)| {
            let id = &entry.plugin_id;
            let candidate_only = detections
                .iter()
                .filter(|hit| hit.declared.is_none() && hit.family_id == entry.family_id)
                .map(EngineDetection::is_candidate)
                .min()?;
            let multi_family = runtime
                .implementations
                .iter()
                .any(|implementation| implementation.family_id != entry.family_id);
            Some((
                (candidate_only, multi_family, id),
                Candidate {
                    plugin_id: id.clone(),
                    family_id: entry.family_id.clone(),
                },
            ))
        })
        .collect();
    // Validated evidence outranks candidate-only evidence. When evidence is
    // equal, prefer a dedicated core and use the plugin ID as a stable fallback.
    choices.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    let mut ranked: Vec<_> = choices
        .into_iter()
        .map(|(_, candidate)| candidate)
        .collect();
    // The linked startup list narrows a generic TCD match. Keep both choices
    // available and leave explicit bindings to lifecycle::select_candidate.
    if detections.iter().any(|hit| {
        hit.declared.is_none() && hit.family_id == "topcat-tcd3" && hit.format == "topcat.tsd-tcd3"
    }) && let Some(generic) = ranked.iter().position(|c| c.family_id == "topcat-engine")
        && let Some(specific) = ranked.iter().position(|c| c.family_id == "topcat-tcd3")
        && generic < specific
    {
        ranked[generic..=specific].rotate_right(1);
    }
    ranked
}

#[test]
fn linked_tcd3_prefers_specific_without_overriding_saved_choice() {
    let runtime = |id: &str, family: &str| RuntimeDescriptor {
        display_name: id.into(),
        target: "x86_64-pc-windows-msvc".into(),
        android_context: shinki_emu_metadata::AndroidContext::Optional,
        implementations: vec![CoreImplementation {
            plugin_id: id.into(),
            family_id: family.into(),
        }],
    };
    let generic = runtime("a", "topcat-engine");
    let specific = runtime("z", "topcat-tcd3");
    let hit = |family: &str, format: &str| EngineDetection {
        family_id: family.into(),
        format: format.into(),
        declared: None,
    };
    let mut hits = [
        hit("topcat-engine", "topcat.sectioned-tcd"),
        hit("topcat-tcd3", "topcat.tsd-tcd3"),
    ];
    let both = || {
        [&generic, &specific]
            .into_iter()
            .map(|r| (r, &r.implementations[0]))
    };
    let ranked = choices(both(), &hits);
    assert_eq!(ranked.len(), 2);
    assert_eq!(ranked[0].plugin_id, "z");
    let saved =
        lifecycle::select_candidate(&ranked, Some("a"), Some("topcat-engine"), |_| true, || None);
    assert_eq!(saved, Some(&ranked[1]));
    assert_eq!(choices(both().take(1), &hits), ranked[1..]);
    assert_eq!(choices(both(), &hits[..1]), ranked[1..]);
    hits[1].format.clear();
    assert_eq!(choices(both(), &hits)[0].plugin_id, "a");
}

pub fn cmp_ascii(left: &str, right: &str) -> Ordering {
    left.bytes()
        .map(|b| b.to_ascii_lowercase())
        .cmp(right.bytes().map(|b| b.to_ascii_lowercase()))
}
pub fn sort_library(rows: &mut [(GameCardViewModel, i64, Option<i64>)], sort: &str) {
    rows.sort_by(
        |(left, left_duration, left_played), (right, right_duration, right_played)| {
            let by_title = || cmp_ascii(&left.title, &right.title);
            left.missing_core
                .cmp(&right.missing_core)
                .then_with(|| match sort {
                    "recent" => right_played
                        .unwrap_or(i64::MIN)
                        .cmp(&left_played.unwrap_or(i64::MIN))
                        .then_with(by_title),
                    "play_time" => right_duration
                        .cmp(left_duration)
                        .then_with(|| left.id.cmp(&right.id)),
                    _ => by_title().then_with(|| left.id.cmp(&right.id)),
                })
        },
    );
}
pub struct GameSearchContext<'a> {
    pub game: &'a GameRecord,
    pub records: &'a [Option<MetadataRecord>],
    pub title: &'a str,
    pub folder_name: &'a str,
    pub linked: &'a [&'a str],
    pub pinned: Option<(&'a str, &'a str)>,
    pub detections: &'a [EngineDetection],
    pub engine_label: &'a str,
    pub emulator: Option<&'a str>,
    pub emulator_label: &'a str,
    pub candidate_labels: &'a [(&'a str, String)],
}

pub fn parse_search_terms(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|term| term.to_lowercase())
        .collect()
}

fn contains_term(haystack: &str, term_lower: &str) -> bool {
    if haystack.is_empty() || term_lower.is_empty() {
        return term_lower.is_empty();
    }
    if term_lower.is_ascii() && haystack.is_ascii() {
        haystack
            .as_bytes()
            .windows(term_lower.len())
            .any(|part| part.eq_ignore_ascii_case(term_lower.as_bytes()))
    } else {
        haystack.to_lowercase().contains(term_lower)
    }
}

fn matches_game_term(ctx: &GameSearchContext<'_>, term_lower: &str) -> bool {
    let contains = |text: &str| contains_term(text, term_lower);
    contains(ctx.title)
        || (ctx.title != ctx.game.title && contains(&ctx.game.title))
        || contains(&ctx.game.game_id)
        || contains(ctx.folder_name)
        || contains(ctx.engine_label)
        || ctx.game.family_id.as_deref().is_some_and(contains)
        || ctx.detections.iter().any(|hit| {
            contains(&hit.family_id)
                || shinki_emu_probe::engine_families::label(&hit.family_id).is_some_and(contains)
        })
        || ctx.emulator.is_some_and(contains)
        || contains(ctx.emulator_label)
        || ctx
            .candidate_labels
            .iter()
            .any(|(id, label)| contains(id) || contains(label))
        || ctx.linked.iter().any(|identity| contains(identity))
        || ctx
            .pinned
            .is_some_and(|pin| contains(pin.0) || contains(pin.1))
        || ctx.records.iter().flatten().any(|record| {
            contains(&record.title)
                || record.alternate_titles.iter().any(|alias| contains(alias))
                || record
                    .localized_titles
                    .iter()
                    .any(|entry| contains(&entry.title))
                || record.developers.iter().any(|dev| contains(dev))
                || record.tags.iter().any(|tag| contains(tag))
                || record.engine.as_deref().is_some_and(contains)
        })
}

pub fn matches_game_query(ctx: &GameSearchContext<'_>, terms: &[String]) -> bool {
    terms
        .iter()
        .all(|term| matches_game_term(ctx, term.as_str()))
}

use shinki_emu_manager_ui_slint::tr;
pub fn human_duration(ms: i64) -> String {
    let seconds = (ms.max(0) / 1000) as u64;
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
    }
}
pub fn human_relative(timestamp: i64, now: i64) -> String {
    let seconds = ((now.saturating_sub(timestamp)) / 1000).max(0);
    if seconds >= 86_400 {
        tr!("{n} 天前", n = seconds / 86_400)
    } else if seconds >= 3600 {
        tr!("{n} 小时前", n = seconds / 3600)
    } else if seconds >= 60 {
        tr!("{n} 分钟前", n = seconds / 60)
    } else {
        tr!("刚刚").into()
    }
}

/// Short commits only in the Manager's core list. The identity still owns
/// the full commits used to compare versions, select packages, and verify installs.
pub fn core_card_version(version: &str, identity: Option<&CoreIdentity>) -> String {
    let Some(identity) = identity else {
        return version.to_owned();
    };
    format!(
        "{}@{} (adapter {})",
        identity.upstream.ref_name,
        &identity.upstream.commit[..8],
        &identity.adapter.commit[..8],
    )
}

pub struct Filters<'a> {
    pub engine: &'a str,
    pub compatibility: &'a str,
    pub playability: &'a str,
    pub metadata: &'a str,
    pub play_status: &'a str,
}
impl Filters<'_> {
    pub fn count(&self) -> i32 {
        i32::from(!self.engine.is_empty())
            + [
                self.compatibility,
                self.playability,
                self.metadata,
                self.play_status,
            ]
            .into_iter()
            .filter(|v| *v != "all")
            .count() as i32
    }
    pub fn includes(
        &self,
        family: Option<&str>,
        hits: &[EngineDetection],
        linked: bool,
        duration: i64,
        last: Option<i64>,
        status: &str,
    ) -> bool {
        let engine = match self.engine {
            "" => true,
            "unrecognized" => hits.is_empty() && family.is_none(),
            id => family == Some(id) || hits.iter().any(|h| h.family_id == id),
        };
        let played = duration > 0 || last.is_some();
        engine
            && match self.metadata {
                "linked" => linked,
                "unlinked" => !linked,
                _ => true,
            }
            && match self.play_status {
                "played" => played,
                "unplayed" => !played,
                _ => true,
            }
            && match self.compatibility {
                "all" => true,
                "unknown" => status.is_empty(),
                id => id == status,
            }
    }
    pub fn playable(&self, hits: &[EngineDetection], installed: bool, ready: bool) -> bool {
        match self.playability {
            "ready" => ready,
            "missing_core" => !hits.is_empty() && !installed,
            "unrecognized" => hits.is_empty(),
            _ => true,
        }
    }
}

pub use shinki_emu_manager_core::{
    AppearanceSettings, GameRecord, GamepadDeadzone, GamepadInput, InputMapping,
    PlaySessionEndReason, PlaySessionRecord, PlayStats, default_vn_preset, input_key_code,
};
pub mod commands;
pub mod documents;
pub mod effects;
pub mod library;
pub mod lifecycle;
pub mod patches;
pub mod translation;
pub mod updates;
pub mod works;
pub const MAX_CONFIGURED_SCAN_DEPTH: usize = 16;
pub mod pad;
pub mod persistence;
pub mod render;
pub use shinki_emu_manager_core::GameSettings as WorkSettings;
pub use shinki_emu_manager_core::{RenderPreference, RenderSupport};
pub type LibraryRow = (GameCardViewModel, i64, Option<i64>);
/// All providers project the same library identity, availability and play history.
pub fn library_row(
    game: &GameRecord,
    stats: &PlayStats,
    now: i64,
    has_core: bool,
    mut card: GameCardViewModel,
) -> LibraryRow {
    card.id.clone_from(&game.game_id);
    card.title = game.display_title().into();
    card.missing_core = !has_core;
    card.ready = has_core && card.problem.is_empty();
    card.play_time = human_duration(stats.total_duration_ms);
    card.last_played = stats
        .last_played_unix_ms
        .map(|t| human_relative(t, now))
        .unwrap_or_default();
    (card, stats.total_duration_ms, stats.last_played_unix_ms)
}

pub mod plugin_settings;

pub use shinki_emu_manager_core::captions;
