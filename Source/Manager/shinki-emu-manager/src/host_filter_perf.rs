use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use shinki_emu_manager_ui_slint::{
    App, FilterGpuTiming, FilterPerfRow, FilterPerfWindow, Filters, ManagerWindow, Session,
    report_error, tr,
};
use slint::{
    ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel,
    winit_030::WinitWindowAccessor,
};

use super::ShinkiUnderlayRenderer;
use crate::filter_perf::{FilterPerfSnapshot, GpuTiming, SAMPLE_LIMIT};

pub(super) fn install<R: ShinkiUnderlayRenderer>(
    manager: &ManagerWindow,
    renderer: &Rc<RefCell<R>>,
) {
    if !renderer.borrow().supports_filter_perf() {
        return;
    }
    let profiler = Rc::new(Profiler {
        manager: manager.as_weak(),
        renderer: renderer.clone(),
        window: RefCell::new(None),
        open: Cell::new(false),
        timer: Timer::default(),
    });
    let filters = manager.global::<Filters>();
    filters.set_profiler_available(true);
    let show = profiler.clone();
    filters.on_open_profiler(move || {
        let Some(manager) = show.manager.upgrade() else {
            return;
        };
        let session = manager.global::<Session>();
        if !session.get_active() || session.get_phase() == "opening" {
            return;
        }
        match show.show(manager.global::<App>().get_dark()) {
            Ok(()) => {
                session.set_menu_open(false);
                session.set_menu_page("main".into());
            }
            Err(error) => {
                tracing::warn!(event = "shinki.emu.filter.profiler_window_failed", %error);
                report_error(&manager, tr!("无法打开滤镜性能窗口。"));
            }
        }
    });
    filters.on_close_profiler(move || profiler.close());
}

struct Profiler<R> {
    manager: slint::Weak<ManagerWindow>,
    renderer: Rc<RefCell<R>>,
    window: RefCell<Option<FilterPerfWindow>>,
    open: Cell<bool>,
    timer: Timer,
}

impl<R: ShinkiUnderlayRenderer> Profiler<R> {
    fn show(self: &Rc<Self>, dark: bool) -> Result<(), slint::PlatformError> {
        let mut window = self.window.borrow_mut();
        if window.is_none() {
            let ui = FilterPerfWindow::new()?;
            ui.set_sample_limit(SAMPLE_LIMIT as i32);
            let state = Rc::downgrade(self);
            ui.on_close_profiler(move || {
                if let Some(state) = state.upgrade() {
                    state.close();
                }
            });
            let state = Rc::downgrade(self);
            ui.window().on_close_requested(move || {
                if let Some(state) = state.upgrade() {
                    state.stop();
                }
                slint::CloseRequestResponse::HideWindow
            });
            *window = Some(ui);
        }
        let ui = window.as_ref().unwrap();
        if self.open.get() {
            ui.window()
                .with_winit_window(|window| window.focus_window());
            return Ok(());
        }
        ui.set_dark(dark);
        ui.show()?;
        self.open.set(true);
        self.renderer.borrow_mut().set_filter_perf_enabled(true);
        let state = Rc::downgrade(self);
        self.timer
            .start(TimerMode::Repeated, Duration::from_millis(250), move || {
                if let Some(state) = state.upgrade() {
                    state.refresh();
                }
            });
        Ok(())
    }

    fn refresh(&self) {
        if !self
            .manager
            .upgrade()
            .is_some_and(|manager| manager.global::<Session>().get_active())
        {
            self.close();
            return;
        }
        let snapshot = self.renderer.borrow_mut().filter_perf_snapshot();
        if let Some(ui) = self.window.borrow().as_ref() {
            apply_snapshot(ui, snapshot);
        }
    }

    fn stop(&self) -> bool {
        if !self.open.replace(false) {
            return false;
        }
        self.timer.stop();
        self.renderer.borrow_mut().set_filter_perf_enabled(false);
        if let Some(ui) = self.window.borrow().as_ref() {
            apply_snapshot(ui, None);
        }
        true
    }

    fn close(&self) {
        if self.stop()
            && let Some(ui) = self.window.borrow().as_ref()
            && let Err(error) = ui.hide()
        {
            tracing::warn!(event = "shinki.emu.filter.profiler_hide_failed", %error);
        }
    }
}

fn apply_snapshot(ui: &FilterPerfWindow, snapshot: Option<FilterPerfSnapshot>) {
    let mut frame_samples = 0;
    let mut gpu_samples = 0;
    let mut gpu_status = FilterGpuTiming::Waiting;
    let mut rate = None;
    let mut interval = None;
    let mut host = None;
    let mut rows = Vec::new();
    if let Some(snapshot) = snapshot {
        frame_samples = snapshot.frame_samples as i32;
        gpu_samples = snapshot.gpu_samples as i32;
        gpu_status = match snapshot.gpu_status {
            GpuTiming::Unsupported => FilterGpuTiming::Unsupported,
            GpuTiming::Waiting => FilterGpuTiming::Waiting,
            GpuTiming::Ready => FilterGpuTiming::Ready,
            GpuTiming::Failed => FilterGpuTiming::Failed,
        };
        interval = snapshot.frame_interval_ms;
        rate = interval.filter(|ms| *ms > 0.0).map(|ms| 1000.0 / ms);
        host = snapshot.host_frame_ms;
        rows = snapshot
            .stages
            .into_iter()
            .map(|stage| FilterPerfRow {
                label: stage.label,
                cpu: metric(stage.cpu_ms, 3, ""),
                gpu: metric(stage.gpu_ms, 3, ""),
            })
            .collect();
    }
    ui.set_frame_samples(frame_samples);
    ui.set_gpu_samples(gpu_samples);
    ui.set_gpu_status(gpu_status);
    ui.set_frame_rate(metric(rate, 1, " fps"));
    ui.set_frame_interval(metric(interval, 2, " ms"));
    ui.set_host_frame(metric(host, 2, " ms"));
    ui.set_stages(ModelRc::new(VecModel::from(rows)));
}

