#[path = "asset_alpha.rs"]
mod alpha;
#[path = "asset_store.rs"]
mod store;

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
};

use roukaku_media_core::SceneCommand;
use roukaku_platform::SceneFrame;
use roukaku_platform_common::WgpuSharedSceneRenderer;
use shinki_emu_abi as abi;
use shinki_emu_filter::{
    FilterEngine, FilterError, FilterOptions, FilterTargets, Lanczos3, PreparedFilter, gpu_checked,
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

#[derive(Default, Clone)]
pub(super) struct AssetFilter {
    pub(super) wake: Option<crate::HostWake>,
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

    pub(super) fn cnn(&self) -> bool {
        use shinki_emu_manager_core::FilterStage;
        self.active
            && self.settings.stages.iter().any(|stage| {
                stage.asset_only()
                    || matches!(
                        stage,
                        FilterStage::Anime4kCnn { .. }
                            | FilterStage::Anime4kMode { .. }
                            | FilterStage::Anime4kOriginalRestore
                            | FilterStage::Anime4kOriginalX2
                            | FilterStage::LegacyAnime4k
                            | FilterStage::ArtCnn16
                            | FilterStage::ArtCnn32
                            | FilterStage::RealEsrAnimeVideoV3 { .. }
                    )
            })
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
    sources: HashMap<String, Arc<DecodedAssetScale>>,
    cache: Cache,
    worker: Option<Worker>,
    waiting: VecDeque<String>,
    running: Option<Arc<DecodedAssetScale>>,
    ready: Option<Completion>,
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
        self.worker = None;
        self.running = None;
        self.ready = None;
        self.waiting.clear();
        self.cache = Cache::default();
        self.revision = u64::MAX;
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
        self.waiting.retain(|id| id != &asset.resource);
        let texture = self
            .cache
            .run(device, queue, filter, &asset)
            .map_err(|error| {
                tracing::warn!(%error, "GPU asset filter failed");
                Failure::status(abi::UNSUPPORTED)
            })?;
        if let Some(texture) = texture {
            own_pixels(&mut asset);
            self.install(device, queue, scene, Arc::new(asset), texture);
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
        asset: Arc<DecodedAssetScale>,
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
            if filter.cnn() && filter.wake.is_some() {
                self.waiting.extend(self.sources.keys().cloned());
            }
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
            let asset = Arc::new(asset);
            self.resident.remove(&asset.resource);
            self.waiting.retain(|id| id != &asset.resource);
            if filter.cnn() && filter.wake.is_some() {
                self.waiting.push_back(asset.resource.clone());
            } else {
                match self.cache.run(device, queue, filter, &asset) {
                    Ok(Some(texture)) => {
                        self.install(device, queue, scene, asset, texture);
                        continue;
                    }
                    Err(error) => tracing::warn!(%error,"GPU asset filter failed"),
                    _ => {}
                }
            }
            bind_raw(device, queue, scene, &asset);
            self.sources.insert(asset.resource.clone(), asset);
        }
        if self.poll() {
            let done = self.ready.take().unwrap();
            let asset = self.running.take().unwrap();
            if self
                .sources
                .get(&asset.resource)
                .is_some_and(|current| Arc::ptr_eq(current, &asset))
                && let Some(texture) = done.0
            {
                self.install(device, queue, scene, asset, texture);
            }
        }
        if self.running.is_none() {
            while let Some(id) = self.waiting.pop_front() {
                let Some(asset) = self.sources.get(&id) else {
                    continue;
                };
                if self.worker.is_none() {
                    self.worker = Worker::start(device.clone(), queue.clone(), filter.clone());
                }
                if self
                    .worker
                    .as_ref()
                    .is_some_and(|w| w.send.send(asset.clone()).is_ok())
                {
                    self.running = Some(asset.clone());
                    break;
                }
                self.worker = None;
            }
        }
    }

    pub(super) fn poll(&mut self) -> bool {
        if self.ready.is_none()
            && self.running.is_some()
            && let Some(worker) = &self.worker
        {
            match worker.recv.try_recv() {
                Ok(done) => self.ready = Some(done),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.ready = Some(Completion(None));
                    self.worker = None;
                }
                _ => {}
            }
        }
        self.ready.is_some()
    }

    pub(super) fn used_by(&mut self, frame: &SceneFrame) -> bool {
        let mut used = false;
        let mut released = HashSet::new();
        for command in &frame.commands {
            let mut sample = |id: &str| {
                used |= !released.contains(id)
                    && (self.resident.touch(id)
                        || self.waiting.iter().any(|s| s == id)
                        || self.running.as_ref().is_some_and(|a| {
                            a.resource == id
                                && self.sources.get(id).is_some_and(|b| Arc::ptr_eq(a, b))
                        }));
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
                self.waiting.retain(|s| s != resource_id);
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

#[path = "asset_worker.rs"]
mod worker;
use worker::{Cache, Completion, Worker};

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

    #[test]
    #[ignore = "requires a native wgpu compute adapter"]
    fn tiled_cnn_and_replacement() {
        use super::super::gpu::capture_rgba8;
        let (device, queue) = test_device();
        let mut filter = AssetFilter {
            active: true,
            ..Default::default()
        };
        filter.settings.stages = vec![shinki_emu_manager_core::FilterStage::Anime4kOriginalX2];
        let (w, h) = (337u32, 9u32);
        let asset = |seed: u8| DecodedAssetScale {
            resource: "test".into(),
            source: abi::Extent {
                width: w,
                height: h,
            },
            target: abi::Extent {
                width: w * 2,
                height: h * 2,
            },
            flags: abi::GPU_ASSET_FILTER_OPAQUE,
            pixels: (0..w * h)
                .flat_map(|i| [(i * 37) as u8, seed, (i * 13) as u8, 255])
                .collect::<Vec<_>>()
                .into(),
        };
        let input = upload(&device, &queue, &asset(1), wgpu::TextureFormat::Rgba8Unorm);
        let prepared = PreparedFilter::prepare(&filter.settings.stages, &filter.options).unwrap();
        let (mut engine, targets) =
            FilterEngine::build(&device, Path::new(""), prepared, w, h).unwrap();
        let mut encoder = device.create_command_encoder(&Default::default());
        let full = engine
            .encode(&device, &mut encoder, &input, &targets)
            .unwrap();
        queue.submit([encoder.finish()]);
        let mut expected = vec![0; (w * h * 16) as usize];
        capture_rgba8(&device, &queue, full, &mut expected).unwrap();
        let mut cache = Cache::default();
        for _ in 0..2 {
            let tile = cache
                .run(&device, &queue, &filter, &asset(1))
                .unwrap()
                .unwrap();
            let mut actual = vec![0; expected.len()];
            capture_rgba8(&device, &queue, &tile, &mut actual).unwrap();
            assert!(
                actual
                    .iter()
                    .zip(&expected)
                    .all(|(a, b)| a.abs_diff(*b) <= 1)
            );
        }
        let (tx, rx) = mpsc::channel();
        filter.wake = Some(Arc::new(move || {
            let _ = tx.send(());
        }));
        let mut assets = Assets::default();
        let mut scene = WgpuSharedSceneRenderer::new(&device, wgpu::TextureFormat::Rgba8UnormSrgb);
        let frame = sprite("test");
        assets.queue(0, asset(1));
        assets.prepare(&device, &queue, &mut scene, &filter, &frame);
        assert!(assets.used_by(&frame));
        rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
        assets.queue(0, asset(2));
        assets.prepare(&device, &queue, &mut scene, &filter, &frame);
        assert!(assets.resident.entries.is_empty());
        rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
        assets.prepare(&device, &queue, &mut scene, &filter, &frame);
        assert!(assets.resident.touch("test"));
        assert_eq!(assets.sources["test"].pixels.as_slice()[1], 2);
    }

    #[test]
    #[ignore = "requires native GPU and SHINKI_CUGAN_TEST_DIR"]
    fn cugan_asset_tiles_and_alpha() {
        use super::super::gpu::capture_rgba8;
        let (device, queue) = test_device();
        let mut filter = AssetFilter {
            active: true,
            ..Default::default()
        };
        filter.options.model_directory =
            || Ok(std::env::var_os("SHINKI_CUGAN_TEST_DIR").unwrap().into());
        filter.settings.stages = vec![shinki_emu_manager_core::FilterStage::RealCugan2x];
        let asset = DecodedAssetScale {
            resource: "test".into(),
            source: abi::Extent {
                width: 69,
                height: 9,
            },
            target: abi::Extent {
                width: 138,
                height: 18,
            },
            flags: abi::GPU_ASSET_FILTER_ALPHA_SAFE,
            pixels: (0..69 * 9)
                .flat_map(|i| [48, 128, 205, if i % 69 >= 35 { 255 } else { 0 }])
                .collect::<Vec<_>>()
                .into(),
        };
        let output = Cache::default()
            .run(&device, &queue, &filter, &asset)
            .unwrap()
            .unwrap();
        let mut rgba = vec![0; 138 * 18 * 4];
        capture_rgba8(&device, &queue, &output, &mut rgba).unwrap();
        for row in rgba.chunks_exact(138 * 4) {
            assert_eq!(
                row.chunks_exact(4).map(|p| p[3] as u32).sum::<u32>(),
                68 * 255
            );
            for x in 126..132 {
                let c = &row[x * 4..x * 4 + 4];
                assert!(c[2] > c[1] && c[1] > c[0] && c[3] == 255, "{c:?}");
                assert!(
                    c[..3]
                        .iter()
                        .zip(&row[4 * 125..])
                        .all(|(a, b)| a.abs_diff(*b) < 8),
                    "{c:?}"
                );
            }
        }
    }

    #[test]
    #[ignore = "requires a native wgpu compute adapter"]
    fn persisted_rgba_roundtrip_bypasses_inference() {
        use super::super::gpu::capture_rgba8;
        use shinki_emu_manager_core::FilterStage;
        static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        let temp = tempfile::tempdir().unwrap();
        DIR.set(temp.path().to_owned()).unwrap();
        let (device, queue) = test_device();
        let mut filter = AssetFilter {
            active: true,
            ..Default::default()
        };
        filter.options.asset_cache_directory = || DIR.get().cloned();
        filter.settings.stages = vec![FilterStage::ArtCnn16];
        let mut asset = DecodedAssetScale {
            resource: "first".into(),
            source: abi::Extent {
                width: 13,
                height: 11,
            },
            target: abi::Extent {
                width: 26,
                height: 22,
            },
            flags: abi::GPU_ASSET_FILTER_ALPHA_SAFE,
            pixels: (0..143)
                .flat_map(|i| [170, 80, i as u8, (i * 7) as u8])
                .collect::<Vec<_>>()
                .into(),
        };
        let render = |cache: &mut Cache, filter: &AssetFilter, asset: &DecodedAssetScale| {
            let tex = cache.run(&device, &queue, filter, asset).unwrap().unwrap();
            let mut rgba = vec![0; 26 * 22 * 4];
            capture_rgba8(&device, &queue, &tex, &mut rgba).unwrap();
            rgba
        };
        let mut first = Cache::default();
        let reference = render(&mut first, &filter, &asset);
        assert!(first.built_engine());
        drop(first);
        asset.resource = "reopened".into();
        let mut second = Cache::default();
        assert_eq!(render(&mut second, &filter, &asset), reference);
        assert!(!second.built_engine());
        let entry = std::fs::read_dir(temp.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        std::fs::write(&entry, b"bad").unwrap();
        assert_eq!(render(&mut second, &filter, &asset), reference);
        assert!(!second.built_engine());
        let mut repaired = Cache::default();
        assert_eq!(render(&mut repaired, &filter, &asset), reference);
        assert!(repaired.built_engine());
        // Hit while a pipeline is resident, then resize/reallocate on a miss.
        assert_eq!(render(&mut repaired, &filter, &asset), reference);
        asset.pixels = vec![255; 13 * 11 * 4].into();
        assert_ne!(render(&mut repaired, &filter, &asset), reference);
        asset.pixels = (0..143)
            .flat_map(|i| [170, 80, i as u8, (i * 7) as u8])
            .collect::<Vec<_>>()
            .into();
        filter.settings.stages = vec![FilterStage::ArtCnn32];
        let mut changed = Cache::default();
        render(&mut changed, &filter, &asset);
        assert!(changed.built_engine());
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
        let expanded = alpha::Alpha::default().encode(&device, &mut encoder, &input, None);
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
            let output = Cache::default()
                .run(&device, &queue, &filter, &asset)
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
