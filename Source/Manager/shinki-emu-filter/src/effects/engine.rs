use std::path::Path;
use std::time::{Duration, Instant};

use shinki_emu_manager_core::FilterStage;

use super::chain::{ChainPlan, PreparedStage, Stage, TargetSpec, prepared_stages};

#[derive(Debug, thiserror::Error)]
pub enum FilterError {
    #[error("{0}")]
    Settings(String),
    #[error("SHINKI_EMU_FILTER_FORMAT4: {0}")]
    Format4(String),
    #[error("SHINKI_EMU_FILTER_DXC_PATH_MISSING")]
    DxcPathMissing,
    #[error("SHINKI_EMU_FILTER_CAPABILITY_MISSING")]
    CapabilityMissing,
    #[error("SHINKI_EMU_FILTER_TEXTURE_FORMAT")]
    TextureFormat,
    #[error("SHINKI_EMU_FILTER_TEXTURE_USAGE")]
    TextureUsage,
    #[error("SHINKI_EMU_FILTER_TEXTURE_DIMENSIONS")]
    TextureDimensions,
    #[error("SHINKI_EMU_FILTER_WGPU_VALIDATION: {0}")]
    GpuValidation(String),
    #[error("SHINKI_EMU_FILTER_COMPILE: {0}")]
    Compile(String),
}

// Count physical slots, not logical steps. This includes an intermediate
// native 4x target when an SRVGG preset requests a smaller output.
fn target_bytes(plan: ChainPlan) -> u64 {
    plan.slots
        .iter()
        .map(|slot| {
            let bpp = slot.format.block_copy_size(None).unwrap_or(16);
            u64::from(slot.size.0) * u64::from(slot.size.1) * u64::from(bpp)
        })
        .sum()
}

/// Metadata-only chain. Every output extent is checked before creating targets.
pub struct PreparedFilter(Vec<PreparedStage>);

/// Host-supplied paths and presentation for filter preparation.
#[derive(Clone, Copy)]
pub struct FilterOptions {
    /// None disables both content caches (e.g. a host with no private storage).
    pub asset_cache_directory: fn() -> Option<std::path::PathBuf>,
    pub model_directory: fn() -> Result<std::path::PathBuf, String>,
    pub label: fn(&'static str) -> &'static str,
    pub model_error: fn(&std::path::Path, &dyn std::fmt::Display) -> String,
}

impl Default for FilterOptions {
    fn default() -> Self {
        Self {
            asset_cache_directory: || None,
            model_directory: || Err("SHINKI_EMU_FILTER_MODEL_DIRECTORY_MISSING".into()),
            label: |label| label,
            model_error: |path, detail| {
                format!("SHINKI_EMU_FILTER_MODEL: {}: {detail}", path.display())
            },
        }
    }
}

impl PreparedFilter {
    pub fn prepare(stages: &[FilterStage], options: &FilterOptions) -> Result<Self, FilterError> {
        FilterStage::validate_chain(stages).map_err(FilterError::Settings)?;
        Ok(Self(prepared_stages(stages, options)?))
    }

    /// Hash the actual validated external weights, including a native-scale fallback.
    pub fn model_digest(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let mut hash = Sha256::new();
        for stage in &self.0 {
            if let Some(bytes) = stage.external_weights() {
                hash.update((bytes.len() as u64).to_le_bytes());
                hash.update(bytes);
            }
        }
        hash.finalize().into()
    }

    /// Whether every stage safely filters straight-alpha sprites.
    pub fn is_alpha_safe(&self) -> bool {
        self.0.iter().all(PreparedStage::is_alpha_safe)
    }

    pub fn is_bypass(&self) -> bool {
        self.0.is_empty()
    }

    pub fn output_dimensions(&self, width: u32, height: u32) -> Result<(u32, u32), FilterError> {
        let plan = self.plan((width, height), u32::MAX)?;
        Ok(plan.output())
    }

    pub fn target_bytes(&self, input: (u32, u32), limit: u32) -> Result<u64, FilterError> {
        self.plan(input, limit).map(target_bytes)
    }

