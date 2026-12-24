#[path = "asset_alpha.rs"]
mod alpha;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
};

use roukaku_media_core::SceneCommand;
use roukaku_platform::SceneFrame;
use roukaku_platform_common::WgpuSharedSceneRenderer;
use shinki_emu_abi as abi;
use shinki_emu_filter::{
    FilterEngine, FilterError, FilterOptions, PreparedFilter, encode_lanczos3, gpu_checked,
};
use shinki_emu_manager_core::FilterSettings;
use shinki_emu_sdk::gpu_scene::DecodedAssetScale;

use super::gpu::Failure;

const BUDGET: u64 = if cfg!(any(
    target_os = "android",
    target_os = "ios",
    target_env = "ohos"
)) {
    192 * 1024 * 1024
} else {
    512 * 1024 * 1024
};

#[derive(Default)]
pub(super) struct AssetFilter {
    settings: FilterSettings,
    dxc_path: PathBuf,
    options: FilterOptions,
    active: bool,
    revision: u64,
}

impl AssetFilter {
    pub(super) fn configure(
        &mut self,
        settings: &FilterSettings,
        dxc_path: &Path,
        active: bool,
        options: FilterOptions,
    ) {
        self.options = options;
        if self.settings != *settings || self.dxc_path != dxc_path || self.active != active {
            self.settings = settings.clone();
            self.dxc_path = dxc_path.to_owned();
            self.active = active;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub(super) fn accepts(&self, asset: &DecodedAssetScale) -> bool {
        self.active || explicit_upscale(asset)
    }
}

fn explicit_upscale(asset: &DecodedAssetScale) -> bool {
    asset.target.width > asset.source.width || asset.target.height > asset.source.height
}

#[derive(Default)]
struct Residency {
    entries: HashMap<String, (u64, u64)>,
    bytes: u64,
    clock: u64,
}

impl Residency {
    fn touch(&mut self, id: &str) -> bool {
        if let Some((_, recent)) = self.entries.get_mut(id) {
            self.clock += 1;
            *recent = self.clock;
            return true;
        }
        false
    }

    fn remove(&mut self, id: &str) {
        if let Some((bytes, _)) = self.entries.remove(id) {
            self.bytes -= bytes;
        }
    }

    fn insert(&mut self, id: &str, bytes: u64, budget: u64) -> Vec<String> {
        assert!(bytes <= budget);
        self.remove(id);
        let mut evicted = Vec::new();
        while self.bytes + bytes > budget {
            let oldest = self
                .entries
                .iter()
                .min_by_key(|(_, (_, recent))| recent)
                .unwrap()
                .0
                .clone();
            self.remove(&oldest);
            evicted.push(oldest);
        }
        self.clock += 1;
        self.bytes += bytes;
        self.entries.insert(id.to_owned(), (bytes, self.clock));
        evicted
    }
}

#[derive(Default)]
pub(super) struct Assets {
    pending: VecDeque<(u64, DecodedAssetScale)>,
    // The core omits raw uploads for accepted registrations. Keep host-owned
    // source pixels for eviction, filter changes and device recovery.
    sources: HashMap<String, DecodedAssetScale>,
    resident: Residency,
    revision: u64,
}

impl Assets {
    #[cfg(test)]
    pub(super) fn pending_count(&self) -> usize {
        self.pending.len()
    }

    pub(super) fn queue(&mut self, after_sequence: u64, mut asset: DecodedAssetScale) {
        own_pixels(&mut asset);
        self.pending.push_back((after_sequence, asset));
    }

    pub(super) fn needs_refresh(&self, filter: &AssetFilter) -> bool {
        self.revision != filter.revision
    }

    pub(super) fn reset_device(&mut self) {
        self.resident = Residency::default();
    }

    pub(super) fn restore(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut WgpuSharedSceneRenderer,
    ) {
        for asset in self.sources.values() {
            bind_raw(device, queue, scene, asset);
        }
    }

    pub(super) fn register(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut WgpuSharedSceneRenderer,
        filter: &AssetFilter,
        mut asset: DecodedAssetScale,
    ) -> Result<(), Failure> {
        self.invalidate(device, queue, scene, filter);
        let texture = filter_asset(device, queue, filter, &asset).map_err(|error| {
            tracing::warn!(%error, "GPU asset filter failed");
            Failure::status(abi::UNSUPPORTED)
        })?;
        if let Some(texture) = texture {
            own_pixels(&mut asset);
            self.install(device, queue, scene, asset, texture);
        } else {
            return Err(Failure::status(abi::UNSUPPORTED));
        }
        Ok(())
    }

    fn install(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut WgpuSharedSceneRenderer,
        asset: DecodedAssetScale,
        texture: wgpu::Texture,
    ) {
        let size = u64::from(texture.width()) * u64::from(texture.height()) * 4;
        for id in self.resident.insert(&asset.resource, size, BUDGET) {
            scene.remove_external_texture(&id);
            bind_raw(device, queue, scene, &self.sources[&id]);
        }
        scene.set_external_texture(
            device,
            &asset.resource,
            texture,
            asset.source.width,
            asset.source.height,
        );
        self.sources.insert(asset.resource.clone(), asset);
    }

    fn invalidate(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut WgpuSharedSceneRenderer,
        filter: &AssetFilter,
    ) {
        if self.needs_refresh(filter) {
            for id in self.resident.entries.keys() {
                scene.remove_external_texture(id);
                bind_raw(device, queue, scene, &self.sources[id]);
            }
            self.reset_device();
            self.revision = filter.revision;
        }
    }

    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut WgpuSharedSceneRenderer,
        filter: &AssetFilter,
        frame: &SceneFrame,
    ) {
        self.invalidate(device, queue, scene, filter);
        while self
            .pending
            .front()
            .is_some_and(|(after, _)| *after < frame.sequence)
        {
            let (_, asset) = self.pending.pop_front().unwrap();
            match filter_asset(device, queue, filter, &asset) {
                Ok(Some(texture)) => self.install(device, queue, scene, asset, texture),
                result => {
                    if let Err(error) = result {
                        tracing::warn!(%error, "Deferred GPU asset filter failed");
                    }
                    self.resident.remove(&asset.resource);
                    bind_raw(device, queue, scene, &asset);
                    self.sources.insert(asset.resource.clone(), asset);
                }
            }
        }
    }

    pub(super) fn used_by(&mut self, frame: &SceneFrame) -> bool {
        let mut used = false;
        let mut released = HashSet::new();
        for command in &frame.commands {
            let mut sample = |id: &str| {
                used |= !released.contains(id) && self.resident.touch(id);
            };
            match command {
                SceneCommand::ReleaseResource { resource_id } => {
                    released.insert(resource_id.as_str());
                }
                SceneCommand::Texture { id, .. } => sample(id),
                SceneCommand::Sprite { texture_id, .. } | SceneCommand::SampledSprite { texture_id, .. } => sample(texture_id),
                SceneCommand::CrossfadeSprite {
                    previous_texture_id,
                    current_texture_id,
                    ..
                }
                | SceneCommand::CrossfadeQuad {
                    previous_texture_id,
                    current_texture_id,
                    ..
                } => {
                    sample(previous_texture_id);
                    sample(current_texture_id);
                }
                SceneCommand::Mesh2D { texture_id, .. }
                | SceneCommand::ProjectiveMesh2D { texture_id, .. } => {
                    if let Some(id) = texture_id {
                        sample(id);
                    }
                }
                SceneCommand::MeshBatch2D { draws, .. } => {
                    for id in draws.iter().filter_map(|draw| draw.texture_id.as_deref()) {
                        sample(id);
                    }
                }
                _ => {}
            }
        }
        used
    }

    pub(super) fn commit(&mut self, frame: &SceneFrame) {
        for command in &frame.commands {
            if let SceneCommand::ReleaseResource { resource_id }
            | SceneCommand::UploadTexture { resource_id, .. }
            | SceneCommand::UploadGlyph { resource_id, .. } = command
            {
                self.resident.remove(resource_id);
                self.sources.remove(resource_id);
            }
        }
    }
}

fn own_pixels(asset: &mut DecodedAssetScale) {
    asset.pixels = asset.pixels.as_slice().to_vec().into();
}

fn bind_raw(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut WgpuSharedSceneRenderer,
    asset: &DecodedAssetScale,
) {
    let texture = upload(device, queue, asset, wgpu::TextureFormat::Rgba8UnormSrgb);
    scene.set_external_texture(
        device,
        &asset.resource,
        texture,
        asset.source.width,
        asset.source.height,
    );
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    asset: &DecodedAssetScale,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    let texture = texture(
        device,
        (asset.source.width, asset.source.height),
        format,
        wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
    );
    queue.write_texture(
        texture.as_image_copy(),
        asset.pixels.as_slice(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(asset.source.width * 4),
            rows_per_image: None,
        },
        texture.size(),
    );
    texture
}

fn texture(
    device: &wgpu::Device,
    size: (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shinki.emu.asset"),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | usage,
        view_formats: &[],
    })
}

