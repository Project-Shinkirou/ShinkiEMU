use super::FilterError;

const SHADER: &str = concat!(
    include_str!("../../../../../Assets/Effects/Anime4KOriginal/legacy.wgsl"),
    include_str!("../../../../../Assets/Effects/Anime4KOriginal/cnn.wgsl"),
);
const WORKGROUP: u32 = 8;
const EXTERNAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Anime4kKind {
    RestoreSmall,
    UpscaleSmall2x,
    RestoreSmallThenUpscaleSmall2x,
}

pub(super) struct Anime4kFilter {
    kind: Anime4kKind,
    passes: Vec<Pass>,
    max_workgroups: u32,
    scratch: Option<Scratch>,
    bindings: Option<Bindings>,
}

#[derive(Clone, Copy)]
enum View {
    Input,
    Output,
    A,
    B,
    Restored,
}

#[derive(Clone, Copy)]
struct PassSpec {
    entry: &'static str,
    source: View,
    base: Option<View>,
    target: View,
}

impl PassSpec {
    const fn convolution(entry: &'static str, source: View, target: View) -> Self {
        Self {
            entry,
            source,
            base: None,
            target,
        }
    }

    const fn reconstruct(entry: &'static str, source: View, base: View, target: View) -> Self {
        Self {
            entry,
            source,
            base: Some(base),
            target,
        }
    }
}

