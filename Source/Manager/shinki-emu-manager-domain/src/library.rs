//! One projection for desktop database snapshots and browser documents.
use super::*;
use shinki_emu_manager_ui_slint::{ChoiceViewModel, SelectedGameViewModel, tr};
pub fn title(game: &GameRecord, records: &[Option<MetadataRecord>], locale: &str) -> String {
    game.user_title
        .as_deref()
        .or_else(|| {
            records
                .iter()
                .flatten()
                .find_map(|record| record.localized_title(locale))
        })
        .or_else(|| {
            records
                .iter()
                .flatten()
                .map(|record| record.title.as_str())
                .find(|title| !title.trim().is_empty())
        })
        .unwrap_or(&game.title)
        .to_owned()
}
pub fn recognized_family<'a>(
    game: &'a GameRecord,
    detections: &'a [EngineDetection],
) -> Option<&'a str> {
    game.family_id
        .as_deref()
        .filter(|family| detections.iter().any(|hit| hit.family_id == *family))
        .or_else(|| match detections {
            [hit] => Some(hit.family_id.as_str()),
            _ => None,
        })
}

pub fn engine_label(id: &str) -> String {
    engine_families::label(id).unwrap_or(id).to_owned()
}
pub fn engine_name(game: &GameRecord, detections: &[EngineDetection]) -> String {
    if let Some(family) = recognized_family(game, detections) {
        return engine_label(family);
    }
    if detections.is_empty() {
        return tr!("未识别引擎").into();
    }
    detections
        .iter()
        .map(|item| engine_label(&item.family_id))
        .collect::<Vec<_>>()
        .join(" / ")
}

pub fn subtitle(game: &GameRecord, hits: &[EngineDetection], emulator: Option<String>) -> String {
    let mut engine = engine_name(game, hits);
    if let Some(label) = emulator {
        engine.push_str(" · ");
        engine.push_str(&label)
    }
    engine
}
#[derive(Default)]
pub struct Engines {
    labels: BTreeMap<String, String>,
    unknown: bool,
}
impl Engines {
    pub fn add(&mut self, game: &GameRecord, detections: &[EngineDetection]) {
        if detections.is_empty() && game.family_id.is_none() {
            self.unknown = true;
        } else {
            if let Some(family) = recognized_family(game, detections) {
                self.labels
                    .entry(family.to_owned())
                    .or_insert_with(|| engine_label(family));
            }
            for hit in detections {
                self.labels
                    .entry(hit.family_id.clone())
                    .or_insert_with(|| engine_label(&hit.family_id));
            }
        }
    }
    pub fn choices(self, nav: &LibraryController) -> Vec<ChoiceViewModel> {
        let mut engine_labels = self.labels;
        let has_unrecognized_engine = self.unknown;
        if !nav.engine_filter.is_empty()
            && nav.engine_filter != "unrecognized"
            && !engine_labels.contains_key(&nav.engine_filter)
        {
            engine_labels.insert(nav.engine_filter.clone(), engine_label(&nav.engine_filter));
        }
        let mut engine_choices: Vec<ChoiceViewModel> = engine_labels
            .into_iter()
            .map(|(id, label)| ChoiceViewModel { id, label })
            .collect();
        engine_choices.sort_by(|left, right| {
            cmp_ascii(&left.label, &right.label).then_with(|| left.id.cmp(&right.id))
        });
        if has_unrecognized_engine || nav.engine_filter == "unrecognized" {
            engine_choices.push(ChoiceViewModel {
                id: "unrecognized".into(),
                label: tr!("未识别引擎").into(),
            });
        }

        engine_choices
    }
}
pub struct GameView<'a> {
    pub game: &'a GameRecord,
    pub hits: &'a [EngineDetection],
    pub stats: &'a PlayStats,
    pub now_ms: i64,
}
impl GameView<'_> {
    pub fn card(
        &self,
        filters: &Filters<'_>,
        linked: bool,
        has_core: bool,
        card: GameCardViewModel,
    ) -> Option<LibraryRow> {
        if !filters.includes(
            recognized_family(self.game, self.hits),
            self.hits,
            linked,
            self.stats.total_duration_ms,
            self.stats.last_played_unix_ms,
            &card.compat,
        ) || !filters.playable(self.hits, has_core, card.problem.is_empty())
        {
            return None;
        }
        Some(library_row(
            self.game,
            self.stats,
            self.now_ms,
            has_core,
            card,
        ))
    }
    pub fn details(&self, metadata: Option<&MetadataRecord>) -> SelectedGameViewModel {
        SelectedGameViewModel {
            id: self.game.game_id.clone(),
            title: self.game.display_title().into(),
            engine: engine_name(self.game, self.hits),
            engine_id: recognized_family(self.game, self.hits)
                .unwrap_or_default()
                .into(),
            play_time: human_duration(self.stats.total_duration_ms),
            last_played: self
                .stats
                .last_played_unix_ms
                .map(|value| human_relative(value, self.now_ms))
                .unwrap_or_default(),
            ..works::details(metadata)
        }
    }
}

