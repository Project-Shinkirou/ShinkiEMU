#![cfg(windows)]

use gpu_interop::{Format, Output};
use shinki_emu_abi as abi;
use shinki_emu_render::{
    FrameMailbox, ManagerStageRenderer, ShinkiUnderlayRenderer, WgpuFrameContext,
};
#[test]
#[ignore = "requires a D3D12 adapter and two devices"]
fn shared_targets_preserve_pixels_and_frame_identity() {
    verify_shared_targets(false);
}

#[test]
#[ignore = "requires WGPU_BACKEND=dx12 and two devices"]
fn offscreen_shared_targets_preserve_pixels_and_frame_identity() {
    verify_shared_targets(true);
}

fn verify_shared_targets(offscreen: bool) {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(desc);
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .unwrap();
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    println!(
        "adapter={} backend={:?}",
        device.adapter_info().name,
        device.adapter_info().backend
    );
    let ctx = WgpuFrameContext {
        device: &device,
        queue: &queue,
    };
    let mailbox = FrameMailbox::new();
    let mut renderer =
        ManagerStageRenderer::new(mailbox.clone(), Default::default(), Default::default());
    renderer.setup(ctx).unwrap();

    let (producer, pq) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    for (index, format) in [Format::Rgba, Format::Bgra, Format::SrgbView]
        .into_iter()
        .enumerate()
    {
        for mode in [abi::GPU_HOST_OWNED, abi::GPU_CORE_OWNED] {
            let epoch = index as u64 * 10 + u64::from(mode);
            let expected = if matches!(format, Format::SrgbView) {
                [137u8, 188, 255, 255]
            } else {
                [64u8, 128, 255, 255]
            };
            let mut stage =
                offscreen.then(|| shinki_emu_render::OffscreenStage::new(epoch).unwrap());
            let gpu = if let Some(stage) = &stage {
                stage.commit_open().unwrap();
                let gpu = stage.native_services().unwrap();
                assert!(gpu.shared_texture.is_some());
                gpu
            } else {
                mailbox.activate(epoch).unwrap();
                mailbox.commit_gpu_open(epoch).unwrap();
                mailbox.gpu_service().unwrap()
            };
            let mut service = gpu.interop.unwrap();
            service.modes = mode;
            let dx = gpu.interop_d3d12.unwrap();
            let entries = [
                abi::ServiceEntry::new(abi::GPU_INTEROP_SERVICE, 1, &service),
                abi::ServiceEntry::new(abi::GPU_INTEROP_D3D12_SERVICE, 1, &dx),
                abi::ServiceEntry::new(
                    abi::GPU_INTEROP_IDENTITY_SERVICE,
                    1,
                    &abi::GPU_INTEROP_IDENTITY_MARKER,
                ),
            ];
            // SAFETY: the request only contains nullable callbacks, raw pointers and scalars.
            let mut req: abi::OpenRequest = unsafe { std::mem::zeroed() };
            req.header = abi::Header::of::<abi::OpenRequest>();
            req.services = entries.as_ptr();
            req.service_count = entries.len();
            req.session_epoch = epoch;
            // SAFETY: services and their mailbox outlive this output and all acquired targets.
            let mut out = unsafe { Output::negotiate(&req, format) }.unwrap();
            let mut tex = None;
            for (oe, g) in [(1, 1), (1, 2), (1, 3), (1, 4), (2, 1), (2, 2), (2, 3)] {
                let w = if oe == 1 { 64 } else { 128 };
                let target = out
                    .acquire(&producer, &pq, (64, 64), (w, 64), oe, g)
                    .unwrap();
                let mut enc = producer.create_command_encoder(&Default::default());
                {
                    let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &target.view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 0.25,
                                    g: 0.5,
                                    b: 1.,
                                    a: 1.,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                }
                pq.submit([enc.finish()]);
                assert!(out.present(target), "{format:?} {mode} present");
                if let Some(stage) = &mut stage {
                    let (id, info) = stage.poll().unwrap().unwrap();
                    assert_eq!((id.output_epoch, id.generation), (oe, g));
                    assert_eq!((info.width, info.logical_width), (w, 64));
                    assert_eq!(stage.accepted_scene_origin(id).unwrap().0, u64::MAX);
                    let captured = stage.capture(id).unwrap();
                    assert!(
                        captured
                            .pixels()
                            .unwrap()
                            .chunks_exact(4)
                            .all(|p| p.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1))
                    );
                    continue;
                }
                renderer.render(ctx).unwrap();
                let id = mailbox.displayed_identity().unwrap().unwrap();
                assert_eq!((id.output_epoch, id.generation), (oe, g));
                if let Some(update) = renderer.take_stage_texture_update().unwrap() {
                    tex = Some(update.texture);
                }
                queue.submit([]);
            }
            if offscreen {
                continue;
            }
            let tex = tex.unwrap();
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: 128 * 64 * 4,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut enc = device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(
                tex.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(512),
                        rows_per_image: Some(64),
                    },
                },
                tex.size(),
            );
            queue.submit([enc.finish()]);
            buffer.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let data = buffer.slice(..).get_mapped_range().unwrap();
            println!("{format:?} owner={mode} rgba={:?}", &data[..4]);
            assert!(
                data.chunks_exact(4)
                    .all(|p| p.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1))
            );
            drop(data);
            buffer.unmap();
            drop(out);
            mailbox.clear(epoch).unwrap();
        }
    }
    renderer.teardown().unwrap();
}
