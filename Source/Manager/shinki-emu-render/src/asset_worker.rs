use super::*;
use shinki_emu_manager_core::FilterStage;
use wgpu::{Device, Queue, Texture, TextureFormat as Format, TextureUsages as Usage};

pub(super) struct Completion(pub Option<Texture>);
impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel
            .store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
pub(super) struct Worker {
    cancel: Arc<std::sync::atomic::AtomicBool>,
    pub send: mpsc::Sender<Arc<DecodedAssetScale>>,
    pub recv: mpsc::Receiver<Completion>,
}
impl Worker {
    pub fn start(device: Device, queue: Queue, filter: AssetFilter) -> Option<Self> {
        let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let token = cancel.clone();
        let (send, jobs) = mpsc::channel::<Arc<DecodedAssetScale>>();
        let (results, recv) = mpsc::channel();
        std::thread::Builder::new()
            .name("asset-upscale".into())
            .spawn(move || {
                let mut cache = Cache {
                    cancel: token,
                    ..Default::default()
                };
                while let Ok(asset) = jobs.recv() {
                    let output = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        cache.run(&device, &queue, &filter, &asset)
                    }));
                    let texture = match output {
                        Ok(Ok(value)) => value,
                        Ok(Err(error)) => {
                            tracing::warn!(%error,"asset upscale failed");
                            cache = Cache {
                                cancel: cache.cancel.clone(),
                                ..Default::default()
                            };
                            None
                        }
                        Err(_) => {
                            tracing::warn!("asset worker panicked");
                            cache = Cache {
                                cancel: cache.cancel.clone(),
                                ..Default::default()
                            };
                            None
                        }
                    };
                    if results.send(Completion(texture)).is_err() {
                        break;
                    }
                    if let Some(wake) = &filter.wake {
                        wake();
                    }
                }
            })
            .map_err(|e| tracing::warn!(%e,"asset worker unavailable"))
            .ok()?;
        Some(Self { send, recv, cancel })
    }
}

// One device and settings revision per cache. Keep only one target set,
// including backend scratch and weights, even during large scene changes.
#[derive(Default)]
pub(super) struct Cache {
    cancel: Arc<std::sync::atomic::AtomicBool>,
    prepared: Option<PreparedFilter>,
    engine: Option<(FilterEngine, Option<FilterTargets>, bool)>,
    store: Option<store::Store>,
    alpha: alpha::Alpha,
    resize: Option<Lanczos3>,
    tile: Option<Texture>,
}
type Size = (u32, u32);
fn bytes((w, h): Size) -> u64 {
    u64::from(w) * u64::from(h) * 4
}
const HALO: u32 = 32;
const SIDE: u32 = if BUDGET < 256 << 20 { 128 } else { 256 };
fn region(start: u32, total: u32, span: u32) -> (u32, u32) {
    (
        start.saturating_sub(HALO).min(total - span),
        SIDE.min(total - start),
    )
}

impl Cache {
    #[cfg(test)]
    pub fn built_engine(&self) -> bool {
        self.engine.is_some()
    }

