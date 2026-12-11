use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

use shinki_emu_manager_ui_slint::{
    FilterPerfRow, ManagerWindow, Performance, PerformanceStats, Session,
};
use slint::{ComponentHandle, ModelRc, SharedString, Timer, TimerMode, VecModel};

use super::ShinkiUnderlayRenderer;
use shinki_emu_filter::filter_perf::FilterPerfSnapshot;

pub(super) fn install<R: ShinkiUnderlayRenderer>(
    manager: &ManagerWindow,
    renderer: &Rc<RefCell<R>>,
) {
    let overlay = Rc::new(Overlay {
        manager: manager.as_weak(),
        renderer: renderer.clone(),
        cadence: FrameCadence::default(),
        timer: Timer::default(),
    });
    manager
        .global::<Performance>()
        .on_set_visible(move |visible| {
            if visible {
                overlay.show();
            } else {
                overlay.close();
            }
        });
}

struct Overlay<R> {
    manager: slint::Weak<ManagerWindow>,
    renderer: Rc<RefCell<R>>,
    cadence: FrameCadence,
    timer: Timer,
}

impl<R: ShinkiUnderlayRenderer> Overlay<R> {
    fn show(self: &Rc<Self>) {
        let Some(manager) = self.manager.upgrade() else {
            return;
        };
        let session = manager.global::<Session>();
        let performance = manager.global::<Performance>();
        if !session.get_active() || session.get_phase() == "opening" || performance.get_visible() {
            return;
        }

        let mut renderer = self.renderer.borrow_mut();
        renderer.set_filter_perf_enabled(true);
        self.cadence
            .sample(renderer.displayed_frame_count(), Instant::now());
        drop(renderer);
        performance.set_visible(true);

        let state = Rc::downgrade(self);
        self.timer
            .start(TimerMode::Repeated, Duration::from_millis(500), move || {
                if let Some(state) = state.upgrade() {
                    state.refresh();
                }
            });
    }

    fn refresh(&self) {
        let Some(manager) = self.manager.upgrade() else {
            self.close();
            return;
        };
        if !manager.global::<Session>().get_active() {
            self.close();
            return;
        }
        let mut renderer = self.renderer.borrow_mut();
        let game_fps = self
            .cadence
            .sample(renderer.displayed_frame_count(), Instant::now());
        let snapshot = renderer.filter_perf_snapshot();
        let input = renderer.displayed_frame_size();
        drop(renderer);
        let mut stats = stats(game_fps, snapshot);
        if let Some((width, height)) = input {
            stats.core_resolution = format!("{width} × {height}").into();
            let aspect = manager.global::<Session>().get_output_aspect();
            let viewport = (
                manager.get_game_viewport_width(),
                manager.get_game_viewport_height(),
            );
            if aspect > 0.0 && viewport.0 > 0.0 && viewport.1 > 0.0 {
                let scale = manager.window().scale_factor();
                let width = (viewport.0.min(viewport.1 * aspect) * scale).round() as u32;
                let height = (viewport.1.min(viewport.0 / aspect) * scale).round() as u32;
                stats.display_resolution = format!("{width} × {height}").into();
            }
        }
        manager.global::<Performance>().set_stats(stats);
    }

    fn close(&self) {
        if self.timer.running() {
            self.timer.stop();
            self.renderer.borrow_mut().set_filter_perf_enabled(false);
            self.cadence.0.set(None);
        }
        if let Some(manager) = self.manager.upgrade() {
            let performance = manager.global::<Performance>();
            performance.set_visible(false);
            performance.set_stats(PerformanceStats::default());
        }
    }
}

/// Counts distinct game frames accepted by the stage renderer over real time.
#[derive(Default)]
struct FrameCadence(Cell<Option<(Instant, u64)>>);

impl FrameCadence {
    fn sample(&self, count: Option<u64>, now: Instant) -> Option<f64> {
        let previous = self.0.replace(count.map(|count| (now, count)));
        let count = count?;
        let (time, previous) = previous?;
        let elapsed = now.duration_since(time).as_secs_f64();
        (elapsed > 0.0).then(|| count.wrapping_sub(previous) as f64 / elapsed)
    }
}

