//! Same-process D3D12 handoff. The producer keeps its own wgpu tracker.
//! Only the borrowed native resource and direct queue cross the C boundary.
use super::*;
use windows::{
    Win32::Graphics::{Direct3D12::*, Dxgi::Common::*},
    core::Interface,
};

#[path = "interop_dx12.rs"]
mod interop;
pub(super) use interop::offer;

#[derive(Default)]
pub(super) struct Pool {
    hosted: interop::Hosted,
    slots: [Option<Slot>; SLOT_COUNT],
    fence: Option<ID3D12Fence>,
    value: u64,
    last: Option<(u64, u64)>,
}

pub(super) fn service(context: &Arc<FrameMailboxInner>) -> abi::SharedTextureV1 {
    abi::SharedTextureV1 {
        header: abi::Header::of::<abi::SharedTextureV1>(),
        backend: abi::SHARED_TEXTURE_D3D12,
        context: Arc::as_ptr(context).cast_mut().cast(),
        present: Some(present),
    }
}

unsafe extern "C" fn present(
    pointer: *mut c_void,
    epoch: u64,
    raw: *const abi::SharedTextureFrameV1,
) -> abi::Status {
    unsafe {
        present_format(
            pointer,
            epoch,
            raw,
            abi::GpuInteropFormatV1::opaque_rgba8(abi::GPU_CORE_OWNED),
            None,
        )
    }
}
unsafe fn present_format(
    pointer: *mut c_void,
    epoch: u64,
    raw: *const abi::SharedTextureFrameV1,
    format: abi::GpuInteropFormatV1,
    identified: Option<(u64, u64)>,
) -> abi::Status {
    boundary(ptr::null_mut(), || {
        let context = unsafe { context(pointer) }?;
        context.require_epoch(epoch).map_err(Failure::status)?;
        if raw.is_null() {
            return context.release_shared(epoch).map_err(Failure::status);
        }
        let bad = || Failure::status(abi::INVALID_ARGUMENT);
        if !raw.is_aligned()
            || !unsafe { &*raw.cast::<abi::Header>() }.accepts::<abi::SharedTextureFrameV1>()
        {
            return Err(bad());
        }
        let f = unsafe { &*raw };
        if f.backend != abi::SHARED_TEXTURE_D3D12
            || f.sequence == 0
            || f.queue.is_null()
            || f.resource.is_null()
        {
            return Err(bad());
        }
        let info = FrameInfo {
            width: f.raster.width,
            height: f.raster.height,
            logical_width: f.logical.width,
            logical_height: f.logical.height,
            stride: f.raster.width.checked_mul(4).ok_or_else(bad)?,
            format: if format.pixel_format == abi::PIXEL_BGRA8 {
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
        let (texture, lease) = {
            let mut gpu = context
                .gpu
                .lock()
                .map_err(|_| Failure::status(abi::PANICKED))?;
            let GpuStage { device, shared, .. } = &mut *gpu;
            let (device, queue) = device
                .as_ref()
                .ok_or_else(|| Failure::status(abi::UNSUPPORTED))?;
            if shared
                .last
                .is_some_and(|(e, s)| e == epoch && s >= f.sequence)
            {
                return Err(bad());
            }
            if shared.last.is_some_and(|(old, _)| old != epoch) {
                // A replacement producer has an independent queue timeline.
                *shared = Pool::default();
            }
            if shared.hosted.busy(epoch) {
                return Err(Failure::status(abi::INVALID_STATE));
            }
            let result = unsafe { shared.copy(device, queue, f, format) }?;
            shared.last = Some((epoch, f.sequence));
            result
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

impl Pool {
    // SAFETY: the producer must obey SharedTextureFrameV1's native object
    // lifetime, queue ownership, format and render-state contract.
    unsafe fn copy(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        f: &abi::SharedTextureFrameV1,
        fmt: abi::GpuInteropFormatV1,
    ) -> Result<(wgpu::Texture, Arc<()>), Failure> {
        type Api = wgpu::hal::api::Dx12;
        let unsupported = || Failure::status(abi::UNSUPPORTED);
        let native = unsafe { device.as_hal::<Api>() }.ok_or_else(unsupported)?;
        let host = native.raw_device().clone();
        let consumer = native.raw_queue().clone();
        drop(native);
        let producer =
            unsafe { ID3D12CommandQueue::from_raw_borrowed(&f.queue) }.ok_or_else(unsupported)?;
        let resource =
            unsafe { ID3D12Resource::from_raw_borrowed(&f.resource) }.ok_or_else(unsupported)?;
        let mut a: Option<ID3D12Device> = None;
        let mut b: Option<ID3D12Device> = None;
        unsafe {
            producer.GetDevice(&mut a).map_err(|_| unsupported())?;
            resource.GetDevice(&mut b).map_err(|_| unsupported())?;
        }
        if a.as_ref() != Some(&host)
            || b.as_ref() != Some(&host)
            || unsafe { producer.GetDesc() }.Type != D3D12_COMMAND_LIST_TYPE_DIRECT
        {
            return Err(unsupported());
        }
        let desc = unsafe { resource.GetDesc() };
        let size = wgpu::Extent3d {
            width: f.raster.width,
            height: f.raster.height,
            depth_or_array_layers: 1,
        };
        if desc.Width != u64::from(size.width)
            || desc.Height != size.height
            || desc.DepthOrArraySize != 1
            || desc.MipLevels != 1
            || desc.SampleDesc.Count != 1
            || desc.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D
            || !desc.Flags.contains(D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET)
            || !(if fmt.pixel_format == abi::PIXEL_BGRA8 {
                matches!(
                    desc.Format,
                    DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_TYPELESS
                )
            } else if fmt.usage & abi::GPU_INTEROP_SRGB_VIEW != 0 {
                matches!(
                    desc.Format,
                    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_R8G8B8A8_TYPELESS
                )
            } else {
                matches!(
                    desc.Format,
                    DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_TYPELESS
                )
            })
            || size.width.max(size.height) > device.limits().max_texture_dimension_2d
        {
            return Err(unsupported());
        }
        let format = if fmt.pixel_format == abi::PIXEL_BGRA8 {
            wgpu::TextureFormat::Bgra8Unorm
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let entry = self
            .slots
            .iter_mut()
            .find(|s| s.as_ref().is_none_or(|s| Arc::strong_count(&s.lease) == 1))
            .ok_or_else(|| Failure::status(abi::CAPACITY))?;
        if entry
            .as_ref()
            .is_none_or(|s| s.texture.size() != size || s.texture.format() != format)
        {
            *entry = Some(Slot {
                texture: super::super::create_input_texture(
                    device,
                    size.width,
                    size.height,
                    format,
                )
                .map_err(|_| unsupported())?,
                lease: Arc::new(()),
            });
        }
        let dest = entry.as_ref().unwrap();
        if self.fence.is_none() {
            self.fence = Some(
                unsafe { host.CreateFence(0, D3D12_FENCE_FLAG_NONE) }.map_err(|_| unsupported())?,
            );
        }
        let fence = self.fence.as_ref().unwrap();
        self.value = self.value.checked_add(2).ok_or_else(unsupported)?;
        // Queue a wait only after a successful signal. No cross-queue CPU pixel copies.
        unsafe {
            producer
                .Signal(fence, self.value - 1)
                .map_err(|_| unsupported())?;
            consumer
                .Wait(fence, self.value - 1)
                .map_err(|_| unsupported())?;
        }
        let source = unsafe {
            let format = if fmt.usage & abi::GPU_INTEROP_SRGB_VIEW != 0 {
                wgpu::TextureFormat::Rgba8UnormSrgb
            } else {
                format
            };
            let hal = wgpu::hal::dx12::Device::texture_from_raw(
                resource.clone(),
                format,
                wgpu::TextureDimension::D2,
                size,
                1,
                1,
            );
            device.create_texture_from_hal::<Api>(
                hal,
                &wgpu::TextureDescriptor {
                    label: Some("shared producer"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                },
                wgpu::TextureUses::COLOR_TARGET,
            )
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_texture(source.as_image_copy(), dest.texture.as_image_copy(), size);
        encoder.transition_resources(
            std::iter::empty(),
            std::iter::once(wgpu::TextureTransition {
                texture: &source,
                selector: None,
                state: wgpu::TextureUses::COLOR_TARGET,
            }),
        );
        let index = queue.submit([encoder.finish()]);
        // The host samples the copy on its own queue. Order the producer's
        // next render behind restoration without stalling the simulation.
        let ordered = unsafe {
            consumer
                .Signal(fence, self.value)
                .and_then(|_| producer.Wait(fence, self.value))
        };
        if ordered.is_err() {
            // Never allow CPU fallback to race an outstanding read.
            let _ = device.poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            });
            return Err(Failure::status(abi::CORE_ERROR));
        }
        Ok((dest.texture.clone(), dest.lease.clone()))
    }
}
