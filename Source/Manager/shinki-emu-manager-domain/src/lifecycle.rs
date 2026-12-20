//! Host-independent launch gates, settings conversion and input bindings.
use super::*;
use shinki_emu_manager_ui_slint::{Appearance, AppearanceViewModel, GamepadBindingViewModel, tr};

pub fn ready(
    patching: bool,
    idle: impl FnOnce() -> Result<(), String>,
    initializing: bool,
) -> Result<(), String> {
    if patching {
        return Err(format!(
            "SHINKI_EMU_PATCH_INVALID_REQUEST: {}",
            tr!("文件补丁转换或导入期间不能启动游戏")
        ));
    }

    idle()?;
    if initializing {
        return Err("SHINKI_EMU_FAMILY_INITIALIZING".into());
    }
    Ok(())
}
pub fn check_binding(
    candidate: &Candidate,
    plugin: Option<&str>,
    family: Option<&str>,
    available: bool,
    installed: bool,
) -> Result<(), String> {
    if !available {
        return Err("SHINKI_EMU_CORE_MISSING".into());
    }
    if !installed || plugin != Some(&candidate.plugin_id) || family != Some(&candidate.family_id) {
        return Err("SHINKI_EMU_FAMILY_BINDING_MISMATCH".into());
    }
    Ok(())
}

pub fn appearance_settings(appearance: &Appearance) -> AppearanceSettings {
    shinki_emu_manager_core::AppearanceSettings {
        theme_mode: appearance.theme_mode.to_string(),
        density: appearance.density.to_string(),
        cover_size: appearance.cover_size.to_string(),
        view_mode: appearance.view_mode.to_string(),
        reduce_motion: appearance.reduce_motion,
        cover_badges: appearance.cover_badges,
        language: appearance.language.to_string(),
    }
}
pub fn appearance_view(settings: &AppearanceSettings) -> AppearanceViewModel {
    AppearanceViewModel {
        theme_mode: settings.theme_mode.clone(),
        density: settings.density.clone(),
        cover_size: settings.cover_size.clone(),
        view_mode: settings.view_mode.clone(),
        reduce_motion: settings.reduce_motion,
        cover_badges: settings.cover_badges,
        language: settings.language.clone(),
    }
}
pub fn binding_views(
    mapping: &shinki_emu_manager_core::InputMapping,
) -> Vec<GamepadBindingViewModel> {
    GamepadInput::DISPLAY_ORDER
        .iter()
        .map(|button| GamepadBindingViewModel {
            id: button.as_str().into(),
            label: button.label().into(),
            key: mapping.gamepad.get(button).cloned().unwrap_or_default(),
        })
        .chain(InputMapping::sources().map(|id| {
            let label = match id.as_str() {
                "pointer.primary" => tr!("鼠标左键").to_string(),
                "pointer.secondary" => tr!("鼠标右键").to_string(),
                "pointer.middle" => tr!("鼠标中键").to_string(),
                _ => format!("⌨  {}", id.trim_start_matches("key.").to_ascii_uppercase()),
            };
            GamepadBindingViewModel {
                key: mapping.remap.get(&id).cloned().unwrap_or_default(),
                label,
                id,
            }
        }))
        .collect()
}

pub fn bind(
    mapping: &mut shinki_emu_manager_core::InputMapping,
    button: &str,
    key: &str,
) -> Result<(), String> {
    if InputMapping::sources().any(|s| s == button) {
        if key.is_empty() || button.strip_prefix("key.") == Some(key) {
            mapping.remap.remove(button);
        } else if input_key_code(key).is_some() {
            mapping.remap.insert(button.into(), key.into());
        } else {
            return Err("SHINKI_EMU_INPUT_KEY_INVALID".into());
        }
        return Ok(());
    }
    let button = GamepadInput::parse(button)
        .ok_or_else(|| "SHINKI_EMU_GAMEPAD_BUTTON_INVALID".to_owned())?;
    if key.is_empty() {
        mapping.gamepad.remove(&button);
    } else if input_key_code(key).is_some() {
        mapping.gamepad.insert(button, key.into());
    } else {
        return Err("SHINKI_EMU_INPUT_KEY_INVALID".into());
    }
    Ok(())
}

