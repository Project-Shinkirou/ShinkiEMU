use super::*;
use shinki_emu_filter::format4::EffectSource;
use shinki_emu_manager::{FilterApply, FilterChainEdit};
use shinki_emu_manager_core::{
    FILTER_DEFAULT_STRENGTH, FILTER_SOURCE_BYTE_LIMIT, FilterSettings, FilterStage,
};
use shinki_emu_manager_domain::effects::{edit_chain, preset_id, project_chain, reset, set_preset};
use shinki_emu_manager_ui_slint::{FiltersViewModel, tr};
use shinki_emu_render::FilterApplyState;

const UNKNOWN_FIELD: &str = "SHINKI_EMU_FILTER_CONFIG_FIELD_UNKNOWN";
const INVALID_STAGE: &str = "SHINKI_EMU_FILTER_STAGE_INDEX";

const BUILTIN_IDS: &[&str] = &[
    "scale",
    "sharpen",
    "lanczos3",
    "scale2x",
    "anime4k_restore_s",
    "anime4k_restore_m",
    "anime4k_restore_l",
    "anime4k_restore_vl",
    "anime4k_upscale_s",
    "anime4k_upscale_m",
    "anime4k_upscale_l",
    "anime4k_upscale_vl",
    "anime4k_denoise_s",
    "anime4k_denoise_m",
    "anime4k_denoise_l",
    "anime4k_denoise_vl",
    "anime4k_mode_a",
    "anime4k_mode_b",
    "anime4k_mode_c",
    "xbrz2x",
    "cugan2x",
    "cugan2x_conservative",
    "cugan4x",
    "artcnn16",
    "artcnn32",
    "realesr2x",
    "xbrz3x",
    "realesr3x",
    "xbrz4x",
    "realesr4x",
    "fsr1",
    "deband",
    "sharp_bilinear",
    "anime4k_original_restore",
    "anime4k_original_x2",
    "anime4k",
];

impl ShinkiEmuManagerController {
    pub(super) fn filter_view(&self) -> Result<FiltersViewModel, String> {
        project_chain(
            &self.filter_settings,
            self.filter_selected_stage,
            self.filter_previous.is_some() && self.filter_rollback.is_none(),
            BUILTIN_IDS,
            unsupported_reason,
            filter_fields,
        )
    }

    /// Prepare a candidate before saving it. Keep the last accepted settings
    /// until the renderer confirms the pending chain's first dispatch.
    fn update_filter(
        &mut self,
        change: impl FnOnce(&mut FilterSettings, &mut usize) -> Result<(), String>,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        let mut candidate = self.filter_settings.clone();
        let mut selected = self.filter_selected_stage;
        change(&mut candidate, &mut selected)?;
        if candidate != self.filter_settings {
            candidate.validate()?;
            let state = apply(&candidate)?;
            if let Err(error) = self.library.save_filter_settings(&candidate) {
                return Err(match apply(&self.filter_settings) {
                    Ok(_) => error.to_string(),
                    Err(rollback) => format!("{error}; {rollback}"),
                });
            }
            let previous = std::mem::replace(&mut self.filter_settings, candidate);
            match state {
                FilterApplyState::Applied => {
                    self.filter_previous = self
                        .filter_rollback
                        .take()
                        .or(Some((previous, self.filter_selected_stage)));
                }
                FilterApplyState::Deferred => {
                    self.filter_rollback
                        .get_or_insert((previous, self.filter_selected_stage));
                }
            }
        }
        self.filter_selected_stage = selected;
        self.model()
    }

    pub(super) fn finish_filter_activation(
        &mut self,
        accepted: bool,
    ) -> Result<Option<ManagerViewModel>, String> {
        let Some((previous, selected)) = self.filter_rollback.take() else {
            return Ok(None);
        };
        if accepted {
            self.filter_previous = Some((previous, selected));
            return self.model().map(Some);
        }
        self.filter_settings = previous;
        self.filter_selected_stage = selected;
        self.library
            .save_filter_settings(&self.filter_settings)
            .map_err(|error| error.to_string())?;
        self.model().map(Some)
    }

    pub(super) fn set_filter_preset(
        &mut self,
        id: &str,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        if preset_id(&self.filter_settings) == id && !matches!(id, "chain" | "external") {
            return self.model();
        }
        self.update_filter(
            |settings, selected| set_preset(settings, selected, id),
            apply,
        )
    }

    pub(super) fn edit_filter_chain(
        &mut self,
        edit: FilterChainEdit<'_>,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        // Restore through the normal validation, renderer and persistence path.
        // Never present an unconfirmed GPU candidate as a successful edit.
        let restore = if matches!(&edit, FilterChainEdit::Restore) && self.filter_rollback.is_none()
        {
            self.filter_previous.clone()
        } else {
            None
        };
        self.update_filter(
            |settings, selected| edit_chain(settings, selected, edit, restore),
            apply,
        )
    }

