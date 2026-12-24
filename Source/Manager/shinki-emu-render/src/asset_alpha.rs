use super::texture;
use wgpu::{Device, Texture, TextureFormat, TextureUsages};

#[derive(Default)]
pub(super) struct Alpha {
    pub(super) radius: Option<u32>,
    pipelines: [Option<wgpu::ComputePipeline>; 2],
}
impl Alpha {
    pub(super) fn encode(
        &mut self,
        device: &Device,
        encoder: &mut wgpu::CommandEncoder,
        original: &Texture,
        filtered: Option<&Texture>,
    ) -> Texture {
        let entry = if filtered.is_some() {
            "merge"
        } else {
            "expand"
        };
        let size = filtered.unwrap_or(original);
        let output = texture(
            device,
            (size.width(), size.height()),
            TextureFormat::Rgba8Unorm,
            TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC,
        );
        let pipeline = self.pipelines[usize::from(filtered.is_some())].get_or_insert_with(|| {
            let module = device.create_shader_module(wgpu::include_wgsl!("asset_alpha.wgsl"));
            let constants = [("radius", f64::from(self.radius.unwrap_or(8)))];
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: if filtered.is_none() { &constants } else { &[] },
                    ..Default::default()
                },
                cache: None,
            })
        });
        let views: Vec<_> = [original, &output]
            .into_iter()
            .chain(filtered)
            .map(|image| image.create_view(&Default::default()))
            .collect();
        let entries: Vec<_> = views
            .iter()
            .enumerate()
            .map(|(i, view)| wgpu::BindGroupEntry {
                binding: i as u32,
                resource: wgpu::BindingResource::TextureView(view),
            })
            .collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(entry),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &entries,
        });
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size.width().div_ceil(8), size.height().div_ceil(8), 1);
        output
    }
}
