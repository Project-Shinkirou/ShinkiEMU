//! Samples successful stage draws while the performance overlay is enabled.
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

use shinki_emu_manager_core::model::FrameIdentity;

use crate::{
    WgpuFrameContext,
    effects::{FilterEngine, FilterError, FilterTargets, gpu_checked},
};

pub const SAMPLE_LIMIT: usize = 120;
const READBACK_SLOTS: usize = 4;
const PENDING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuTiming {
    Unsupported,
    Waiting,
    Ready,
    Failed,
}

pub struct FilterPerfSnapshot {
    pub frame_samples: usize,
    pub gpu_samples: usize,
    pub host_frame_ms: Option<f64>,
    pub frame_interval_ms: Option<f64>,
    pub gpu_status: GpuTiming,
    pub stages: Vec<FilterStageSample>,
}

pub struct FilterStageSample {
    pub label: slint::SharedString,
    pub cpu_ms: Option<f64>,
    pub gpu_ms: Option<f64>,
}

pub struct FilterPerfCapture {
    scope: (u64, u64, u32, u32),
    stages: Vec<StageSamples>,
    cpu: Vec<Duration>,
    gpu: Option<GpuReadback>,
    gpu_status: GpuTiming,
    previous_frame: Option<Instant>,
    host_frame: Samples,
    frame_interval: Samples,
}

impl FilterPerfCapture {
    pub fn new(
        context: &WgpuFrameContext<'_>,
        engine: &FilterEngine,
        identity: FrameIdentity,
        width: u32,
        height: u32,
    ) -> Self {
        let stages: Vec<_> = engine
            .stage_labels()
            .map(|label| StageSamples {
                label: label.into(),
                cpu: Samples::default(),
                gpu: Samples::default(),
            })
            .collect();
        let period = context.queue.get_timestamp_period();
        let (gpu, gpu_status) = if period.is_finite()
            && period > 0.0
            && context
                .device
                .features()
                .contains(wgpu::Features::TIMESTAMP_QUERY)
        {
            match gpu_checked(context.device, || {
                Ok(GpuReadback::new(context.device, stages.len(), period))
            }) {
                Ok(readback) => (Some(readback), GpuTiming::Waiting),
                Err(error) => {
                    tracing::warn!(event = "shinki.emu.filter.timestamp_setup_failed", %error);
                    (None, GpuTiming::Failed)
                }
            }
        } else {
            (None, GpuTiming::Unsupported)
        };
        Self {
            scope: (identity.session_epoch, identity.output_epoch, width, height),
            cpu: vec![Duration::ZERO; stages.len()],
            stages,
            gpu,
            gpu_status,
            previous_frame: None,
            host_frame: Samples::default(),
            frame_interval: Samples::default(),
        }
    }

    pub fn matches(&self, identity: FrameIdentity, width: u32, height: u32) -> bool {
        self.scope == (identity.session_epoch, identity.output_epoch, width, height)
    }

    pub fn encode<'a>(
        &mut self,
        engine: &mut FilterEngine,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &'a wgpu::Texture,
        targets: &'a FilterTargets,
    ) -> Result<&'a wgpu::Texture, FilterError> {
        self.collect_gpu();
        let gpu = self.gpu.as_ref().filter(|pool| pool.has_slot());
        let output = engine.encode_profiled(
            device,
            encoder,
            input,
            targets,
            gpu.map(|pool| &pool.queries),
            &mut self.cpu,
        )?;
        if let Some(pool) = gpu {
            pool.encode_resolve(encoder);
        }
        Ok(output)
    }

    /// Schedule readback after submission. Failed draws never enter the sample window.
    pub fn presented(&mut self, host_start: Instant, new_frame: bool) {
        let now = Instant::now();
        self.host_frame.push(millis(now.duration_since(host_start)));
        for (stage, cpu) in self.stages.iter_mut().zip(&self.cpu) {
            stage.cpu.push(millis(*cpu));
        }
        if new_frame && let Some(previous) = self.previous_frame.replace(now) {
            self.frame_interval
                .push(millis(now.duration_since(previous)));
        }
        if let Some(pool) = self.gpu.as_mut().filter(|pool| pool.has_slot()) {
            pool.map_submitted();
        }
    }

    pub fn snapshot(&mut self, device: &wgpu::Device) -> FilterPerfSnapshot {
        if self.gpu.as_ref().is_some_and(|pool| pool.in_flight != 0) {
            // Also drive the final readback when the game stops producing frames.
            if device.poll(wgpu::PollType::Poll).is_err() {
                self.gpu = None;
                self.gpu_status = GpuTiming::Failed;
            }
            self.collect_gpu();
        }
        let gpu_ready = self.gpu_status == GpuTiming::Ready;
        FilterPerfSnapshot {
            frame_samples: self.host_frame.values.len(),
            gpu_samples: if gpu_ready {
                self.stages[0].gpu.values.len()
            } else {
                0
            },
            host_frame_ms: self.host_frame.mean(),
            frame_interval_ms: self.frame_interval.mean(),
            gpu_status: self.gpu_status,
            stages: self
                .stages
                .iter()
                .map(|stage| FilterStageSample {
                    label: stage.label.clone(),
                    cpu_ms: stage.cpu.mean(),
                    gpu_ms: if gpu_ready { stage.gpu.mean() } else { None },
                })
                .collect(),
        }
    }

    fn collect_gpu(&mut self) {
        let Some(pool) = &mut self.gpu else { return };
        match pool.collect(&mut self.stages) {
            Ok(true) => self.gpu_status = GpuTiming::Ready,
            Ok(false) => {}
            Err(()) => {
                self.gpu = None;
                self.gpu_status = GpuTiming::Failed;
            }
        }
    }
}

