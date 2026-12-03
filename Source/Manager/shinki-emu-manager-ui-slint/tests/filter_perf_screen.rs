use std::{cell::Cell, path::PathBuf, rc::Rc, time::Instant};

use shinki_emu_manager_ui_slint::{FilterGpuTiming, FilterPerfRow, FilterPerfWindow, i18n};
use slint::{
    ComponentHandle, LogicalSize, ModelRc, PhysicalSize, Rgb8Pixel, VecModel,
    platform::{
        Key, Platform, WindowAdapter, WindowEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};

struct SoftwarePlatform(Rc<MinimalSoftwareWindow>, Instant);

impl Platform for SoftwarePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }

    fn duration_since_start(&self) -> std::time::Duration {
        self.1.elapsed()
    }
}

#[test]
fn filter_perf_renders_waiting_and_gpu_availability_and_handles_escape() {
    let surface = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(SoftwarePlatform(surface.clone(), Instant::now())))
        .unwrap();
    let ui = FilterPerfWindow::new().unwrap();
    ui.set_sample_limit(120);
    ui.show().unwrap();
    let (width, height) = (660, 480);
    surface.set_size(PhysicalSize::new(width, height));
    surface.dispatch_event(WindowEvent::Resized {
        size: LogicalSize::new(width as f32, height as f32),
    });
    let dir = std::env::var_os("SHINKI_UI_SCREENSHOT_DIR").map(PathBuf::from);
    if let Some(dir) = &dir {
        std::fs::create_dir_all(dir).unwrap();
    }
    let render = |name: &str| {
        let mut pixels = vec![Rgb8Pixel::default(); (width * height) as usize];
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            surface.request_redraw();
            surface.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, width as usize);
            });
        }
        let rgb: Vec<_> = pixels
            .iter()
            .flat_map(|pixel| [pixel.r, pixel.g, pixel.b])
            .collect();
        if let Some(dir) = &dir {
            image::RgbImage::from_raw(width, height, rgb.clone())
                .unwrap()
                .save(dir.join(format!("filter-perf-{name}.png")))
                .unwrap();
        }
        rgb
    };
    i18n::apply("en");
    let waiting = render("waiting-en");
    ui.set_frame_rate("60.0 fps".into());
    ui.set_frame_interval("16.67 ms".into());
    ui.set_host_frame("0.25 ms".into());
    ui.set_frame_samples(120);
    let stages = |gpu: [&str; 2]| {
        ModelRc::new(VecModel::from(vec![
            FilterPerfRow {
                label: "Scale2x".into(),
                cpu: "0.031".into(),
                gpu: gpu[0].into(),
            },
            FilterPerfRow {
                label: "Lanczos3".into(),
                cpu: "0.054".into(),
                gpu: gpu[1].into(),
            },
        ]))
    };
    ui.set_gpu_status(FilterGpuTiming::Unsupported);
    ui.set_stages(stages(["—", "—"]));
    let unsupported = render("unsupported-en");
    assert_ne!(waiting, unsupported);
    ui.set_gpu_status(FilterGpuTiming::Ready);
    ui.set_gpu_samples(118);
    ui.set_stages(stages(["0.113", "0.201"]));
    assert_ne!(unsupported, render("samples-en"));
    if dir.is_some() {
        ui.set_dark(true);
        i18n::apply("ja");
        render("samples-ja-dark");
        i18n::apply("zh-CN");
        render("samples-zh-dark");
    }
    let closed = Rc::new(Cell::new(false));
    let close_action = closed.clone();
    ui.on_close_profiler(move || close_action.set(true));
    surface.dispatch_event(WindowEvent::KeyPressed {
        text: Key::Escape.into(),
    });
    assert!(closed.get());
}