    pub fn run(
        &mut self,
        device: &Device,
        queue: &Queue,
        filter: &AssetFilter,
        asset: &DecodedAssetScale,
    ) -> Result<Option<Texture>, FilterError> {
        if !filter.accepts(asset) {
            return Ok(None);
        }
        let source = (asset.source.width, asset.source.height);
        let limit = device.limits().max_texture_dimension_2d;
        if source.0 > limit || source.1 > limit {
            return Err(FilterError::TextureDimensions);
        }
        let cnn = filter.cnn();
        let alpha_safe = asset.flags == abi::GPU_ASSET_FILTER_ALPHA_SAFE;
        if filter.active && self.engine.is_none() && self.prepared.is_none() {
            let prepared = PreparedFilter::prepare(&filter.settings.stages, &filter.options)?;
            if cnn
                && !filter
                    .settings
                    .stages
                    .iter()
                    .any(|s| matches!(s, FilterStage::Format4 { .. }))
            {
                self.store = store::Store::open(filter, &prepared, device);
            }
            self.prepared = Some(prepared);
        }
        let prepared = self.prepared.as_ref();
        let (natural, safe) = if let Some((engine, _, safe)) = &self.engine {
            (engine.output_dimensions(source)?, *safe)
        } else if let Some(chain) = prepared {
            (
                chain.output_dimensions(source.0, source.1)?,
                chain.is_alpha_safe(),
            )
        } else {
            (source, true)
        };
        let output = if explicit_upscale(asset) {
            (
                asset.target.width.min(limit),
                asset.target.height.min(limit),
            )
        } else {
            natural
        };
        if output.0 > limit || output.1 > limit || bytes(output) > BUDGET {
            return Ok(None);
        }
        let enabled = filter.active
            && (!alpha_safe || cnn || safe)
            && natural.0 <= limit
            && natural.1 <= limit;
        // Try the exact content before allocating any neural-network targets.
        let key = self
            .store
            .as_ref()
            .filter(|_| enabled)
            .and_then(|store| store.key(asset, output));
        if let (Some(store), Some(key)) = (&mut self.store, key)
            && let Some((pixels, tier)) = store.load(key, bytes(output) as usize)
        {
            if let Some((engine, targets, _)) = &mut self.engine
                && targets.take().is_some()
            {
                engine.release_asset_scratch();
                self.tile = None;
                // Lanczos owns bind groups for its last input and output.
                // Do not retain a native 4x image on a 2x cache hit.
                self.resize = None;
            }
            tracing::debug!(tier, "Asset cache hit");
            return gpu_checked(device, || {
                let sampled = texture(
                    device,
                    output,
                    Format::Rgba8UnormSrgb,
                    Usage::COPY_DST | Usage::COPY_SRC,
                );
                queue.write_texture(
                    sampled.as_image_copy(),
                    pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(output.0 * 4),
                        rows_per_image: None,
                    },
                    sampled.size(),
                );
                queue.submit([]);
                Ok(Some(sampled))
            });
        }
        let split = enabled
            && cnn
            && matches!(
                filter.settings.stages.as_slice(),
                [FilterStage::Anime4kCnn { .. }
                    | FilterStage::Anime4kOriginalRestore
                    | FilterStage::Anime4kOriginalX2
                    | FilterStage::Anime4kMode { .. }]
            )
            && natural.0 % source.0 == 0
            && natural.1 % source.1 == 0;
        let size = if split {
            (source.0.min(SIDE + 2 * HALO), source.1.min(SIDE + 2 * HALO))
        } else {
            source
        };
        let expand = alpha_safe && cnn && enabled;
        // Bound the working set independently of the LRU. The final texture
        // replaces the previous entry only after the queue submission succeeds.
        let targets = if !enabled {
            0
        } else if let Some((engine, _, _)) = &self.engine {
            engine.target_bytes(size, limit)?
        } else {
            prepared.unwrap().target_bytes(size, limit)?
        };
        let transient = targets
            + bytes(source) * (1 + u64::from(expand))
            + bytes(output) * (1 + u64::from(expand) + u64::from(output != natural))
            + if size != source { bytes(natural) } else { 0 }
            + if split {
                bytes(size) * 128
            } else if enabled && cnn {
                48 << 20
            } else {
                0
            };
        if transient > BUDGET {
            return Ok(None);
        }
        let result = gpu_checked(device, || {
            let input = upload(device, queue, asset, Format::Rgba8Unorm);
            let mut encoder = device.create_command_encoder(&Default::default());
            self.alpha.radius =
                Some(
                    if filter.settings.stages.iter().any(|s| {
                        s.asset_only() || matches!(s, FilterStage::RealEsrAnimeVideoV3 { .. })
                    }) {
                        18
                    } else if matches!(
                        filter.settings.stages.as_slice(),
                        [FilterStage::ArtCnn16 | FilterStage::ArtCnn32]
                    ) {
                        7
                    } else {
                        8
                    },
                );
            let expanded = expand.then(|| self.alpha.encode(device, &mut encoder, &input, None));
            let rgb = expanded.as_ref().unwrap_or(&input);
            let filtered = if enabled {
                if let Some(chain) = self.prepared.take() {
                    let (engine, targets) =
                        FilterEngine::build(device, &filter.dxc_path, chain, size.0, size.1)?;
                    self.engine = Some((engine, Some(targets), safe));
                }
                let (engine, targets, _) = self.engine.as_mut().unwrap();
                if targets
                    .as_ref()
                    .is_none_or(|t| !t.matches_input(size.0, size.1))
                {
                    *targets = Some(engine.resize_targets(device, size.0, size.1)?);
                }
                let targets = targets.as_ref().unwrap();
                if size == source {
                    engine
                        .encode_asset(device, queue, &mut encoder, rgb, targets, &self.cancel)?
                        .clone()
                } else {
                    let result = texture(
                        device,
                        natural,
                        Format::Rgba8Unorm,
                        Usage::COPY_DST | Usage::COPY_SRC,
                    );
                    if self
                        .tile
                        .as_ref()
                        .is_none_or(|t| (t.width(), t.height()) != size)
                    {
                        self.tile =
                            Some(texture(device, size, Format::Rgba8Unorm, Usage::COPY_DST));
                    }
                    let tile = self.tile.as_ref().unwrap();
                    let (sx, sy) = (natural.0 / source.0, natural.1 / source.1);
                    for y in (0..source.1).step_by(SIDE as usize) {
                        for x in (0..source.0).step_by(SIDE as usize) {
                            let (left, w) = region(x, source.0, size.0);
                            let (top, h) = region(y, source.1, size.1);
                            let mut from = rgb.as_image_copy();
                            from.origin = wgpu::Origin3d {
                                x: left,
                                y: top,
                                z: 0,
                            };
                            encoder.copy_texture_to_texture(
                                from,
                                tile.as_image_copy(),
                                tile.size(),
                            );
                            let out = engine.encode(device, &mut encoder, tile, targets)?;
                            let mut part = out.as_image_copy();
                            part.origin = wgpu::Origin3d {
                                x: (x - left) * sx,
                                y: (y - top) * sy,
                                z: 0,
                            };
                            let mut to = result.as_image_copy();
                            to.origin = wgpu::Origin3d {
                                x: x * sx,
                                y: y * sy,
                                z: 0,
                            };
                            encoder.copy_texture_to_texture(
                                part,
                                to,
                                wgpu::Extent3d {
                                    width: w * sx,
                                    height: h * sy,
                                    depth_or_array_layers: 1,
                                },
                            );
                        }
                    }
                    result
                }
            } else {
                rgb.clone()
            };
            let resized;
            let filtered = if (filtered.width(), filtered.height()) != output {
                resized = texture(
                    device,
                    output,
                    Format::Rgba8Unorm,
                    Usage::STORAGE_BINDING | Usage::COPY_SRC,
                );
                self.resize
                    .get_or_insert_with(|| Lanczos3::new(device))
                    .encode(device, &mut encoder, &filtered, &resized)?;
                &resized
            } else {
                &filtered
            };
            let merged = expand.then(|| {
                self.alpha
                    .encode(device, &mut encoder, &input, Some(filtered))
            });
            let sampled = texture(
                device,
                output,
                Format::Rgba8UnormSrgb,
                Usage::COPY_DST | Usage::COPY_SRC,
            );
            encoder.copy_texture_to_texture(
                merged.as_ref().unwrap_or(filtered).as_image_copy(),
                sampled.as_image_copy(),
                sampled.size(),
            );
            queue.submit([encoder.finish()]);
            Ok(sampled)
        })?;
        if let (Some(store), Some(key)) = (&mut self.store, key)
            && !self.cancel.load(std::sync::atomic::Ordering::Relaxed)
        {
            let mut pixels = vec![0; bytes(output) as usize];
            let readback = gpu_checked(device, || {
                super::super::gpu::capture_rgba8(device, queue, &result, &mut pixels)
                    .map_err(FilterError::GpuValidation)
            });
            match readback {
                Ok(()) => store.save(key, pixels),
                Err(error) => tracing::debug!(%error,"Skipping asset cache readback"),
            }
        }
        Ok(Some(result))
    }
}
