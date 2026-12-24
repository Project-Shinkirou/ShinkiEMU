use super::engine::{FilterError, FilterOptions, StageTimestamps};
use sha2::{Digest, Sha256};
use std::io::Read;
use wgpu::{util::DeviceExt, *};

// The SyncGap sampling grid is part of the model output. Enlarging only
// the reconstruction tiles saves redundant halo convolutions.
const SIDE: u32 = 64;
const WIDE_SIDE: u32 = 96;
const MODELS: [(&str, &str); 3] = [
    (
        "up2x-no-denoise.bin",
        "7f135a712830b16678cb8247b9517308c5f3858fca9b10e1c3ad5ef6e261de0c",
    ),
    (
        "up2x-conservative.bin",
        "91c72c136e7ff8556323d4449c5ceeff22d9829bf8463a01137cadb8d59b84a0",
    ),
    (
        "up4x-no-denoise.bin",
        "aa3d9bda3f46bb48f709d874ccaf67877e94a2fd6cedca7dac5ccb3bf714e066",
    ),
];

pub(super) struct Model {
    pub scale: u32,
    pub(super) raw: Vec<u8>,
}
impl Model {
    pub fn resolve(index: usize, options: &FilterOptions) -> Result<Self, FilterError> {
        let dir = (options.model_directory)().map_err(FilterError::Settings)?;
        let (file, hash) = MODELS[index];
        let path = dir.join("realcugan-se").join(file);
        let mut raw = Vec::new();
        std::fs::File::open(&path)
            .and_then(|f| f.take(3 << 20).read_to_end(&mut raw))
            .map_err(|e| FilterError::Settings((options.model_error)(&path, &e)))?;
        if Sha256::digest(&raw)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
            != hash
        {
            return Err(FilterError::Settings((options.model_error)(
                &path,
                &"Real-CUGAN SE SHA-256 mismatch",
            )));
        }
        Ok(Self {
            scale: if index == 2 { 4 } else { 2 },
            raw,
        })
    }
}

// Each layer produces a distinct logical tensor. Reuse its region only
// after the last consumer, including both U-Net skip connections.
#[derive(Clone, Copy)]
struct Op {
    src: usize,
    other: usize,
    kind: u32,
    k: u32,
    stride: u32,
    act: u32,
    c: u32,
}
fn graph(scale: u32) -> Vec<Op> {
    let mut ops = vec![Op {
        src: 0,
        other: 0,
        kind: 0,
        k: 0,
        stride: 0,
        act: 0,
        c: 3,
    }];
    fn layer(ops: &mut Vec<Op>, kind: u32, c: u32, k: u32, stride: u32, act: u32) -> usize {
        let src = ops.len() - 1;
        ops.push(Op {
            src,
            other: 0,
            kind,
            c,
            k,
            stride,
            act,
        });
        src + 1
    }
    fn conv(ops: &mut Vec<Op>, c: u32) -> usize {
        layer(ops, 1, c, 3, 1, 2)
    }
    fn add(ops: &mut Vec<Op>, other: usize) {
        let src = ops.len() - 1;
        ops.push(Op {
            src,
            other,
            kind: 5,
            c: ops[src].c,
            k: 0,
            stride: 0,
            act: 0,
        });
    }
    fn attention(ops: &mut Vec<Op>) -> usize {
        let src = ops.len() - 1;
        let c = ops[src].c;
        layer(ops, 3, c, 0, 0, 0);
        layer(ops, 1, c / 8, 1, 1, 1);
        let other = layer(ops, 1, c, 1, 1, 4);
        ops.push(Op {
            src,
            other,
            kind: 4,
            c,
            k: 0,
            stride: 0,
            act: 0,
        });
        other + 1
    }
    let mid = if scale == 2 { 3 } else { 64 };
    conv(&mut ops, 32);
    let a = conv(&mut ops, 64);
    layer(&mut ops, 1, 64, 2, 2, 2);
    conv(&mut ops, 128);
    conv(&mut ops, 64);
    attention(&mut ops);
    layer(&mut ops, 2, 64, 2, 2, 2);
    add(&mut ops, a);
    conv(&mut ops, 64);
    let base = layer(&mut ops, 2, mid, 4, 2, 0);
    conv(&mut ops, 32);
    let b = conv(&mut ops, 64);
    layer(&mut ops, 1, 64, 2, 2, 2);
    conv(&mut ops, 64);
    conv(&mut ops, 128);
    let d = attention(&mut ops);
    layer(&mut ops, 1, 128, 2, 2, 2);
    conv(&mut ops, 256);
    conv(&mut ops, 128);
    attention(&mut ops);
    layer(&mut ops, 2, 128, 2, 2, 2);
    add(&mut ops, d);
    conv(&mut ops, 64);
    conv(&mut ops, 64);
    attention(&mut ops);
    layer(&mut ops, 2, 64, 2, 2, 2);
    add(&mut ops, b);
    conv(&mut ops, 64);
    layer(&mut ops, 1, mid, 3, 1, 0);
    add(&mut ops, base);
    if scale == 4 {
        layer(&mut ops, 1, 12, 3, 1, 0);
    }
    layer(&mut ops, 6, 3, 0, 0, 0);
    ops
}

