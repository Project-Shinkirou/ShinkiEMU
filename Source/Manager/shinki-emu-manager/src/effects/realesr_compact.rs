use std::{io::Read, path::Path};

use sha2::{Digest, Sha256};
use wgpu::util::DeviceExt;

use super::{FilterError, engine::StageTimestamps};

const MAGIC: &[u8; 12] = b"SHINKISRVGG\0";
const HEADER: usize = 12 + 7 * 4 + 32;
const FEATURES: u32 = 64;
const BODY: usize = 16;
const HALO: u32 = BODY as u32 + 2;
const TILE_SIDE: u32 = 256;
const SHADER: &str = include_str!("../../../../../Assets/Effects/Builtin/srvgg_compact.wgsl");

struct Layer {
    offset: u32,
    inputs: u32,
    outputs: u32,
    prelu: bool,
}

fn layers(scale: u32) -> impl Iterator<Item = Layer> {
    let mut offset = 0;
    (0..BODY + 2).map(move |index| {
        let inputs = if index == 0 { 3 } else { FEATURES };
        let prelu = index <= BODY;
        let outputs = if prelu { FEATURES } else { 3 * scale * scale };
        let layer = Layer {
            offset,
            inputs,
            outputs,
            prelu,
        };
        offset += outputs * (inputs * 9 + 1 + u32::from(prelu));
        layer
    })
}

fn weight_count(scale: u32) -> usize {
    layers(scale)
        .map(|layer| layer.outputs * (layer.inputs * 9 + 1 + u32::from(layer.prelu)))
        .sum::<u32>() as usize
}

pub(super) struct Model {
    scale: u32,
    weights: Vec<u8>,
}

impl Model {
    pub(super) fn scale(&self) -> u32 {
        self.scale
    }

    pub(super) fn resolve(scale: u32, path: Option<&Path>) -> Result<Self, FilterError> {
        if let Some(path) = path {
            return Self::open(scale, path);
        }
        let directory = crate::platform::data_dir()
            .map_err(FilterError::Settings)?
            .join("effects")
            .join("models");
        let model = |s| directory.join(format!("realesr-animevideov3-x{s}.shinki-srvgg"));
        let requested = model(scale);
        // Upstream publishes this checkpoint at its native 4x scale.
        let (native, path) = match requested.try_exists() {
            Ok(false) if scale != 4 => (4, model(4)),
            _ => (scale, requested),
        };
        Self::open(native, &path)
    }

    fn open(scale: u32, path: &Path) -> Result<Self, FilterError> {
        let report = |error: &dyn std::fmt::Display| {
            FilterError::Settings(shinki_emu_manager_ui_slint::tr!(
                "无法加载 Real-ESRGAN 权重 {path}。请用 Assets/Effects/RealESRGAN/convert_srvgg.py 转换对应倍率的权重。详细信息：{error}",
                path = path.display(),
                error = error,
            ))
        };
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|e| report(&e))?
            .take((HEADER + weight_count(scale) * 4 + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| report(&e))?;
        Self::parse(scale, &bytes).map_err(|e| report(&e))
    }