    fn plan(&self, input: (u32, u32), limit: u32) -> Result<ChainPlan, FilterError> {
        ChainPlan::new(input, limit, self.0.iter().map(|stage| stage.layout))
    }
}

/// A compiled chain on the host device. Only the backends own scratch
/// resources; the renderer owns the targets between them and the final image.
#[derive(Default)]
pub struct FilterEngine(Vec<Stage>);

/// Texture slots and their checked stage schedule, owned by the renderer.
pub struct FilterTargets {
    plan: ChainPlan,
    textures: Vec<wgpu::Texture>,
}

impl FilterTargets {
    pub fn matches_input(&self, width: u32, height: u32) -> bool {
        self.plan.input == (width, height)
    }

    pub fn is_bypass(&self) -> bool {
        self.plan.steps.is_empty()
    }
}

#[derive(Clone, Copy)]
pub(super) struct StageTimestamps<'a> {
    query_set: &'a wgpu::QuerySet,
    begin: u32,
}

impl<'a> StageTimestamps<'a> {
    pub(super) fn for_pass(
        timing: Option<Self>,
        first: bool,
        last: bool,
    ) -> Option<wgpu::ComputePassTimestampWrites<'a>> {
        let timing = timing?;
        (first || last).then_some(wgpu::ComputePassTimestampWrites {
            query_set: timing.query_set,
            beginning_of_pass_write_index: first.then_some(timing.begin),
            end_of_pass_write_index: last.then_some(timing.begin + 1),
        })
    }
}

impl FilterEngine {
    /// Optional feature used only by the format-4 backend.
    pub fn format4_features() -> wgpu::Features {
        wgpu::Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES
    }

    pub fn build(
        device: &wgpu::Device,
        dxc_path: &Path,
        prepared: PreparedFilter,
        width: u32,
        height: u32,
    ) -> Result<(Self, FilterTargets), FilterError> {
        let plan = prepared.plan((width, height), device.limits().max_texture_dimension_2d)?;
        if prepared.0.iter().any(PreparedStage::needs_dxc) {
            if !device.features().contains(Self::format4_features()) {
                return Err(FilterError::CapabilityMissing);
            }
            verify_dxc_path(dxc_path)?;
        }
        gpu_checked(device, || {
            let mut engine = Self(
                prepared
                    .0
                    .into_iter()
                    .map(|stage| stage.build(device, dxc_path))
                    .collect::<Result<_, _>>()?,
            );
            let targets = engine.allocate(device, plan)?;
            Ok((engine, targets))
        })
    }

    pub fn output_dimensions(&self, input: (u32, u32)) -> Result<(u32, u32), FilterError> {
        Ok(ChainPlan::new(input, u32::MAX, self.0.iter().map(|stage| stage.layout))?.output())
    }

    pub fn target_bytes(&self, input: (u32, u32), limit: u32) -> Result<u64, FilterError> {
        ChainPlan::new(input, limit, self.0.iter().map(|stage| stage.layout)).map(target_bytes)
    }

    /// Drop disposable activation buffers when serving cached assets.
    /// Keep the convolution pipelines and immutable weights for future misses.
    pub fn release_asset_scratch(&mut self) {
        for stage in &mut self.0 {
            if let super::chain::Backend::Cugan(net) = &mut stage.backend {
                net.release_scratch();
            }
        }
    }

