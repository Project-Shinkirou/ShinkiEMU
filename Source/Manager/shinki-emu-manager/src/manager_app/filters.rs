use super::*;
use shinki_emu_filter::format4::EffectSource;
use shinki_emu_render::FilterApplyState;
use shinki_emu_manager::{
    FilterApply, FilterChainEdit,
};
use shinki_emu_manager_core::{Anime4kMode, Anime4kNetwork, Anime4kSize, FILTER_DEFAULT_STRENGTH, FILTER_SOURCE_BYTE_LIMIT, FilterSettings, FilterStage};
use shinki_emu_manager_ui_slint::{FilterStageViewModel, FiltersViewModel, tr};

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
        let stages: Vec<_> = self
            .filter_settings
            .stages
            .iter()
            .map(|stage| stage_view(stage_id(stage), Some(stage)))
            .collect();
        let selected = self.filter_selected_stage;
        let fields = if stages.get(selected).is_some_and(|stage| stage.available) {
            filter_fields(&self.filter_settings.stages[selected])?
        } else {
            Vec::new()
        };
        Ok(FiltersViewModel {
            preset: self.filter_preset_id().into(),
            fields,
            selected_stage: if stages.is_empty() {
                -1
            } else {
                selected as i32
            },
            stages,
            choices: BUILTIN_IDS.iter().map(|&id| stage_view(id, None)).collect(),
            source_unavailable_reason: unsupported_reason("external").into(),
        })
    }

    fn filter_preset_id(&self) -> &'static str {
        match self.filter_settings.stages.as_slice() {
            [] => "none",
            [stage] => stage_id(stage),
            _ => "chain",
        }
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
                FilterApplyState::Applied => self.filter_rollback = None,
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
            return Ok(None);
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
        if self.filter_preset_id() == id && !matches!(id, "chain" | "external") {
            return self.model();
        }
        let stage = if id == "none" {
            None
        } else {
            Some(builtin_stage(id)?)
        };
        self.update_filter(
            |settings, selected| {
                settings.stages.clear();
                settings.stages.extend(stage);
                *selected = 0;
                Ok(())
            },
            apply,
        )
    }

    pub(super) fn edit_filter_chain(
        &mut self,
        edit: FilterChainEdit<'_>,
        apply: FilterApply<'_>,
    ) -> Result<ManagerViewModel, String> {
        self.update_filter(
            |settings, selected| {
                let checked = |index| {
                    usize::try_from(index)
                        .ok()
                        .filter(|&i| i < settings.stages.len())
                        .ok_or(INVALID_STAGE)
                };
                match edit {
                    FilterChainEdit::Select(index) => *selected = checked(index)?,
                    FilterChainEdit::Add(preset) => {
                        *selected = settings.stages.len();
                        settings.stages.push(builtin_stage(preset)?);
                    }
                    FilterChainEdit::Remove(index) => {
                        let index = checked(index)?;
                        settings.stages.remove(index);
                        if index < *selected {
                            *selected -= 1;
                        } else {
                            *selected = (*selected).min(settings.stages.len().saturating_sub(1));
                        }
                    }
                    FilterChainEdit::Move { from, to } => {
                        let (from, to) = (checked(from)?, checked(to)?);
                        if from != to {
                            let stage = settings.stages.remove(from);
                            settings.stages.insert(to, stage);
                            *selected = if *selected == from {
                                to
                            } else if from < *selected && *selected <= to {
                                *selected - 1
                            } else if to <= *selected && *selected < from {
                                *selected + 1
                            } else {
                                *selected
                            };
                        }
                    }
                }
                Ok(())
            },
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
                        "filter.scale",
                        FilterStage::Scale { scale }
                        | FilterStage::Lanczos3 { scale }
                        | FilterStage::SharpBilinear { scale }
                        | FilterStage::Fsr1 { scale, .. },
                    ) => {
                        *scale = value;
                    }
                    (
                        "filter.strength",
                        FilterStage::Sharpen { strength }
                        | FilterStage::Fsr1 { strength, .. }
                        | FilterStage::Deband { strength }
                        | FilterStage::Format4 { strength, .. },
                    ) => {
                        *strength = value;
                    }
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
                    _ => return Err(UNKNOWN_FIELD.into()),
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
        self.update_filter(
            |settings, selected| {
                if let Some(stage) = settings.stages.get_mut(*selected) {
                    if let FilterStage::Format4 {
                        strength,
                        parameters,
                        ..
                    } = stage
                    {
                        *strength = FILTER_DEFAULT_STRENGTH;
                        parameters.clear();
                    } else {
                        *stage = builtin_stage(stage_id(stage))?;
                    }
                }
                Ok(())
            },
            apply,
        )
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
    let field = |key: &str, label: &str, value: f32, range: (f32, f32, f32)| ConfigFieldViewModel {
        key: key.into(),
        label: label.into(),
        kind: "float".into(),
        value: value.to_string(),
        display_value: value.to_string(),
        min: range.0.into(),
        max: range.1.into(),
        step: range.2.into(),
        ..ConfigFieldViewModel::default()
    };
    let strength_field = |strength| {
        field(
            "filter.strength",
            tr!("锐化强度"),
            strength,
            (0.0, 1.0, 0.05),
        )
    };
    Ok(match stage {
        FilterStage::Scale { scale }
        | FilterStage::Lanczos3 { scale }
        | FilterStage::SharpBilinear { scale } => {
            vec![field(
                "filter.scale",
                tr!("缩放倍率"),
                *scale,
                (1.0, 4.0, 0.25),
            )]
        }
        FilterStage::Sharpen { strength } => vec![strength_field(*strength)],
        FilterStage::Fsr1 { scale, strength } => vec![
            field("filter.scale", tr!("缩放倍率"), *scale, (1.0, 4.0, 0.25)),
            strength_field(*strength),
        ],
        FilterStage::Deband { strength } => vec![field(
            "filter.strength",
            tr!("去色带强度"),
            *strength,
            (0.0, 1.0, 0.05),
        )],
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
        _ => Vec::new(),
    })
}

