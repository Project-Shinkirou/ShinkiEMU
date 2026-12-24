//! One host output per negotiated session. The ABI borrows only the input slice.
use crate::model::{FamilyError, FamilyResult};
use parking_lot::Mutex;
use shinki_emu_abi as abi;
#[cfg(target_env = "ohos")]
use shinki_emu_sdk::runtime::{AudioSink, OhosAudioOutput, PcmFormat, PcmFormatSpec};
#[cfg(not(target_env = "ohos"))]
use shinki_emu_sdk::{NativeAudioOutput, NativeAudioProgressReader};
use std::{
    ffi::c_void,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

struct Timeline {
    base: abi::AudioProgressV2,
    #[cfg(not(target_env = "ohos"))]
    reader: NativeAudioProgressReader,
}

pub(crate) struct Output {
    timeline: Mutex<Timeline>,
    reset: Mutex<()>,
    terminal: AtomicBool,
    #[cfg(target_env = "ohos")]
    writer: Mutex<()>,
    stop: Arc<AtomicBool>,
    #[cfg(not(target_env = "ohos"))]
    writer: Mutex<(NativeAudioOutput, Vec<f32>)>,
    #[cfg(target_env = "ohos")]
    reader: OhosAudioOutput,
}
impl Output {
    #[cfg(target_env = "ohos")]
    pub fn open(null: bool) -> FamilyResult<Box<Self>> {
        if null {
            return Err(FamilyError::invalid(
                "SHINKI_EMU_HOST_AUDIO",
                "null device unsupported on OpenHarmony",
            ));
        }
        let reader = OhosAudioOutput::tracked(std::time::Duration::from_secs(3));
        reader
            .configure(PcmFormatSpec {
                sample_rate: 48000,
                channels: 2,
                format: PcmFormat::F32,
            })
            .map_err(|e| FamilyError::invalid("SHINKI_EMU_HOST_AUDIO", e.to_string()))?;
        Ok(Box::new(Self {
            reader,
            timeline: Mutex::new(Timeline {
                base: Default::default(),
            }),
            writer: Mutex::new(()),
            reset: Mutex::new(()),
            terminal: AtomicBool::new(false),
            stop: Arc::new(AtomicBool::new(false)),
        }))
    }
    #[cfg(not(target_env = "ohos"))]
    pub fn open(null: bool) -> FamilyResult<Box<Self>> {
        let stop = Arc::new(AtomicBool::new(false));
        let device = if null {
            NativeAudioOutput::open_null()
        } else {
            NativeAudioOutput::open(stop.clone())
        }
        .map_err(|e| FamilyError::invalid("SHINKI_EMU_HOST_AUDIO", e.to_string()))?;
        Ok(Box::new(Self {
            stop,
            timeline: Mutex::new(Timeline {
                reader: device.progress_reader(),
                base: Default::default(),
            }),
            reset: Mutex::new(()),
            terminal: AtomicBool::new(false),
            writer: Mutex::new((device, vec![])),
        }))
    }
    pub fn service(&self) -> abi::AudioOutputV1 {
        abi::AudioOutputV1 {
            header: abi::AudioOutputV1::HEADER,
            context: std::ptr::from_ref(self).cast_mut().cast(),
            write: Some(write),
            flush: Some(flush),
            progress: Some(progress),
            cancel: Some(cancel),
        }
    }
    pub fn control(&self) -> abi::AudioOutputV2 {
        abi::AudioOutputV2 {
            header: abi::AudioOutputV2::HEADER,
            context: std::ptr::from_ref(self).cast_mut().cast(),
            discard_pending: Some(discard_pending),
            progress: Some(progress_v2),
        }
    }

    fn snapshot(&self, timeline: &Timeline) -> abi::AudioProgressV2 {
        #[cfg(not(target_env = "ohos"))]
        let current = timeline.reader.progress();
        #[cfg(target_env = "ohos")]
        let current = self.reader.progress();
        let mut p = timeline.base;
        p.accepted_frames += current.accepted_frames;
        p.played_frames += current.played_frames;
        p
    }

    fn discard(&self) -> abi::Status {
        let _reset = self.reset.lock();
        if self.terminal.load(Ordering::Acquire) {
            return abi::CANCELLED;
        }
        // Signal before acquiring the producer lock: write/flush can be
        // sleeping on queue capacity while holding it.
        self.stop.store(true, Ordering::Release);
        #[cfg(target_env = "ohos")]
        if self.reader.begin_discard().is_err() {
            return abi::CORE_ERROR;
        }
        #[cfg(target_env = "ohos")]
        let _writer = self.writer.lock();
        #[cfg(not(target_env = "ohos"))]
        let mut writer = self.writer.lock();
        if self.terminal.load(Ordering::Acquire) {
            return abi::CANCELLED;
        }
        let mut timeline = self.timeline.lock();
        let mut base = self.snapshot(&timeline);
        #[cfg(not(target_env = "ohos"))]
        {
            if writer.0.discard_pending().is_err() {
                return abi::CORE_ERROR;
            }
            timeline.reader = writer.0.progress_reader();
        }
        #[cfg(target_env = "ohos")]
        match self.reader.finish_discard() {
            Ok(Some(())) => (),
            Ok(None) => return abi::CANCELLED,
            Err(_) => return abi::CORE_ERROR,
        }
        base.discarded_frames = base.accepted_frames - base.played_frames;
        base.generation += 1;
        timeline.base = base;
        self.stop.store(false, Ordering::Release);
        if self.terminal.load(Ordering::Acquire) {
            self.stop.store(true, Ordering::Release);
            return abi::CANCELLED;
        }
        abi::OK
    }

    pub fn stop(&self) {
        self.terminal.store(true, Ordering::Release);
        self.stop.store(true, Ordering::Release);
        #[cfg(target_env = "ohos")]
        let _ = self.reader.cancel();
    }
}
fn guarded(p: *mut c_void, f: impl FnOnce(&Output) -> abi::Status) -> abi::Status {
    if p.is_null() || !p.cast::<Output>().is_aligned() {
        return abi::INVALID_ARGUMENT;
    }
    // The session holds the boxed output through the core's final close.
    catch_unwind(AssertUnwindSafe(|| f(unsafe { &*p.cast::<Output>() }))).unwrap_or(abi::PANICKED)
}
unsafe extern "C" fn write(p: *mut c_void, data: *const f32, frames: usize) -> abi::Status {
    if data.is_null() || !data.is_aligned() || frames > 48000 * 10 {
        return abi::INVALID_ARGUMENT;
    }
    guarded(p, |out| {
        // One producer by contract. Never queue an old write behind a reset.
        let Some(writer) = out.writer.try_lock() else {
            return abi::CANCELLED;
        };
        if out.stop.load(Ordering::Acquire) {
            return abi::CANCELLED;
        }
        #[cfg(target_env = "ohos")]
        let _guard = writer;
        #[cfg(target_env = "ohos")]
        return match out
            .reader
            .write(unsafe { std::slice::from_raw_parts(data, frames * 2) }.to_vec())
        {
            Ok(Some(_)) => abi::OK,
            Ok(None) => abi::CANCELLED,
            Err(_) => abi::CORE_ERROR,
        };
        #[cfg(not(target_env = "ohos"))]
        {
            let mut writer = writer;
            let (device, tmp) = &mut *writer;
            if device.check().is_err() {
                return abi::CORE_ERROR;
            }
            tmp.clear();
            tmp.extend_from_slice(unsafe { std::slice::from_raw_parts(data, frames * 2) });
            match device.write(std::mem::take(tmp), &out.stop) {
                Ok(Some(reuse)) => {
                    *tmp = reuse;
                    abi::OK
                }
                Ok(None) => abi::CANCELLED,
                Err(_) => abi::CORE_ERROR,
            }
        }
    })
}
unsafe extern "C" fn flush(p: *mut c_void) -> abi::Status {
    guarded(p, |out| {
        let Some(writer) = out.writer.try_lock() else {
            return abi::CANCELLED;
        };
        if out.stop.load(Ordering::Acquire) {
            return abi::CANCELLED;
        }
        #[cfg(target_env = "ohos")]
        let result = {
            let _guard = writer;
            out.reader.drain()
        };
        #[cfg(not(target_env = "ohos"))]
        let result = {
            let mut writer = writer;
            writer.0.flush(&out.stop)
        };
        match result {
            Ok(Some(())) => abi::OK,
            Ok(None) => abi::CANCELLED,
            Err(_) => abi::CORE_ERROR,
        }
    })
}
unsafe extern "C" fn progress(p: *mut c_void, to: *mut abi::AudioProgressV1) -> abi::Status {
    if to.is_null() || !to.is_aligned() {
        return abi::INVALID_ARGUMENT;
    }
    guarded(p, |out| {
        let value = out.snapshot(&out.timeline.lock());
        unsafe {
            to.write(abi::AudioProgressV1 {
                accepted_frames: value.accepted_frames,
                played_frames: value.played_frames,
            })
        }
        abi::OK
    })
}
unsafe extern "C" fn discard_pending(p: *mut c_void) -> abi::Status {
    guarded(p, Output::discard)
}
unsafe extern "C" fn progress_v2(p: *mut c_void, to: *mut abi::AudioProgressV2) -> abi::Status {
    if to.is_null() || !to.is_aligned() {
        return abi::INVALID_ARGUMENT;
    }
    guarded(p, |out| {
        unsafe { to.write(out.snapshot(&out.timeline.lock())) };
        abi::OK
    })
}
unsafe extern "C" fn cancel(p: *mut c_void) {
    guarded(p, |o| {
        o.stop();
        abi::OK
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn v1_only_sink_does_not_cancel_or_flush_on_unsupported_discard() {
        use shinki_emu_sdk::{host_audio::HostAudioSink, runtime::AudioSink};
        let out = Output::open(true).unwrap();
        let table = out.service();
        let entry = abi::ServiceEntry::new(abi::AUDIO_OUTPUT_EXTENSION, 1, &table);
        let mut request: abi::OpenRequest = unsafe { std::mem::zeroed() };
        request.header = abi::Header::of::<abi::OpenRequest>();
        request.services = &entry;
        request.service_count = 1;
        let sink = unsafe { HostAudioSink::from_request(&request) }
            .unwrap()
            .unwrap();
        assert!(!sink.supports_discard_pending());
        assert!(sink.progress_v2().unwrap().is_none());
        sink.write(vec![0.1; 12]).unwrap().unwrap();
        assert!(!sink.discard_pending().unwrap());
        sink.write(vec![0.2; 4]).unwrap().unwrap();
        assert_eq!(sink.progress().unwrap().accepted_frames, 8);
    }

    #[test]
    fn discard_preempts_a_full_writer_and_reuses_the_session() {
        let out = Output::open(true).unwrap();
        let v1 = out.service();
        let control = out.control();
        let discard = || unsafe { control.discard_pending.unwrap()(control.context) };
        let progress = || {
            let mut p = abi::AudioProgressV2::default();
            assert_eq!(
                unsafe { control.progress.unwrap()(control.context, &mut p) },
                abi::OK
            );
            assert!(p.played_frames + p.discarded_frames <= p.accepted_frames);
            p
        };
        let write =
            |pcm: &[f32]| unsafe { v1.write.unwrap()(v1.context, pcm.as_ptr(), pcm.len() / 2) };
        assert_eq!(write(&[0.25; 12]), abi::OK);
        assert_eq!(discard(), abi::OK);
        assert_eq!(
            progress(),
            abi::AudioProgressV2 {
                accepted_frames: 6,
                played_frames: 0,
                discarded_frames: 6,
                generation: 1
            }
        );
        std::thread::scope(|scope| {
            let shared = &*out;
            let worker = scope.spawn(move || {
                let table = shared.service();
                let data = vec![0.25; 480000];
                unsafe { table.write.unwrap()(table.context, data.as_ptr(), data.len() / 2) }
            });
            let start = std::time::Instant::now();
            while !shared.writer.is_locked() {
                assert!(start.elapsed() < std::time::Duration::from_secs(2));
                std::thread::yield_now();
            }
            assert_eq!(discard(), abi::OK);
            assert_eq!(worker.join().unwrap(), abi::CANCELLED);
        });
        assert_eq!(progress().generation, 2);
        assert_eq!(write(&[-0.25; 1024]), abi::OK);
        assert_eq!(unsafe { v1.flush.unwrap()(v1.context) }, abi::OK);
        let start = std::time::Instant::now();
        while progress().played_frames < 512 {
            assert!(start.elapsed() < std::time::Duration::from_secs(2));
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(discard(), abi::OK);
        let p = progress();
        assert_eq!(p.generation, 3);
        assert_eq!(p.accepted_frames, p.played_frames + p.discarded_frames);
        unsafe { v1.cancel.unwrap()(v1.context) };
        assert_eq!(discard(), abi::CANCELLED);
        assert_eq!(write(&[0.0; 2]), abi::CANCELLED);
    }

    #[test]
    fn cancel_unblocks_full_output_and_progress_is_monotonic() {
        let out = Output::open(true).unwrap();
        let service = out.service();
        let mut p = abi::AudioProgressV1::default();
        let mut last = 0;
        std::thread::scope(|scope| {
            let shared = &*out;
            let worker = scope.spawn(move || {
                let s = shared.service();
                let pcm = vec![0.1; 1024];
                for _ in 0..512 {
                    let status =
                        unsafe { s.write.unwrap()(s.context, pcm.as_ptr(), pcm.len() / 2) };
                    if status != abi::OK {
                        return status;
                    }
                }
                abi::OK
            });
            let start = std::time::Instant::now();
            while p.played_frames < 512 && start.elapsed() < std::time::Duration::from_secs(2) {
                assert_eq!(
                    unsafe { service.progress.unwrap()(service.context, &mut p) },
                    abi::OK
                );
                assert!(p.played_frames >= last && p.played_frames <= p.accepted_frames);
                last = p.played_frames;
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            unsafe { service.cancel.unwrap()(service.context) };
            assert_eq!(worker.join().unwrap(), abi::CANCELLED);
            assert!(p.played_frames >= 512);
        });
    }
}
