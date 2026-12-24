use std::{borrow::Cow, collections::BTreeMap, path::Path};

use shinki_emu_manager_core::{
    Anime4kMode, Anime4kNetwork, Anime4kSize, FILTER_DEFAULT_STRENGTH, FilterStage,
};

use super::{
    FilterError,
    anime4k_original::{Anime4kFilter, Anime4kKind, Anime4kVariant},
    classic::{ClassicFilter, ClassicKind},
    engine::StageTimestamps,
    format4_gpu::{Format4Filter, PreparedFormat4},
    realesr_compact::{Model, SrvggFilter},
};

pub(super) type Size = (u32, u32);
const RGBA8: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

const RESTORE_SOURCE: &str =
    include_str!("../../../../../Assets/Effects/Anime4K/restore_cnn_s.hlsl");
const UPSCALE_SOURCE: &str =
    include_str!("../../../../../Assets/Effects/Anime4K/upscale_cnn_x2_s.hlsl");
const SCALE_SOURCE: &str = include_str!("../../../../../Assets/Effects/Builtin/scale.hlsl");
const SHARPEN_SOURCE: &str = include_str!("../../../../../Assets/Effects/Builtin/sharpen.hlsl");

#[derive(Clone, Copy)]
pub(super) enum OutputMode {
    SameExtent,
    Resize(Resize),
}

#[derive(Clone, Copy)]
pub(super) enum Resize {
    Factor(f32),
    Exact { x: u32, y: u32 },
}

