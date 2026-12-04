use super::*;
use shinki_emu_manager_core::model::{
    FrameAlpha, FrameFormat, FrameInfo, FrameLease, FrameRowOrder,
};

fn info(width: u32, height: u32, stride: u32, alpha: FrameAlpha) -> FrameInfo {
    FrameInfo {
        width,
        height,
        logical_width: width,
        logical_height: height,
        stride,
        format: FrameFormat::Rgba8Srgb { alpha },
        rows: FrameRowOrder::TopToBottom,
    }
}

fn lease(pixels: Vec<u8>, info: FrameInfo, epoch: u64, generation: u64) -> FrameLease {
    FrameLease::from_vec(
        pixels,
        info,
        FrameIdentity {
            session_epoch: epoch,
            output_epoch: 1,
            generation,
        },
    )
    .unwrap()
}

#[test]
fn performance_frame_count_excludes_repaints_and_stale_sessions() {
    let mailbox = FrameMailbox::new();
    let info = info(16, 9, 64, FrameAlpha::Opaque);
    let frame = |epoch, generation| FrameIdentity {
        session_epoch: epoch,
        output_epoch: 0,
        generation,
    };
    mailbox.activate(7).unwrap();
    mailbox.presented(frame(7, 1), info).unwrap();
    mailbox.presented(frame(7, 1), info).unwrap();
    assert_eq!(mailbox.displayed_count(), Some(1));
    mailbox.presented(frame(7, 4), info).unwrap();
    assert_eq!(mailbox.displayed_count(), Some(2));
    mailbox.activate(8).unwrap();
    mailbox.presented(frame(7, 5), info).unwrap();
    mailbox.presented(frame(8, 1), info).unwrap();
    assert_eq!(mailbox.displayed_count(), Some(3));
}

#[test]
fn old_frame_and_shutdown_cannot_replace_or_clear_a_new_session_baseline() {
    let mailbox = FrameMailbox::new();
    mailbox.activate(1).unwrap();
    let old = lease(vec![1, 2, 3, 255], info(1, 1, 4, FrameAlpha::Opaque), 1, 7);
    mailbox.publish(old.clone()).unwrap();
    mailbox.clear(1).unwrap();
    mailbox.activate(2).unwrap();
    mailbox
        .publish(lease(
            vec![5, 6, 7, 255],
            info(1, 1, 4, FrameAlpha::Opaque),
            2,
            1,
        ))
        .unwrap();
    assert!(mailbox.publish(old).is_err());
    mailbox.clear(1).unwrap();
    let current = mailbox.snapshot().unwrap().unwrap();
    assert_eq!(
        current.identity,
        FrameIdentity {
            session_epoch: 2,
            output_epoch: 1,
            generation: 1
        }
    );
    assert_eq!(current.pixels().unwrap(), &[5, 6, 7, 255]);
}

#[test]
fn replacement_and_close_preserve_an_already_acquired_cpu_lease() {
    let mailbox = FrameMailbox::new();
    mailbox.activate(3).unwrap();
    mailbox
        .publish(lease(
            vec![3, 4, 5, 255],
            info(1, 1, 4, FrameAlpha::Opaque),
            3,
            1,
        ))
        .unwrap();
    let held = mailbox.snapshot().unwrap().unwrap();
    mailbox
        .publish(lease(
            vec![7, 8, 9, 255],
            info(1, 1, 4, FrameAlpha::Opaque),
            3,
            2,
        ))
        .unwrap();
    mailbox.clear(3).unwrap();
    assert!(mailbox.snapshot().unwrap().is_none());
    assert_eq!(held.pixels().unwrap(), &[3, 4, 5, 255]);
}

#[test]
fn filtered_output_keeps_the_complete_native_frame_interactive() {
    let content = super::content_viewport_for_output(1280, 720, 721, 1280, 1082, 1920).unwrap();
    assert_eq!(
        content,
        roukaku_media_core::Viewport2D {
            x: 0,
            y: 0,
            width: 1082,
            height: 1920,
        }
    );

    let content = super::content_viewport_for_output(1280, 720, 1920, 1200, 2880, 1800).unwrap();
    assert_eq!(
        content,
        roukaku_media_core::Viewport2D {
            x: 0,
            y: 0,
            width: 2880,
            height: 1800,
        }
    );
}