// Only the three checksum-pinned models above reach this conversion.
// ncnn stores OIHW FP16 kernels, then FP32 biases. Pack as HWIO, padding RGB to four lanes.
fn weights(ops: &[Op], raw: &[u8]) -> (Vec<u32>, Vec<u8>) {
    let mut starts = Vec::new();
    let mut bytes = Vec::new();
    let mut pos = 0;
    for op in ops {
        starts.push((bytes.len() / 16) as u32);
        if !matches!(op.kind, 1 | 2) {
            continue;
        }
        let inputs = ops[op.src].c as usize;
        let outputs = op.c as usize;
        let area = (op.k * op.k) as usize;
        let end = pos + 4 + 2 * inputs * outputs * area;
        assert_eq!(&raw[pos..pos + 4], &[71, 107, 48, 1]);
        bytes.extend_from_slice(&raw[end..end + outputs * 4]);
        bytes.resize(bytes.len().next_multiple_of(16), 0);
        for k in 0..area {
            for i in 0..inputs.next_multiple_of(4) {
                for o in 0..outputs.next_multiple_of(4) {
                    let value = if o < outputs && i < inputs {
                        let offset = pos + 4 + 2 * ((o * inputs + i) * area + k);
                        let bits = u16::from_le_bytes([raw[offset], raw[offset + 1]]);
                        super::realesr_compact::decode_half(bits)
                    } else {
                        0.0
                    };
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
            }
        }
        pos = end + outputs * 4;
    }
    assert_eq!(pos, raw.len());
    (starts, bytes)
}

type Tensor = [u32; 4];
fn plan(ops: &[Op], scale: u32, w: u32, h: u32) -> (Vec<Tensor>, u32) {
    let mut tensors: Vec<Tensor> = vec![];
    let mut live: Vec<(usize, u32, u32)> = vec![];
    let mut peak = 0;
    for (i, op) in ops.iter().enumerate() {
        let dim = |axis: usize, n: u32| {
            if op.kind == 0 {
                return n.next_multiple_of(2) + if scale == 2 { 36 } else { 38 };
            }
            let v = tensors[op.src][axis];
            match op.kind {
                1 => (v - op.k) / op.stride + 1,
                2 => v * 2 - if op.k == 4 { 4 } else { 0 },
                3 => 1,
                6 => n * scale,
                _ => v,
            }
        };
        let (x, y, z) = (dim(0, w), dim(1, h), op.c.div_ceil(4));
        let size = x * y * z;
        live.retain(|(last, _, _)| *last >= i);
        let mut offset = 0;
        for &(_, begin, end) in &live {
            if offset + size <= begin {
                break;
            }
            offset = end;
        }
        if op.kind != 6 {
            let last = ops
                .iter()
                .rposition(|next| next.src == i || (matches!(next.kind, 4 | 5) && next.other == i))
                .unwrap();
            live.push((last, offset, offset + size));
            live.sort_by_key(|v| v.1);
            peak = peak.max(offset + size);
        }
        tensors.push([x, y, z, offset]);
    }
    (tensors, peak)
}

// Four SE layers use 64, 128, 128 and 64 channels. Keep their
// image-wide means outside the transient tensor allocator.
const GAP_GROUPS: u32 = (64 + 128 + 128 + 64) / 4;
const PARAM_BYTES: u64 = 80;
const BATCH_TILES: usize = 6;

#[derive(Clone, Copy)]
struct Dispatch {
    pipeline: usize,
    groups: [u32; 3],
}
struct Schedule {
    size: [u32; 2],
    params: Buffer,
    dispatches: Vec<Dispatch>,
    ends: Vec<usize>,
    stride: u32,
}

// Sample a centered tile in each stratum (at most 3x3 tiles). Use both
// ends for two-tile axes. The output sweep uses identical gates everywhere.
fn representatives(n: u32) -> Vec<u32> {
    let count = n.div_ceil(3).max(2).min(n);
    (0..count).map(|i| (2 * i + 1) * n / (2 * count)).collect()
}
impl Schedule {
    fn new(device: &Device, size: [u32; 2], net: &Cugan) -> Result<Self, FilterError> {
        let [width, height] = size;
        let nx = width.div_ceil(SIDE);
        let ny = height.div_ceil(SIDE);
        let mut tiles = Vec::new();
        if nx * ny > 1 {
            for y in representatives(ny) {
                for x in representatives(nx) {
                    tiles.push((x * SIDE, y * SIDE));
                }
            }
        }
        let samples = tiles.len();
        let stop = net.ops.iter().rposition(|op| op.kind == 3).unwrap() + 1;
        let stride = device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(PARAM_BYTES as u32)
            .next_power_of_two();
        let out_side = net.output_side;
        let count = width.div_ceil(out_side) * height.div_ceil(out_side);
        let length = (samples * stop + count as usize * net.ops.len()) as u64 * u64::from(stride);
        if length > device.limits().max_buffer_size || length > u32::MAX as u64 {
            return Err(FilterError::TextureDimensions);
        }
        let mut bytes = Vec::with_capacity(length as usize);
        let mut dispatches = vec![];
        let mut ends = vec![];
        for y in (0..height).step_by(out_side as usize) {
            for x in (0..width).step_by(out_side as usize) {
                tiles.push((x, y));
            }
        }
        for (tile, (x, y)) in tiles.into_iter().enumerate() {
            let phase = if samples == 0 {
                0
            } else if tile == 0 {
                1
            } else if tile < samples {
                2
            } else {
                3
            };
            let side = if tile < samples { SIDE } else { out_side };
            let (tensors, peak) = plan(
                &net.ops,
                net.scale,
                side.min(width - x),
                side.min(height - y),
            );
            if peak > net.gap_start {
                return Err(FilterError::TextureDimensions);
            }
            let mut gap = net.gap_start;
            for (i, op) in net.ops.iter().enumerate() {
                if tile < samples && i == stop {
                    break;
                }
                let [w, h, z, _] = tensors[i];
                let mut skip = tensors[op.other];
                let dispatch = match op.kind {
                    1 => Dispatch {
                        pipeline: 1,
                        groups: [z.div_ceil(16), w.div_ceil(16), h],
                    },
                    3 => {
                        skip = [gap, phase, samples as u32, 0];
                        gap += z;
                        Dispatch {
                            pipeline: 2,
                            groups: [z, 1, 1],
                        }
                    }
                    _ => Dispatch {
                        pipeline: 0,
                        groups: [w.div_ceil(8), h.div_ceil(8), z],
                    },
                };
                bytes.extend(
                    tensors[op.src]
                        .into_iter()
                        .chain(tensors[i])
                        .chain(skip)
                        .chain([
                            op.kind,
                            op.k,
                            op.stride,
                            op.act,
                            net.offsets[i],
                            net.scale,
                            x,
                            y,
                        ])
                        .flat_map(u32::to_le_bytes),
                );
                dispatches.push(dispatch);
                bytes.resize(dispatches.len() * stride as usize, 0);
            }
            debug_assert_eq!(gap, net.gap_start + GAP_GROUPS);
            ends.push(dispatches.len());
        }
        let params = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Real-CUGAN dispatches"),
            contents: &bytes,
            usage: BufferUsages::UNIFORM,
        });
        Ok(Self {
            size,
            params,
            dispatches,
            ends,
            stride,
        })
    }
}