struct Pass {
    spec: PassSpec,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

struct Scratch {
    size: wgpu::Extent3d,
    features: [wgpu::TextureView; 2],
    restored: Option<wgpu::TextureView>,
}

struct Bindings {
    input: wgpu::Texture,
    output: wgpu::Texture,
    groups: Vec<wgpu::BindGroup>,
}

impl Anime4kFilter {
    pub(super) fn new(device: &wgpu::Device, kind: Anime4kKind) -> Result<Self, FilterError> {
        use View::{A, B, Input, Output, Restored};

        let restore = kind != Anime4kKind::UpscaleSmall2x;
        let upscale = kind != Anime4kKind::RestoreSmall;
        let combined = restore && upscale;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shinki.emu.anime4k-original"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let mut passes = Vec::with_capacity(usize::from(restore) * 4 + usize::from(upscale) * 5);
        let mut add_passes = |specs: &[PassSpec]| {
            passes.extend(specs.iter().map(|&spec| {
                let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(spec.entry),
                    layout: None,
                    module: &shader,
                    entry_point: Some(spec.entry),
                    compilation_options: Default::default(),
                    cache: None,
                });
                let layout = pipeline.get_bind_group_layout(0);
                Pass {
                    spec,
                    pipeline,
                    layout,
                }
            }));
        };
        if restore {
            let (entry, target) = if combined {
                ("restore_to_float", Restored)
            } else {
                ("restore_to_unorm", Output)
            };
            add_passes(&[
                PassSpec::convolution("restore_0_features", Input, A),
                PassSpec::convolution("restore_1_features", A, B),
                PassSpec::convolution("restore_2_features", B, A),
                PassSpec::reconstruct(entry, A, Input, target),
            ]);
        }
        if upscale {
            let base = if combined { Restored } else { Input };
            add_passes(&[
                PassSpec::convolution("upscale_0_features", base, A),
                PassSpec::convolution("upscale_1_features", A, B),
                PassSpec::convolution("upscale_2_features", B, A),
                PassSpec::convolution("upscale_3_features", A, B),
                PassSpec::reconstruct("depth_to_space", B, base, Output),
            ]);
        }
        if let Some(error) = pollster::block_on(scope.pop()) {
            return Err(FilterError::GpuValidation(error.to_string()));
        }
        Ok(Self {
            kind,
            passes,
            max_workgroups: device.limits().max_compute_workgroups_per_dimension,
            scratch: None,
            bindings: None,
        })
    }

    pub(super) fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Texture,
        output: &wgpu::Texture,
        timing: Option<super::engine::StageTimestamps<'_>>,
    ) -> Result<(), FilterError> {
        let size = input.size();
        let scale = if self.kind == Anime4kKind::RestoreSmall {
            1
        } else {
            2
        };
        if input.format() != EXTERNAL_FORMAT || output.format() != EXTERNAL_FORMAT {
            return Err(FilterError::TextureFormat);
        }
        if input == output
            || !input.usage().contains(wgpu::TextureUsages::TEXTURE_BINDING)
            || !output
                .usage()
                .contains(wgpu::TextureUsages::STORAGE_BINDING)
        {
            return Err(FilterError::TextureUsage);
        }
        if [input, output].into_iter().any(|texture| {
            texture.dimension() != wgpu::TextureDimension::D2
                || texture.depth_or_array_layers() != 1
                || texture.sample_count() != 1
                || texture.mip_level_count() != 1
        }) || size.width.checked_mul(scale) != Some(output.width())
            || size.height.checked_mul(scale) != Some(output.height())
        {
            return Err(FilterError::TextureDimensions);
        }
        let x = size.width.div_ceil(WORKGROUP);
        let y = size.height.div_ceil(WORKGROUP);
        if x.max(y) > self.max_workgroups {
            return Err(FilterError::TextureDimensions);
        }

        if !self
            .bindings
            .as_ref()
            .is_some_and(|bindings| &bindings.input == input && &bindings.output == output)
        {
            self.bind(device, input, output);
        }
        let bindings = self.bindings.as_ref().expect("anime4k frame bindings");
        for (index, (pass, group)) in self.passes.iter().zip(&bindings.groups).enumerate() {
            // A pass ends before a feature texture is rebound for the opposite usage.
            let mut compute = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(pass.spec.entry),
                timestamp_writes: super::engine::StageTimestamps::for_pass(
                    timing,
                    index == 0,
                    index + 1 == self.passes.len(),
                ),
            });
            compute.set_pipeline(&pass.pipeline);
            compute.set_bind_group(0, group, &[]);
            compute.dispatch_workgroups(x, y, 1);
        }
        Ok(())
    }

    fn bind(&mut self, device: &wgpu::Device, input: &wgpu::Texture, output: &wgpu::Texture) {
        let size = input.size();
        if !self
            .scratch
            .as_ref()
            .is_some_and(|scratch| scratch.size == size)
        {
            self.scratch = Some(Scratch::new(
                device,
                size,
                self.kind == Anime4kKind::RestoreSmallThenUpscaleSmall2x,
            ));
        }
        let scratch = self.scratch.as_ref().expect("anime4k scratch textures");
        let input_view = input.create_view(&wgpu::TextureViewDescriptor::default());
        let output_view = output.create_view(&wgpu::TextureViewDescriptor::default());
        let view = |target| match target {
            View::Input => &input_view,
            View::Output => &output_view,
            View::A => &scratch.features[0],
            View::B => &scratch.features[1],
            View::Restored => scratch.restored.as_ref().expect("anime4k restored frame"),
        };
        let groups = self
            .passes
            .iter()
            .map(|pass| {
                let source = view(pass.spec.source);
                let mut entries = [
                    texture_entry(0, source),
                    texture_entry(2, view(pass.spec.target)),
                    texture_entry(1, source),
                ];
                let count = if let Some(base) = pass.spec.base {
                    entries[2] = texture_entry(1, view(base));
                    3
                } else {
                    2
                };
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(pass.spec.entry),
                    layout: &pass.layout,
                    entries: &entries[..count],
                })
            })
            .collect();
        self.bindings = Some(Bindings {
            input: input.clone(),
            output: output.clone(),
            groups,
        });
    }
}

impl Scratch {
    fn new(device: &wgpu::Device, size: wgpu::Extent3d, combined: bool) -> Self {
        let make = |label| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba16Float,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::STORAGE_BINDING,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        Self {
            size,
            features: [
                make("shinki.emu.anime4k.features-a"),
                make("shinki.emu.anime4k.features-b"),
            ],
            restored: combined.then(|| make("shinki.emu.anime4k.restored")),
        }
    }
}

fn texture_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

