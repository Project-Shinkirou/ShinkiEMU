use super::*;
use shinki_emu_manager_ui_slint::ChoiceViewModel;

impl ShinkiEmuManagerController {
    pub(super) fn engine_label(&self, family_id: &str) -> String {
        shinki_emu_manager_core::engine_families::label(family_id)
            .unwrap_or(family_id)
            .to_owned()
    }

    pub(super) fn emulator_label(&self, plugin_id: &str) -> String {
        let Some((package, _)) = self.registry.installed().resolve(plugin_id) else {
            return plugin_id.to_owned();
        };
        let name = self
            .registry
            .descriptor(plugin_id)
            .map_or(package.runtime.display_name.as_str(), |core| {
                core.display_name.as_str()
            });
        let version = package.identity.as_ref().map_or_else(
            || package.version.clone(),
            shinki_emu_metadata::CoreIdentity::display_version,
        );
        if package.runtime.implementations.len() > 1 {
            format!("{name} ({plugin_id}) · {version}")
        } else {
            format!("{name} · {version}")
        }
    }

    pub(super) fn appearance_view(&self) -> AppearanceViewModel {
        AppearanceViewModel {
            theme_mode: self.appearance.theme_mode.clone(),
            density: self.appearance.density.clone(),
            cover_size: self.appearance.cover_size.clone(),
            view_mode: self.appearance.view_mode.clone(),
            reduce_motion: self.appearance.reduce_motion,
            cover_badges: self.appearance.cover_badges,
            language: self.appearance.language.clone(),
        }
    }

    pub(super) fn emulator_choices(&self, game_id: &str) -> Vec<ChoiceViewModel> {
        self.probe_selection_for_game(game_id)
            .unwrap_or_default()
            .iter()
            .map(|choice| ChoiceViewModel {
                id: choice.plugin_id.clone(),
                label: self.emulator_label(&choice.plugin_id),
            })
            .collect()
    }
}

pub(super) fn binding_views(
    mapping: &shinki_emu_manager_core::InputMapping,
) -> Vec<GamepadBindingViewModel> {
    GamepadInput::DISPLAY_ORDER
        .iter()
        .map(|button| GamepadBindingViewModel {
            id: button.as_str().into(),
            label: button.label().into(),
            key: mapping.gamepad.get(button).cloned().unwrap_or_default(),
        })
        .collect()
}