#[test]
fn saved_filter_is_prepared_without_a_device_or_compiler() {
    let mut renderer = ManagerStageRenderer::with_dxc_path(
        FrameMailbox::new(),
        PathBuf::from("unavailable/dxcompiler.dll"),
    );
    let settings = legacy("anime4k_restore_upscale", 2.0);
    assert_eq!(renderer.configure_filter_inner(&settings).unwrap(), FilterApplyState::Deferred);
    assert!(renderer.take_stage_texture_update().unwrap().is_none());
    let Some(PendingFilter::Prepared(prepared)) = renderer.pending_filter.take() else {
        panic!("legacy settings must be deferred until input dimensions are known");
    };
    assert_eq!(prepared.output_dimensions(721, 1280).unwrap(), (1442, 2560));
}

#[test]
fn invalid_reconfigure_preserves_the_pending_good_request() {
    use shinki_emu_manager_core::FilterStage;

    let mut renderer = ManagerStageRenderer::new(FrameMailbox::new());
    renderer.configure_filter_inner(&legacy("scale", 1.5)).unwrap();
    let invalid = FilterSettings {
        stages: vec![FilterStage::Scale { scale: f32::NAN }],
    };
    assert!(renderer.configure_filter_inner(&invalid).is_err());
    assert!(renderer.configure_filter_inner(&external("invalid format-4 source")).is_err());
    let Some(PendingFilter::Prepared(prepared)) = renderer.pending_filter.take() else {
        panic!("invalid candidates must not displace the pending request");
    };
    assert_eq!(prepared.output_dimensions(721, 1280).unwrap(), (1082, 1920));
}

#[test]
fn teardown_discards_pending_filter_without_activating_it() {
    let mut renderer = ManagerStageRenderer::new(FrameMailbox::new());
    renderer.configure_filter_inner(&legacy("sharpen", 1.0)).unwrap();
    renderer.teardown().unwrap();
    assert!(renderer.pending_filter.is_none());
    assert!(renderer.take_stage_texture_update().unwrap().is_none());
}