fn unsupported_reason(id: &str) -> &'static str {
    if matches!(id, "scale" | "sharpen" | "anime4k" | "external") {
        if cfg!(target_env = "ohos") {
            return tr!("找不到 DXC，无法编译 HLSL 滤镜。");
        }
        // The compiler path is fixed for this process. A present library is
        // only a prerequisite; shader validation and activation still run.
        static DXC_PRESENT: std::sync::LazyLock<bool> =
            std::sync::LazyLock::new(|| shinki_emu_manager::filter_platform::configured_dxc_path().is_file());
        if !*DXC_PRESENT {
            return tr!("找不到 DXC，无法编译 HLSL 滤镜。");
        }
    }
    ""
}

fn stage_view(id: &str, stage: Option<&FilterStage>) -> FilterStageViewModel {
    let mut reason = unsupported_reason(id);
    let label = match (id, stage) {
        ("scale", _) => tr!("平滑放大"),
        ("sharpen", _) => tr!("锐化"),
        ("lanczos3", _) => "Lanczos3",
        ("scale2x", _) => "Scale2x",
        ("anime4k_restore_s", _) => tr!("Anime4K 修复 (S)"),
        ("anime4k_restore_m", _) => tr!("Anime4K 修复 (M)"),
        ("anime4k_restore_l", _) => tr!("Anime4K 修复 (L)"),
        ("anime4k_restore_vl", _) => tr!("Anime4K 修复 (VL)"),
        ("anime4k_upscale_s", _) => tr!("Anime4K 2× 放大 (S)"),
        ("anime4k_upscale_m", _) => tr!("Anime4K 2× 放大 (M)"),
        ("anime4k_upscale_l", _) => tr!("Anime4K 2× 放大 (L)"),
        ("anime4k_upscale_vl", _) => tr!("Anime4K 2× 放大 (VL)"),
        ("anime4k_denoise_s", _) => tr!("Anime4K 降噪 + 2× 放大 (S)"),
        ("anime4k_denoise_m", _) => tr!("Anime4K 降噪 + 2× 放大 (M)"),
        ("anime4k_denoise_l", _) => tr!("Anime4K 降噪 + 2× 放大 (L)"),
        ("anime4k_denoise_vl", _) => tr!("Anime4K 降噪 + 2× 放大 (VL)"),
        ("anime4k_mode_a", _) => tr!("Anime4K 模式 A"),
        ("anime4k_mode_b", _) => tr!("Anime4K 模式 B"),
        ("anime4k_mode_c", _) => tr!("Anime4K 模式 C"),
        ("xbrz2x", _) => "xBRZ 2×",
        ("realesr2x", _) => "Real-ESRGAN AnimeVideo v3 2×",
        ("xbrz3x", _) => "xBRZ 3×",
        ("realesr3x", _) => "Real-ESRGAN AnimeVideo v3 3×",
        ("xbrz4x", _) => "xBRZ 4×",
        ("realesr4x", _) => "Real-ESRGAN AnimeVideo v3 4×",
        ("fsr1", _) => "AMD FSR 1.0",
        ("deband", _) => tr!("去色带"),
        ("sharp_bilinear", _) => tr!("锐利双线性"),
        ("anime4k_original_restore", _) => tr!("原版 Anime4K 修复"),
        ("anime4k_original_x2", _) => tr!("原版 Anime4K 修复 + 2× 放大"),
        ("anime4k", _) => tr!("Magpie Anime4K 2×（旧版）"),
        (
            "external",
            Some(FilterStage::Format4 {
                source, disabled, ..
            }),
        ) => {
            if *disabled {
                reason = tr!("此滤镜已停用。");
            }
            // Only the optional display name is needed here; the renderer
            // validates the format, and field extraction parses the selected stage.
            source
                .lines()
                .map(str::trim)
                .find_map(|line| line.strip_prefix("//!SORT_NAME "))
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| tr!("外部 HLSL 效果"))
        }
        ("invalid_scale", _) => tr!("无效的缩放倍率"),
        _ => unreachable!("unknown stage id {id}"),
    };
    FilterStageViewModel {
        id: id.into(),
        label: label.into(),
        available: reason.is_empty(),
        unavailable_reason: reason.into(),
    }
}