fn filter_asset(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    filter: &AssetFilter,
    asset: &DecodedAssetScale,
) -> Result<Option<wgpu::Texture>, FilterError> {
    use wgpu::{TextureFormat as Format, TextureUsages as Usage};
    if !filter.accepts(asset) {
        return Ok(None);
    }
    let source = (asset.source.width, asset.source.height);
    let limit = device.limits().max_texture_dimension_2d;
    if source.0 > limit || source.1 > limit {
        return Err(FilterError::TextureDimensions);
    }
    let prepared = filter
        .active
        .then(|| PreparedFilter::prepare(&filter.settings.stages, &filter.options))
        .transpose()?;
    let natural = prepared.as_ref().map_or(Ok(source), |chain| {
        chain.output_dimensions(source.0, source.1)
    })?;
    let output = if explicit_upscale(asset) {
        (asset.target.width, asset.target.height)
    } else {
        natural
    };
    let output = (output.0.min(limit), output.1.min(limit));
    let alpha_safe = asset.flags == abi::GPU_ASSET_FILTER_ALPHA_SAFE;
    use shinki_emu_manager_core::FilterStage;
    let cnn = filter.settings.stages.iter().any(|stage| {
        matches!(
            stage,
            FilterStage::Anime4kCnn { .. }
                | FilterStage::Anime4kMode { .. }
                | FilterStage::Anime4kOriginalRestore
                | FilterStage::Anime4kOriginalX2
                | FilterStage::LegacyAnime4k
                | FilterStage::RealEsrAnimeVideoV3 { .. }
        )
    });
    let chain = prepared.filter(|chain| {
        (!alpha_safe || cnn || chain.is_alpha_safe()) && natural.0 <= limit && natural.1 <= limit
    });
    if u64::from(output.0) * u64::from(output.1) * 4 > BUDGET {
        return Ok(None);
    }
    gpu_checked(device, || {
        let input = upload(device, queue, asset, Format::Rgba8Unorm);
        let mut encoder = device.create_command_encoder(&Default::default());
        let expanded = (alpha_safe && cnn && chain.is_some())
            .then(|| alpha::encode(device, &mut encoder, &input, None));
        let mut active = chain
            .map(|chain| FilterEngine::build(device, &filter.dxc_path, chain, source.0, source.1))
            .transpose()?;
        let filtered = if let Some((engine, targets)) = &mut active {
            engine.encode(
                device,
                &mut encoder,
                expanded.as_ref().unwrap_or(&input),
                targets,
            )?
        } else {
            &input
        };
        let resized;
        let filtered = if (filtered.width(), filtered.height()) != output {
            resized = texture(
                device,
                output,
                Format::Rgba8Unorm,
                Usage::STORAGE_BINDING | Usage::COPY_SRC,
            );
            encode_lanczos3(device, &mut encoder, filtered, &resized)?;
            &resized
        } else {
            filtered
        };
        let merged = expanded
            .as_ref()
            .map(|_| alpha::encode(device, &mut encoder, &input, Some(filtered)));
        let filtered = merged.as_ref().unwrap_or(filtered);
        // The scene samples in its native blend space. Mark the encoded
        // filter output as sRGB without converting the stored bytes.
        let sampled = texture(
            device,
            output,
            Format::Rgba8UnormSrgb,
            Usage::COPY_DST | Usage::COPY_SRC,
        );
        encoder.copy_texture_to_texture(
            filtered.as_image_copy(),
            sampled.as_image_copy(),
            sampled.size(),
        );
        queue.submit([encoder.finish()]);
        Ok(Some(sampled))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use roukaku_media_core::{BlendMode, RectI};

    fn sprite(id: &str) -> SceneFrame {
        SceneFrame {
            sequence: 1,
            width: 1,
            height: 1,
            clear_rgba: [0, 0, 0, 255],
            commands: vec![SceneCommand::Sprite {
                id: "sprite".into(),
                texture_id: id.into(),
                source: None,
                destination: RectI {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                },
                opacity: 1.0,
                blend: BlendMode::Alpha,
            }],
            semantics: None,
        }
    }

    #[test]
    fn filtered_asset_budget_evicts_least_recently_drawn() {
        let mut assets = Assets::default();
        assert!(assets.resident.insert("drawn", 4, 8).is_empty());
        assert!(assets.resident.insert("idle", 4, 8).is_empty());
        assert!(assets.used_by(&sprite("drawn")));
        assert_eq!(assets.resident.insert("new", 4, 8), ["idle"]);
        assert_eq!(assets.resident.bytes, 8);
        assert!(!assets.used_by(&sprite("idle")));
        assert!(assets.used_by(&sprite("drawn")));
        assert_eq!(assets.resident.insert("new", 8, 8), ["drawn"]);
        assert_eq!(assets.resident.bytes, 8);
    }

    fn test_device() -> (wgpu::Device, wgpu::Queue) {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        (device, queue)
    }

    #[test]
    #[ignore = "requires a native wgpu compute adapter"]
    fn transparent_cnn_asset() {
        use super::super::gpu::capture_rgba8;
        use shinki_emu_manager_core::FilterStage;
        let (device, queue) = test_device();
        let asset = DecodedAssetScale {
            resource: "sprite".into(),
            source: abi::Extent {
                width: 8,
                height: 8,
            },
            target: abi::Extent {
                width: 12,
                height: 12,
            },
            flags: abi::GPU_ASSET_FILTER_ALPHA_SAFE,
            pixels: [255, 0, 255, 0, 25, 180, 70, 128].repeat(32).into(),
        };
        let input = upload(&device, &queue, &asset, wgpu::TextureFormat::Rgba8Unorm);
        let mut encoder = device.create_command_encoder(&Default::default());
        let expanded = alpha::encode(&device, &mut encoder, &input, None);
        queue.submit([encoder.finish()]);
        let mut rgb = [0; 8 * 8 * 4];
        capture_rgba8(&device, &queue, &expanded, &mut rgb).unwrap();
        assert!(rgb.chunks_exact(4).all(|p| p == [25, 180, 70, 255]));

        let mut stages = vec![FilterStage::Anime4kOriginalX2];
        if let Some(path) = std::env::var_os("SHINKI_TEST_SRVGG_X4") {
            stages.push(FilterStage::RealEsrAnimeVideoV3 {
                scale: 4,
                model_path: Some(path.into()),
            });
        }
        for stage in stages {
            let mut filter = AssetFilter {
                active: true,
                ..Default::default()
            };
            filter.settings.stages = vec![stage];
            let output = filter_asset(&device, &queue, &filter, &asset)
                .unwrap()
                .unwrap();
            let mut rgba = [0; 12 * 12 * 4];
            capture_rgba8(&device, &queue, &output, &mut rgba).unwrap();
            for row in rgba.chunks_exact(48) {
                assert_eq!([row[3], row[7], row[47]], [0, 64, 128]);
                assert!(row[5] > row[4]);
            }
        }
    }

    #[test]
    #[ignore = "requires a native wgpu compute adapter"]
    fn deferred_asset_texture_is_sampled_without_whole_frame_filter() {
        let (device, queue) = test_device();
        super::super::gpu::verify_deferred_asset_render(&device, &queue, sprite("filtered"));
    }
}