    fn parse(scale: u32, bytes: &[u8]) -> Result<Self, &'static str> {
        if !(2..=4).contains(&scale) || bytes.len() < HEADER || &bytes[..12] != MAGIC {
            return Err("invalid SRVGG header");
        }
        let field = |index: usize| {
            let start = 12 + index * 4;
            u32::from_le_bytes(bytes[start..start + 4].try_into().unwrap())
        };
        if (0..6)
            .map(field)
            .ne([1, scale, 3, 3, FEATURES, BODY as u32])
        {
            return Err("model version, scale or architecture mismatch");
        }
        let width = match field(6) {
            16 => 2,
            32 => 4,
            _ => return Err("unsupported SRVGG precision"),
        };
        let payload = &bytes[HEADER..];
        if payload.len() != weight_count(scale) * width {
            return Err("invalid SRVGG payload size");
        }
        if Sha256::digest(payload)[..] != bytes[HEADER - 32..HEADER] {
            return Err("invalid SRVGG payload checksum");
        }
        let mut weights = Vec::with_capacity(weight_count(scale) * 4);
        for word in payload.chunks_exact(width) {
            let value = if width == 4 {
                f32::from_le_bytes(word.try_into().unwrap())
            } else {
                let bits = u16::from_le_bytes(word.try_into().unwrap());
                let exponent = (bits >> 10) & 31;
                let fraction = bits & 1023;
                let magnitude = match exponent {
                    0 => f32::from(fraction) * (1.0 / 16_777_216.0),
                    31 => f32::NAN,
                    _ => f32::from_bits(
                        (u32::from(exponent) + 112) << 23 | u32::from(fraction) << 13,
                    ),
                };
                if bits >> 15 == 0 {
                    magnitude
                } else {
                    -magnitude
                }
            };
            if !value.is_finite() {
                return Err("non-finite SRVGG weight");
            }
            weights.extend_from_slice(&value.to_le_bytes());
        }
        Ok(Self { scale, weights })
    }
}

struct Tile {
    extent: [u32; 2],
    feature_extent: [u32; 2],
    uniform: wgpu::Buffer,
}

fn tiles(device: &wgpu::Device, size: [u32; 2], side: u32) -> Vec<Tile> {
    let mut tiles = Vec::new();
    for y in (0..size[1]).step_by(side as usize) {
        for x in (0..size[0]).step_by(side as usize) {
            let origin = [x, y];
            let extent = std::array::from_fn(|i| side.min(size[i] - origin[i]));
            let start: [u32; 2] = std::array::from_fn(|i| origin[i].saturating_sub(HALO));
            let feature_extent =
                std::array::from_fn(|i| (origin[i] + extent[i] + HALO).min(size[i]) - start[i]);
            let bytes: Vec<_> = origin
                .into_iter()
                .chain(extent)
                .chain(start)
                .chain(feature_extent)
                .flat_map(u32::to_le_bytes)
                .collect();
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("SRVGG tile and receptive field"),
                contents: &bytes,
                usage: wgpu::BufferUsages::UNIFORM,
            });
            tiles.push(Tile {
                extent,
                feature_extent,
                uniform,
            });
        }
    }
    tiles
}

pub(super) struct SrvggFilter {
    scale: u32,
    pipelines: [wgpu::ComputePipeline; 3],
    weights: wgpu::Buffer,
    uniforms: Vec<wgpu::Buffer>,
    tile_side: u32,
    tiles: Option<([u32; 2], Vec<Tile>)>,
    scratch: Option<(wgpu::Extent3d, [wgpu::TextureView; 2])>,
}

