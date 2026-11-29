use super::*;
use crate::test_native::{self, Call, Fixture};
use shinki_emu_manager_core::model::*;

fn background(owner: &mut FamilyOwner) -> BackgroundEvent {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(event) = owner.take_background() {
            return event;
        }
        assert!(Instant::now() < deadline, "owner background result missing");
        std::thread::yield_now();
    }
}

struct Harness {
    owner: FamilyOwner,
    mailbox: FrameMailbox,
    calls: Arc<Mutex<Vec<Call>>>,
    entered: std::sync::mpsc::Receiver<()>,
    wake: Receiver<()>,
    candidate: Candidate,
    _root: tempfile::TempDir,
}
impl Harness {
    fn new(gate: Option<std::sync::mpsc::Receiver<()>>, close_error: bool) -> Self {
        Self::with(move |fixture| {
            fixture.gate = gate;
            fixture.close_error = close_error;
        })
    }
    fn with(configure: impl FnOnce(&mut Fixture) + Send + 'static) -> Self {
        let mailbox = FrameMailbox::new();
        let root = tempfile::tempdir().unwrap();
        let mut owner = FamilyOwner::new(root.path().to_owned(), mailbox.clone());
        owner.start().unwrap();
        loop {
            match background(&mut owner) {
                BackgroundEvent::Ready(result) => {
                    result.unwrap();
                    break;
                }
                BackgroundEvent::Progress(PrepareProgress::Scan { .. })
                | BackgroundEvent::Scanned(_, _) => panic!("core loading must not scan games"),
                BackgroundEvent::Exited(error) => panic!("owner exited during startup: {error}"),
                BackgroundEvent::Activated { .. } => panic!("preparation must not activate native cores"),
            }
        }
        let calls = Arc::new(Mutex::new(Vec::new()));
        let sink = calls.clone();
        let (entered, receiver) = std::sync::mpsc::channel();
        owner
            .register_provider(move || {
                let mut fixture = Fixture::new("owner-test", "owner-test", "owner-test");
                fixture.calls = sink;
                fixture.entered = Some(entered);
                configure(&mut fixture);
                test_native::install(0, fixture)
            })
            .unwrap();
        loop {
            match background(&mut owner) {
                BackgroundEvent::Activated { result, .. } => {
                    result.unwrap();
                    break;
                }
                BackgroundEvent::Exited(error) => {
                    panic!("owner exited during registration: {error}")
                }
                _ => {}
            }
        }
        let candidate = Candidate { plugin_id: "owner-test".into(), family_id: "owner-test".into() };
        let (_, wake) = bounded(1);
        Self {
            owner,
            mailbox,
            calls,
            entered: receiver,
            wake,
            candidate,
            _root: root,
        }
    }
    fn request(&mut self) -> OpenSession {
        let epoch = allocate_session_epoch().unwrap();
        let (wake, receiver) = bounded(1);
        self.wake = receiver;
        OpenSession {
            epoch,
            game: GameRecord {
                game_id: "game".into(),
                title: "Owner test".into(),
                user_title: None,
                location: ".".into(),
                family_id: Some("owner-test".into()),
                content_fingerprint: None,
                added_at_unix_ms: 1,
            },
            #[cfg(any(windows, target_os = "macos", all(target_os = "linux", not(target_env = "ohos"))))]
            optical: None,
            candidate: self.candidate.clone(),
            configuration: Vec::new(),
            render_extent: None,
            window: WindowState {
                width: 1,
                height: 1,
                scale_factor: 1.0,
                focused: true,
                visible: true,
                suspended: false,
            },
            text: None,
            wake: Arc::new(move || {
                let _ = wake.try_send(());
            }),
            modal: None,
            window_service: None,
            cancellation: shinki_emu_manager_core::NativeCancellation::new(epoch),
        }
    }
    fn open(&mut self) -> u64 {
        let request = self.request();
        let epoch = request.epoch;
        self.owner.open(request).unwrap();
        epoch
    }
    /// Waits for the close update; an action error published by an earlier
    /// update is carried into it so tests see every error the owner reported.
    fn closed(&self, epoch: u64) -> Update {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut action_error = None;
        loop {
            if let Some(mut update) = self.owner.take_update(epoch) {
                action_error = action_error.or(update.action_error.take());
                if update.closed {
                    update.action_error = action_error;
                    return update;
                }
            }
            assert!(Instant::now() < deadline, "owner did not close");
            let _ = self.wake.recv_timeout(Duration::from_millis(10));
        }
    }
    fn frame(&self) -> FrameLease {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(frame) = self.mailbox.snapshot().unwrap() {
                return frame;
            }
            assert!(Instant::now() < deadline, "native frame missing");
            let _ = self.wake.recv_timeout(Duration::from_millis(10));
        }
    }
}