type Variant = (&'static str, &'static [&'static [usize]], u32);
const VARIANTS: [Variant; 13] =
    include!("../../../../../Assets/Effects/Anime4KOriginal/variants.rs");
const RUNTIME: &str = include_str!("../../../../../Assets/Effects/Anime4KOriginal/runtime.wgsl");

pub(super) struct Anime4kVariant {
    scale: u32,
    pipelines: Vec<(wgpu::ComputePipeline, wgpu::BindGroupLayout)>,
    sources: Vec<Vec<(u32, usize)>>,
    targets: Vec<usize>,
    scratch_count: usize,
    scratch: Option<(wgpu::Extent3d, Vec<wgpu::TextureView>)>,
    bindings: Option<Bindings>,
}

impl Anime4kVariant {
    pub(super) fn new(device: &wgpu::Device, variant: usize) -> Result<Self, FilterError> {
        let (shader, graph, scale) = VARIANTS[variant];
        let max_sources = graph
            .iter()
            .map(|bindings| bindings.len())
            .max()
            .unwrap_or(0);
        if max_sources > device.limits().max_sampled_textures_per_shader_stage as usize
            || device.limits().max_bindings_per_bind_group < 32 + graph.len() as u32
        {
            return Err(FilterError::CapabilityMissing);
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Anime4K v4.0.1"),
            source: wgpu::ShaderSource::Wgsl(format!("{RUNTIME}\n{shader}").into()),
        });
        let mut last_use = vec![0; graph.len() + 1];
        for (pass, bindings) in graph.iter().enumerate() {
            for &binding in *bindings {
                last_use[binding] = pass;
            }
        }
        let mut pipelines = Vec::with_capacity(graph.len());
        // Slot 0 is input and slot 1 is output. A feature slot can be
        // reassigned only after its final reading pass has ended.
        let mut available_after = Vec::new();
        let mut targets = vec![0];
        let mut sources = Vec::with_capacity(graph.len());
        for (index, bindings) in graph.iter().enumerate() {
            let entry = format!("pass_{index}");
            let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(&entry),
                layout: None,
                module: &module,
                entry_point: Some(&entry),
                compilation_options: Default::default(),
                cache: None,
            });
            let layout = pipeline.get_bind_group_layout(0);
            pipelines.push((pipeline, layout));
            sources.push(
                bindings
                    .iter()
                    .map(|&id| (id as u32, targets[id]))
                    .collect(),
            );
            let target = if index + 1 == graph.len() {
                1
            } else {
                let slot = available_after.iter().position(|&last| last < index);
                let slot = slot.unwrap_or(available_after.len());
                if slot == available_after.len() {
                    available_after.push(last_use[index + 1]);
                } else {
                    available_after[slot] = last_use[index + 1];
                }
                slot + 2
            };
            targets.push(target);
        }
        Ok(Self {
            scale,
            pipelines,
            sources,
            targets,
            scratch_count: available_after.len(),
            scratch: None,
            bindings: None,
        })
    }

    pub(super) fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Texture,
        output: &wgpu::Texture,
        timing: Option<super::engine::StageTimestamps<'_>>,
    ) -> Result<(), FilterError> {
        if input.format() != EXTERNAL_FORMAT || output.format() != EXTERNAL_FORMAT {
            return Err(FilterError::TextureFormat);
        }
        if input == output
            || !input.usage().contains(wgpu::TextureUsages::TEXTURE_BINDING)
            || !output
                .usage()
                .contains(wgpu::TextureUsages::STORAGE_BINDING)
        {
            return Err(FilterError::TextureUsage);
        }
        let size = input.size();
        if input.width().checked_mul(self.scale) != Some(output.width())
            || input.height().checked_mul(self.scale) != Some(output.height())
            || output.width().max(output.height()).div_ceil(WORKGROUP)
                > device.limits().max_compute_workgroups_per_dimension
            || [input, output].into_iter().any(|t| {
                t.depth_or_array_layers() != 1
                    || t.sample_count() != 1
                    || t.dimension() != wgpu::TextureDimension::D2
            })
        {
            return Err(FilterError::TextureDimensions);
        }
        if !self
            .bindings
            .as_ref()
            .is_some_and(|b| &b.input == input && &b.output == output)
        {
            if self
                .scratch
                .as_ref()
                .is_none_or(|(current, _)| *current != size)
            {
                self.scratch = Some((
                    size,
                    (0..self.scratch_count)
                        .map(|_| {
                            device
                                .create_texture(&wgpu::TextureDescriptor {
                                    label: Some("Anime4K feature surface"),
                                    size,
                                    mip_level_count: 1,
                                    sample_count: 1,
                                    dimension: wgpu::TextureDimension::D2,
                                    format: wgpu::TextureFormat::Rgba16Float,
                                    usage: wgpu::TextureUsages::TEXTURE_BINDING
                                        | wgpu::TextureUsages::STORAGE_BINDING,
                                    view_formats: &[],
                                })
                                .create_view(&wgpu::TextureViewDescriptor::default())
                        })
                        .collect(),
                ));
            }
            let input_view = input.create_view(&wgpu::TextureViewDescriptor {
                mip_level_count: Some(1),
                ..Default::default()
            });
            let output_view = output.create_view(&wgpu::TextureViewDescriptor {
                mip_level_count: Some(1),
                ..Default::default()
            });
            let scratch = &self.scratch.as_ref().unwrap().1;
            let views: Vec<_> = [&input_view, &output_view]
                .into_iter()
                .chain(scratch)
                .collect();
            let groups = self
                .pipelines
                .iter()
                .zip(&self.sources)
                .enumerate()
                .map(|(index, ((_, layout), sources))| {
                    let mut entries: Vec<_> = sources
                        .iter()
                        .map(|&(binding, slot)| texture_entry(binding, views[slot]))
                        .collect();
                    entries.push(texture_entry(
                        index as u32 + 32,
                        views[self.targets[index + 1]],
                    ));
                    device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout,
                        entries: &entries,
                    })
                })
                .collect();
            self.bindings = Some(Bindings {
                input: input.clone(),
                output: output.clone(),
                groups,
            });
        }
        let groups = &self.bindings.as_ref().unwrap().groups;
        for (index, ((pipeline, _), group)) in self.pipelines.iter().zip(groups).enumerate() {
            let last = index + 1 == groups.len();
            let dim = if last { output.size() } else { size };
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Anime4K CNN"),
                timestamp_writes: super::engine::StageTimestamps::for_pass(
                    timing,
                    index == 0,
                    last,
                ),
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.dispatch_workgroups(
                dim.width.div_ceil(WORKGROUP),
                dim.height.div_ceil(WORKGROUP),
                1,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::effects) fn test_device() -> (wgpu::Device, wgpu::Queue) {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("native compute adapter");
        eprintln!("Filter test adapter: {:?}", adapter.get_info());
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap()
    }

    pub(in crate::effects) fn test_surfaces(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bytes: &[u8],
        (width, height): (u32, u32),
        (out_width, out_height): (u32, u32),
    ) -> (wgpu::Texture, wgpu::Texture) {
        let input = surface(
            device,
            width,
            height,
            wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        queue.write_texture(
            input.as_image_copy(),
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            input.size(),
        );
        let output = surface(
            device,
            out_width,
            out_height,
            wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        (input, output)
    }

    #[test]
    #[ignore = "requires a native wgpu compute adapter"]
    fn anime4k_variants_match_upstream_glsl() {
        let (device, queue) = test_device();
        let mut fields =
            include_str!("../../../../../Assets/Effects/Anime4KOriginal/variants-parity.txt")
                .split_whitespace();
        let width: u32 = fields.next().unwrap().parse().unwrap();
        let height: u32 = fields.next().unwrap().parse().unwrap();
        let input = hex::decode(fields.next().unwrap()).unwrap();
        assert_eq!(fields.clone().count(), VARIANTS.len());
        for (index, expected) in fields.enumerate() {
            let (filter, encoder, output) = crate::effects::gpu_checked(&device, || {
                let mut filter = Anime4kVariant::new(&device, index)?;
                let (source, output) = test_surfaces(
                    &device,
                    &queue,
                    &input,
                    (width, height),
                    (width * filter.scale, height * filter.scale),
                );
                let mut encoder = device.create_command_encoder(&Default::default());
                filter.encode(&device, &mut encoder, &source, &output, None)?;
                Ok((filter, encoder, output))
            })
            .unwrap();
            let actual = readback(&device, &queue, encoder, &output);
            drop(filter);
            let expected = hex::decode(expected).unwrap();
            assert_eq!(actual.len(), expected.len());
            let delta = actual
                .iter()
                .zip(expected)
                .map(|(&a, b)| a.abs_diff(b))
                .max()
                .unwrap();
            eprintln!("Anime4K variant {index}: max byte delta {delta}");
            assert!(delta <= 1, "variant {index}, delta {delta}");
        }
    }

    const FIXTURES: &str = include_str!("../../../../../Assets/Effects/Anime4KOriginal/parity.txt");

    pub(in crate::effects) fn surface(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: EXTERNAL_FORMAT,
            usage,
            view_formats: &[],
        })
    }

    pub(in crate::effects) fn readback(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        mut encoder: wgpu::CommandEncoder,
        output: &wgpu::Texture,
    ) -> Vec<u8> {
        let row_bytes = output.width() * 4;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let aligned = row_bytes.div_ceil(alignment) * alignment;
        let read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(aligned) * u64::from(output.height()),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            output.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &read,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(aligned),
                    rows_per_image: Some(output.height()),
                },
            },
            output.size(),
        );
        queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        read.slice(..)
            .map_async(wgpu::MapMode::Read, move |result| tx.send(result).unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        read.slice(..)
            .get_mapped_range()
            .unwrap()
            .chunks_exact(aligned as usize)
            .flat_map(|row| row[..row_bytes as usize].iter().copied())
            .collect()
    }

    #[test]
    #[ignore = "requires a native wgpu compute adapter"]
    fn anime4k_original_matches_upstream_glsl() {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("headless wgpu adapter");
        eprintln!("Anime4K parity adapter: {:?}", adapter.get_info());
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        for (index, kind) in [
            Anime4kKind::RestoreSmall,
            Anime4kKind::UpscaleSmall2x,
            Anime4kKind::RestoreSmallThenUpscaleSmall2x,
        ]
        .into_iter()
        .enumerate()
        {
            let mut filter = Anime4kFilter::new(&device, kind).unwrap();
            let scale = if index == 0 { 1 } else { 2 };
            let mut surfaces: Option<(wgpu::Texture, wgpu::Texture)> = None;
            for case in FIXTURES.split("\n\n") {
                let mut fields = case.split_whitespace();
                let label = fields.next().unwrap();
                let width: u32 = fields.next().unwrap().parse().unwrap();
                let height: u32 = fields.next().unwrap().parse().unwrap();
                let input_bytes = hex::decode(fields.next().unwrap()).unwrap();
                let oracle = hex::decode(fields.nth(index).unwrap()).unwrap();
                if !surfaces
                    .as_ref()
                    .is_some_and(|(input, _)| (input.width(), input.height()) == (width, height))
                {
                    let input = surface(
                        &device,
                        width,
                        height,
                        wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                    );
                    let output = surface(
                        &device,
                        width * scale,
                        height * scale,
                        wgpu::TextureUsages::COPY_SRC
                            | wgpu::TextureUsages::STORAGE_BINDING
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                    );
                    surfaces = Some((input, output));
                }
                let (input, output) = surfaces.as_ref().unwrap();
                queue.write_texture(
                    input.as_image_copy(),
                    &input_bytes,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(width * 4),
                        rows_per_image: Some(height),
                    },
                    input.size(),
                );
                let mut encoder = device.create_command_encoder(&Default::default());
                if label == "odd-first" {
                    let wrong_size =
                        surface(&device, width * scale + 1, height * scale, output.usage());
                    assert!(matches!(
                        filter.encode(&device, &mut encoder, input, &wrong_size, None),
                        Err(FilterError::TextureDimensions)
                    ));
                }
                filter
                    .encode(&device, &mut encoder, input, output, None)
                    .unwrap();
                let actual = readback(&device, &queue, encoder, output);
                assert_eq!(actual.len(), oracle.len());
                let (byte, (&a, &b)) = actual
                    .iter()
                    .zip(&oracle)
                    .enumerate()
                    .max_by_key(|(_, (a, b))| a.abs_diff(**b))
                    .unwrap();
                let delta = a.abs_diff(b);
                eprintln!("{kind:?} {label}: {width}x{height} x{scale}, max byte delta {delta}");
                // Covers FP16 rounding, shader contraction and RGBA8 conversion.
                assert!(
                    delta <= 1,
                    "{kind:?} {label} byte {byte}: WGSL {a}, GLSL {b}"
                );
                if scale == 1 {
                    assert!(
                        actual
                            .chunks_exact(4)
                            .zip(input_bytes.chunks_exact(4))
                            .all(|(a, b)| a[3] == b[3])
                    );
                }
            }
        }
    }
}