fn metric(value: Option<f64>, decimals: usize, unit: &str) -> SharedString {
    value.map_or_else(
        || "—".into(),
        |value| format!("{value:.decimals$}{unit}").into(),
    )
}

/// Slint 1.18's automatic setup accepts required features only. Supply a
/// device with timestamps when available; leave unsupported adapters on the
/// original surface-aware device selection path.
pub(super) fn timestamp_device(
    settings: &slint::wgpu_30::WGPUSettings,
) -> Option<slint::wgpu_30::WGPUConfiguration> {
    let mut avoid = wgpu::Backends::GL;
    #[cfg(not(target_vendor = "apple"))]
    avoid.insert(wgpu::Backends::METAL);
    #[cfg(not(target_os = "windows"))]
    avoid.insert(wgpu::Backends::DX12);
    let mut backends = settings.backends - avoid;
    if backends.is_empty() {
        backends = settings.backends;
    }
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        flags: settings.instance_flags,
        backend_options: settings.backend_options.clone(),
        memory_budget_thresholds: settings.instance_memory_budget_thresholds,
        display: None,
    });
    let adapter = pollster::block_on(async {
        if let Ok(adapter) = wgpu::util::initialize_adapter_from_env(&instance, None).await {
            return Some(adapter);
        }
        instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: settings.power_preference,
                ..Default::default()
            })
            .await
            .ok()
    })?;
    let required_features = settings.device_required_features | wgpu::Features::TIMESTAMP_QUERY;
    if adapter.get_info().device_type == wgpu::DeviceType::Cpu
        || !adapter.features().contains(required_features)
    {
        return None;
    }
    let (device, queue) = match pollster::block_on(
        adapter.request_device(&wgpu::DeviceDescriptor {
            label: settings.device_label.as_deref(),
            required_features,
            required_limits: settings
                .device_required_limits
                .clone()
                .using_resolution(adapter.limits()),
            experimental_features: settings.device_experimental_features,
            memory_hints: settings.device_memory_hints.clone(),
            trace: wgpu::Trace::default(),
        }),
    ) {
        Ok(pair) => pair,
        Err(error) => {
            tracing::warn!(event = "shinki.emu.filter.timestamp_device_failed", %error);
            return None;
        }
    };
    Some(slint::wgpu_30::WGPUConfiguration::Manual {
        instance,
        adapter,
        device,
        queue,
    })
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "opens native Windows windows on a timestamp-capable GPU"]
    fn filter_perf_native_window_smoke() {
        super::super::select_wgpu_backend().unwrap();
        let manager = ManagerWindow::new().unwrap();
        shinki_emu_manager_ui_slint::i18n::apply("en");
        let ui = FilterPerfWindow::new().unwrap();
        ui.set_sample_limit(SAMPLE_LIMIT as i32);
        let timestamps = Rc::new(Cell::new(false));
        let observed = timestamps.clone();
        ui.window()
            .set_rendering_notifier(move |state, graphics| {
                if matches!(state, slint::RenderingState::RenderingSetup)
                    && let slint::GraphicsAPI::WGPU30 { device, .. } = graphics
                {
                    observed.set(device.features().contains(wgpu::Features::TIMESTAMP_QUERY));
                }
            })
            .unwrap();
        manager.show().unwrap();
        ui.show().unwrap();

        let shot = Rc::new(RefCell::new(None));
        let output = shot.clone();
        let manager_weak = manager.as_weak();
        let ui_weak = ui.as_weak();
        Timer::single_shot(Duration::from_millis(400), move || {
            if let (Some(manager), Some(ui)) = (manager_weak.upgrade(), ui_weak.upgrade()) {
                let id = |window: &slint::Window| window.with_winit_window(|native| native.id());
                let manager_id = id(manager.window());
                let separate = manager_id.is_some() && manager_id != id(ui.window());
                *output.borrow_mut() = Some((separate, ui.window().take_snapshot()));
            }
            let _ = slint::quit_event_loop();
        });
        slint::run_event_loop().unwrap();
        let (separate, pixels) = shot.take().expect("native screenshot callback");
        let pixels = pixels.unwrap();
        assert!(separate, "profiler has its own Winit window");
        assert!(timestamps.get(), "Slint's device enabled timestamp queries");
        assert!(pixels.width() >= 540 && pixels.height() >= 390);
        if let Some(dir) = std::env::var_os("SHINKI_UI_SCREENSHOT_DIR") {
            let dir = std::path::PathBuf::from(dir);
            std::fs::create_dir_all(&dir).unwrap();
            let mut ppm = format!("P6\n{} {}\n255\n", pixels.width(), pixels.height()).into_bytes();
            ppm.extend(
                pixels
                    .as_bytes()
                    .chunks_exact(4)
                    .flat_map(|pixel| pixel[..3].iter().copied()),
            );
            std::fs::write(dir.join("filter-perf-native-windows.ppm"), ppm).unwrap();
        }
    }
}