#[test]
#[ignore = "requires a native Vulkan adapter"]
fn vulkan_stage_handoff_reuses_texture_across_generations() {
    use shinki_emu_manager_core::FilterStage;

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("native Vulkan adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("Vulkan device");
    let context = || WgpuFrameContext {
        device: &device,
        queue: &queue,
    };

    for (alpha, scale) in [
        (FrameAlpha::Opaque, false),
        (FrameAlpha::Ignored, false),
        (FrameAlpha::Ignored, true),
    ] {
        let mailbox = FrameMailbox::new();
        mailbox.activate(7).unwrap();
        let mut renderer = ManagerStageRenderer::new(mailbox.clone());
        renderer.setup(context()).unwrap();
        // Exercise the Android hand-off on a host Vulkan device.
        renderer.vulkan_stage_sampling = true;
        if scale {
            renderer
                .configure_filter_inner(&FilterSettings {
                    stages: vec![FilterStage::Scale2x],
                })
                .unwrap();
        }
        let frame_info = info(2, 2, 8, alpha);
        let upload = |epoch, generation, rgb: [u8; 3]| {
            let [r, g, b] = rgb;
            let a = if alpha == FrameAlpha::Ignored { 17 } else { 255 };
            mailbox
                .publish(lease([r, g, b, a].repeat(4), frame_info, epoch, generation))
                .unwrap();
        };

        upload(7, 1, [37, 73, 101]);
        renderer.render(context()).unwrap();
        let first = renderer.take_stage_texture_update().unwrap().unwrap();
        let size = if scale { 4 } else { 2 };
        assert_eq!((first.raster_width, first.raster_height), (size, size));
        assert_eq!(
            read_pixels(context(), &first.texture),
            vec![[37, 73, 101, 255]; (size * size) as usize]
        );

        upload(7, 2, [193, 149, 83]);
        renderer.render(context()).unwrap();
        assert!(renderer.take_stage_texture_update().unwrap().is_none());
        assert_eq!(renderer.output_texture.as_ref(), Some(&first.texture));
        assert_eq!(mailbox.displayed_identity().unwrap().unwrap().generation, 2);
        assert_eq!(
            read_pixels(context(), &first.texture),
            vec![[193, 149, 83, 255]; (size * size) as usize]
        );

        for (epoch, render_between_sessions) in [(8, true), (9, false)] {
            mailbox.clear(epoch - 1).unwrap();
            if render_between_sessions {
                renderer.render(context()).unwrap();
                assert!(renderer.take_stage_texture_update().unwrap().is_none());
            }
            mailbox.activate(epoch).unwrap();
            upload(epoch, 1, [71, 53, 31]);
            renderer.render(context()).unwrap();
            let next = renderer.take_stage_texture_update().unwrap().unwrap();
            if scale {
                assert_eq!(next.texture, first.texture);
            }
            assert_eq!(
                read_pixels(context(), &next.texture),
                vec![[71, 53, 31, 255]; (size * size) as usize]
            );
        }
    }
}

#[test]
#[ignore = "requires a physical WGPU adapter"]
fn gpu_scene_presents_replacement_target_without_cpu_frame_upload() {
    use shinki_emu_abi as abi;
    use shinki_emu_manager_core::FilterStage;

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::PRIMARY;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("native WGPU adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&Default::default())).expect("WGPU device");
    let context = || WgpuFrameContext { device: &device, queue: &queue };
    let mailbox = FrameMailbox::new();
    let mut renderer = ManagerStageRenderer::new(mailbox.clone());
    mailbox.activate(7).unwrap();
    renderer.setup(context()).unwrap();
    renderer.configure_filter_inner(&FilterSettings { stages: vec![FilterStage::Scale2x] }).unwrap();
    let svc = mailbox.gpu_service().expect("physical WGPU adapter").base;
    let mut error = abi::Error::default();
    let mut make_target = || {
        let mut id = 0;
        assert_eq!(unsafe { svc.create.unwrap()(svc.context, 7, &mut id, &mut error) }, abi::OK);
        id
    };
    let old = make_target();
    let fresh = make_target();
    let submit = |id, sequence, rgba| {
        let command = abi::GpuSceneCommandV1 {
            op: abi::GPU_CLEAR,
            color: rgba,
            ..Default::default()
        };
        let frame = abi::GpuSceneFrameV1 {
            header: abi::Header::of::<abi::GpuSceneFrameV1>(),
            sequence,
            logical: abi::Extent { width: 2, height: 2 },
            raster: abi::Extent { width: 2, height: 2 },
            clear_rgba: rgba,
            commands: &command,
            command_count: 1,
        };
        let mut error = abi::Error::default();
        let status = unsafe { svc.submit.unwrap()(svc.context, id, &frame, &mut error) };
        (status, error)
    };
    let assert_submit = |id, sequence, rgba| {
        let (status, error) = submit(id, sequence, rgba);
        assert_eq!(status, abi::OK, "{}", String::from_utf8_lossy(&error.message[..error.message_len as usize]));
    };
    assert_submit(old, 1, [37, 73, 101, 255]);
    assert!(mailbox.identity().unwrap().is_none(), "an in-flight open must not display a provisional frame");
    mailbox.commit_gpu_open(7).unwrap();
    renderer.render(context()).unwrap();
    let first = renderer.take_stage_texture_update().unwrap().unwrap();
    assert_eq!((first.logical_width, first.raster_width), (2, 4));
    assert_eq!(read_pixels(context(), &first.texture), vec![[37, 73, 101, 255]; 16]);
    let mut thumbnail = [0u8; 16];
    assert_eq!(unsafe { svc.capture.unwrap()(svc.context, old, thumbnail.as_mut_ptr(), thumbnail.len(), &mut error) }, abi::OK);
    assert_eq!(thumbnail.as_slice(), [37, 73, 101, 255].repeat(4));
    assert_submit(fresh, 1, [193, 149, 83, 17]);
    assert_eq!(unsafe { svc.capture.unwrap()(svc.context, fresh, thumbnail.as_mut_ptr(), thumbnail.len(), &mut error) }, abi::OK);
    let reference: [u8; 4] = thumbnail[..4].try_into().unwrap();
    assert_eq!(reference[3], 255);
    assert!(reference[..3].iter().zip([193, 149, 83]).all(|(&a, b)| a.abs_diff(b) <= 1));
    unsafe { svc.destroy.unwrap()(svc.context, old) };
    assert_eq!(submit(old, 2, [0; 4]).0, abi::STALE_CONTEXT);
    renderer.render(context()).unwrap();
    assert_eq!(mailbox.displayed_identity().unwrap().unwrap().generation, 2);
    for pixel in read_pixels(context(), &first.texture) {
        // The filter's floating-point path can round by one channel value.
        assert_eq!(pixel[3], 255);
        assert!(pixel[..3].iter().zip(reference).all(|(&a, b)| a.abs_diff(b) <= 1));
    }
    assert!(renderer.input_texture.is_none(), "GPU publication must not allocate an upload texture");
    renderer.configure_filter_inner(&FilterSettings::default()).unwrap();
    renderer.render(context()).unwrap();
    let raw = renderer.take_stage_texture_update().unwrap().unwrap();
    let Some(StageFrame::Gpu(gpu)) = mailbox.stage_snapshot().unwrap() else {
        panic!("expected a leased GPU target");
    };
    assert_eq!(raw.texture, gpu.texture, "bypass must sample the scene texture itself");
    assert_eq!(read_pixels(context(), &raw.texture), vec![reference; 4]);
    assert!(mailbox.snapshot().unwrap().is_none(), "no CPU lease is published");
    mailbox.clear(7).unwrap();
    assert_eq!(submit(fresh, 2, [0; 4]).0, abi::STALE_CONTEXT);
    unsafe { svc.destroy.unwrap()(svc.context, fresh) };
}

#[test]
#[ignore = "requires a physical WGPU adapter"]
fn gpu_scene_presents_cpu_native_effects_in_order_and_old_hosts_keep_offscreen_pixels() {
    use roukaku_media_core::{OwnedPixelBuffer, SceneCommand};
    use roukaku_platform::SceneFrame;
    use shinki_emu_abi as abi;
    use shinki_emu_sdk::gpu_scene::{GpuSceneHost, SceneOutput, SceneRequirements};
    use std::ptr;

    fn offered(table: *const abi::GpuSceneServiceV1) -> GpuSceneHost {
        let cancellation = shinki_emu_manager_core::NativeCancellation::new(7);
        let request = abi::OpenRequestGpuV1 {
            text: abi::OpenRequestTextV1 {
                base: abi::OpenRequest {
                    header: abi::Header::of::<abi::OpenRequestGpuV1>(),
                    session_epoch: 7,
                    game_path: abi::Bytes::EMPTY,
                    configuration: ptr::null(),
                    configuration_count: 0,
                    window: abi::WindowState {
                        drawable_width: 2,
                        drawable_height: 2,
                        scale_factor: 1.0,
                        focused: 1,
                        suspended: 0,
                    },
                    host: shinki_emu_manager_core::no_host_services(&cancellation),
                    module_owner: ptr::null_mut(),
                    render_extent: abi::Extent { width: 2, height: 2 },
                },
                text_async: ptr::null(),
            },
            gpu_scene: table,
        };
        unsafe { GpuSceneHost::from_request(ptr::from_ref(&request).cast()) }.unwrap().unwrap()
    }

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::PRIMARY;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.request_adapter(&Default::default())).unwrap();
    eprintln!("Hosted scene adapter: {} ({:?})", adapter.get_info().name, adapter.get_info().backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let context = || WgpuFrameContext { device: &device, queue: &queue };
    let mailbox = FrameMailbox::new();
    mailbox.activate(7).unwrap();
    let mut renderer = ManagerStageRenderer::new(mailbox.clone());
    renderer.setup(context()).unwrap();
    let table = mailbox.gpu_service().expect("physical WGPU adapter");
    let requirements = SceneRequirements::SpritesWithNativeRaster;
    let mut output = SceneOutput::open(
        Some(offered(ptr::from_ref(&table).cast())),
        requirements,
        || panic!("hosted composition must not create a local device"),
    ).unwrap();

    let extent = abi::Extent { width: 2, height: 2 };
    let frame = |sequence, rgba| SceneFrame {
        sequence,
        width: 2,
        height: 2,
        clear_rgba: [0, 0, 0, 255],
        commands: vec![SceneCommand::rect("overlay", 0, 0, 2, 2, rgba)],
        semantics: None,
    };
    let visible = |renderer: &mut ManagerStageRenderer, generation, pixels: &[[u8; 4]]| {
        renderer.render(context()).unwrap();
        let result = renderer.take_stage_texture_update().unwrap().unwrap();
        assert_eq!(mailbox.displayed_identity().unwrap().unwrap().generation, generation);
        assert_eq!(read_pixels(context(), &result.texture), pixels);
        result.texture
    };

    let before = [25, 75, 125, 255];
    assert!(output.submit(&frame(1, before), extent).unwrap().is_none());
    assert!(mailbox.scene_identity().unwrap().is_none());
    mailbox.commit_gpu_open(7).unwrap();
    visible(&mut renderer, 1, &[before; 4]);
    assert!(renderer.input_texture.is_none(), "ordinary frames bypass the CPU uploader");
    assert_eq!(output.capture().unwrap().as_ref(), before.repeat(4));

    let native = [[91, 51, 31, 255], [101, 19, 97, 255], before, [2, 3, 4, 255]];
    let effect: OwnedPixelBuffer = native.into_iter().flatten().collect::<Vec<_>>().into();
    let effect_ptr = effect.as_slice().as_ptr();
    output.present_native_raster(2, extent, extent, &effect).unwrap();
    assert!(output.submit(&frame(2, before), extent).is_err(), "a stale scene cannot overwrite the effect");
    drop(effect);
    let effect_lease = mailbox.snapshot().unwrap().unwrap();
    assert_eq!(effect_lease.pixels().unwrap().as_ptr(), effect_ptr);
    assert_eq!(mailbox.scene_identity().unwrap(), Some(effect_lease.identity));
    visible(&mut renderer, 2, &native);

    let after = [191, 143, 83, 255];
    assert!(output.submit(&frame(3, after), extent).unwrap().is_none());
    let texture = visible(&mut renderer, 3, &[after; 4]);
    let Some(StageFrame::Gpu(gpu)) = mailbox.stage_snapshot().unwrap() else {
        panic!("returning from the effect must present a leased scene texture");
    };
    assert_eq!(texture, gpu.texture);
    assert!(mailbox.snapshot().unwrap().is_none());
    assert_eq!(output.capture().unwrap().as_ref(), after.repeat(4));

    let mut next = output.rebuild().unwrap();
    drop(output);
    assert!(next.submit(&frame(1, before), extent).unwrap().is_none());
    visible(&mut renderer, 4, &[before; 4]);
    drop(next);
    mailbox.clear(7).unwrap();

    let v1 = abi::GpuSceneServiceV1 {
        size: std::mem::size_of::<abi::GpuSceneServiceV1>() as u32,
        ..table.base
    };
    // Leave the epoch inactive. Trying to create a target would report
    // STALE_CONTEXT, so successful fallback proves negotiation happens first.
    let mut fallback = SceneOutput::open(Some(offered(&v1)), requirements, || {
        shinki_emu_sdk::native_wgpu_instance().map_err(|cause| {
            shinki_emu_sdk::runtime::SessionError::new("SHINKI_EMU_GPU_TEST", cause.to_string())
        })
    }).unwrap();
    let fallback_pixels = fallback.submit(&frame(1, after), extent).unwrap().unwrap();
    assert_eq!(&*fallback_pixels, after.repeat(4));
    eprintln!("Scene→native raster→scene→replacement advanced generations 1–4; v1 fallback returned 16 RGBA bytes");
}

#[test]
#[ignore = "requires a native compute adapter and a format-4 DXC installation"]
fn gpu_filter_chain_preserves_pixels_geometry_and_rollback() {
    use shinki_emu_manager::effects::FilterEngine;
    use shinki_emu_manager_core::FilterStage;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .expect("native GPU adapter");
    eprintln!("Manager filter GPU: {} ({:?})", adapter.get_info().name, adapter.get_info().backend);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: FilterEngine::format4_features(),
        ..Default::default()
    })).expect("native format-4 device");
    let context = || WgpuFrameContext { device: &device, queue: &queue };
    let mailbox = FrameMailbox::new();
    mailbox.activate(7).unwrap();
    let mut renderer = ManagerStageRenderer::new(mailbox.clone());
    renderer.setup(context()).unwrap();

    // Native presentation converts bottom-up BGRA to upright RGBA in the
    // same encoder as the selected filters; logical input remains 640×480.
    let mut frame_info = info(3, 2, 12, FrameAlpha::Ignored);
    frame_info.format = FrameFormat::Bgra8Srgb { alpha: FrameAlpha::Ignored };
    frame_info.rows = FrameRowOrder::BottomToTop;
    frame_info.logical_width = 640;
    frame_info.logical_height = 480;
    let top = [[10, 24, 31, 255], [20, 32, 42, 255], [50, 76, 87, 255]];
    let bottom = [[90, 102, 122, 255], [121, 133, 144, 255], [150, 158, 162, 255]];
    let native = bottom.into_iter().chain(top).flat_map(|[r, g, b, _]| [b, g, r, 17]).collect::<Vec<_>>();
    let frame = lease(native.clone(), frame_info, 7, 1);
    let identity = frame.identity;
    mailbox.publish(frame).unwrap();
    renderer.render(context()).unwrap();
    let bypass = renderer.take_stage_texture_update().unwrap().unwrap();
    assert_eq!(bypass.texture, *renderer.presented_input.as_ref().unwrap());
    assert_eq!(read_pixels(context(), &bypass.texture), [top, bottom].concat());

    let solid = [27, 73, 120, 255];
    let solid_bgra = [solid[2], solid[1], solid[0], 17].repeat(6);
    mailbox.publish(lease(solid_bgra, frame_info, 7, 2)).unwrap();
    let activate = |renderer: &mut ManagerStageRenderer, settings: &FilterSettings| {
        renderer.configure_filter_inner(settings).unwrap();
        renderer.render(context()).unwrap();
        match renderer.take_filter_event() {
            Some(FilterEvent::Activated) => {}
            Some(FilterEvent::Rejected(error) | FilterEvent::RenderFailed(error)) => panic!("{error}"),
            None => panic!("missing activation event"),
        }
        renderer.take_stage_texture_update().unwrap().unwrap()
    };
    let scale = activate(&mut renderer, &legacy("scale", 1.5));
    assert_eq!((scale.raster_width, scale.raster_height), (5, 3));
    assert_eq!(read_pixels(context(), &scale.texture), vec![solid; 15]);
    let anime = activate(&mut renderer, &legacy("anime4k_restore_upscale", 2.0));
    assert_eq!((anime.raster_width, anime.raster_height), (6, 4));
    assert!(read_pixels(context(), &anime.texture).iter().all(|pixel| {
        pixel[3] == 255 && pixel[0] != pixel[2]
    }));

    let paint = external(&effect("float4(1.0, pixel.g, pixel.b, pixel.a)")).stages.remove(0);
    let swap = external(&effect("pixel.grba")).stages.remove(0);
    let ordered = FilterSettings {
        stages: vec![paint.clone(), FilterStage::Scale2x, swap.clone()],
    };
    let reversed = FilterSettings {
        stages: vec![swap, FilterStage::Scale2x, paint],
    };
    mailbox.publish(lease(native.clone(), frame_info, 7, 3)).unwrap();
    let forward = activate(&mut renderer, &ordered);
    let reverse = activate(&mut renderer, &reversed);
    assert_eq!((forward.raster_width, forward.raster_height), (6, 4));
    assert_eq!((forward.logical_width, forward.logical_height), (640, 480));
    assert_eq!(forward.content, Viewport2D { x: 0, y: 0, width: 6, height: 4 });
    assert_eq!(read_pixels(context(), &forward.texture)[0], [24, 255, 31, 255]);
    assert_eq!(read_pixels(context(), &reverse.texture)[0], [255, 10, 31, 255]);
    // No stage target can be written by a texture copy. A later generation
    // writes the same final GPU handle and publishes no replacement image.
    assert!(!reverse.texture.usage().contains(TextureUsages::COPY_DST));
    mailbox.publish(lease(native.clone(), frame_info, 7, 4)).unwrap();
    renderer.render(context()).unwrap();
    assert!(renderer.take_stage_texture_update().unwrap().is_none());
    assert_eq!(renderer.output_texture.as_ref(), Some(&reverse.texture));
    assert_eq!(mailbox.displayed().unwrap().unwrap().1, frame_info);
    assert_eq!(mailbox.displayed().unwrap().unwrap().0.session_epoch, identity.session_epoch);

    // Fail a prepared request on the next rendering notification. Do not
    // overwrite the last working texture or its input frame metadata.
    let previous = renderer.dxc_path.clone();
    renderer.pending_filter = Some(PendingFilter::Prepared(
        PreparedFilter::new(&legacy("anime4k_restore_upscale", 2.0)).unwrap(),
    ));
    renderer.dxc_path = PathBuf::from("unavailable/dxcompiler.dll");
    renderer.render(context()).unwrap();
    assert!(matches!(renderer.take_filter_event(), Some(FilterEvent::Rejected(_))));
    assert_eq!(renderer.output_texture.as_ref(), Some(&reverse.texture));
    renderer.render(context()).unwrap();
    assert!(renderer.take_filter_event().is_none());
    assert_eq!(read_pixels(context(), &reverse.texture)[0], [255, 10, 31, 255]);
    renderer.dxc_path = previous;
    let bypass = activate(&mut renderer, &FilterSettings::default());
    assert_eq!(bypass.texture, *renderer.presented_input.as_ref().unwrap());
    assert_eq!(read_pixels(context(), &bypass.texture), [top, bottom].concat());

    // Built-ins still work without DXC and can follow a classic resize.
    renderer.dxc_path = PathBuf::from("unavailable/dxcompiler.dll");
    let stages = |stages| FilterSettings { stages };
    let classic = activate(&mut renderer, &stages(vec![FilterStage::Scale2x]));
    let restored = activate(&mut renderer, &stages(vec![
        FilterStage::Scale2x, FilterStage::Anime4kOriginalRestore,
    ]));
    assert_eq!(restored.texture.size(), classic.texture.size());
    assert_ne!(read_pixels(context(), &restored.texture), read_pixels(context(), &classic.texture));
    let upscaled = activate(&mut renderer, &stages(vec![
        FilterStage::Scale2x, FilterStage::Anime4kOriginalX2,
    ]));
    assert_eq!((upscaled.raster_width, upscaled.raster_height), (12, 8));
    assert!(read_pixels(context(), &upscaled.texture).iter().all(|pixel| pixel[3] == 255));
    eprintln!("Manager filter GPU: bypass bytes, legacy effects, ordered external/Scale2x, original Anime4K, stable targets, geometry and rollback");
}