fn pipelines(device: &Device) -> ([ComputePipeline; 3], BindGroupLayout) {
    let types = [
        BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: false },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        },
        BindingType::StorageTexture {
            access: StorageTextureAccess::WriteOnly,
            format: TextureFormat::Rgba8Unorm,
            view_dimension: TextureViewDimension::D2,
        },
        BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: BufferSize::new(16),
        },
        BindingType::Buffer {
            ty: BufferBindingType::Storage { read_only: false },
            has_dynamic_offset: false,
            min_binding_size: BufferSize::new(16),
        },
        BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: true,
            min_binding_size: BufferSize::new(PARAM_BYTES),
        },
    ];
    let entries = types
        .into_iter()
        .enumerate()
        .map(|(i, ty)| BindGroupLayoutEntry {
            binding: i as u32,
            visibility: ShaderStages::COMPUTE,
            ty,
            count: None,
        })
        .collect::<Vec<_>>();
    let group = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("Real-CUGAN SE"),
        entries: &entries,
    });
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[Some(&group)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(include_wgsl!(
        "../../../../../Assets/Effects/RealCUGAN/cugan.wgsl"
    ));
    let kernels = ["main", "conv", "pool"].map(|entry| {
        device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some(entry),
            layout: Some(&layout),
            module: &module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            cache: None,
        })
    });
    (kernels, group)
}

