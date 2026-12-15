use super::*;
use shinki_emu_manager_ui_slint::ChoiceViewModel;

impl ShinkiEmuManagerController {
    pub(super) fn engine_label(&self, family_id: &str) -> String {
        shinki_emu_probe::engine_families::label(family_id)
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
        shinki_emu_manager_domain::lifecycle::appearance_view(&self.appearance)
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

pub(super) use shinki_emu_manager_domain::lifecycle::binding_views;