#[cfg(any(target_os = "windows", target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
#[test]
#[ignore = "requires a native compute adapter with timestamp queries"]
fn filter_perf_tracks_real_passes_and_resets() {
    use shinki_emu_manager::filter_perf::GpuTiming;
    use shinki_emu_manager_core::FilterStage;
    use std::time::Duration;

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let request_adapter = || pollster::block_on(instance.request_adapter(&Default::default()))
        .expect("native compute adapter");
    for timestamps in [wgpu::Features::empty(), wgpu::Features::TIMESTAMP_QUERY] {
        let adapter = request_adapter();
        let info_gpu = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            required_features: timestamps,
            ..Default::default()
        })).expect("native compute device");
        let context = || WgpuFrameContext { device: &device, queue: &queue };
        let mailbox = FrameMailbox::new();
        mailbox.activate(7).unwrap();
        let mut renderer = ManagerStageRenderer::new(mailbox.clone());
        renderer.setup(context()).unwrap();
        let chain = FilterSettings {
            stages: vec![FilterStage::Scale2x, FilterStage::Lanczos3 { scale: 1.25 }],
        };
        renderer.configure_filter(&chain).unwrap();
        let stage_info = info(64, 48, 256, FrameAlpha::Opaque);
        let publish = |epoch, generation| {
            mailbox.publish(lease([19, 47, 83, 255].repeat(64 * 48), stage_info, epoch, generation)).unwrap();
        };

        publish(7, 1);
        renderer.render(context()).unwrap();
        assert!(matches!(renderer.take_filter_event(), Some(FilterEvent::Activated)));
        assert!(renderer.filter_perf_snapshot().is_none(), "a disabled overlay does not sample");

        renderer.set_filter_perf_enabled(true);
        for generation in 2..=3 {
            publish(7, generation);
            renderer.render(context()).unwrap();
        }
        renderer.render(context()).unwrap(); // Repaint is not a new frame.
        let deadline = Instant::now() + Duration::from_secs(2);
        let snapshot = loop {
            let snapshot = renderer.filter_perf_snapshot().unwrap();
            if timestamps.is_empty() || snapshot.gpu_samples == 2 || Instant::now() >= deadline {
                break snapshot;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(snapshot.frame_samples, 2);
        assert!(snapshot.host_frame_ms.unwrap() > 0.0);
        assert!(snapshot.frame_interval_ms.unwrap() > 0.0);
        assert_eq!(
            snapshot.stages.iter().map(|stage| stage.label.as_str()).collect::<Vec<_>>(),
            ["Scale2x", "Lanczos3"],
        );
        for stage in &snapshot.stages {
            assert!(stage.cpu_ms.unwrap() > 0.0);
            eprintln!("Filter perf {} ({:?}) {}: CPU {:?} ms, GPU {:?} ms",
                info_gpu.name, info_gpu.backend, stage.label, stage.cpu_ms, stage.gpu_ms);
        }
        if timestamps.is_empty() {
            assert_eq!(snapshot.gpu_status, GpuTiming::Unsupported);
            assert!(snapshot.stages.iter().all(|stage| stage.gpu_ms.is_none()));
        } else {
            assert_eq!(snapshot.gpu_status, GpuTiming::Ready);
            assert_eq!(snapshot.gpu_samples, 2);
            assert!(snapshot.stages.iter().all(|stage| stage.gpu_ms.is_some_and(|ms| ms > 0.0)));
        }

        renderer.configure_filter(&FilterSettings::default()).unwrap();
        renderer.render(context()).unwrap();
        assert!(renderer.filter_perf_snapshot().is_none(), "bypass clears both histories");
        renderer.configure_filter(&chain).unwrap();
        publish(7, 4);
        renderer.render(context()).unwrap();
        assert_eq!(renderer.filter_perf_snapshot().unwrap().frame_samples, 1);
        mailbox.clear(7).unwrap();
        mailbox.activate(8).unwrap();
        publish(8, 1);
        renderer.render(context()).unwrap();
        let next = renderer.filter_perf_snapshot().unwrap();
        assert_eq!(next.frame_samples, 1, "new session starts a fresh window");
        assert_eq!(next.frame_interval_ms, None);
        renderer.set_filter_perf_enabled(false);
        publish(8, 2);
        renderer.render(context()).unwrap();
        assert!(renderer.filter_perf_snapshot().is_none());
        renderer.teardown().unwrap();
    }
}