use shinki_emu_manager_ui_slint::{ReleaseViewModel, SelectionViewModel};
use shinki_emu_metadata::MetadataRelease;
/// Inputs supplied by a storage snapshot and the currently available runtime.
pub struct SelectionInfo<'a> {
    pub record: Option<&'a MetadataRecord>,
    pub vn: Option<&'a str>,
    pub linked: bool,
    pub plugin: Option<&'a str>,
    pub emulator: String,
    pub choices: Vec<ChoiceViewModel>,
    pub bound: bool,
    pub missing_core: bool,
    pub can_open: bool,
    pub steam_app_id: Option<u32>,
    pub releases: &'a [MetadataRelease],
    pub pinned: Option<(&'a str, &'a str)>,
    pub history: &'a [PlaySessionRecord],
}
impl GameView<'_> {
    pub fn selection(
        &self,
        info: SelectionInfo,
        local_time: impl Fn(i64) -> String,
    ) -> SelectionViewModel {
        let mut releases: Vec<_> = info
            .releases
            .iter()
            .map(|r| ReleaseViewModel {
                release_id: r.release_id.clone(),
                title: r.title.clone().unwrap_or_default(),
                platforms: r.platforms.clone(),
                released: r.released.clone(),
                languages: r.languages.clone(),
                mtl_languages: r.mtl_languages.clone(),
                official: r.official,
                patch: r.patch,
                release_type: r.release_type.clone(),
                producers: r.producers.clone(),
                notes: r.notes.clone(),
                steam_app_ids: r.steam_app_ids.clone(),
                steam_match: info.steam_app_id.is_some_and(|id| r.steam_app_ids.contains(&id)),
            })
            .collect();
        // An old pin may precede the cached release list.
        let (id, label) = info.pinned.unwrap_or_default();
        if !id.is_empty() && !releases.iter().any(|r| r.release_id == id) {
            releases.push(ReleaseViewModel {
                release_id: id.into(),
                title: label.into(),
                ..Default::default()
            });
        }
        releases.sort_by_key(|r| (
            r.release_id != id,
            !r.steam_match,
            r.patch == Some(true),
            r.official != Some(true),
        ));
        let release_title = releases
            .iter()
            .find(|r| r.release_id == id)
            .map(|r| r.title.trim())
            .filter(|label| !label.is_empty())
            .unwrap_or(label.trim())
            .to_string();
        let locale = shinki_emu_manager_ui_slint::i18n::current().id();
        SelectionViewModel {
            vndb_id: info.vn.unwrap_or_default().into(),
            has_work_link: info.linked,
            game: SelectedGameViewModel {
                release_title,
                emulator: info.emulator,
                emulator_id: info.plugin.unwrap_or_default().into(),
                launchable: info.bound && info.can_open,
                missing_core: info.missing_core,
                ..self.details(info.record)
            },
            emulator_choices: if !info.bound || info.choices.len() > 1 {
                info.choices
            } else {
                vec![]
            },
            pinned_release: id.into(),
            releases,
            history: info
                .history
                .iter()
                .map(|s| lifecycle::history_row(s, &local_time))
                .collect(),
            metadata_status: info
                .record
                .map(|m| {
                    tr!(
                        "已关联 {provider}：{title}",
                        provider = m.provider.as_str(),
                        title = m.localized_title(locale).unwrap_or(&m.title)
                    )
                    .to_string()
                })
                .unwrap_or_default(),
            ..Default::default()
        }
    }
}
pub type Versions = BTreeMap<String, (String, String)>;
pub fn versions(
    copies: impl Iterator<Item = (String, String, Option<String>, String)>,
) -> Versions {
    let mut by_work = BTreeMap::<String, Vec<_>>::new();
    for (id, vn, pin, folder) in copies {
        by_work
            .entry(vn)
            .or_default()
            .push((id, pin.filter(|p| !p.is_empty()).unwrap_or(folder)));
    }
    by_work
        .into_iter()
        .filter(|(_, group)| group.len() > 1)
        .flat_map(|(vn, group)| {
            group
                .into_iter()
                .map(move |(id, label)| (id, (vn.clone(), label)))
        })
        .collect()
}
pub fn other_versions(versions: &Versions, selected: &str) -> Vec<ChoiceViewModel> {
    let Some((vn, _)) = versions.get(selected) else {
        return Vec::new();
    };
    versions
        .iter()
        .filter(|(id, (other, _))| other == vn && id.as_str() != selected)
        .map(|(id, (_, label))| ChoiceViewModel {
            id: id.clone(),
            label: label.clone(),
        })
        .collect()
}