pub(super) struct Cugan {
    kernels: [ComputePipeline; 3],
    layout: BindGroupLayout,
    schedule: Option<Schedule>,
    gap_start: u32,
    model: Buffer,
    scratch: Option<Buffer>,
    output_side: u32,
    scale: u32,
    ops: Vec<Op>,
    offsets: Vec<u32>,
}
impl Cugan {
    pub fn new(device: &Device, model: Model) -> Result<Self, FilterError> {
        let scale = model.scale;
        let ops = graph(scale);
        let limits = device.limits();
        let limit = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let wide = scale == 2
            && !cfg!(any(
                target_os = "android",
                target_os = "ios",
                target_env = "ohos"
            ))
            && device.adapter_info().device_type == DeviceType::DiscreteGpu;
        let mut output_side = if wide { WIDE_SIDE } else { SIDE };
        let peak = loop {
            let (_, peak) = plan(&ops, scale, output_side, output_side);
            if u64::from(peak + GAP_GROUPS) * 16 <= limit {
                break peak;
            }
            if output_side == SIDE {
                return Err(FilterError::CapabilityMissing);
            }
            output_side = SIDE;
        };
        let (offsets, contents) = weights(&ops, &model.raw);
        let model = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("Real-CUGAN SE weights"),
            contents: &contents,
            usage: BufferUsages::STORAGE,
        });
        let (kernels, layout) = pipelines(device);
        Ok(Self {
            kernels,
            layout,
            schedule: None,
            gap_start: peak,
            model,
            scratch: None,
            output_side,
            scale,
            ops,
            offsets,
        })
    }
    pub fn release_scratch(&mut self) {
        self.scratch = None;
        self.schedule = None;
    }

    pub fn encode(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder,
        input: &Texture,
        output: &Texture,
        timing: Option<StageTimestamps<'_>>,
    ) -> Result<(), FilterError> {
        self.run(device, encoder, input, output, timing, None)
    }
    pub fn run(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder,
        input: &Texture,
        output: &Texture,
        timing: Option<StageTimestamps<'_>>,
        batch: Option<(&Queue, &std::sync::atomic::AtomicBool)>,
    ) -> Result<(), FilterError> {
        let views = [input, output].map(|t| t.create_view(&Default::default()));
        let size = [input.width(), input.height()];
        if self.schedule.as_ref().is_none_or(|p| p.size != size) {
            self.schedule = Some(Schedule::new(device, size, self)?);
        }
        let plan = self.schedule.as_ref().unwrap();
        let params = BindingResource::Buffer(BufferBinding {
            buffer: &plan.params,
            offset: 0,
            size: BufferSize::new(PARAM_BYTES),
        });
        let entries = [
            BindingResource::TextureView(&views[0]),
            BindingResource::TextureView(&views[1]),
            self.model.as_entire_binding(),
            self.scratch
                .get_or_insert_with(|| {
                    device.create_buffer(&BufferDescriptor {
                        label: Some("Real-CUGAN tile"),
                        size: u64::from(self.gap_start + GAP_GROUPS) * 16,
                        usage: BufferUsages::STORAGE,
                        mapped_at_creation: false,
                    })
                })
                .as_entire_binding(),
            params,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, resource)| BindGroupEntry {
            binding: i as u32,
            resource,
        })
        .collect::<Vec<_>>();
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Real-CUGAN SE"),
            layout: &self.layout,
            entries: &entries,
        });
        let mut start = 0;
        // Preserve the previous cancellation granularity on larger tiles.
        let batch_size = if self.output_side > SIDE {
            3
        } else {
            BATCH_TILES
        };
        for chunk in plan.ends.chunks(batch_size) {
            let end = *chunk.last().unwrap();
            let last = end == plan.dispatches.len();
            if batch.is_some_and(|(_, cancel)| cancel.load(std::sync::atomic::Ordering::Relaxed)) {
                return Err(FilterError::Settings("asset job cancelled".into()));
            }
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
                timestamp_writes: StageTimestamps::for_pass(timing, start == 0, last),
                ..Default::default()
            });
            let mut active = usize::MAX;
            for i in start..end {
                let op = plan.dispatches[i];
                if active != op.pipeline {
                    pass.set_pipeline(&self.kernels[op.pipeline]);
                    active = op.pipeline;
                }
                pass.set_bind_group(0, &group, &[i as u32 * plan.stride]);
                let [x, y, z] = op.groups;
                pass.dispatch_workgroups(x, y, z);
            }
            drop(pass);
            start = end;
            if let Some((queue, _)) = batch
                && !last
            {
                let previous =
                    std::mem::replace(encoder, device.create_command_encoder(&Default::default()));
                let index = queue.submit([previous.finish()]);
                device
                    .poll(PollType::Wait {
                        submission_index: Some(index),
                        timeout: None,
                    })
                    .map_err(|e| FilterError::GpuValidation(e.to_string()))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_grid_is_bounded_and_unique() {
        for n in 1..=256 {
            let xs = representatives(n);
            assert_eq!(xs.len(), n.div_ceil(3).max(2).min(n) as usize);
            assert!(xs.windows(2).all(|pair| pair[0] < pair[1]));
            assert!(xs.iter().all(|&x| x < n));
        }
    }

    #[test]
    #[ignore = "native compute adapter and SHINKI_CUGAN_TEST_DIR required"]
    fn cugan_shared_gates_on_flat_boundary_and_reuse() {
        use super::super::anime4k_original::tests::{readback, test_device, test_surfaces};
        let (device, queue) = test_device();
        let options = FilterOptions {
            model_directory: || Ok(std::env::var_os("SHINKI_CUGAN_TEST_DIR").unwrap().into()),
            ..Default::default()
        };
        for index in 0..3 {
            let model = Model::resolve(index, &options).unwrap();
            let s = model.scale;
            let mut net = Cugan::new(&device, model).unwrap();
            let mut first = None;
            // Different surroundings, identical input within the receptive
            // field of the seam. Compare pixels of matching subpixel phase.
            for seed in [31u8, 174, 31] {
                let pixels = (0..193 * 15)
                    .flat_map(|i| {
                        let x = i % 193;
                        if x < 30 {
                            [seed, 35, 40, 255]
                        } else if x > 126 {
                            [(i * 53) as u8, seed, 202, 255]
                        } else {
                            [117, 130, 166, 255]
                        }
                    })
                    .collect::<Vec<_>>();
                let (input, output) =
                    test_surfaces(&device, &queue, &pixels, (193, 15), (193 * s, 15 * s));
                let mut encoder = device.create_command_encoder(&Default::default());
                net.encode(&device, &mut encoder, &input, &output, None)
                    .unwrap();
                let rgb = readback(&device, &queue, encoder, &output);
                for row in rgb.chunks_exact((193 * s * 4) as usize) {
                    let center = net.output_side as usize * s as usize * 4;
                    let span = 4 * s as usize * 4;
                    assert_eq!(&row[center - span..center], &row[center..center + span]);
                }
                if seed == 31 {
                    if let Some(ref expected) = first {
                        assert_eq!(&rgb, expected);
                    }
                    first = Some(rgb);
                } else {
                    net.release_scratch();
                    assert!(net.scratch.is_none() && net.schedule.is_none());
                }
            }
        }
    }

    #[test]
    fn cugan_scratch_fits() {
        for scale in [2, 4] {
            let ops = graph(scale);
            let side = if scale == 2 { WIDE_SIDE } else { SIDE };
            let (_, peak) = plan(&ops, scale, side, side);
            for w in 1..=side {
                for h in 1..=side {
                    let (t, size) = plan(&ops, scale, w, h);
                    assert!(size <= peak, "{scale} {w} {h} {size} {peak}");
                    let a = t[t.len() - 2];
                    assert_eq!(
                        a[0],
                        w.next_multiple_of(2) * 2 + if scale == 2 { 0 } else { 2 }
                    );
                }
            }
        }
    }
    #[test]
    #[ignore = "native compute adapter and SHINKI_CUGAN_TEST_DIR required"]
    fn cugan_matches_ncnn() {
        use super::super::anime4k_original::tests::{readback, test_device, test_surfaces};
        let (device, queue) = test_device();
        let bytes = (0..9 * 7)
            .flat_map(|i| {
                [
                    (i * 111) as u8,
                    (i * 111 + 37) as u8,
                    (i * 111 + 74) as u8,
                    255,
                ]
            })
            .collect::<Vec<_>>();
        let options = FilterOptions {
            model_directory: || Ok(std::env::var_os("SHINKI_CUGAN_TEST_DIR").unwrap().into()),
            ..Default::default()
        };
        for (i, expected) in [
            &include_bytes!("../../../../../Assets/Effects/RealCUGAN/up2x-no-denoise.ref")[..],
            &include_bytes!("../../../../../Assets/Effects/RealCUGAN/up2x-conservative.ref")[..],
            &include_bytes!("../../../../../Assets/Effects/RealCUGAN/up4x-no-denoise.ref")[..],
        ]
        .into_iter()
        .enumerate()
        {
            let model = Model::resolve(i, &options).unwrap();
            let s = model.scale;
            let (input, output) = test_surfaces(&device, &queue, &bytes, (9, 7), (9 * s, 7 * s));
            let mut encoder = device.create_command_encoder(&Default::default());
            Cugan::new(&device, model)
                .unwrap()
                .encode(&device, &mut encoder, &input, &output, None)
                .unwrap();
            let pixels = readback(&device, &queue, encoder, &output);
            let error = pixels
                .chunks_exact(4)
                .flat_map(|px| px[..3].iter())
                .zip(expected)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            assert!(
                error <= 2,
                "model {i} max error {error} {:?} {:?}",
                &pixels[..8],
                &expected[..6]
            );
        }
    }
}