    pub fn resize_targets(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> Result<FilterTargets, FilterError> {
        let plan = ChainPlan::new(
            (width, height),
            device.limits().max_texture_dimension_2d,
            self.0.iter().map(|stage| stage.layout),
        )?;
        gpu_checked(device, || self.allocate(device, plan))
    }

    fn allocate(
        &mut self,
        device: &wgpu::Device,
        plan: ChainPlan,
    ) -> Result<FilterTargets, FilterError> {
        for (stage, step) in self.0.iter_mut().zip(&plan.steps) {
            stage.backend.prepare(device, step.input, step.output)?;
        }
        let textures = plan
            .slots
            .iter()
            .map(|spec| create_target(device, *spec))
            .collect();
        Ok(FilterTargets { plan, textures })
    }

    /// Record the ordered dispatches on the caller's encoder. An empty chain
    /// returns the input directly. No stage boundary requires a texture copy.
    pub fn encode<'a>(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &'a wgpu::Texture,
        targets: &'a FilterTargets,
    ) -> Result<&'a wgpu::Texture, FilterError> {
        self.encode_inner(device, encoder, input, targets, None, None)
    }

    /// Names in execution order, including each stage of expanded presets.
    pub fn stage_labels(&self) -> impl ExactSizeIterator<Item = &str> {
        self.0.iter().map(|stage| stage.label.as_ref())
    }

    /// Time CPU encoding per stage and, if supplied, record GPU timestamps
    /// at the beginning of its first compute pass and end of its last pass.
    /// The query set must have two timestamp queries per stage.
    pub fn encode_profiled<'a>(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &'a wgpu::Texture,
        targets: &'a FilterTargets,
        gpu: Option<&wgpu::QuerySet>,
        cpu: &mut [Duration],
    ) -> Result<&'a wgpu::Texture, FilterError> {
        assert_eq!(cpu.len(), self.0.len());
        self.encode_inner(device, encoder, input, targets, Some((cpu, gpu)), None)
    }

    /// Resource processing may submit intermediate batches. Frame encoding
    /// and timestamped passes always stay in the caller's encoder.
    pub fn encode_asset<'a>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: &'a wgpu::Texture,
        targets: &'a FilterTargets,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<&'a wgpu::Texture, FilterError> {
        self.encode_inner(device, encoder, input, targets, None, Some((queue, cancel)))
    }

    #[inline(always)]
    fn encode_inner<'a>(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &'a wgpu::Texture,
        targets: &'a FilterTargets,
        mut timing: Option<(&mut [Duration], Option<&wgpu::QuerySet>)>,
        batch: Option<(&wgpu::Queue, &std::sync::atomic::AtomicBool)>,
    ) -> Result<&'a wgpu::Texture, FilterError> {
        if !targets.matches_input(input.width(), input.height())
            || targets.plan.steps.len() != self.0.len()
        {
            return Err(FilterError::TextureDimensions);
        }
        if targets.is_bypass() {
            return Ok(input);
        }
        if input.format() != wgpu::TextureFormat::Rgba8Unorm {
            return Err(FilterError::TextureFormat);
        }
        if !input.usage().contains(wgpu::TextureUsages::TEXTURE_BINDING) {
            return Err(FilterError::TextureUsage);
        }
        let mut source = input;
        for (index, (stage, step)) in self.0.iter_mut().zip(&targets.plan.steps).enumerate() {
            let target = &targets.textures[step.slot];
            if source == target || target.format() != stage.layout.format {
                return Err(FilterError::TextureFormat);
            }
            if let (Some(batch), super::chain::Backend::Cugan(effect)) = (batch, &mut stage.backend)
            {
                effect.run(device, encoder, source, target, None, Some(batch))?;
            } else if let Some((cpu, gpu)) = &mut timing {
                let timestamps = gpu.map(|query_set| StageTimestamps {
                    query_set,
                    begin: index as u32 * 2,
                });
                let start = Instant::now();
                stage
                    .backend
                    .encode(device, encoder, source, target, timestamps)?;
                cpu[index] = start.elapsed();
            } else {
                stage
                    .backend
                    .encode(device, encoder, source, target, None)?;
            }
            source = target;
        }
        Ok(source)
    }
}

fn create_target(device: &wgpu::Device, spec: TargetSpec) -> wgpu::Texture {
    use wgpu::TextureUsages as Usage;
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shinki.emu.filter.target"),
        size: super::chain::extent(spec.size),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: spec.format,
        usage: Usage::TEXTURE_BINDING
            | Usage::STORAGE_BINDING
            | if spec.present {
                Usage::RENDER_ATTACHMENT | Usage::COPY_SRC
            } else {
                Usage::empty()
            },
        view_formats: &[],
    })
}

/// Error scopes catch resource or encoding failures before a caller commits.
pub fn gpu_checked<T>(
    device: &wgpu::Device,
    work: impl FnOnce() -> Result<T, FilterError>,
) -> Result<T, FilterError> {
    let oom = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let result = work();
    let validation = pollster::block_on(validation.pop());
    let oom = pollster::block_on(oom.pop());
    if let Some(error) = validation.or(oom) {
        return Err(FilterError::GpuValidation(error.to_string()));
    }
    result
}

fn verify_dxc_path(path: &Path) -> Result<(), FilterError> {
    let expected_name = format!(
        "{}dxcompiler.{}",
        std::env::consts::DLL_PREFIX,
        std::env::consts::DLL_EXTENSION
    );
    if !path.is_file()
        || !path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(&expected_name))
    {
        return Err(FilterError::DxcPathMissing);
    }
    Ok(())
}
