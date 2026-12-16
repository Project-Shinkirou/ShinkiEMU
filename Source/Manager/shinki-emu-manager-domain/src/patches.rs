//! Patch library filtering, catalog matching and job admission shared by hosts.
use super::{GameSearchContext, cmp_ascii, matches_game_query};
use shinki_emu_manager_ui_slint::{PatchGameViewModel, RecipeViewModel, i18n::pick, tr};
use shinki_emu_metadata::PatchCatalog;

pub fn query(value: &str) -> Result<String, String> {
    if value.chars().count() > 256 {
        return Err("SHINKI_EMU_SEARCH_QUERY_BOUNDS".into());
    }
    Ok(value.into())
}
pub fn filter(value: &str) -> Result<String, String> {
    if !matches!(value, "all" | "linked" | "unlinked") {
        return Err("SHINKI_EMU_PATCH_FILTER_INVALID".into());
    }
    Ok(value.into())
}
pub fn listed(ctx: &GameSearchContext, terms: &[String], filter: &str, linked: bool) -> bool {
    let include = match filter {
        "linked" => linked,
        "unlinked" => !linked,
        _ => true,
    };
    include && matches_game_query(ctx, terms)
}
pub fn sort(games: &mut [PatchGameViewModel]) {
    games.sort_by(|a, b| cmp_ascii(&a.title, &b.title).then_with(|| a.id.cmp(&b.id)))
}
pub fn recipes(
    catalog: &PatchCatalog,
    vn_id: &str,
    emulators: &[&str],
    recommended: Option<&str>,
) -> Vec<RecipeViewModel> {
    catalog
        .entries
        .iter()
        .filter(|patch| {
            patch.applies_to_work(vn_id)
                && patch
                    .emulators
                    .iter()
                    .any(|id| emulators.contains(&id.as_str()))
        })
        .map(|patch| RecipeViewModel {
            id: patch.id.clone(),
            title: format!(
                "{} · {}",
                pick(&patch.title),
                patch
                    .releases
                    .iter()
                    .map(|release| release.release_id.as_str())
                    .collect::<Vec<_>>()
                    .join(" / ")
            ),
            recommended: recommended == Some(patch.id.as_str()),
        })
        .collect()
}
pub fn hint(
    catalog: Option<&PatchCatalog>,
    vn_id: &str,
    emulators: &[&str],
    empty: bool,
) -> String {
    let mut hint = if empty {
        tr!("补丁目录中没有适用于这部作品和当前模拟器的补丁，可以选择本地脚本。").to_owned()
    } else {
        String::new()
    };
    if let Some(catalog) = catalog {
        for patch in catalog.entries.iter().filter(|patch| {
            patch.applies_to_work(vn_id)
                && patch
                    .emulators
                    .iter()
                    .any(|id| emulators.contains(&id.as_str()))
        }) {
            use std::fmt::Write;
            for release in &patch.releases {
                let _ = write!(
                    hint,
                    "\n{} · {} · {}{}",
                    release.release_id,
                    pick(&release.title),
                    release.edition,
                    release
                        .game_version
                        .as_ref()
                        .map(|version| format!(" · {version}"))
                        .unwrap_or_default()
                );
            }
        }
    }

    hint
}

use shinki_emu_manager_ui_slint::PatchStateViewModel;

pub enum Choice {
    Script(String),
    Input(String),
    Output(String),
    InPlace(bool),
}

/// A change of destination alone cannot cure a source version mismatch.
pub fn choose(state: &mut PatchStateViewModel, mismatch: &mut bool, choice: Choice) {
    let changed = match choice {
        Choice::Script(path) => {
            state.in_place = false;
            std::mem::replace(&mut state.script, path) != state.script
        }
        Choice::Input(path) => {
            std::mem::replace(&mut state.patch_directory, path) != state.patch_directory
        }
        Choice::Output(path) => {
            state.output_directory = path;
            false
        }
        Choice::InPlace(on) => {
            state.in_place = on;
            false
        }
    };
    state.step = 0;
    state.phase.clear();
    state.output.clear();
    state.rolled_back = false;
    state.downloads.clear();
    state.checks.clear();
    state.completed = 0;
    state.total = None;
    if changed {
        *mismatch = false
    }
    if !*mismatch {
        state.error.clear()
    }
}
pub fn validate_selection(script: bool, in_place: bool, output: bool) -> Result<(), String> {
    if script && (in_place || output) {
        return Ok(());
    }
    Err(format!(
        "SHINKI_EMU_PATCH_INVALID_REQUEST: {}",
        tr!("请选择脚本和新的输出目录")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destination_cannot_bypass_version_checks_or_reuse_a_finished_job() {
        let mut state = PatchStateViewModel {
            step: 5,
            output: "old".into(),
            error: "mismatch".into(),
            script: "one".into(),
            ..Default::default()
        };
        let mut mismatch = true;
        choose(&mut state, &mut mismatch, Choice::InPlace(true));
        assert!(mismatch && state.in_place);
        assert_eq!(state.error, "mismatch");
        assert!(state.output.is_empty());
        assert_eq!(state.step, 0);
        choose(&mut state, &mut mismatch, Choice::Script("two".into()));
        assert!(!mismatch && !state.in_place && state.error.is_empty());
        assert!(validate_selection(true, false, false).is_err());
        assert!(validate_selection(false, true, true).is_err());
        assert!(validate_selection(true, true, false).is_ok());
    }
}

pub use shinki_emu_patch_model::{OutputProfile, PatchProgress};

pub fn progress(state: &mut PatchStateViewModel, progress: PatchProgress, cancelled: bool) {
    state.phase = if cancelled {
        tr!("正在取消…").into()
    } else {
        progress.phase
    };
    state.completed = progress.completed;
    state.total = progress.total;

    use shinki_emu_manager_ui_slint::{PatchCheckViewModel, PatchDownloadViewModel, PatchVerify};
    match progress.activity {
        shinki_emu_patch_model::PatchActivity::Phase => {}
        shinki_emu_patch_model::PatchActivity::Download {
            name,
            sha256,
            verification,
        } => {
            let row = PatchDownloadViewModel {
                name,
                sha256,
                completed: progress.completed,
                total: progress.total,
                verify: match verification {
                    shinki_emu_patch_model::PatchVerification::Pending => PatchVerify::Pending,
                    shinki_emu_patch_model::PatchVerification::Ok => PatchVerify::Ok,
                    shinki_emu_patch_model::PatchVerification::Failed => PatchVerify::Failed,
                },
            };
            if let Some(previous) = state
                .downloads
                .iter_mut()
                .find(|previous| previous.name == row.name)
            {
                *previous = row;
            } else if state.downloads.len() < 256 {
                state.downloads.push(row);
            }
        }
        shinki_emu_patch_model::PatchActivity::Check {
            label,
            passed,
            detail,
        } => {
            let row = PatchCheckViewModel {
                label,
                passed,
                detail,
            };
            if let Some(previous) = state
                .checks
                .iter_mut()
                .find(|previous| previous.label == row.label)
            {
                *previous = row;
            } else if state.checks.len() < 256 {
                state.checks.push(row);
            }
        }
    }
}