fn legacy(preset: &str, scale: f32) -> FilterSettings {
    serde_json::from_value(serde_json::json!({
        "configuration": {"preset": preset, "scale": scale, "strength": 0.35, "parameters": {}},
        "source": null,
    })).unwrap()
}

fn external(source: &str) -> FilterSettings {
    FilterSettings {
        stages: vec![shinki_emu_manager_core::FilterStage::Format4 {
            source: source.into(),
            strength: 0.35,
            parameters: Default::default(),
            disabled: false,
        }],
    }
}

fn effect(expression: &str) -> String {
    format!(r#"//!MAGPIE EFFECT
//!VERSION 4
//!TEXTURE
Texture2D INPUT;
//!TEXTURE
Texture2D OUTPUT;
//!SAMPLER
//!FILTER POINT
SamplerState sam;
//!PASS 1
//!DESC Paint test fixture
//!IN INPUT
//!OUT OUTPUT
//!BLOCK_SIZE 8
//!NUM_THREADS 64
void Pass1(uint2 blockStart, uint3 threadId) {{
    uint2 p = blockStart + Rmp8x8(threadId.x);
    if (any(p >= GetOutputSize())) return;
    float4 pixel = INPUT.Load(int3(p, 0));
    OUTPUT[p] = {expression};
}}
"#)
}

fn read_pixels(context: WgpuFrameContext<'_>, texture: &wgpu::Texture) -> Vec<[u8; 4]> {
    let row_bytes = texture.width() * 4;
    let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let stride = row_bytes.div_ceil(alignment) * alignment;
    let readback = context.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("capture Manager test output only"),
        size: u64::from(stride) * u64::from(texture.height()),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = context.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(stride), rows_per_image: None },
        },
        texture.size(),
    );
    let submission = context.queue.submit([encoder.finish()]);
    let (send, receive) = std::sync::mpsc::channel();
    let slice = readback.slice(..);
    slice.map_async(wgpu::MapMode::Read, move |result| send.send(result).unwrap());
    context.device.poll(wgpu::PollType::Wait {
        submission_index: Some(submission),
        timeout: Some(std::time::Duration::from_secs(30)),
    }).unwrap();
    receive.recv().unwrap().unwrap();
    slice.get_mapped_range().unwrap().chunks_exact(stride as usize)
        .flat_map(|row| row[..row_bytes as usize].chunks_exact(4))
        .map(|pixel| pixel.try_into().unwrap())
        .collect()
}