fn millis(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

struct StageSamples {
    label: slint::SharedString,
    cpu: Samples,
    gpu: Samples,
}

struct Samples {
    values: VecDeque<f64>,
    sum: f64,
}

impl Default for Samples {
    fn default() -> Self {
        Self {
            values: VecDeque::with_capacity(SAMPLE_LIMIT),
            sum: 0.0,
        }
    }
}

impl Samples {
    fn push(&mut self, value: f64) {
        if self.values.len() == SAMPLE_LIMIT {
            self.sum -= self.values.pop_front().unwrap();
        }
        self.values.push_back(value);
        self.sum += value;
    }

    fn mean(&self) -> Option<f64> {
        (!self.values.is_empty()).then(|| (self.sum / self.values.len() as f64).max(0.0))
    }
}

struct ReadbackSlot {
    buffer: wgpu::Buffer,
    status: Arc<AtomicU8>,
}

struct GpuReadback {
    queries: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    slots: [ReadbackSlot; READBACK_SLOTS],
    oldest: usize,
    in_flight: usize,
    tick_ms: f64,
}

impl GpuReadback {
    fn new(device: &wgpu::Device, stages: usize, period: f32) -> Self {
        let count = stages as u32 * 2;
        let size = u64::from(count) * wgpu::QUERY_SIZE as u64;
        let buffer = |usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shinki.emu.filter.timing"),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        Self {
            queries: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("shinki.emu.filter.timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count,
            }),
            resolved: buffer(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC),
            slots: std::array::from_fn(|_| ReadbackSlot {
                buffer: buffer(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ),
                status: Arc::new(AtomicU8::new(PENDING)),
            }),
            oldest: 0,
            in_flight: 0,
            tick_ms: f64::from(period) / 1_000_000.0,
        }
    }

    fn has_slot(&self) -> bool {
        self.in_flight < self.slots.len()
    }

    fn next_slot(&self) -> &ReadbackSlot {
        &self.slots[(self.oldest + self.in_flight) % self.slots.len()]
    }

    fn encode_resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.resolve_query_set(&self.queries, 0..self.queries.count(), &self.resolved, 0);
        encoder.copy_buffer_to_buffer(
            &self.resolved,
            0,
            &self.next_slot().buffer,
            0,
            self.resolved.size(),
        );
    }

    fn map_submitted(&mut self) {
        let slot = self.next_slot();
        slot.status.store(PENDING, Ordering::Relaxed);
        let status = slot.status.clone();
        slot.buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                status.store(
                    if result.is_ok() { READY } else { FAILED },
                    Ordering::Release,
                );
            });
        self.in_flight += 1;
    }

    fn collect(&mut self, stages: &mut [StageSamples]) -> Result<bool, ()> {
        let mut collected = false;
        while self.in_flight != 0 {
            let slot = &self.slots[self.oldest];
            match slot.status.load(Ordering::Acquire) {
                READY => {
                    {
                        let bytes = slot.buffer.slice(..).get_mapped_range().map_err(|_| ())?;
                        let elapsed = bytes.chunks_exact(2 * wgpu::QUERY_SIZE as usize).map(ticks);
                        // A timestamp counter may wrap during a frame. Drop the entire
                        // sample so all stages still describe the same set of frames.
                        if elapsed.clone().all(|span| span.is_some()) {
                            for (stage, duration) in stages.iter_mut().zip(elapsed.flatten()) {
                                stage.gpu.push(duration as f64 * self.tick_ms);
                            }
                            collected = true;
                        }
                    }
                    slot.buffer.unmap();
                    self.oldest = (self.oldest + 1) % self.slots.len();
                    self.in_flight -= 1;
                }
                FAILED => return Err(()),
                _ => break,
            }
        }
        Ok(collected)
    }
}

fn ticks(pair: &[u8]) -> Option<u64> {
    let start = u64::from_ne_bytes(pair[..8].try_into().unwrap());
    let end = u64::from_ne_bytes(pair[8..].try_into().unwrap());
    end.checked_sub(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_perf_averages_only_the_last_120_samples() {
        let mut samples = Samples::default();
        assert_eq!(samples.mean(), None);
        for value in 0..(SAMPLE_LIMIT + 3) {
            samples.push(value as f64);
        }
        assert_eq!(samples.values.len(), SAMPLE_LIMIT);
        assert_eq!(
            samples.mean(),
            Some((3.0 + (SAMPLE_LIMIT + 2) as f64) / 2.0)
        );
    }

    #[test]
    fn filter_perf_rejects_reversed_timestamps_and_accepts_zero_duration() {
        let pair = |start: u64, end: u64| [start.to_ne_bytes(), end.to_ne_bytes()].concat();
        assert_eq!(ticks(&pair(10, 50)), Some(40));
        assert_eq!(ticks(&pair(10, 10)), Some(0));
        assert_eq!(ticks(&pair(10, 9)), None);
    }
}
