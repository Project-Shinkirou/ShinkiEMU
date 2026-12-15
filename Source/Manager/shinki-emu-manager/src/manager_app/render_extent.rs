use super::*;
use shinki_emu_manager_core::{GameSettings,RenderPreference,SurfaceRecord};
use shinki_emu_manager_ui_slint::RenderViewModel;

pub(super) fn render_default_key(plugin_id: &str) -> String {
    format!("render.default.{plugin_id}")
}

pub(super) use shinki_emu_manager_domain::render::{resolve_render_extent,render_view,validate_for};

impl ShinkiEmuManagerController {
    pub(super) fn emulator_render_default(
        &self,
        plugin_id: &str,
    ) -> Result<Option<RenderPreference>, String> {
        self.library
            .app_state::<RenderPreference>(&render_default_key(plugin_id))
            .map_err(|error| error.to_string())
    }

    /// Game preference, then the emulator default, then the game viewport.
    pub(super) fn effective_render_preference(
        &self,
        plugin_id: &str,
        settings: &GameSettings,
    ) -> Result<RenderPreference, String> {
        match settings.render {
            Some(pref) => Ok(pref),
            None => Ok(self
                .emulator_render_default(plugin_id)?
                .unwrap_or(RenderPreference::Adaptive)),
        }
    }

    pub(super) fn set_render_preference(
        &mut self,
        game_id: &str,
        pref: Option<RenderPreference>,
    ) -> Result<ManagerViewModel, String> {
        self.ensure_no_session()?;
        if let Some(pref) = &pref {
            match self.selected_emulator(game_id)? {
                Some(plugin_id) => {
                    let descriptor = self
                        .registry
                        .descriptor(&plugin_id)
                        .ok_or("SHINKI_EMU_CORE_CONFIGURATION_REQUIRED")?;
                    validate_for(descriptor.render.as_ref(), pref)?;
                }
                None => pref.validate()?,
            }
        }
        let mut settings = self
            .library
            .game_settings(game_id)
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        settings.render = pref;
        self.library
            .set_game_settings(game_id, &settings)
            .map_err(|error| error.to_string())?;
        self.model()
    }

    pub(super) fn set_emulator_render_default(
        &mut self,
        plugin_id: &str,
        pref: RenderPreference,
    ) -> Result<ManagerViewModel, String> {
        self.ensure_no_session()?;
        let descriptor = self
            .registry
            .descriptor(plugin_id)
            .ok_or("SHINKI_EMU_FAMILY_PROVIDER_MISSING")?;
        validate_for(descriptor.render.as_ref(), &pref)?;
        self.library
            .set_app_state(&render_default_key(plugin_id), &pref)
            .map_err(|error| error.to_string())?;
        self.model()
    }

    pub(super) fn game_render_view(&self, game_id: &str) -> Result<RenderViewModel, String> {
        let settings = self
            .library
            .game_settings(game_id)
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        let support = self
            .selected_emulator(game_id)?
            .and_then(|plugin_id| self.registry.descriptor(&plugin_id))
            .and_then(|descriptor| descriptor.render.as_ref());
        Ok(render_view(
            support,
            settings.render.as_ref(),
            settings.last_surface.as_ref(),
            true,
        ))
    }

    pub(super) fn emulator_render_view(&self, plugin_id: &str) -> Result<RenderViewModel, String> {
        let support = self
            .registry
            .descriptor(plugin_id)
            .and_then(|descriptor| descriptor.render.as_ref());
        Ok(render_view(
            support,
            self.emulator_render_default(plugin_id)?.as_ref(),
            None,
            false,
        ))
    }

    pub(super) fn record_last_surface(
        &mut self,
        game_id: &str,
        surface: SurfaceRecord,
    ) -> Result<(), String> {
        let mut settings = self
            .library
            .game_settings(game_id)
            .map_err(|error| error.to_string())?
            .unwrap_or_default();
        settings.last_surface = Some(surface);
        self.library
            .set_game_settings(game_id, &settings)
            .map_err(|error| error.to_string())
    }
}