fn builtin_stage(id: &str) -> Result<FilterStage, String> {
    Ok(match id {
        "scale" => FilterStage::Scale { scale: 1.0 },
        "sharpen" => FilterStage::Sharpen {
            strength: FILTER_DEFAULT_STRENGTH,
        },
        "anime4k" => FilterStage::LegacyAnime4k,
        "lanczos3" => FilterStage::Lanczos3 { scale: 2.0 },
        "scale2x" => FilterStage::Scale2x,
        "anime4k_restore_s" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::S,
        },
        "anime4k_restore_m" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::M,
        },
        "anime4k_restore_l" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::L,
        },
        "anime4k_restore_vl" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::Vl,
        },
        "anime4k_upscale_s" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::S,
        },
        "anime4k_upscale_m" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::M,
        },
        "anime4k_upscale_l" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::L,
        },
        "anime4k_upscale_vl" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::Vl,
        },
        "anime4k_denoise_s" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::S,
        },
        "anime4k_denoise_m" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::M,
        },
        "anime4k_denoise_l" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::L,
        },
        "anime4k_denoise_vl" => FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::Vl,
        },
        "anime4k_mode_a" => FilterStage::Anime4kMode {
            mode: Anime4kMode::A,
        },
        "anime4k_mode_b" => FilterStage::Anime4kMode {
            mode: Anime4kMode::B,
        },
        "anime4k_mode_c" => FilterStage::Anime4kMode {
            mode: Anime4kMode::C,
        },
        "xbrz2x" => FilterStage::Xbrz { scale: 2 },
        "realesr2x" => FilterStage::RealEsrAnimeVideoV3 {
            scale: 2,
            model_path: None,
        },
        "xbrz3x" => FilterStage::Xbrz { scale: 3 },
        "realesr3x" => FilterStage::RealEsrAnimeVideoV3 {
            scale: 3,
            model_path: None,
        },
        "xbrz4x" => FilterStage::Xbrz { scale: 4 },
        "realesr4x" => FilterStage::RealEsrAnimeVideoV3 {
            scale: 4,
            model_path: None,
        },
        "fsr1" => FilterStage::Fsr1 {
            scale: 2.0,
            strength: FILTER_DEFAULT_STRENGTH,
        },
        "deband" => FilterStage::Deband {
            strength: FILTER_DEFAULT_STRENGTH,
        },
        "sharp_bilinear" => FilterStage::SharpBilinear { scale: 2.0 },
        "anime4k_original_restore" => FilterStage::Anime4kOriginalRestore,
        "anime4k_original_x2" => FilterStage::Anime4kOriginalX2,
        _ => return Err("SHINKI_EMU_FILTER_PRESET_UNSUPPORTED".into()),
    })
}