impl OutputMode {
    fn resolve(self, input: Size) -> Result<Size, FilterError> {
        match self {
            Self::SameExtent => Ok(input),
            Self::Resize(Resize::Factor(factor)) => {
                let scaled = |size: u32| {
                    // Retain the legacy f32 rounding, but avoid a saturating cast
                    // at the u32 boundary (u32::MAX is not representable in f32).
                    let size = (size as f32 * factor).round();
                    (1.0..=f64::from(u32::MAX))
                        .contains(&f64::from(size))
                        .then_some(size as u32)
                        .ok_or(FilterError::TextureDimensions)
                };
                Ok((scaled(input.0)?, scaled(input.1)?))
            }
            Self::Resize(Resize::Exact { x, y }) => input
                .0
                .checked_mul(x)
                .zip(input.1.checked_mul(y))
                .ok_or(FilterError::TextureDimensions),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct StageLayout {
    pub(super) output: OutputMode,
    pub(super) format: wgpu::TextureFormat,
}

#[derive(Debug)]
pub(super) struct ChainPlan {
    pub(super) input: Size,
    pub(super) steps: Vec<Step>,
    pub(super) slots: Vec<TargetSpec>,
}

#[derive(Debug)]
pub(super) struct Step {
    pub(super) input: Size,
    pub(super) output: Size,
    pub(super) slot: usize,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TargetSpec {
    pub(super) size: Size,
    pub(super) format: wgpu::TextureFormat,
    pub(super) present: bool,
}

impl ChainPlan {
    pub(super) fn new(
        input: Size,
        limit: u32,
        layouts: impl ExactSizeIterator<Item = StageLayout>,
    ) -> Result<Self, FilterError> {
        let check = |(width, height): Size| {
            ((1..=limit).contains(&width) && (1..=limit).contains(&height))
                .then_some(())
                .ok_or(FilterError::TextureDimensions)
        };
        check(input)?;
        let count = layouts.len();
        let mut steps = Vec::with_capacity(count);
        let mut slots = Vec::<TargetSpec>::new();
        let mut size = input;
        let mut source = None;
        for (index, layout) in layouts.enumerate() {
            let output = layout.output.resolve(size)?;
            check(output)?;
            let present = index + 1 == count;
            let slot = slots
                .iter()
                .enumerate()
                .position(|(i, target)| {
                    Some(i) != source && target.size == output && target.format == layout.format
                })
                .unwrap_or_else(|| {
                    slots.push(TargetSpec {
                        size: output,
                        format: layout.format,
                        present,
                    });
                    slots.len() - 1
                });
            if present {
                slots[slot].present = true;
            }
            steps.push(Step {
                input: size,
                output,
                slot,
            });
            size = output;
            source = Some(slot);
        }
        Ok(Self {
            input,
            steps,
            slots,
        })
    }

    pub(super) fn output(&self) -> Size {
        self.steps.last().map_or(self.input, |step| step.output)
    }
}

pub(super) fn extent((width, height): Size) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

pub(super) struct PreparedStage {
    pub(super) layout: StageLayout,
    label: Cow<'static, str>,
    backend: PreparedBackend,
}

enum PreparedBackend {
    Format4(PreparedFormat4),
    Classic(ClassicKind),
    Anime4k(Anime4kKind),
    Anime4kVariant(usize),
    Cugan(super::cugan::Model),
    Art(u32),
    Srvgg(Model),
}

pub(super) struct Stage {
    pub(super) layout: StageLayout,
    pub(super) label: Cow<'static, str>,
    pub(super) backend: Backend,
}

pub(super) enum Backend {
    Format4(Format4Filter),
    Classic(ClassicFilter),
    Anime4k(Anime4kFilter),
    Anime4kVariant(Anime4kVariant),
    Cugan(super::cugan::Cugan),
    Art(super::artcnn::Art),
    Srvgg(SrvggFilter),
}

impl PreparedStage {
    pub(super) fn external_weights(&self) -> Option<&[u8]> {
        match &self.backend {
            PreparedBackend::Srvgg(model) => Some(&model.weights),
            PreparedBackend::Cugan(model) => Some(&model.raw),
            _ => None,
        }
    }

    pub(super) fn is_alpha_safe(&self) -> bool {
        matches!(
            self.backend,
            PreparedBackend::Classic(
                ClassicKind::Xbrz(_)
                    | ClassicKind::Easu
                    | ClassicKind::Rcas(_)
                    | ClassicKind::Deband(_)
                    | ClassicKind::SharpBilinear
            )
        )
    }

    pub(super) fn needs_dxc(&self) -> bool {
        matches!(self.backend, PreparedBackend::Format4(_))
    }

    pub(super) fn build(
        self,
        device: &wgpu::Device,
        dxc_path: &Path,
    ) -> Result<Stage, FilterError> {
        let backend = match self.backend {
            PreparedBackend::Format4(effect) => {
                Backend::Format4(effect.build(device, dxc_path, self.layout.format)?)
            }
            PreparedBackend::Classic(kind) => Backend::Classic(ClassicFilter::new(device, kind)),
            PreparedBackend::Anime4k(kind) => Backend::Anime4k(Anime4kFilter::new(device, kind)?),
            PreparedBackend::Anime4kVariant(id) => {
                Backend::Anime4kVariant(Anime4kVariant::new(device, id)?)
            }
            PreparedBackend::Cugan(model) => {
                Backend::Cugan(super::cugan::Cugan::new(device, model)?)
            }
            PreparedBackend::Art(c) => Backend::Art(super::artcnn::Art::new(device, c)),
            PreparedBackend::Srvgg(model) => Backend::Srvgg(SrvggFilter::new(device, model)?),
        };
        Ok(Stage {
            layout: self.layout,
            label: self.label,
            backend,
        })
    }
}

impl Backend {
    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        input: Size,
        output: Size,
    ) -> Result<(), FilterError> {
        match self {
            Self::Format4(effect) => effect.prepare(device, input, output),
            Self::Classic(_)
            | Self::Anime4k(_)
            | Self::Anime4kVariant(_)
            | Self::Cugan(_)
            | Self::Art(_)
            | Self::Srvgg(_) => Ok(()),
        }
    }

    pub(super) fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Texture,
        output: &wgpu::Texture,
        timing: Option<StageTimestamps<'_>>,
    ) -> Result<(), FilterError> {
        match self {
            Self::Format4(effect) => effect.encode(device, encoder, input, output, timing),
            Self::Classic(effect) => effect.encode(device, encoder, input, output, timing),
            Self::Anime4k(effect) => effect.encode(device, encoder, input, output, timing),
            Self::Anime4kVariant(effect) => effect.encode(device, encoder, input, output, timing),
            Self::Cugan(effect) => effect.encode(device, encoder, input, output, timing),
            Self::Art(effect) => effect.encode(device, encoder, input, output, timing),
            Self::Srvgg(effect) => effect.encode(device, encoder, input, output, timing),
        }
    }
}

pub(super) fn prepared_stages(
    input: &[FilterStage],
    options: &super::engine::FilterOptions,
) -> Result<Vec<PreparedStage>, FilterError> {
    let mut stages = Vec::with_capacity(input.len());
    let empty = BTreeMap::new();
    let format4 = |label: Option<&'static str>,
                   source: &str,
                   strength,
                   params,
                   mode: Option<OutputMode>,
                   format| {
        let effect = PreparedFormat4::new(source, strength, params)?;
        let label = match label {
            Some(label) => Cow::Borrowed(label),
            None => effect.display_name().map_or_else(
                || Cow::Borrowed((options.label)("外部 HLSL 效果")),
                |name| Cow::Owned(name.to_owned()),
            ),
        };
        Ok::<_, FilterError>(PreparedStage {
            layout: StageLayout {
                output: mode.unwrap_or(effect.output_mode()),
                format,
            },
            label,
            backend: PreparedBackend::Format4(effect),
        })
    };
    let builtin = |label, source, strength, mode, format| {
        format4(Some(label), source, strength, &empty, mode, format)
    };
    let classic = |label, kind, output| PreparedStage {
        layout: StageLayout {
            output,
            format: RGBA8,
        },
        label: Cow::Borrowed(label),
        backend: PreparedBackend::Classic(kind),
    };
    let anime = |id, label, scale| PreparedStage {
        layout: StageLayout {
            output: OutputMode::Resize(Resize::Exact { x: scale, y: scale }),
            format: RGBA8,
        },
        label: Cow::Borrowed(label),
        backend: PreparedBackend::Anime4kVariant(id),
    };
    for stage in input {
        match stage {
            FilterStage::Anime4kCnn { network, size } => {
                let (first, label, scale) = match network {
                    Anime4kNetwork::Restore => (0, "Anime4K Restore CNN", 1),
                    Anime4kNetwork::Upscale => (4, "Anime4K Upscale CNN", 2),
                    Anime4kNetwork::UpscaleDenoise => (8, "Anime4K Upscale Denoise CNN", 2),
                };
                let offset = match size {
                    Anime4kSize::S => 0,
                    Anime4kSize::M => 1,
                    Anime4kSize::L => 2,
                    Anime4kSize::Vl => 3,
                };
                stages.push(anime(first + offset, label, scale));
            }
            FilterStage::Anime4kMode { mode } => match mode {
                Anime4kMode::A => stages.extend([
                    anime(3, "Anime4K Restore CNN VL", 1),
                    anime(5, "Anime4K Upscale CNN M", 2),
                ]),
                Anime4kMode::B => stages.extend([
                    anime(12, "Anime4K Restore CNN Soft VL", 1),
                    anime(5, "Anime4K Upscale CNN M", 2),
                ]),
                Anime4kMode::C => stages.push(anime(11, "Anime4K Upscale Denoise CNN VL", 2)),
            },
            stage @ (FilterStage::RealCugan2x
            | FilterStage::RealCuganConservative2x
            | FilterStage::RealCugan4x) => {
                let index = match stage {
                    FilterStage::RealCugan2x => 0,
                    FilterStage::RealCuganConservative2x => 1,
                    _ => 2,
                };
                let model = super::cugan::Model::resolve(index, options)?;
                stages.push(PreparedStage {
                    layout: StageLayout {
                        output: OutputMode::Resize(Resize::Exact {
                            x: model.scale,
                            y: model.scale,
                        }),
                        format: RGBA8,
                    },
                    label: Cow::Borrowed("Real-CUGAN SE"),
                    backend: PreparedBackend::Cugan(model),
                });
            }
            stage @ (FilterStage::ArtCnn16 | FilterStage::ArtCnn32) => {
                let small = matches!(stage, FilterStage::ArtCnn16);
                stages.push(PreparedStage {
                    layout: StageLayout {
                        output: OutputMode::Resize(Resize::Exact { x: 2, y: 2 }),
                        format: RGBA8,
                    },
                    label: Cow::Borrowed(if small {
                        "ArtCNN C4F16"
                    } else {
                        "ArtCNN C4F32"
                    }),
                    backend: PreparedBackend::Art(if small { 16 } else { 32 }),
                });
            }
            FilterStage::RealEsrAnimeVideoV3 { scale, model_path } => {
                let model = Model::resolve(*scale, model_path.as_deref(), options)?;
                let native = model.scale();
                stages.push(PreparedStage {
                    layout: StageLayout {
                        output: OutputMode::Resize(Resize::Exact {
                            x: native,
                            y: native,
                        }),
                        format: RGBA8,
                    },
                    label: Cow::Borrowed("Real-ESRGAN AnimeVideo v3"),
                    backend: PreparedBackend::Srvgg(model),
                });
                if native != *scale {
                    stages.push(classic(
                        "Lanczos3",
                        ClassicKind::Lanczos3,
                        OutputMode::Resize(Resize::Factor(*scale as f32 / native as f32)),
                    ));
                }
            }
            FilterStage::Xbrz { scale } => stages.push(classic(
                "xBRZ",
                ClassicKind::Xbrz(*scale),
                OutputMode::Resize(Resize::Exact {
                    x: *scale,
                    y: *scale,
                }),
            )),
            FilterStage::Fsr1 { scale, strength } => {
                stages.push(classic(
                    "FSR 1.0 EASU",
                    ClassicKind::Easu,
                    OutputMode::Resize(Resize::Factor(*scale)),
                ));
                stages.push(classic(
                    "FSR 1.0 RCAS",
                    ClassicKind::Rcas(*strength),
                    OutputMode::SameExtent,
                ));
            }
            FilterStage::Deband { strength } => stages.push(classic(
                "Deband",
                ClassicKind::Deband(*strength),
                OutputMode::SameExtent,
            )),
            FilterStage::SharpBilinear { scale } => stages.push(classic(
                "SharpBilinear",
                ClassicKind::SharpBilinear,
                OutputMode::Resize(Resize::Factor(*scale)),
            )),
            FilterStage::Scale { scale } => stages.push(builtin(
                (options.label)("平滑放大"),
                SCALE_SOURCE,
                FILTER_DEFAULT_STRENGTH,
                Some(OutputMode::Resize(Resize::Factor(*scale))),
                RGBA8,
            )?),
            FilterStage::Sharpen { strength } => {
                stages.push(builtin(
                    (options.label)("锐化"),
                    SHARPEN_SOURCE,
                    *strength,
                    None,
                    RGBA8,
                )?);
            }
            FilterStage::LegacyAnime4k => {
                stages.push(builtin(
                    "Magpie Anime4K · Restore CNN (S)",
                    RESTORE_SOURCE,
                    FILTER_DEFAULT_STRENGTH,
                    None,
                    wgpu::TextureFormat::Rgba16Float,
                )?);
                stages.push(builtin(
                    "Magpie Anime4K · Upscale CNN 2× (S)",
                    UPSCALE_SOURCE,
                    FILTER_DEFAULT_STRENGTH,
                    None,
                    RGBA8,
                )?);
            }
            FilterStage::Format4 {
                source,
                strength,
                parameters,
                disabled: false,
            } => {
                stages.push(format4(None, source, *strength, parameters, None, RGBA8)?);
            }
            FilterStage::Format4 { disabled: true, .. } => {}
            FilterStage::Lanczos3 { scale } => stages.push(PreparedStage {
                layout: StageLayout {
                    output: OutputMode::Resize(Resize::Factor(*scale)),
                    format: RGBA8,
                },
                label: Cow::Borrowed("Lanczos3"),
                backend: PreparedBackend::Classic(ClassicKind::Lanczos3),
            }),
            FilterStage::Scale2x => stages.push(PreparedStage {
                layout: StageLayout {
                    output: OutputMode::Resize(Resize::Exact { x: 2, y: 2 }),
                    format: RGBA8,
                },
                label: Cow::Borrowed("Scale2x"),
                backend: PreparedBackend::Classic(ClassicKind::Scale2x),
            }),
            FilterStage::Anime4kOriginalRestore => stages.push(PreparedStage {
                layout: StageLayout {
                    output: OutputMode::SameExtent,
                    format: RGBA8,
                },
                label: Cow::Borrowed((options.label)("原版 Anime4K 修复")),
                backend: PreparedBackend::Anime4k(Anime4kKind::RestoreSmall),
            }),
            FilterStage::Anime4kOriginalX2 => stages.push(PreparedStage {
                layout: StageLayout {
                    output: OutputMode::Resize(Resize::Exact { x: 2, y: 2 }),
                    format: RGBA8,
                },
                label: Cow::Borrowed((options.label)("原版 Anime4K 修复 + 2× 放大")),
                backend: PreparedBackend::Anime4k(Anime4kKind::RestoreSmallThenUpscaleSmall2x),
            }),
        }
    }
    Ok(stages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::PreparedFilter;
    use shinki_emu_manager_core::FilterSettings;

    fn prepare(settings: &FilterSettings) -> Result<PreparedFilter, FilterError> {
        PreparedFilter::prepare(&settings.stages, &Default::default())
    }

    #[test]
    fn alpha_safe_asset_chains_require_every_stage_to_preserve_edges() {
        let mut settings = FilterSettings {
            stages: vec![
                FilterStage::Xbrz { scale: 2 },
                FilterStage::Fsr1 {
                    scale: 1.5,
                    strength: 0.35,
                },
                FilterStage::Deband { strength: 0.5 },
                FilterStage::SharpBilinear { scale: 1.5 },
            ],
        };
        assert!(prepare(&settings).unwrap().is_alpha_safe());
        settings.stages.push(FilterStage::Anime4kCnn {
            network: Anime4kNetwork::Restore,
            size: Anime4kSize::S,
        });
        assert!(!prepare(&settings).unwrap().is_alpha_safe());
    }

    #[test]
    fn filter_plan_reuses_nonaliasing_targets_and_checks_intermediate_sizes() {
        let same = StageLayout {
            output: OutputMode::SameExtent,
            format: RGBA8,
        };
        let double = StageLayout {
            output: OutputMode::Resize(Resize::Exact { x: 2, y: 2 }),
            format: RGBA8,
        };
        let plan =
            ChainPlan::new((721, 1280), 4096, [same, double, same, same].into_iter()).unwrap();
        assert_eq!(plan.output(), (1442, 2560));
        assert_eq!(plan.steps[1].input, (721, 1280));
        assert_eq!(plan.steps[2].input, (1442, 2560));
        assert_eq!(
            plan.steps.iter().map(|s| s.slot).collect::<Vec<_>>(),
            [0, 1, 2, 1]
        );
        assert!(plan.slots[1].present);
        assert!(ChainPlan::new((721, 1280), 2048, [same, double].into_iter()).is_err());
        assert!(ChainPlan::new((u32::MAX, 1), u32::MAX, [double].into_iter()).is_err());
    }

    #[test]
    fn format4_filter_dimensions_follow_each_source_including_the_legacy_pair() {
        let external = |source: &str| FilterStage::Format4 {
            source: source.into(),
            strength: FILTER_DEFAULT_STRENGTH,
            parameters: BTreeMap::new(),
            disabled: false,
        };
        for (stages, expected) in [
            (vec![FilterStage::Scale { scale: 1.5 }], (1082, 1920)),
            (vec![external(SCALE_SOURCE)], (721, 1280)),
            (vec![external(UPSCALE_SOURCE)], (1442, 2560)),
            (
                vec![
                    FilterStage::LegacyAnime4k,
                    FilterStage::Scale { scale: 1.5 },
                ],
                (2163, 3840),
            ),
            (
                vec![
                    FilterStage::Scale { scale: 1.5 },
                    FilterStage::LegacyAnime4k,
                ],
                (2164, 3840),
            ),
        ] {
            let settings = FilterSettings { stages };
            assert_eq!(
                prepare(&settings)
                    .unwrap()
                    .output_dimensions(721, 1280)
                    .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn format4_filter_rejects_invalid_source_metadata_and_parameters() {
        let settings = |source: String, parameters| FilterSettings {
            stages: vec![FilterStage::Format4 {
                source,
                strength: FILTER_DEFAULT_STRENGTH,
                parameters,
                disabled: false,
            }],
        };
        assert!(prepare(&settings("not an effect".into(), BTreeMap::new())).is_err());
        let invalid_format = UPSCALE_SOURCE.replace("R16G16B16A16_FLOAT", "R32_FLOAT");
        assert!(prepare(&settings(invalid_format, BTreeMap::new())).is_err());
        assert!(
            prepare(&settings(
                SCALE_SOURCE.into(),
                BTreeMap::from([("unknown".into(), 1.0)]),
            ))
            .is_err()
        );
    }
}