    pub(super) fn set_filter_parameter(
        &mut self,
        key: &str,
        value: &str,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        let value: f32 = value
            .trim()
            .parse()
            .map_err(|_| "SHINKI_EMU_FILTER_PARAMETER")?;
        self.update_filter(
            |settings, selected| {
                match (
                    key,
                    settings.stages.get_mut(*selected).ok_or(INVALID_STAGE)?,
                ) {
                    (
                        key,
                        FilterStage::Format4 {
                            parameters, source, ..
                        },
                    ) => {
                        let name = key.strip_prefix("parameter.").ok_or(UNKNOWN_FIELD)?;
                        let effect =
                            EffectSource::parse(source).map_err(|error| error.to_string())?;
                        let parameter = effect
                            .parameters
                            .iter()
                            .find(|parameter| parameter.name == name)
                            .ok_or(UNKNOWN_FIELD)?;
                        if !(parameter.min..=parameter.max).contains(&value) {
                            return Err("SHINKI_EMU_FILTER_PARAMETER_RANGE".into());
                        }
                        parameters.insert(name.into(), value);
                    }
                    (key, stage) => {
                        shinki_emu_manager_domain::effects::set_parameter(stage, key, value)?
                    }
                }
                Ok(())
            },
            apply,
        )
    }

    pub(super) fn reset_filter_parameters(
        &mut self,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        self.update_filter(|settings, selected| reset(settings, *selected), apply)
    }

    pub(super) fn load_filter_source(
        &mut self,
        path: &Path,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        use std::io::Read;
        let file = fs::File::open(path).map_err(|_| "SHINKI_EMU_FILTER_SOURCE_OPEN")?;
        let mut bytes = Vec::new();
        file.take(FILTER_SOURCE_BYTE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "SHINKI_EMU_FILTER_SOURCE_READ")?;
        if bytes.len() > FILTER_SOURCE_BYTE_LIMIT {
            return Err("SHINKI_EMU_FILTER_SOURCE_SIZE".into());
        }
        let source = String::from_utf8(bytes).map_err(|_| "SHINKI_EMU_FILTER_SOURCE_UTF8")?;
        self.update_filter(
            |settings, selected| {
                *selected = settings.stages.len();
                settings.stages.push(FilterStage::Format4 {
                    source,
                    strength: FILTER_DEFAULT_STRENGTH,
                    parameters: BTreeMap::new(),
                    disabled: false,
                });
                Ok(())
            },
            apply,
        )
    }
}

fn filter_fields(stage: &FilterStage) -> Result<Vec<ConfigFieldViewModel>, String> {
    use shinki_emu_manager_domain::effects::{field, strength_field};
    Ok(match stage {
        FilterStage::Format4 {
            source,
            strength,
            parameters,
            ..
        } => {
            let effect = EffectSource::parse(source).map_err(|error| error.to_string())?;
            let mut fields = Vec::with_capacity(1 + effect.parameters.len());
            fields.push(strength_field(*strength));
            for parameter in effect.parameters {
                let value = parameters
                    .get(&parameter.name)
                    .copied()
                    .unwrap_or(parameter.default);
                fields.push(field(
                    &format!("parameter.{}", parameter.name),
                    &parameter.label,
                    value,
                    (parameter.min, parameter.max, parameter.step),
                ));
            }
            fields
        }
        _ => shinki_emu_manager_domain::effects::builtin_fields(stage),
    })
}

fn unsupported_reason(id: &str) -> &'static str {
    if matches!(id, "scale" | "sharpen" | "anime4k" | "external") {
        if cfg!(target_env = "ohos") {
            return tr!("找不到 DXC，无法编译 HLSL 滤镜。");
        }
        // The compiler path is fixed for this process. A present library is
        // only a prerequisite; shader validation and activation still run.
        static DXC_PRESENT: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
            shinki_emu_manager::filter_platform::configured_dxc_path().is_file()
        });
        if !*DXC_PRESENT {
            return tr!("找不到 DXC，无法编译 HLSL 滤镜。");
        }
    }
    ""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_uses_only_accepted_filters_and_preserves_selection() {
        let root = tempfile::tempdir().unwrap();
        let mut app = ShinkiEmuManagerController::open_library(
            root.path().join("manager"),
            FrameMailbox::new(),
            Vec::new(),
        )
        .unwrap();
        let mut apply = |_: &FilterSettings| Ok(FilterApplyState::Applied);
        let mut defer = |_: &FilterSettings| Ok(FilterApplyState::Deferred);
        app.set_filter_preset("scale", &mut apply).unwrap();
        app.edit_filter_chain(FilterChainEdit::Add("sharpen"), &mut apply)
            .unwrap();
        let accepted = app.filter_settings.clone();
        assert_eq!(app.filter_selected_stage, 1);
        app.set_filter_preset("none", &mut defer).unwrap();
        assert!(!app.filter_view().unwrap().can_restore);
        app.finish_filter_activation(false).unwrap();
        assert_eq!(app.filter_settings, accepted);
        assert_eq!(app.filter_selected_stage, 1);
        app.set_filter_preset("none", &mut defer).unwrap();
        app.finish_filter_activation(true).unwrap();
        assert!(app.filter_view().unwrap().can_restore);
        app.edit_filter_chain(FilterChainEdit::Restore, &mut apply)
            .unwrap();
        assert_eq!(app.filter_settings, accepted);
        assert_eq!(app.filter_selected_stage, 1);
    }
}
