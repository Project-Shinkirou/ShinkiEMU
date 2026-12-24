//! Portable filter-chain edits and Manager presentation. Each graphics backend
//! advertises only the effects it can dispatch.
use shinki_emu_manager_core::{Anime4kMode, Anime4kNetwork, Anime4kSize, FILTER_DEFAULT_STRENGTH};
pub use shinki_emu_manager_core::{FilterSettings, FilterStage};
use shinki_emu_manager_ui_slint::{ConfigFieldViewModel, FilterStageViewModel, tr};
const INVALID_STAGE: &str = "SHINKI_EMU_FILTER_STAGE_INDEX";
/// Zero-based indices in the user-visible chain, before backend expansion.
pub enum FilterChainEdit<'a> {
    Restore,
    Select(i32),
    Add(&'a str),
    Remove(i32),
    Move { from: i32, to: i32 },
}

pub fn edit_chain(
    settings: &mut FilterSettings,
    selected: &mut usize,
    edit: FilterChainEdit,
    restore: Option<(FilterSettings, usize)>,
) -> Result<(), String> {
    let checked = |index| {
        usize::try_from(index)
            .ok()
            .filter(|&i| i < settings.stages.len())
            .ok_or(INVALID_STAGE)
    };
    match edit {
        FilterChainEdit::Restore => {
            let (previous, index) = restore.ok_or(INVALID_STAGE)?;
            *settings = previous;
            *selected = index;
        }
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
}
pub fn reset(settings: &mut FilterSettings, selected: usize) -> Result<(), String> {
    if let Some(stage) = settings.stages.get_mut(selected) {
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
}
pub fn set_parameter(stage: &mut FilterStage, key: &str, value: f32) -> Result<(), String> {
    match (key, stage) {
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

        _ => return Err("SHINKI_EMU_FILTER_CONFIG_FIELD_UNKNOWN".into()),
    }
    Ok(())
}
pub fn field(key: &str, label: &str, value: f32, range: (f32, f32, f32)) -> ConfigFieldViewModel {
    ConfigFieldViewModel {
        key: key.into(),
        label: label.into(),
        kind: "float".into(),
        value: value.to_string(),
        display_value: value.to_string(),
        min: range.0.into(),
        max: range.1.into(),
        step: range.2.into(),
        ..ConfigFieldViewModel::default()
    }
}
pub fn strength_field(strength: f32) -> ConfigFieldViewModel {
    field(
        "filter.strength",
        tr!("锐化强度"),
        strength,
        (0.0, 1.0, 0.05),
    )
}
pub fn builtin_fields(stage: &FilterStage) -> Vec<ConfigFieldViewModel> {
    match stage {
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

        _ => vec![],
    }
}
pub fn stage_view(id: &str, stage: Option<&FilterStage>, mut reason: &str) -> FilterStageViewModel {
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
        ("cugan2x", _) => "Real-CUGAN SE 2× (Asset)",
        ("cugan2x_conservative", _) => "Real-CUGAN SE Conservative 2× (Asset)",
        ("cugan4x", _) => "Real-CUGAN SE 4× (Asset)",
        ("artcnn16", _) => "ArtCNN C4F16 2×",
        ("artcnn32", _) => "ArtCNN C4F32 2×",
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

pub fn builtin_stage(id: &str) -> Result<FilterStage, String> {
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
        "cugan2x" => FilterStage::RealCugan2x,
        "cugan2x_conservative" => FilterStage::RealCuganConservative2x,
        "cugan4x" => FilterStage::RealCugan4x,
        "artcnn16" => FilterStage::ArtCnn16,
        "artcnn32" => FilterStage::ArtCnn32,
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

pub fn stage_id(stage: &FilterStage) -> &'static str {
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
        FilterStage::RealCugan2x => "cugan2x",
        FilterStage::RealCuganConservative2x => "cugan2x_conservative",
        FilterStage::RealCugan4x => "cugan4x",
        FilterStage::ArtCnn16 => "artcnn16",
        FilterStage::ArtCnn32 => "artcnn32",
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

pub const FOLLOW_REFRESH_RATE: &str = "refresh-rate";

pub fn presentation_interval_ns(limit: &str, refresh_period_ns: u64) -> u64 {
    match limit {
        FOLLOW_REFRESH_RATE => refresh_period_ns,
        "30" => 1_000_000_000_u64.div_ceil(30),
        "60" => 1_000_000_000_u64.div_ceil(60),
        "120" => 1_000_000_000_u64.div_ceil(120),
        _ => 0,
    }
}

pub fn valid_presentation_limit(limit: &str) -> bool {
    matches!(
        limit,
        "unlimited" | FOLLOW_REFRESH_RATE | "30" | "60" | "120"
    )
}

use serde_json::{Value, json};
use shinki_emu_manager_ui_slint::FiltersViewModel;
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Chain {
    current: FilterSettings,
    selected: usize,
    previous: Option<(FilterSettings, usize)>,
}
impl Chain {
    pub fn read(data: &Value) -> Self {
        serde_json::from_value::<Self>(data.clone())
            .ok()
            .filter(|c| c.current.validate().is_ok())
            .unwrap_or_default()
    }
    pub fn view(&self, available: &[&str], reason: &str) -> Result<FiltersViewModel, String> {
        project_chain(
            &self.current,
            self.selected,
            self.previous.is_some(),
            available,
            |id| if available.contains(&id) { "" } else { reason },
            |stage| Ok(builtin_fields(stage)),
        )
    }
    pub fn apply(&mut self, command: &Value, available: &[&str]) -> Result<(), String> {
        let key = command[1].as_str().unwrap_or_default();
        let stage = |i: usize| {
            command[i]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
                .unwrap_or(-1)
        };
        use FilterChainEdit::*;
        let mut next = self.current.clone();
        let mut index = self.selected;
        let op = command[0].as_str().unwrap_or_default();
        if matches!(op, "add" | "preset") && key != "none" && !available.contains(&key) {
            return Err("SHINKI_EMU_FILTER_PRESET_UNSUPPORTED".into());
        }
        match op {
            "preset" => set_preset(&mut next, &mut index, key)?,
            "field" => {
                let value = command[2]
                    .as_str()
                    .and_then(|raw| raw.parse().ok())
                    .ok_or("SHINKI_EMU_FILTER_PARAMETER")?;
                set_parameter(next.stages.get_mut(index).ok_or(INVALID_STAGE)?, key, value)?;
            }
            "reset" => reset(&mut next, index)?,
            _ => {
                let action = match op {
                    "add" => Add(key),
                    "remove" => Remove(stage(1)),
                    "select" => Select(stage(1)),
                    "move" => Move {
                        from: stage(1),
                        to: stage(2),
                    },
                    "restore" => Restore,
                    _ => return Err(INVALID_STAGE.into()),
                };
                edit_chain(&mut next, &mut index, action, self.previous.clone())?
            }
        }
        next.validate()?;
        if next != self.current {
            self.previous = Some((std::mem::replace(&mut self.current, next), self.selected))
        }
        self.selected = index;
        Ok(())
    }
    pub fn passes(&self) -> Result<Vec<Value>, String> {
        let mut passes = vec![];
        for stage in &self.current.stages {
            use FilterStage::*;
            let mut push = |source: &str, scale: f32, entry: &str, constants: Value| {
                passes.push(
                    json!({"source":source,"scale":scale,"entry":entry,"constants":constants}),
                )
            };
            match *stage {
                Scale2x => push("scale2x", 2., "main", json!({})),
                Xbrz { scale } => push("xbrz", scale as f32, "main", json!({"scale":scale})),
                Deband { strength } => push("deband", 1., "main", json!({"strength":strength})),
                SharpBilinear { scale } => push("sharp_bilinear", scale, "main", json!({})),
                Lanczos3 { scale } => push("lanczos3", scale, "direct", json!({})),
                Fsr1 { scale, strength } => {
                    push("fsr1_easu", scale, "main", json!({}));
                    push("fsr1_rcas", 1., "main", json!({"strength":strength}))
                }
                _ => return Err("SHINKI_EMU_FILTER_PRESET_UNSUPPORTED".into()),
            }
        }
        Ok(passes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neural_presets_roundtrip() {
        for id in [
            "artcnn16",
            "artcnn32",
            "cugan2x",
            "cugan2x_conservative",
            "cugan4x",
        ] {
            let mut settings = FilterSettings::default();
            set_preset(&mut settings, &mut 0, id).unwrap();
            settings.validate().unwrap();
            let restored: FilterSettings = serde_json::from_value(json!(settings)).unwrap();
            assert_eq!(preset_id(&restored), id);
            assert_eq!(restored.stages[0].asset_only(), id.starts_with("cugan"));
        }
    }
    #[test]
    fn edits_validate_and_preserve_restore() {
        let mut chain = Chain::default();
        let available = ["fsr1", "scale2x", "deband"];
        for command in [
            json!(["add", "scale2x"]),
            json!(["add", "fsr1"]),
            json!(["move", 1, 0]),
        ] {
            chain.apply(&command, &available).unwrap();
        }
        let before = chain.passes().unwrap();
        assert_eq!(before[0]["source"], "fsr1_easu");
        assert_eq!(before[2]["source"], "scale2x");
        assert!(
            chain
                .apply(&json!(["field", "filter.strength", "7"]), &available)
                .is_err()
        );
        assert_eq!(chain.passes().unwrap(), before);
        chain.apply(&json!(["remove", 0]), &available).unwrap();
        chain.apply(&json!(["restore"]), &available).unwrap();
        assert_eq!(chain.passes().unwrap(), before);
    }
}

pub fn preset_id(settings: &FilterSettings) -> &'static str {
    match settings.stages.as_slice() {
        [] => "none",
        [stage] => stage_id(stage),
        _ => "chain",
    }
}
pub fn set_preset(
    settings: &mut FilterSettings,
    index: &mut usize,
    id: &str,
) -> Result<(), String> {
    if preset_id(settings) == id && !matches!(id, "chain" | "external") {
        return Ok(());
    }
    let stage = if id == "none" {
        None
    } else {
        Some(builtin_stage(id)?)
    };
    settings.stages.clear();
    settings.stages.extend(stage);
    *index = 0;
    Ok(())
}

pub fn project_chain<'a>(
    settings: &FilterSettings,
    index: usize,
    can_restore: bool,
    ids: &[&str],
    unavailable: impl Fn(&str) -> &'a str,
    fields: impl Fn(&FilterStage) -> Result<Vec<ConfigFieldViewModel>, String>,
) -> Result<FiltersViewModel, String> {
    let stages = settings
        .stages
        .iter()
        .map(|stage| {
            let id = stage_id(stage);
            stage_view(id, Some(stage), unavailable(id))
        })
        .collect::<Vec<_>>();
    let selected = stages.get(index);
    Ok(FiltersViewModel {
        can_restore,
        preset: preset_id(settings).into(),
        fields: if selected.is_some_and(|s| s.available) {
            fields(&settings.stages[index])?
        } else {
            Vec::new()
        },
        selected_stage: if selected.is_some() { index as i32 } else { -1 },
        choices: ids
            .iter()
            .map(|id| stage_view(id, None, unavailable(id)))
            .collect(),
        stages,
        source_unavailable_reason: unavailable("external").into(),
    })
}