fn stats(game_fps: Option<f64>, snapshot: Option<FilterPerfSnapshot>) -> PerformanceStats {
    let mut stats = PerformanceStats {
        game_fps: game_fps.map_or_else(|| "— FPS".into(), |fps| metric(Some(fps), 1, " FPS")),
        ..PerformanceStats::default()
    };
    if let Some(snapshot) = snapshot {
        let filter_fps = snapshot.frame_interval_ms.filter(|ms| *ms > 0.0).map(|ms| {
            if game_fps == Some(0.0) {
                0.0
            } else {
                1000.0 / ms
            }
        });
        stats.filter_fps = metric(filter_fps, 1, " FPS");
        stats.host_time = metric(snapshot.host_frame_ms, 2, " ms");
        stats.stages = ModelRc::new(VecModel::from(
            snapshot
                .stages
                .into_iter()
                .map(|stage| FilterPerfRow {
                    label: stage.label.into(),
                    cpu: metric(stage.cpu_ms, 3, ""),
                    gpu: metric(stage.gpu_ms, 3, ""),
                })
                .collect::<Vec<_>>(),
        ));
    }
    stats
}

fn metric(value: Option<f64>, decimals: usize, unit: &str) -> SharedString {
    value.map_or_else(
        || "—".into(),
        |value| format!("{value:.decimals$}{unit}").into(),
    )
}

/// Slint 1.18's automatic setup accepts required features only. Probe whether
/// the selected GPU adapter supports timestamp queries and enable them in
/// `settings` while staying on `WGPUConfiguration::Automatic`.
///
/// Passing `WGPUConfiguration::Manual` pins the live `Instance`, `Adapter`,
/// `Device`, and `Queue` inside Slint's thread-local `GLOBAL_CONTEXT`,
/// deferring Vulkan destruction into Windows `ExitProcess` TLS teardown where
/// `nvoglv64.dll` faults with `STATUS_ACCESS_VIOLATION` (`0xc0000005`).
#[cfg(not(target_env = "ohos"))]
pub(super) fn probe_adapter(settings: &mut slint::wgpu_30::WGPUSettings, fallback: bool) {
    let timestamps = cfg!(any(target_os = "windows", target_os = "macos", target_os = "linux"));
    if !timestamps && !fallback {
        return;
    }
    // Match Slint's primary adapter probe when the requested mask has alternatives.
    let mut avoid = wgpu::Backends::GL;
    #[cfg(not(target_vendor = "apple"))]
    avoid.insert(wgpu::Backends::METAL);
    #[cfg(not(target_os = "windows"))]
    avoid.insert(wgpu::Backends::DX12);
    let preferred = settings.backends - avoid;
    let backends = if preferred.is_empty() { settings.backends } else { preferred };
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
    });
    let required_features = settings.device_required_features | wgpu::Features::TIMESTAMP_QUERY;
    if let Some(adapter) = adapter {
        if timestamps
            && adapter.get_info().device_type != wgpu::DeviceType::Cpu
            && adapter.features().contains(required_features)
        {
            settings.device_required_features = required_features;
        }
    } else if fallback {
        settings.backends = wgpu::Backends::PRIMARY;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn performance_overlay_counts_frames_over_elapsed_time_even_without_filter_samples() {
        let clock = Instant::now();
        let cadence = FrameCadence::default();
        assert_eq!(cadence.sample(Some(24), clock), None);
        let half_second = Duration::from_millis(500);
        let fps = cadence.sample(Some(54), clock + half_second);
        assert_eq!(fps, Some(60.0));
        let display = stats(fps, None);
        assert_eq!(display.game_fps.as_str(), "60.0 FPS");
        assert!(display.filter_fps.is_empty());
        assert_eq!(cadence.sample(Some(54), clock + half_second * 2), Some(0.0));
        assert_eq!(cadence.sample(None, clock + half_second * 3), None);
        assert_eq!(cadence.sample(Some(120), clock + half_second * 4), None);
    }
}
