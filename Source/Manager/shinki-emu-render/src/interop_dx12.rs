//! D3D12 implementation of the independently versioned interop services.
//! A committed resource can outlive either wgpu wrapper. Never export a
//! resource placed in a host suballocation to another lifetime tracker.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
type Api = wgpu::hal::api::Dx12;
type Frame = abi::GpuInteropFrameV1;
type Native = abi::GpuInteropD3D12FrameV1;
const MODES: u32 = abi::GPU_HOST_OWNED | abi::GPU_CORE_OWNED;
static FORMATS: [abi::GpuInteropFormatV1; 6] = [
    abi::GpuInteropFormatV1::srgb_view(abi::GPU_HOST_OWNED),
    abi::GpuInteropFormatV1::srgb_view(abi::GPU_CORE_OWNED),
    abi::GpuInteropFormatV1::opaque_bgra8(abi::GPU_HOST_OWNED),
    abi::GpuInteropFormatV1::opaque_bgra8(abi::GPU_CORE_OWNED),
    abi::GpuInteropFormatV1::opaque_rgba8(abi::GPU_HOST_OWNED),
    abi::GpuInteropFormatV1::opaque_rgba8(abi::GPU_CORE_OWNED),
];
static NEXT: AtomicU64 = AtomicU64::new(1);

pub(in crate::stage_renderer::gpu) fn offer(
    device: &wgpu::Device,
    mailbox: &Arc<FrameMailboxInner>,
    services: &mut shinki_emu_manager_core::model::GpuServices,
) {
    let Some(dx) = (unsafe { device.as_hal::<Api>() }) else {
        return;
    };
    let luid = unsafe { dx.raw_device().GetAdapterLuid() };
    services.interop_d3d12 = Some(abi::GpuInteropD3D12V1 {
        header: abi::Header::of::<abi::GpuInteropD3D12V1>(),
        adapter_luid: ((luid.HighPart as u64) << 32) | u64::from(luid.LowPart),
    });
    services.interop = Some(abi::GpuInteropV1 {
        header: abi::Header::of::<abi::GpuInteropV1>(),
        context: Arc::as_ptr(mailbox).cast_mut().cast(),
        backend: abi::GPU_INTEROP_D3D12,
        modes: MODES,
        formats: FORMATS.as_ptr(),
        format_count: FORMATS.len(),
        max_dimension: device.limits().max_texture_dimension_2d,
        acquire: Some(acquire),
        present: Some(submit),
        release: Some(release),
    });
}

#[derive(Default)]
pub(super) struct Hosted {
    slots: [Option<Slot>; SLOT_COUNT],
    pending: Option<Pending>,
    formats: [Option<abi::GpuInteropFormatV1>; SLOT_COUNT],
}
impl Hosted {
    pub(super) fn busy(&self, epoch: u64) -> bool {
        self.pending.as_ref().is_some_and(|p| p.epoch == epoch)
    }
}
struct Pending {
    epoch: u64,
    ticket: u64,
    index: usize,
    sequence: u64,
    timestamp_ns: u64,
    identified: Option<(u64, u64)>,
    format: abi::GpuInteropFormatV1,
    info: FrameInfo,
    resource: ID3D12Resource,
    producer: ID3D12CommandQueue,
    consumer: ID3D12CommandQueue,
    fence: ID3D12Fence,
}
fn bad() -> Failure {
    Failure::status(abi::INVALID_ARGUMENT)
}
fn unavailable() -> Failure {
    Failure::status(abi::UNSUPPORTED)
}
fn stale() -> Failure {
    Failure::status(abi::STALE_CONTEXT)
}
fn failed(_: windows::core::Error) -> Failure {
    Failure::status(abi::CORE_ERROR)
}

unsafe fn identity(raw: *const Frame) -> Result<Option<(u64, u64)>, Failure> {
    if unsafe { (*raw).header.accepts::<abi::GpuIdentifiedFrameV1>() } {
        let f = unsafe { &*raw.cast::<abi::GpuIdentifiedFrameV1>() };
        if f.output_epoch == 0 || f.generation == 0 {
            return Err(bad());
        }
        Ok(Some((f.output_epoch, f.generation)))
    } else {
        Ok(None)
    }
}
unsafe fn validate(raw: *const Frame) -> Result<(Frame, Native, FrameInfo), Failure> {
    if raw.is_null()
        || !raw.is_aligned()
        || !unsafe { &*raw.cast::<abi::Header>() }.accepts::<Frame>()
    {
        return Err(bad());
    }
    let f = unsafe { *raw };
    f.validate(abi::GPU_INTEROP_D3D12, MODES, u32::MAX)
        .map_err(Failure::status)?;
    if !f.native.cast::<Native>().is_aligned() || !unsafe { &*f.native }.accepts::<Native>() {
        return Err(bad());
    }
    let n = unsafe { *f.native.cast::<Native>() };
    if !FORMATS.contains(&f.format()) {
        return Err(unavailable());
    }
    if n.queue.is_null() {
        return Err(bad());
    }
    let info = FrameInfo {
        width: f.raster.width,
        height: f.raster.height,
        logical_width: f.logical.width,
        logical_height: f.logical.height,
        stride: f.raster.width.checked_mul(4).ok_or_else(bad)?,
        format: if f.pixel_format == abi::PIXEL_BGRA8 {
            FrameFormat::Bgra8Srgb {
                alpha: FrameAlpha::Opaque,
            }
        } else {
            FrameFormat::Rgba8Srgb {
                alpha: FrameAlpha::Opaque,
            }
        },
        rows: FrameRowOrder::TopToBottom,
    };
    info.validate().map_err(|_| bad())?;
    if info
        .required_bytes()
        .is_none_or(|n| n > abi::GPU_MAX_IMAGE_BYTES)
    {
        return Err(unavailable());
    }
    Ok((f, n, info))
}

