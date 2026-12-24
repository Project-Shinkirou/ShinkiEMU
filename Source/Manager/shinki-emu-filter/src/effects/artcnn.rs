use super::engine::{FilterError, StageTimestamps};
use wgpu::{util::DeviceExt, *};

const SIDE: u32 = 128;
const BORDER: u32 = 7;
const PLANE: u32 = (SIDE + 2 * BORDER) * (SIDE + 2 * BORDER);

pub(super) struct Art {
    channels: u32,
    pipeline: ComputePipeline,
    weights: Buffer,
    scratch: Buffer,
    uniforms: Vec<Buffer>,
    size: [u32; 2],
}
impl Art {
    pub fn new(device: &Device, channels: u32) -> Self {
        let bytes: &[u8] = if channels == 16 {
            include_bytes!("../../../../../Assets/Effects/ArtCNN/ArtCNN_C4F16.bin")
        } else {
            include_bytes!("../../../../../Assets/Effects/ArtCNN/ArtCNN_C4F32.bin")
        };
        let weights = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("ArtCNN weights"),
            contents: bytes,
            usage: BufferUsages::STORAGE,
        });
        let scratch = device.create_buffer(&BufferDescriptor {
            label: Some("ArtCNN features"),
            size: u64::from(PLANE * channels * 3 * 4),
            usage: BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(include_wgsl!(
            "../../../../../Assets/Effects/ArtCNN/artcnn.wgsl"
        ));
        let pipeline = device.create_compute_pipeline(&ComputePipelineDescriptor {
            label: Some("ArtCNN"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self {
            channels,
            pipeline,
            weights,
            scratch,
            uniforms: vec![],
            size: [0, 0],
        }
    }
    fn prepare(&mut self, device: &Device, size: [u32; 2]) {
        if self.size == size {
            return;
        }
        self.uniforms.clear();
        let [w, h] = size;
        let c = self.channels;
        let slot = PLANE * c / 4;
        for y in (0..h).step_by(SIDE as usize) {
            for x in (0..w).step_by(SIDE as usize) {
                let left = x.saturating_sub(BORDER);
                let top = y.saturating_sub(BORDER);
                let mut offset = 0;
                let mut src = 0;
                for layer in 0..7u32 {
                    let dst = if layer == 0 {
                        0
                    } else {
                        (2 - layer % 2) * slot
                    };
                    let params = [
                        left,
                        top,
                        w.min(x + SIDE + BORDER) - left,
                        h.min(y + SIDE + BORDER) - top,
                        x,
                        y,
                        x + SIDE,
                        y + SIDE,
                        layer,
                        c,
                        offset,
                        src,
                        dst,
                        0,
                        0,
                        0,
                    ];
                    let contents: Vec<_> = params.into_iter().flat_map(u32::to_le_bytes).collect();
                    self.uniforms
                        .push(device.create_buffer_init(&util::BufferInitDescriptor {
                            label: Some("ArtCNN tile"),
                            contents: &contents,
                            usage: BufferUsages::UNIFORM,
                        }));
                    offset += c * (1 + 9 * if layer == 0 { 1 } else { c }) / 4;
                    src = dst;
                }
            }
        }
        self.size = size;
    }
    pub fn encode(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder,
        input: &Texture,
        output: &Texture,
        timing: Option<StageTimestamps<'_>>,
    ) -> Result<(), FilterError> {
        self.prepare(device, [input.width(), input.height()]);
        let views = [input, output].map(|t| t.create_view(&Default::default()));
        let layout = self.pipeline.get_bind_group_layout(0);
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            timestamp_writes: StageTimestamps::for_pass(timing, true, true),
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        for (i, uniform) in self.uniforms.iter().enumerate() {
            let entries = [
                BindingResource::TextureView(&views[0]),
                BindingResource::TextureView(&views[1]),
                self.weights.as_entire_binding(),
                self.scratch.as_entire_binding(),
                uniform.as_entire_binding(),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, resource)| BindGroupEntry {
                binding: i as u32,
                resource,
            })
            .collect::<Vec<_>>();
            let group = device.create_bind_group(&BindGroupDescriptor {
                label: Some("ArtCNN"),
                layout: &layout,
                entries: &entries,
            });
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(
                input.width().min(SIDE + 2 * BORDER).div_ceil(8),
                input.height().min(SIDE + 2 * BORDER).div_ceil(8),
                if i % 7 == 6 { 1 } else { self.channels / 4 },
            );
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires native compute adapter"]
fn artcnn_matches_onnx() {
    use super::anime4k_original::tests::{readback, test_device, test_surfaces};
    let (device, queue) = test_device();
    let bytes = (0..137 * 7)
        .flat_map(|i| {
            let c = (i * 37) as u8;
            [c, c, c, 255]
        })
        .collect::<Vec<_>>();
    for (channels, expected) in [
        (
            16,
            include_bytes!("../../../../../Assets/Effects/ArtCNN/ArtCNN_C4F16.ref"),
        ),
        (
            32,
            include_bytes!("../../../../../Assets/Effects/ArtCNN/ArtCNN_C4F32.ref"),
        ),
    ] {
        let (input, output) = test_surfaces(&device, &queue, &bytes, (137, 7), (274, 14));
        let mut encoder = device.create_command_encoder(&Default::default());
        Art::new(&device, channels)
            .encode(&device, &mut encoder, &input, &output, None)
            .unwrap();
        let pixels = readback(&device, &queue, encoder, &output);
        for (i, (pixel, y)) in pixels.chunks_exact(4).zip(expected).enumerate() {
            assert!(
                pixel[..3].iter().all(|v| v.abs_diff(*y) <= 1) && pixel[3] == 255,
                "{channels} {i} {pixel:?} {y}"
            );
        }
    }
}