#[test]
fn selected_core_without_patch_extension_reports_unsupported() {
    let harness = Harness::new(None, false);
    let dispatch = harness.owner.patch_dispatch().unwrap();
    let error = dispatch.transform(
        &Arc::from(harness.candidate.plugin_id.as_str()),
        "sample-v1",
        b"sample",
        std::borrow::Cow::Borrowed(b"{}"),
        &Arc::new(AtomicBool::new(false)),
    ).unwrap_err();
    assert_eq!(error.kind(), shinki_emu_patch::PatchErrorKind::TransformUnsupported);
}

#[test]
fn patch_dispatch_cancel_or_owner_disconnect_releases_the_worker() {
    use shinki_emu_patch::PatchErrorKind;

    for cancel in [true, false] {
        let (commands, receiver) = bounded(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let signal = cancelled.clone();
        let (reply, result) = bounded(1);
        let worker = std::thread::spawn(move || {
            let error = PatchDispatch(commands).transform(
                &Arc::from("owner-test"),
                "sample-v1",
                b"sample",
                std::borrow::Cow::Borrowed(b"{}"),
                &signal,
            ).unwrap_err();
            let _ = reply.send(error.kind());
        });
        let command = receiver.recv_timeout(Duration::from_secs(5)).unwrap();
        if cancel {
            cancelled.store(true, Ordering::Release);
            // Keep the native reply sender alive while the patch worker exits.
            assert_eq!(result.recv_timeout(Duration::from_secs(5)).unwrap(), PatchErrorKind::Cancelled);
            drop(command);
        } else {
            drop(command);
            drop(receiver);
            assert_eq!(result.recv_timeout(Duration::from_secs(5)).unwrap(), PatchErrorKind::TransformFailed);
        }
        worker.join().unwrap();
    }
}

#[test]
fn android_host_close_publishes_cancellation_before_waking_window_waiters() {
    for shutdown in [false, true] {
        let (release, gate) = std::sync::mpsc::channel();
        let mut harness = Harness::new(Some(gate), false);
        let mut open = harness.request();
        let epoch = open.epoch;
        let token = open.cancellation.clone();
        let ui_thread = std::thread::current().id();
        let (observed, observations) = std::sync::mpsc::channel();
        open.wake = Arc::new(move || {
            // WindowBridge::close first cancels its ModalBridge, which calls
            // this wake inline. Sample there, not after racing the owner.
            if std::thread::current().id() == ui_thread {
                let _ = observed.send(token.is_cancelled());
            }
        });
        harness.owner.open(open).unwrap();
        harness.entered.recv_timeout(Duration::from_secs(5)).unwrap();
        let window = harness.owner.window_service.lock().as_ref().unwrap().clone();
        let worker_window = window.clone();
        let worker = std::thread::spawn(move || {
            let abi = worker_window.sink();
            let mut request: shinki_emu_abi::WindowRequest = unsafe { std::mem::zeroed() };
            request.kind = shinki_emu_abi::WINDOW_QUERY_STATE;
            request.session_epoch = epoch;
            request.context_epoch = 1;
            request.request_id = 1;
            let mut output = unsafe { std::mem::zeroed() };
            let status = unsafe {
                abi.request.unwrap()(
                    abi.context,
                    &request,
                    &mut output,
                    &mut shinki_emu_abi::Error::default(),
                )
            };
            release.send(()).unwrap();
            status
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while window.take().is_none() {
            assert!(Instant::now() < deadline, "window request never reached the host");
            std::thread::yield_now();
        }
        if shutdown {
            let error = harness.owner.shutdown().unwrap_err();
            assert!(error.contains("SHINKI_EMU_TEST_OPEN_CANCELLED"), "{error}");
        } else {
            harness.owner.close(epoch, Vec::new()).unwrap();
            let update = harness.closed(epoch);
            assert!(!update.opened);
            assert!(update.error.unwrap().contains("SHINKI_EMU_TEST_OPEN_CANCELLED"));
        }
        assert_eq!(worker.join().unwrap(), shinki_emu_abi::CANCELLED);
        assert!(observations.try_recv().unwrap(), "shutdown={shutdown}");
    }
}

#[test]
fn android_host_first_frame_markers_reach_persisted_diagnostics_once() {
    let logs = tempfile::tempdir().unwrap();
    let mut config = roukaku_observability::HostObservabilityConfig::for_cli("info");
    config.console = false;
    config.log_dir = Some(logs.path().to_owned());
    let guard = roukaku_observability::init_host(config).unwrap();
    let mut harness = Harness::new(None, false);

    for _ in 0..2 {
        let epoch = harness.open();
        let frame = harness.frame();
        harness.mailbox.presented(frame.identity, frame.info).unwrap();
        harness.mailbox.presented(frame.identity, frame.info).unwrap();
        harness.owner.close(epoch, Vec::new()).unwrap();
        assert!(harness.closed(epoch).error.is_none());
        guard.flush().unwrap();

        let text = std::fs::read_to_string(logs.path().join("roukaku.jsonl")).unwrap();
        let records: Vec<serde_json::Value> = text
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .filter(|record: &serde_json::Value| {
                record["fields"]["session_epoch"].as_u64() == Some(epoch)
            })
            .collect();
        for name in [
            "shinki.emu.native.first_cpu_frame",
            "shinki.emu.host.first_stage_frame_accepted",
        ] {
            let matching: Vec<_> = records.iter().filter(|record| record["event"] == name).collect();
            let [record] = matching.as_slice() else {
                panic!("expected exactly one {name} for epoch {epoch}, got {}", matching.len());
            };
            assert_eq!(record["fields"]["width"].as_u64(), Some(u64::from(frame.info.width)));
            assert_eq!(record["fields"]["height"].as_u64(), Some(u64::from(frame.info.height)));
            let fields = record["fields"].as_object().unwrap();
            assert!(fields.keys().all(|key| matches!(key.as_str(),
                "plugin_id" | "session_epoch" | "output_epoch" | "generation" |
                "width" | "height" | "logical_width" | "logical_height"
            )));
        }
    }
}

#[test]
fn blocked_open_keeps_ui_free_and_cancellation_prevents_publication() {
    let (release, gate) = std::sync::mpsc::channel();
    let mut harness = Harness::new(Some(gate), false);
    let epoch = harness.open();
    harness
        .entered
        .recv_timeout(Duration::from_secs(5))
        .unwrap();
    harness.owner.close(epoch, Vec::new()).unwrap();
    release.send(()).unwrap();
    let update = harness.closed(epoch);
    assert!(update.error.unwrap().contains("SHINKI_EMU_TEST_OPEN_CANCELLED"));
    assert!(!update.opened);
    assert!(harness.mailbox.snapshot().unwrap().is_none());
    harness.owner.shutdown().unwrap();
    let calls = harness.calls.lock();
    assert_eq!(calls[0].name, "initialize");
    assert_eq!(calls[1].name, "describe");
    assert!(calls.iter().all(|call| call.thread == calls[0].thread));
    assert_ne!(calls[0].thread, std::thread::current().id());
    assert!(!calls.iter().any(|call| call.name == "frame"));
}
#[test]
fn native_producer_runs_without_ui_ticks_and_cpu_lease_survives_close_error() {
    let mut harness = Harness::new(None, true);
    let epoch = harness.open();
    let first = harness.frame();
    let deadline = Instant::now() + Duration::from_secs(5);
    while harness.frame().identity.generation <= first.identity.generation {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    let mods = KeyModifiers {
        shift: false,
        control: false,
        alt: false,
        super_key: false,
    };
    harness
        .owner
        .events(
            epoch,
            vec![
                FamilyEvent::Key {
                    logical: None,
                    code: KeyCode::Enter,
                    state: KeyState::Pressed,
                    modifiers: mods,
                },
                FamilyEvent::Key {
                    logical: None,
                    code: KeyCode::Escape,
                    state: KeyState::Released,
                    modifiers: mods,
                },
            ],
        )
        .unwrap();
    harness.owner.close(epoch, Vec::new()).unwrap();
    let update = harness.closed(epoch);
    assert!(update.error.unwrap().contains("SHINKI_EMU_TEST_CLOSE"));
    harness.owner.shutdown().unwrap();
    assert_eq!(first.pixels().unwrap(), &[23, 45, 67, 255]);
    let calls = harness.calls.lock();
    let input: Vec<_> = calls
        .iter()
        .filter(|call| call.name == "input")
        .map(|call| call.key.as_str())
        .collect();
    assert_eq!(input, ["Enter", "Escape"]);
    assert_eq!(calls.last().unwrap().name, "close");
}
#[test]
fn reopen_is_admitted_only_after_consuming_closed_session() {
    let mut harness = Harness::new(None, false);
    let first_epoch = harness.open();
    let old = harness.frame();
    let request = harness.request();
    assert!(harness.owner.open(request).is_err());
    harness.owner.close(first_epoch, Vec::new()).unwrap();
    assert!(harness.closed(first_epoch).error.is_none());
    let next = harness.open();
    let current = harness.frame();
    assert_ne!(next, first_epoch);
    assert_eq!(current.identity.session_epoch, next);
    assert_eq!(old.pixels().unwrap(), &[23, 45, 67, 255]);
    harness.owner.close(next, Vec::new()).unwrap();
    assert!(harness.closed(next).error.is_none());
    harness.owner.shutdown().unwrap();
}

#[test]
fn action_error_keeps_the_session_open() {
    let mut harness = Harness::new(None, false);
    let epoch = harness.open();
    let _ = harness.frame();
    harness.owner.action(epoch, 0x1002).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let update = loop {
        if let Some(update) = harness.owner.take_update(epoch)
            && (update.action_error.is_some() || update.closed) {
                break update;
            }
        assert!(Instant::now() < deadline, "action error did not arrive");
        let _ = harness.wake.recv_timeout(Duration::from_millis(10));
    };
    assert!(update.action_error.is_some());
    assert!(!update.closed);
    harness.owner.action(epoch, 0x1001).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let controls = harness
            .calls
            .lock()
            .iter()
            .filter(|call| call.name == "control")
            .count();
        if controls >= 2 {
            break;
        }
        if let Some(update) = harness.owner.take_update(epoch) {
            assert!(update.action_error.is_none());
            assert!(!update.closed);
        }
        assert!(Instant::now() < deadline, "successful action did not run");
        let _ = harness.wake.recv_timeout(Duration::from_millis(10));
    }
    if let Some(update) = harness.owner.take_update(epoch) {
        assert!(update.action_error.is_none());
        assert!(!update.closed);
    }
    harness.owner.close(epoch, Vec::new()).unwrap();
    assert!(harness.closed(epoch).error.is_none());
    harness.owner.shutdown().unwrap();
}

fn call_names(harness: &Harness) -> Vec<&'static str> {
    harness.calls.lock().iter().map(|call| call.name).collect()
}

fn key(code: KeyCode) -> FamilyEvent {
    FamilyEvent::Key {
        logical: None,
        code,
        state: KeyState::Pressed,
        modifiers: KeyModifiers {
            shift: false,
            control: false,
            alt: false,
            super_key: false,
        },
    }
}

#[test]
fn a_core_that_finishes_is_closed_by_the_owner_without_error() {
    let mut harness = Harness::with(|fixture| fixture.finish_after_polls = Some(20));
    let epoch = harness.open();
    let update = harness.closed(epoch);
    assert_eq!(update.error, None);
    assert!(update.finished);
    assert!(update.opened);
    let names = call_names(&harness);
    assert_eq!(names.last(), Some(&"close"));
    assert_eq!(names.iter().filter(|name| **name == "close").count(), 1);
    // The owner admits the next session once the finished one is consumed;
    // the new session runs its own native poll count before finishing.
    let next = harness.open();
    let update = harness.closed(next);
    assert_eq!(update.error, None);
    assert!(update.finished);
    assert!(update.opened);
    assert_eq!(
        call_names(&harness)
            .iter()
            .filter(|name| **name == "close")
            .count(),
        2
    );
    harness.owner.shutdown().unwrap();
}

#[test]
fn input_rejected_by_a_core_that_just_finished_is_dropped_without_error() {
    let mut harness = Harness::with(|fixture| {
        fixture.finish_on_key = Some("Enter");
        fixture.reject_input_after_finish = true;
    });
    let epoch = harness.open();
    let _ = harness.frame();
    harness
        .owner
        .events(
            epoch,
            vec![key(KeyCode::Enter), key(KeyCode::Escape), key(KeyCode::Space)],
        )
        .unwrap();
    let update = harness.closed(epoch);
    assert_eq!(update.error, None);
    assert!(update.finished);
    harness.owner.shutdown().unwrap();
    let calls = harness.calls.lock();
    let input: Vec<_> = calls
        .iter()
        .filter(|call| call.name.starts_with("input"))
        .map(|call| (call.name, call.key.as_str()))
        .collect();
    // Escape was rejected and the rest of the batch never reached the core.
    assert_eq!(input, [("input", "Enter"), ("input_rejected", "")]);
    let rejected = calls
        .iter()
        .position(|call| call.name == "input_rejected")
        .unwrap();
    assert!(calls[rejected..].iter().any(|call| call.name == "state"));
    assert_eq!(calls.last().unwrap().name, "close");
}

#[test]
fn an_action_rejected_by_a_core_that_finishes_on_it_closes_as_finished() {
    // The core ends the game while servicing the action and rejects it, so
    // the rejected call, not a later poll, is the first to see the finish.
    let mut harness = Harness::with(|fixture| {
        fixture.finish_on_control = Some(0x1001);
        fixture.reject_input_after_finish = true;
    });
    let epoch = harness.open();
    let _ = harness.frame();
    harness.owner.action(epoch, 0x1001).unwrap();
    let update = harness.closed(epoch);
    assert_eq!(update.error, None);
    assert_eq!(update.action_error, None);
    assert!(update.finished);
    assert_eq!(call_names(&harness).last(), Some(&"close"));
    harness.owner.shutdown().unwrap();
}

#[test]
fn a_finished_core_whose_close_fails_reports_the_cleanup_error() {
    let mut harness = Harness::with(|fixture| {
        fixture.finish_after_polls = Some(20);
        fixture.close_error = true;
    });
    let epoch = harness.open();
    let update = harness.closed(epoch);
    assert!(update.error.unwrap().contains("SHINKI_EMU_TEST_CLOSE"));
    assert!(update.finished);
    assert_eq!(call_names(&harness).last(), Some(&"close"));
    harness.owner.shutdown().unwrap();
}

#[test]
fn failed_selected_fresh_probe_cancels_open_services_without_opening_a_session() {
    let mut harness = Harness::with(|fixture| {
        fixture.marker = Some("missing-owner-fresh-probe-resource");
    });
    let request = harness.request();
    let epoch = request.epoch;
    let cancellation = request.cancellation.clone();
    harness.owner.open(request).unwrap();
    let update = harness.closed(epoch);
    assert!(update.error.unwrap().contains("SHINKI_EMU_FAMILY_FRESH_PROBE_NO_MATCH"));
    assert!(cancellation.is_cancelled());
    assert!(!harness.calls.lock().iter().any(|call| call.name == "open"));
}