fn allocate(
    device: &ID3D12Device,
    info: FrameInfo,
    format: abi::GpuInteropFormatV1,
) -> Result<ID3D12Resource, Failure> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        CreationNodeMask: 1,
        VisibleNodeMask: 1,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
        Width: info.width.into(),
        Height: info.height,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: if format.usage & abi::GPU_INTEROP_SRGB_VIEW != 0 {
            DXGI_FORMAT_R8G8B8A8_TYPELESS
        } else if format.pixel_format == abi::PIXEL_BGRA8 {
            DXGI_FORMAT_B8G8R8A8_UNORM
        } else {
            DXGI_FORMAT_R8G8B8A8_UNORM
        },
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ..Default::default()
    };
    let mut resource = None;
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut resource,
        )
    }
    .map_err(failed)?;
    resource.ok_or_else(unavailable)
}

unsafe extern "C" fn acquire(pointer: *mut c_void, epoch: u64, raw: *mut Frame) -> abi::Status {
    boundary(ptr::null_mut(), || {
        let context = unsafe { context(pointer) }?;
        let (f, n, info) = unsafe { validate(raw) }?;
        if f.ownership != abi::GPU_HOST_OWNED || f.ticket != 0 || !n.resource.is_null() {
            return Err(bad());
        }
        let mut stage = context
            .gpu
            .lock()
            .map_err(|_| Failure::status(abi::PANICKED))?;
        context.require_epoch(epoch).map_err(Failure::status)?;
        let GpuStage { device, shared, .. } = &mut *stage;
        let (device, queue) = device.as_ref().ok_or_else(unavailable)?;
        if info.width.max(info.height) > device.limits().max_texture_dimension_2d {
            return Err(unavailable());
        }
        if shared
            .last
            .is_some_and(|(e, s)| e == epoch && s >= f.sequence)
        {
            return Err(stale());
        }
        if shared.hosted.busy(epoch) {
            return Err(Failure::status(abi::INVALID_STATE));
        }
        if shared.last.is_some_and(|(e, _)| e != epoch) || shared.hosted.pending.is_some() {
            *shared = Pool::default();
        }
        let producer = unsafe { ID3D12CommandQueue::from_raw_borrowed(&n.queue) }
            .ok_or_else(bad)?
            .clone();
        let dx = unsafe { device.as_hal::<Api>() }.ok_or_else(unavailable)?;
        let host = dx.raw_device().clone();
        let consumer = dx.raw_queue().clone();
        drop(dx);
        let mut source: Option<ID3D12Device> = None;
        unsafe { producer.GetDevice(&mut source) }.map_err(failed)?;
        if source.as_ref() != Some(&host)
            || unsafe { producer.GetDesc() }.Type != D3D12_COMMAND_LIST_TYPE_DIRECT
        {
            return Err(unavailable());
        }
        let slots = &mut shared.hosted.slots;
        let index = slots
            .iter()
            .position(|s| s.as_ref().is_none_or(|s| Arc::strong_count(&s.lease) == 1))
            .ok_or_else(|| Failure::status(abi::CAPACITY))?;
        let ticket = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .map_err(|_| unavailable())?;
        let identified = unsafe { identity(raw) }?;
        let same_format = shared.hosted.formats[index] == Some(f.format());
        shared.hosted.formats[index] = Some(f.format());
        let resource = if let Some(slot) = slots[index].take().filter(|s| {
            same_format && s.texture.width() == info.width && s.texture.height() == info.height
        }) {
            // PRESENT maps to COMMON on D3D12. The next importer starts with
            // a fresh tracker, so never carry a stale shader-resource state.
            let mut encoder = device.create_command_encoder(&Default::default());
            encoder.transition_resources(
                std::iter::empty(),
                std::iter::once(wgpu::TextureTransition {
                    texture: &slot.texture,
                    selector: None,
                    state: wgpu::TextureUses::PRESENT,
                }),
            );
            queue.submit([encoder.finish()]);
            let texture = unsafe { slot.texture.as_hal::<Api>() }.ok_or_else(unavailable)?;
            unsafe { texture.raw_resource() }.clone()
        } else {
            allocate(&host, info, f.format())?
        };
        let fence: ID3D12Fence =
            unsafe { host.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.map_err(failed)?;
        unsafe {
            consumer.Signal(&fence, 1).map_err(failed)?;
            producer.Wait(&fence, 1).map_err(failed)?;
        }
        shared.hosted.pending = Some(Pending {
            epoch,
            ticket,
            index,
            sequence: f.sequence,
            timestamp_ns: f.timestamp_ns,
            identified,
            format: f.format(),
            info,
            resource: resource.clone(),
            producer,
            consumer,
            fence,
        });
        unsafe {
            (*raw).ticket = ticket;
            (*f.native.cast::<Native>()).resource = resource.into_raw();
        }
        Ok(())
    })
}

unsafe extern "C" fn submit(pointer: *mut c_void, epoch: u64, raw: *const Frame) -> abi::Status {
    boundary(ptr::null_mut(), || {
        let context = unsafe { context(pointer) }?;
        let (f, n, info) = unsafe { validate(raw) }?;
        let identified = unsafe { identity(raw) }?;
        if f.ownership == abi::GPU_CORE_OWNED {
            let old = abi::SharedTextureFrameV1 {
                header: abi::Header::of::<abi::SharedTextureFrameV1>(),
                backend: abi::SHARED_TEXTURE_D3D12,
                logical: f.logical,
                raster: f.raster,
                sequence: f.sequence,
                resource: n.resource,
                queue: n.queue,
            };
            let status =
                unsafe { super::present_format(pointer, epoch, &old, f.format(), identified) };
            return if status == abi::OK {
                Ok(())
            } else {
                Err(Failure::status(status))
            };
        }
        let (texture, lease) = {
            let mut stage = context
                .gpu
                .lock()
                .map_err(|_| Failure::status(abi::PANICKED))?;
            context.require_epoch(epoch).map_err(Failure::status)?;
            let GpuStage { device, shared, .. } = &mut *stage;
            let (device, _) = device.as_ref().ok_or_else(unavailable)?;
            let p = shared.hosted.pending.as_ref().ok_or_else(stale)?;
            if p.identified != identified
                || p.format != f.format()
                || p.ticket != f.ticket
                || p.epoch != epoch
                || p.sequence != f.sequence
                || p.info != info
                || p.timestamp_ns != f.timestamp_ns
                || p.producer.as_raw() != n.queue
                || p.resource.as_raw() != n.resource
            {
                return Err(stale());
            }
            let p = shared.hosted.pending.take().unwrap();
            unsafe {
                p.producer.Signal(&p.fence, 2).map_err(failed)?;
                p.consumer.Wait(&p.fence, 2).map_err(failed)?;
            }
            let size = wgpu::Extent3d {
                width: info.width,
                height: info.height,
                depth_or_array_layers: 1,
            };
            let format = super::super::super::pixels::input_format(info.format);
            let dimension = wgpu::TextureDimension::D2;
            // The producer submitted a complete render pass. Import its final
            // state directly for sampling; no texture copy and no CPU pixels.
            let texture = unsafe {
                let hal = wgpu::hal::dx12::Device::texture_from_raw(
                    p.resource, format, dimension, size, 1, 1,
                );
                device.create_texture_from_hal::<Api>(
                    hal,
                    &wgpu::TextureDescriptor {
                        label: Some("host-owned interop"),
                        size,
                        format,
                        dimension,
                        mip_level_count: 1,
                        sample_count: 1,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING
                            | wgpu::TextureUsages::COPY_SRC,
                        view_formats: &[],
                    },
                    wgpu::TextureUses::COLOR_TARGET,
                )
            };
            let lease = Arc::new(());
            shared.hosted.slots[p.index] = Some(Slot {
                texture: texture.clone(),
                lease: lease.clone(),
            });
            shared.last = Some((epoch, f.sequence));
            (texture, lease)
        };
        context
            .publish_gpu(
                (u64::MAX, f.sequence),
                epoch,
                info,
                texture,
                lease,
                false,
                identified,
            )
            .map_err(Failure::status)
    })
}

unsafe extern "C" fn release(pointer: *mut c_void, epoch: u64, ticket: u64) -> abi::Status {
    boundary(ptr::null_mut(), || {
        let context = unsafe { context(pointer) }?;
        let mut stage = context
            .gpu
            .lock()
            .map_err(|_| Failure::status(abi::PANICKED))?;
        context.require_epoch(epoch).map_err(Failure::status)?;
        let pending = &mut stage.shared.hosted.pending;
        if ticket != 0
            && !pending
                .as_ref()
                .is_some_and(|p| p.epoch == epoch && p.ticket == ticket)
        {
            return Err(stale());
        }
        // An abandoned resource may be in either state. Retire it rather than
        // reintroducing an unknown state into the free pool.
        *pending = None;
        if ticket == 0 {
            context.release_shared(epoch).map_err(Failure::status)?;
        }
        Ok(())
    })
}