impl SrvggFilter {
    pub(super) fn new(device: &wgpu::Device, model: Model) -> Result<Self, FilterError> {
        let limits = device.limits();
        if limits.max_uniform_buffers_per_shader_stage < 2
            || limits.max_storage_buffers_per_shader_stage < 1
            || limits.max_storage_buffer_binding_size < model.weights.len() as u64
            || limits.max_buffer_size < model.weights.len() as u64
            || limits.max_texture_array_layers < FEATURES / 4
            || limits.max_compute_workgroups_per_dimension < FEATURES / 4
            || limits.max_compute_invocations_per_workgroup < 64
            || limits.max_compute_workgroup_size_x < 8
            || limits.max_compute_workgroup_size_y < 8
        {
            return Err(FilterError::CapabilityMissing);
        }
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("SRVGGNetCompact"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipelines = ["first_layer", "body_layer", "reconstruct"].map(|entry| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        });
        let weights = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("SRVGG convolution weights"),
            contents: &model.weights,
            usage: wgpu::BufferUsages::STORAGE,
        });
        let uniforms = layers(model.scale)
            .map(|layer| {
                let bytes: Vec<_> = [layer.offset, layer.inputs, layer.outputs, model.scale]
                    .into_iter()
                    .flat_map(u32::to_le_bytes)
                    .collect();
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("SRVGG layer parameters"),
                    contents: &bytes,
                    usage: wgpu::BufferUsages::UNIFORM,
                })
            })
            .collect();
        Ok(Self {
            scale: model.scale,
            pipelines,
            weights,
            uniforms,
            scratch: None,
            tile_side: TILE_SIDE,
            tiles: None,
        })
    }

    pub(super) fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Texture,
        output: &wgpu::Texture,
        timing: Option<StageTimestamps<'_>>,
    ) -> Result<(), FilterError> {
        let rgba8 = wgpu::TextureFormat::Rgba8Unorm;
        if input.format() != rgba8 || output.format() != rgba8 {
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
        let input_size = input.size();
        let max_groups = device.limits().max_compute_workgroups_per_dimension;
        if input_size.width.checked_mul(self.scale) != Some(output.width())
            || input_size.height.checked_mul(self.scale) != Some(output.height())
            || (self.tile_side * self.scale).div_ceil(8) > max_groups
            || [input, output].into_iter().any(|t| {
                t.depth_or_array_layers() != 1
                    || t.sample_count() != 1
                    || t.dimension() != wgpu::TextureDimension::D2
            })
        {
            return Err(FilterError::TextureDimensions);
        }
        let dimensions = [input_size.width, input_size.height];
        if self
            .tiles
            .as_ref()
            .is_none_or(|(shape, _)| *shape != dimensions)
        {
            self.tiles = Some((dimensions, tiles(device, dimensions, self.tile_side)));
        }
        let tiles = &self.tiles.as_ref().unwrap().1;
        let size = wgpu::Extent3d {
            width: input_size.width.min(self.tile_side + 2 * HALO),
            height: input_size.height.min(self.tile_side + 2 * HALO),
            depth_or_array_layers: FEATURES / 4,
        };
        if self
            .scratch
            .as_ref()
            .is_none_or(|(current, _)| *current != size)
        {
            self.scratch = Some((
                size,
                std::array::from_fn(|_| {
                    device
                        .create_texture(&wgpu::TextureDescriptor {
                            label: Some("SRVGG feature array"),
                            size,
                            mip_level_count: 1,
                            sample_count: 1,
                            dimension: wgpu::TextureDimension::D2,
                            format: wgpu::TextureFormat::Rgba16Float,
                            usage: wgpu::TextureUsages::TEXTURE_BINDING
                                | wgpu::TextureUsages::STORAGE_BINDING,
                            view_formats: &[],
                        })
                        .create_view(&wgpu::TextureViewDescriptor {
                            dimension: Some(wgpu::TextureViewDimension::D2Array),
                            ..Default::default()
                        })
                }),
            ));
        }
        let (_, scratch) = self.scratch.as_ref().unwrap();
        let input_view = input.create_view(&wgpu::TextureViewDescriptor {
            mip_level_count: Some(1),
            ..Default::default()
        });
        let output_view = output.create_view(&wgpu::TextureViewDescriptor {
            mip_level_count: Some(1),
            ..Default::default()
        });
        for (tile_index, tile) in tiles.iter().enumerate() {
            for (index, uniform) in self.uniforms.iter().enumerate() {
                let first = index == 0;
                let last = index == BODY + 1;
                let pipeline = &self.pipelines[if first {
                    0
                } else if last {
                    2
                } else {
                    1
                }];
                let view = |binding, t| wgpu::BindGroupEntry {
                    binding,
                    resource: wgpu::BindingResource::TextureView(t),
                };
                let mut entries = vec![
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: self.weights.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: tile.uniform.as_entire_binding(),
                    },
                ];
                if first || last {
                    entries.push(view(0, &input_view));
                }
                if !first {
                    entries.push(view(1, &scratch[(index + 1) % 2]));
                }
                if last {
                    entries.push(view(3, &output_view));
                } else {
                    entries.push(view(2, &scratch[index % 2]));
                }
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &entries,
                });
                let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("SRVGG convolution"),
                    timestamp_writes: StageTimestamps::for_pass(
                        timing,
                        first && tile_index == 0,
                        last && tile_index + 1 == tiles.len(),
                    ),
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &group, &[]);
                let extent = if last {
                    tile.extent.map(|d| d * self.scale)
                } else {
                    tile.feature_extent
                };
                pass.dispatch_workgroups(
                    extent[0].div_ceil(8),
                    extent[1].div_ceil(8),
                    if last { 1 } else { FEATURES / 4 },
                );
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::{
        anime4k_original::tests::{readback, test_device, test_surfaces},
        gpu_checked,
    };

    fn synthetic(scale: u32, precision: u32) -> Vec<u8> {
        let mut weights = vec![0.0_f32; weight_count(scale)];
        for (index, layer) in layers(scale).enumerate() {
            let stride = (layer.inputs * 9) as usize;
            let offset = layer.offset as usize;
            let channels = layer.outputs as usize;
            for c in 0..channels {
                let bias = offset + channels * stride + c;
                weights[bias] = ((c % 5) as f32 - 2.0) / 128.0;
                let start = offset + c * stride;
                let primary = (c % layer.inputs as usize) * 9;
                let other = ((c + 1) % layer.inputs as usize) * 9;
                weights[start + primary + 4] = if index == 0 { -0.5 } else { 0.875 };
                weights[start + other + (index + c) % 9] += 0.125;
                if layer.prelu {
                    weights[bias + channels] = [0.25, 0.5, 0.75, 1.0][c % 4];
                }
            }
        }
        let payload: Vec<u8> = if precision == 32 {
            weights.into_iter().flat_map(f32::to_le_bytes).collect()
        } else {
            // The synthetic coefficients are powers of two or exact binary fractions.
            weights
                .into_iter()
                .flat_map(|value| {
                    let bits = value.to_bits();
                    let half = if value == 0.0 {
                        0
                    } else {
                        ((bits >> 16) as u16 & 0x8000)
                            | ((((bits >> 23) & 255) - 112) as u16) << 10
                            | ((bits >> 13) as u16 & 1023)
                    };
                    half.to_le_bytes()
                })
                .collect()
        };
        let mut bytes = MAGIC.to_vec();
        for value in [1, scale, 3, 3, 64, 16, precision] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(Sha256::digest(&payload));
        bytes.extend(payload);
        bytes
    }

    #[test]
    fn srvgg_parser_validates_shape_length_checksum_and_weights() {
        let bytes = synthetic(2, 32);
        let half = synthetic(2, 16);
        let expected = Model::parse(2, &bytes).unwrap();
        assert_eq!(expected.weights, Model::parse(2, &half).unwrap().weights);
        assert!(Model::parse(3, &bytes).is_err());
        assert!(Model::parse(1, &bytes).is_err());
        assert!(Model::parse(2, &bytes[..HEADER - 1]).is_err());
        assert!(Model::parse(2, &bytes[..bytes.len() - 1]).is_err());
        for offset in [0, 12, 16, 20, 24, 28, 32, 36, 40, HEADER] {
            let mut corrupt = bytes.clone();
            corrupt[offset] ^= 128;
            assert!(Model::parse(2, &corrupt).is_err(), "offset {offset}");
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(Model::parse(2, &trailing).is_err());
        let mut nonfinite = bytes;
        nonfinite[HEADER..HEADER + 4].copy_from_slice(&f32::INFINITY.to_le_bytes());
        let hash = Sha256::digest(&nonfinite[HEADER..]);
        nonfinite[HEADER - 32..HEADER].copy_from_slice(&hash);
        assert!(Model::parse(2, &nonfinite).is_err());
    }

    fn cpu_reference(model: &Model, input: &[u8], width: usize, height: usize) -> Vec<u8> {
        let weights: Vec<_> = model
            .weights
            .chunks_exact(4)
            .map(|word| f32::from_le_bytes(word.try_into().unwrap()))
            .collect();
        let mut features: Vec<_> = input
            .chunks_exact(4)
            .flat_map(|p| p[..3].iter().map(|&v| f32::from(v) / 255.0))
            .collect();
        for layer in layers(model.scale) {
            let inputs = layer.inputs as usize;
            let outputs = layer.outputs as usize;
            let offset = layer.offset as usize;
            let biases = offset + outputs * inputs * 9;
            let mut next = vec![0.0; width * height * outputs];
            for y in 0..height {
                for x in 0..width {
                    for c in 0..outputs {
                        let mut sum = weights[biases + c];
                        for i in 0..inputs {
                            for ky in 0..3 {
                                for kx in 0..3 {
                                    let tx = (x + kx).wrapping_sub(1);
                                    let ty = (y + ky).wrapping_sub(1);
                                    if tx < width && ty < height {
                                        let k = offset + (c * inputs + i) * 9 + ky * 3 + kx;
                                        sum +=
                                            weights[k] * features[(ty * width + tx) * inputs + i];
                                    }
                                }
                            }
                        }
                        if layer.prelu && sum < 0.0 {
                            sum *= weights[biases + outputs + c];
                        }
                        next[(y * width + x) * outputs + c] = sum;
                    }
                }
            }
            features = next;
        }
        let scale = model.scale as usize;
        let phases = scale * scale;
        let pixel = |x: isize, y: isize, c| {
            let x = x.clamp(0, width as isize - 1) as usize;
            let y = y.clamp(0, height as isize - 1) as usize;
            f32::from(input[(y * width + x) * 4 + c]) / 255.0
        };
        let mut result = Vec::new();
        for y in 0..height * scale {
            for x in 0..width * scale {
                let fx = (x as f32 + 0.5) / scale as f32 - 0.5;
                let fy = (y as f32 + 0.5) / scale as f32 - 0.5;
                let ix = fx.floor() as isize;
                let iy = fy.floor() as isize;
                let (u, v) = (fx - ix as f32, fy - iy as f32);
                let phase = y % scale * scale + x % scale;
                for c in 0..4 {
                    let a = pixel(ix, iy, c) * (1.0 - u) + pixel(ix + 1, iy, c) * u;
                    let b = pixel(ix, iy + 1, c) * (1.0 - u) + pixel(ix + 1, iy + 1, c) * u;
                    let mut value = a * (1.0 - v) + b * v;
                    if c < 3 {
                        value += features
                            [((y / scale) * width + x / scale) * 3 * phases + c * phases + phase];
                    }
                    result.push((value.clamp(0.0, 1.0) * 255.0).round() as u8);
                }
            }
        }
        result
    }

    #[test]
    #[ignore = "requires a native wgpu compute adapter"]
    fn srvgg_gpu_matches_cpu_forward() {
        let (device, queue) = test_device();
        let pixels = [
            9, 42, 81, 255, 200, 13, 44, 77, 71, 23, 99, 0, 196, 87, 91, 129, 39, 255, 7, 200, 13,
            67, 33, 135,
        ];
        for scale in 2..=4 {
            let model =
                Model::parse(scale, &synthetic(scale, if scale == 3 { 32 } else { 16 })).unwrap();
            let expected = cpu_reference(&model, &pixels, 3, 2);
            let (filter, encoder, output) = gpu_checked(&device, || {
                let mut filter = SrvggFilter::new(&device, model)?;
                // Force a tile seam in this small CPU-reference fixture.
                filter.tile_side = 2;
                let (input, output) =
                    test_surfaces(&device, &queue, &pixels, (3, 2), (3 * scale, 2 * scale));
                let mut encoder = device.create_command_encoder(&Default::default());
                filter.encode(&device, &mut encoder, &input, &output, None)?;
                Ok((filter, encoder, output))
            })
            .unwrap();
            let actual = readback(&device, &queue, encoder, &output);
            drop(filter);
            assert_eq!(actual.len(), expected.len());
            let delta = actual
                .iter()
                .zip(expected)
                .map(|(&a, b)| a.abs_diff(b))
                .max()
                .unwrap();
            eprintln!("SRVGG {scale}x maximum byte delta: {delta}");
            assert!(
                delta <= 1,
                "{scale}x with FP16 features had byte delta {delta}"
            );
        }
    }
}