pub fn set_deadzone(mapping: &mut InputMapping, deadzone: &str) -> Result<(), String> {
    mapping.deadzone =
        GamepadDeadzone::parse(deadzone).ok_or("SHINKI_EMU_INPUT_DEADZONE_INVALID")?;
    Ok(())
}
pub fn reset_bindings(mapping: &mut InputMapping) -> Result<(), String> {
    mapping.remap.clear();
    mapping.gamepad = default_vn_preset().gamepad;
    Ok(())
}
pub fn installed_choices(hits: &[EngineDetection], installed: &[RuntimeRelease]) -> Vec<Candidate> {
    choices(
        installed
            .iter()
            .flat_map(|e| e.runtime.implementations.iter().map(|i| (&e.runtime, i))),
        hits,
    )
}
/// Preserve an explicit selection while it exists. Replacement is a host
/// capability because a patch receipt may pin a particular implementation.
pub fn select_candidate<'a>(
    choices: &'a [Candidate],
    saved: Option<&str>,
    family: Option<&str>,
    available: impl FnOnce(&str) -> bool,
    replacement: impl FnOnce() -> Option<&'a Candidate>,
) -> Option<&'a Candidate> {
    match saved {
        Some(id) if !available(id) => replacement(),
        Some(id) => choices
            .iter()
            .find(|c| id == c.plugin_id && family == Some(&c.family_id)),
        None => choices.first(),
    }
}
pub fn resolve_installed<'a>(
    choices: &'a [Candidate],
    installed: &[RuntimeRelease],
    saved: Option<&str>,
    family: Option<&str>,
) -> Option<&'a Candidate> {
    select_candidate(
        choices,
        saved,
        family,
        |id| {
            installed
                .iter()
                .any(|r| r.runtime.implementations.iter().any(|i| i.plugin_id == id))
        },
        || choices.iter().find(|c| family == Some(&c.family_id)),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_bindings_and_inactive_cores_cannot_launch() {
        let c = Candidate {
            plugin_id: "p".into(),
            family_id: "f".into(),
        };
        assert!(check_binding(&c, Some("p"), Some("f"), true, true).is_ok());
        assert!(check_binding(&c, Some("q"), Some("f"), true, true).is_err());
        assert!(check_binding(&c, Some("p"), Some("x"), true, true).is_err());
        assert!(check_binding(&c, Some("p"), Some("f"), true, false).is_err());
        assert!(ready(false, || Err("busy".into()), false).is_err());
    }
}

pub fn history_row(
    session: &PlaySessionRecord,
    local_time_label: impl FnOnce(i64) -> String,
) -> shinki_emu_manager_ui_slint::PlaySessionViewModel {
    shinki_emu_manager_ui_slint::PlaySessionViewModel {
        started: local_time_label(session.start_unix_ms),
        duration: human_duration(session.duration_ms),
        ended_by: match session.ended_by {
            Some(PlaySessionEndReason::Leave) => tr!("返回游戏库").into(),
            Some(PlaySessionEndReason::Finished) => tr!("游戏已结束").into(),
            Some(PlaySessionEndReason::Shutdown) => tr!("关闭程序").into(),
            Some(PlaySessionEndReason::Crash) => tr!("异常结束").into(),
            None => tr!("进行中").into(),
        },
    }
}

pub fn game_settings_view(
    game: &GameRecord,
    choices: Vec<shinki_emu_manager_ui_slint::ChoiceViewModel>,
    selected: Option<&str>,
    mapping: Option<&InputMapping>,
) -> shinki_emu_manager_ui_slint::GameSettingsViewModel {
    shinki_emu_manager_ui_slint::GameSettingsViewModel {
        game_id: game.game_id.clone(),
        title: game.display_title().into(),
        emulator_choices: choices,
        emulator_id: selected.unwrap_or_default().into(),
        input_override: mapping.is_some(),
        bindings: mapping.map(binding_views).unwrap_or_default(),
        ..Default::default()
    }
}

pub fn engine_action(
    control: u32,
    label: &str,
    icon: u32,
) -> shinki_emu_manager_ui_slint::EngineActionViewModel {
    shinki_emu_manager_ui_slint::EngineActionViewModel {
        control: control as i32,
        label: label.into(),
        icon: menu_icon_name(icon).into(),
    }
}
fn menu_icon_name(icon: u32) -> &'static str {
    match icon {
        shinki_emu_abi::MENU_ICON_QUICK_SAVE => "quick-save",
        shinki_emu_abi::MENU_ICON_QUICK_LOAD => "quick-load",
        shinki_emu_abi::MENU_ICON_SAVE => "save",
        shinki_emu_abi::MENU_ICON_LOAD => "load",
        shinki_emu_abi::MENU_ICON_AUTO => "auto",
        shinki_emu_abi::MENU_ICON_SKIP => "skip",
        shinki_emu_abi::MENU_ICON_BACKLOG => "backlog",
        shinki_emu_abi::MENU_ICON_SETTINGS => "settings",
        _ => "generic",
    }
}

#[test]
fn key_and_pointer_rules_preserve_old_profiles_and_ignore_invalid_edits() {
    let mut mapping = InputMapping::default();
    bind(&mut mapping, "key.x", "enter").unwrap();
    bind(&mut mapping, "pointer.secondary", "x").unwrap();
    assert_eq!(mapping.remapped("pointer.secondary"), input_key_code("x"));
    assert!(bind(&mut mapping, "pointer.secondary", "bogus").is_err());
    assert!(bind(&mut mapping, "key.bogus", "x").is_err());
    assert_eq!(mapping.remapped("key.x"), input_key_code("enter"));
    bind(&mut mapping, "key.x", "x").unwrap();
    assert!(mapping.remapped("key.x").is_none());
    let encoded = serde_json::to_string(&mapping).unwrap();
    let mut restored: InputMapping = serde_json::from_str(&encoded).unwrap();
    reset_bindings(&mut restored).unwrap();
    assert_eq!(restored, InputMapping::default());
}