fn stage_id(stage: &FilterStage) -> &'static str {
    match stage {
        FilterStage::Scale { .. } => "scale",
        FilterStage::Sharpen { .. } => "sharpen",
        FilterStage::LegacyAnime4k => "anime4k",
        FilterStage::Lanczos3 { .. } => "lanczos3",
        FilterStage::Scale2x => "scale2x",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::S,
        } => "anime4k_restore_s",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::M,
        } => "anime4k_restore_m",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::L,
        } => "anime4k_restore_l",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::Vl,
        } => "anime4k_restore_vl",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::S,
        } => "anime4k_upscale_s",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::M,
        } => "anime4k_upscale_m",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::L,
        } => "anime4k_upscale_l",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Upscale,
            size: Anime4kSize::Vl,
        } => "anime4k_upscale_vl",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::S,
        } => "anime4k_denoise_s",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::M,
        } => "anime4k_denoise_m",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::L,
        } => "anime4k_denoise_l",
        FilterStage::Anime4kCnn {
            network: Anime4kNetwork::UpscaleDenoise,
            size: Anime4kSize::Vl,
        } => "anime4k_denoise_vl",
        FilterStage::Anime4kMode {
            mode: Anime4kMode::A,
        } => "anime4k_mode_a",
        FilterStage::Anime4kMode {
            mode: Anime4kMode::B,
        } => "anime4k_mode_b",
        FilterStage::Anime4kMode {
            mode: Anime4kMode::C,
        } => "anime4k_mode_c",
        FilterStage::Xbrz { scale: 2 } => "xbrz2x",
        FilterStage::RealEsrAnimeVideoV3 { scale: 2, .. } => "realesr2x",
        FilterStage::Xbrz { scale: 3 } => "xbrz3x",
        FilterStage::RealEsrAnimeVideoV3 { scale: 3, .. } => "realesr3x",
        FilterStage::Xbrz { scale: 4 } => "xbrz4x",
        FilterStage::RealEsrAnimeVideoV3 { scale: 4, .. } => "realesr4x",
        FilterStage::Fsr1 { .. } => "fsr1",
        FilterStage::Deband { .. } => "deband",
        FilterStage::SharpBilinear { .. } => "sharp_bilinear",
        FilterStage::Xbrz { .. } | FilterStage::RealEsrAnimeVideoV3 { .. } => "invalid_scale",
        FilterStage::Anime4kOriginalRestore => "anime4k_original_restore",
        FilterStage::Anime4kOriginalX2 => "anime4k_original_x2",
        FilterStage::Format4 { .. } => "external",
    }
}
