use super::*;
#[cfg(target_os = "android")]
use std::cell::RefCell;
use std::rc::Rc;
#[cfg(any(target_os = "android", test))]
use std::time::{Duration, Instant};

fn install_input(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    enqueue: impl Fn(&str, bool, f32) -> Result<(), String> + 'static,
    flush: impl Fn() -> Result<(), String> + 'static,
    on_flush_error: impl Fn(&shinki_emu_manager_ui_slint::ManagerWindow, String) + 'static,
) {
    struct Dispatch<F, E> {
        scheduled: Cell<bool>,
        flush: F,
        on_error: E,
    }

    let weak = window.as_weak();
    let dispatch = Rc::new(Dispatch {
        scheduled: Cell::new(false),
        flush,
        on_error: on_flush_error,
    });
    shinki_emu_manager_domain::commands::bind_input(window, move |control, pressed, value| {
        if let Err(error) = enqueue(control.as_str(), pressed, value) {
            if let Some(window) = weak.upgrade() {
                report_input_error(&window, &error);
            }
            return;
        }
        if dispatch.scheduled.replace(true) {
            return;
        }

        // A single Slint pointer event sends X, Y, and possibly a button edge.
        // Drain after that input turn, independently of presentation timers.
        let pending = dispatch.clone();
        let window = weak.clone();
        if let Err(error) = slint::spawn_local(async move {
            pending.scheduled.set(false);
            if let Some(window) = window.upgrade()
                && let Err(error) = (pending.flush)()
            {
                (pending.on_error)(&window, error);
            }
        }) {
            dispatch.scheduled.set(false);
            if let Some(window) = weak.upgrade() {
                (dispatch.on_error)(&window, format!("SHINKI_EMU_INPUT_WAKE_FAILED: {error}"));
            }
        }
    });
}

fn launch_game<C: ManagerController>(
    wiring: &Wiring<C>,
    schedule: &HostCallbackSlot,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    game_id: &str,
) {
    let result = window_events::current_window_state(window.window())
        .and_then(|state| {
            window_events::sync_game_window(window, &mut *wiring.controller.borrow_mut(), state)
        })
        .and_then(|()| wiring.controller.borrow_mut().launch(game_id));
    match result {
        Ok(model) => {
            let mapping = wiring.controller.borrow().input_mapping();
            if let Err(error) = wiring.gamepad.borrow_mut().set_mapping(mapping) {
                terminate_game(&wiring.controller, &wiring.adapter, window, error);
                return;
            }
            apply_model(&wiring.adapter, &model);
            let session = window.global::<Session>();
            session.set_active(true);
            session.set_title("".into());
            let dialogs = window.global::<Dialogs>();
            dialogs.set_fatal_active(false);
            dialogs.set_fatal_retryable(false);
            fire_host_callback(schedule);
        }
        Err(error) => {
            tracing::error!(event = "shinki.emu.manager.launch.failed", diagnostic_code = %error);
            #[cfg(target_os = "android")]
            terminate_game(&wiring.controller, &wiring.adapter, window, error);
            #[cfg(not(target_os = "android"))]
            report_error(window, &error);
        }
    }
}

#[cfg(any(target_os = "android", test))]
#[derive(Clone, Copy, PartialEq)]
struct AndroidLaunchGeometry {
    surface: (u32, u32),
    viewport: (u32, u32),
    scale: f64,
}

#[cfg(any(target_os = "android", test))]
struct AndroidLaunchViewport {
    started: Instant,
    sample: Option<(AndroidLaunchGeometry, Instant)>,
}

#[cfg(any(target_os = "android", test))]
impl AndroidLaunchViewport {
    const ROTATION_WAIT: Duration = Duration::from_millis(1500);
    const SETTLE_TIME: Duration = Duration::from_millis(96);

    fn new(started: Instant) -> Self {
        Self {
            started,
            sample: None,
        }
    }

    fn ready(
        &mut self,
        state: shinki_emu_manager_core::model::WindowState,
        viewport: Option<(u32, u32)>,
        now: Instant,
    ) -> bool {
        // Rotation is an asynchronous request. Freeform windows and large
        // screens may keep their original orientation.
        let waiting_for_rotation =
            state.width < state.height && now.duration_since(self.started) < Self::ROTATION_WAIT;
        let Some(viewport) =
            viewport.filter(|_| state.visible && !state.suspended && !waiting_for_rotation)
        else {
            self.sample = None;
            return false;
        };
        let geometry = AndroidLaunchGeometry {
            surface: (state.width, state.height),
            viewport,
            scale: state.scale_factor,
        };
        if let Some((previous, settled_since)) = self.sample
            && geometry == previous
        {
            return now.duration_since(settled_since) >= Self::SETTLE_TIME;
        }
        self.sample = Some((geometry, now));
        false
    }
}

#[cfg(target_os = "android")]
fn defer_android_launch<C: ManagerController>(
    wiring: &Wiring<C>,
    schedule: &HostCallbackSlot,
    timer: &Rc<slint::Timer>,
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    game_id: &str,
) {
    let deferred = wiring.controller.borrow_mut().defer_game_launch(game_id);
    if let Err(error) = deferred {
        report_error(window, &error);
        return;
    }
    if let Err(error) = window_commands::set_game_fullscreen(window, true) {
        terminate_game(&wiring.controller, &wiring.adapter, window, error);
        return;
    }
    let session = window.global::<Session>();
    session.set_phase("opening".into());
    session.set_title("".into());
    session.set_active(true);

    let wiring = wiring.clone();
    let schedule = schedule.clone();
    let weak_timer = Rc::downgrade(timer);
    let viewport = RefCell::new(AndroidLaunchViewport::new(Instant::now()));
    timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(32),
        move || {
            let Some(timer) = weak_timer.upgrade() else {
                return;
            };
            let Some(window) = wiring.window.upgrade() else {
                timer.stop();
                return;
            };
            if !wiring.controller.borrow().has_pending_game_launch() {
                timer.stop();
                return;
            }
            let state = match window_events::current_window_state(window.window()) {
                Ok(state) => state,
                Err(error) => {
                    timer.stop();
                    terminate_game(&wiring.controller, &wiring.adapter, &window, error);
                    return;
                }
            };
            if !viewport.borrow_mut().ready(
                state,
                window_events::game_viewport_pixels(&window, state),
                Instant::now(),
            ) {
                return;
            }
            timer.stop();
            let pending = wiring.controller.borrow_mut().take_deferred_game_launch();
            if let Some(game_id) = pending {
                launch_game(&wiring, &schedule, &window, &game_id);
            }
        },
    );
}

pub(super) fn install<C: ManagerController, R: ShinkiUnderlayRenderer>(
    wiring: &Wiring<C>,
    renderer: &std::rc::Rc<std::cell::RefCell<R>>,
    runtime_schedule: &HostCallbackSlot,
) {
    let Some(window) = wiring.window.upgrade() else {
        return;
    };
    let w = wiring.clone();
    let menu = wiring.clone();
    shinki_emu_manager_domain::commands::bind_menu(&window, move |open| {
        let Some(window) = menu.window.upgrade() else {
            return;
        };
        let result = menu.controller.borrow_mut().set_menu_suspended(open);
        if let Err(error) = result {
            report_input_error(&window, &error)
        }
    });
    let retry_schedule = runtime_schedule.clone();
    shinki_emu_manager_domain::commands::bind_retry(&window, move || {
        let Some(window) = w.window.upgrade() else {
            return;
        };
        let result = w.controller.borrow_mut().retry_native();
        let dialogs = window.global::<Dialogs>();
        match result {
            Ok(()) => {
                #[cfg(target_os = "android")]
                if window.global::<Session>().get_phase().as_str() == "opening" {
                    let fullscreen = window.global::<Session>().get_fullscreen();
                    if let Err(error) = window_commands::set_game_fullscreen(&window, fullscreen) {
                        terminate_game(&w.controller, &w.adapter, &window, error);
                        return;
                    }
                }
                dialogs.set_fatal_active(false);
                dialogs.set_fatal_retryable(false);
                fire_host_callback(&retry_schedule);
            }
            Err(error) => {
                let text = describe_error(&error);
                dialogs.set_fatal_title(text.title.into());
                dialogs.set_fatal_detail(text.detail.into());
                dialogs.set_fatal_code(text.code.into());
            }
        }
    });
    let w = wiring.clone();
    let launch_schedule = runtime_schedule.clone();
    #[cfg(target_os = "android")]
    let launch_timer = Rc::new(slint::Timer::default());
    #[cfg(target_os = "android")]
    let viewport_timer = launch_timer.clone();
    shinki_emu_manager_domain::commands::bind_launch(&window, move |game_id| {
        tracing::info!(event = "shinki.emu.manager.launch.requested");
        let Some(window) = w.window.upgrade() else {
            return;
        };
        #[cfg(target_os = "android")]
        defer_android_launch(
            &w,
            &launch_schedule,
            &viewport_timer,
            &window,
            game_id.as_str(),
        );
        #[cfg(not(target_os = "android"))]
        launch_game(&w, &launch_schedule, &window, game_id.as_str());
    });
    let w = wiring.clone();
    let leave_schedule = runtime_schedule.clone();
    shinki_emu_manager_domain::commands::bind_leave(&window, move || {
        let Some(window) = w.window.upgrade() else {
            return;
        };
        #[cfg(target_os = "android")]
        launch_timer.stop();
        let result = w.controller.borrow_mut().leave_game();
        finish_leave(&window, &w.adapter, result);
        fire_host_callback(&leave_schedule);
    });
    let store=wiring.controller.borrow().extension_store();
    let action_names=store.list().unwrap_or_default().into_iter().filter(|e|e.enabled)
        .flat_map(|e|e.provides.into_keys()).filter(|s|shinki_emu_manager_core::InputMapping::action_label(s).is_some()).collect::<Vec<_>>().join(",");
    let weak=window.as_weak();
    window.global::<shinki_emu_manager_ui_slint::Settings>().on_extension_setting(move|name,raw,reset|{
        let Some(window)=weak.upgrade() else{return};
        use shinki_emu_manager_domain::plugin_settings;
        let update=||->Result<(),String>{
            let mut entries=store.list()?;
            if !name.is_empty(){
                let i=plugin_settings::change(&mut entries,&name,(!reset).then_some(raw.as_str()))?;
                store.configure(&entries[i].id,None,Some(entries[i].configuration.clone()))?;
            }
            plugin_settings::present(&window,&entries);
            Ok(())
        };
        if let Err(reason)=update(){ report_input_error(&window,&reason); }
    });
    let storage = wiring.controller.clone();
    let initial = storage.borrow().input_mapping();
    let target=window.as_weak();
    shinki_emu_manager_domain::pad::bind_overlay(&window,initial,move |portrait,keys| {
        if let Err(cause)=storage.borrow_mut().save_overlay(portrait,keys)
            && let Some(window)=target.upgrade(){
            report_input_error(&window,&cause);
        }
    });
    window.global::<Session>().invoke_edit_key(-1,format!("actions:{action_names}").into(),0.,0.);
    #[cfg(target_os="android")]
    crate::platform::android::bind_controls(&window);
    let contacts = wiring.controller.clone();
    let weak = window.as_weak();
    window
        .global::<Session>()
        .on_contact(move |id, phase, x, y, source| {
            let Some(window) = weak.upgrade() else { return };
            let session = window.global::<Session>();
            if !session.get_native_touch() || (source != 0 && !session_input_open(&window)) {
                return;
            }
            let (w, h) = (session.get_pointer_width(), session.get_pointer_height());
            if w <= 0. || h <= 0. || source == 0 {
                if let Err(error) = contacts.borrow_mut().game_contact(
                    shinki_emu_abi::RoutedInput {
                        code: shinki_emu_abi::CONTACT_CANCEL,
                        ..Default::default()
                    },
                    [0., 0.],
                ) {
                    report_input_error(&window, &error);
                }
                return;
            }
            let (px, py) = (
                (x - session.get_pointer_x()) / w,
                (y - session.get_pointer_y()) / h,
            );
            if phase == 0 && (!(0.0..1.0).contains(&px) || !(0.0..1.0).contains(&py)) {
                return;
            }
            // A hardware mouse landing on an Android touch panel keeps its
            // ordinary pointer path, even when the game binds touch gestures.
            if source as u32 == shinki_emu_abi::SOURCE_MOUSE {
                if phase == 3 {
                    session.invoke_input("pointer.cancel".into(), false, 0.);
                } else {
                    session.invoke_input("pointer.x".into(), true, px * session.get_native_width());
                    session.invoke_input("pointer.y".into(), true, py * session.get_native_height());
                    if phase != 1 {
                        session.invoke_input("pointer.primary".into(), phase == 0, 1.);
                    }
                }
                return;
            }
            let event = shinki_emu_abi::RoutedInput {
                id: id as u32 as u64,
                code: phase as u32 + 1,
                source: source as u32,
                x: (px * session.get_native_width()).into(),
                y: (py * session.get_native_height()).into(),
                ..Default::default()
            };
            if let Err(error) = contacts.borrow_mut().game_contact(event, [x, y]) {
                report_input_error(&window, &error);
            }
        });
    let input = wiring.controller.clone();
    let flush = wiring.controller.clone();
    let w = wiring.clone();
    install_input(
        &window,
        move |control, pressed, value| input.borrow_mut().game_input(control, pressed, value),
        move || flush.borrow_mut().flush_game_input(),
        move |window, error| terminate_game(&w.controller, &w.adapter, window, error),
    );
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_engine_action(&window, move |control| {
        let Some(window) = w.window.upgrade() else {
            return;
        };
        let Ok(control) = u32::try_from(control) else {
            return report_error(&window, "SHINKI_EMU_ENGINE_ACTION_UNAVAILABLE");
        };
        if let Err(error) = w.controller.borrow_mut().engine_action(control) {
            let session = window.global::<Session>();
            session.set_action_message(describe_error(&error).title.into());
            session.set_action_serial(session.get_action_serial().saturating_add(1));
        }
    });
    let w = wiring.clone();
    shinki_emu_manager_domain::commands::bind_fullscreen(&window, move |fullscreen| {
        if let Some(window) = w.window.upgrade()
            && let Err(error) = window_commands::set_game_fullscreen(&window, fullscreen)
        {
            report_error(&window, &error);
        }
    });
    filters::install(wiring, renderer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::{
        EventLoopProxy, Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    };
    use std::{cell::RefCell, sync::Mutex};

    fn android_surface(width: u32, height: u32) -> shinki_emu_manager_core::model::WindowState {
        shinki_emu_manager_core::model::WindowState {
            width,
            height,
            scale_factor: 3.0,
            focused: true,
            visible: true,
            suspended: false,
        }
    }

    #[test]
    fn android_launch_waits_for_rotation_and_updated_insets() {
        let now = Instant::now();
        let mut pending = AndroidLaunchViewport::new(now);
        let portrait = android_surface(1080, 2400);
        let landscape = android_surface(2400, 1080);
        assert!(!pending.ready(portrait, Some((1080, 2328)), now));
        assert!(!pending.ready(landscape, None, now + Duration::from_millis(160)));
        assert!(!pending.ready(
            landscape,
            Some((2328, 1044)),
            now + Duration::from_millis(200)
        ));
        assert!(!pending.ready(
            landscape,
            Some((2328, 1080)),
            now + Duration::from_millis(240)
        ));
        assert!(pending.ready(
            landscape,
            Some((2328, 1080)),
            now + Duration::from_millis(340)
        ));
    }

    #[test]
    fn android_launch_uses_the_actual_viewport_when_rotation_is_ignored() {
        let now = Instant::now();
        let retained = now + AndroidLaunchViewport::ROTATION_WAIT;
        let mut pending = AndroidLaunchViewport::new(now);
        let portrait = android_surface(1080, 2400);
        assert!(!pending.ready(portrait, Some((1080, 2328)), retained));
        assert!(pending.ready(
            portrait,
            Some((1080, 2328)),
            retained + AndroidLaunchViewport::SETTLE_TIME,
        ));
    }

    type Jobs = Arc<Mutex<Vec<Box<dyn FnOnce() + Send>>>>;

    struct Proxy(Jobs);

    impl EventLoopProxy for Proxy {
        fn quit_event_loop(&self) -> Result<(), slint::EventLoopError> {
            Ok(())
        }

        fn invoke_from_event_loop(
            &self,
            job: Box<dyn FnOnce() + Send>,
        ) -> Result<(), slint::EventLoopError> {
            self.0.lock().unwrap().push(job);
            Ok(())
        }
    }

    struct TestPlatform {
        jobs: Option<Jobs>,
        window: Rc<MinimalSoftwareWindow>,
    }

    impl Platform for TestPlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            Ok(self.window.clone())
        }

        fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
            self.jobs
                .as_ref()
                .map(|jobs| Box::new(Proxy(jobs.clone())) as Box<dyn EventLoopProxy>)
        }
    }

    #[test]
    fn first_pointer_batch_dispatches_without_a_frame_or_timer() {
        let jobs = Jobs::default();
        slint::platform::set_platform(Box::new(TestPlatform {
            jobs: Some(jobs.clone()),
            window: MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer),
        }))
        .unwrap();
        let window = shinki_emu_manager_ui_slint::ManagerWindow::new().unwrap();
        let pending = Rc::new(RefCell::new(Vec::new()));
        let delivered = Rc::new(RefCell::new(Vec::new()));
        let submit = pending.clone();
        let flush_pending = pending.clone();
        let flush_delivered = delivered.clone();
        install_input(
            &window,
            move |control, pressed, value| {
                submit
                    .borrow_mut()
                    .push((control.to_owned(), pressed, value));
                Ok(())
            },
            move || {
                let batch = std::mem::take(&mut *flush_pending.borrow_mut());
                if !batch.is_empty() {
                    flush_delivered.borrow_mut().push(batch);
                }
                Ok(())
            },
            |_, error| panic!("{error}"),
        );
        let session = window.global::<Session>();
        for (previous_batches, edge) in [true, false].into_iter().enumerate() {
            session.invoke_input("pointer.x".into(), true, 569.0);
            session.invoke_input("pointer.y".into(), true, 646.0);
            session.invoke_input("pointer.primary".into(), edge, 1.0);

            // A UI input turn must never dispatch the intermediate X/Y state.
            assert_eq!(delivered.borrow().len(), previous_batches);
            let scheduled = std::mem::take(&mut *jobs.lock().unwrap());
            assert_eq!(scheduled.len(), 1, "input must post one event-loop wake");
            for job in scheduled {
                job();
            }
            assert!(
                jobs.lock().unwrap().is_empty(),
                "flush must not self-reschedule"
            );
            assert_eq!(
                delivered.borrow().last().unwrap().as_slice(),
                [
                    ("pointer.x".to_owned(), true, 569.0),
                    ("pointer.y".to_owned(), true, 646.0),
                    ("pointer.primary".to_owned(), edge, 1.0),
                ],
            );
        }
    }

    #[test]
    fn session_finish_background_poll_restores_the_library_surface() {
        use slint::platform::WindowEvent;

        const WIDTH: usize = 360;
        const HEIGHT: usize = 780;
        let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(TestPlatform {
            jobs: None,
            window: software.clone(),
        }))
        .unwrap();
        let adapter = Rc::new(SlintManagerAdapter::new().unwrap());
        let weak = Rc::downgrade(&adapter);
        let window = adapter.window();
        window.global::<App>().set_page("library-search".into());
        software.set_size(slint::PhysicalSize::new(WIDTH as u32, HEIGHT as u32));
        software.dispatch_event(WindowEvent::Resized {
            size: slint::LogicalSize::new(WIDTH as f32, HEIGHT as f32),
        });

        let capture = |name: &str| {
            let mut pixels = vec![slint::Rgb8Pixel::default(); WIDTH * HEIGHT];
            software.request_redraw();
            assert!(software.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, WIDTH);
            }));
            if let Some(dir) = std::env::var_os("SHINKI_UI_SCREENSHOT_DIR") {
                use std::io::Write;
                let name = std::path::PathBuf::from(dir).join(format!("session-finish-{name}.ppm"));
                let mut file = std::io::BufWriter::new(std::fs::File::create(name).unwrap());
                write!(file, "P6\n{WIDTH} {HEIGHT}\n255\n").unwrap();
                for pixel in &pixels {
                    file.write_all(&[pixel.r, pixel.g, pixel.b]).unwrap();
                }
                file.flush().unwrap();
            }
            pixels
        };
        let mut model = ManagerViewModel::default();
        model.app.appearance.reduce_motion = true;
        adapter.apply(&model);
        let library = capture("library");

        model.session.launch_title = "Rewrite+".into();
        adapter.set_session_active(true);
        apply_session_progress(window, &weak, Some(model.clone()), true);
        assert!(window.global::<Session>().get_active());
        let opening = capture("opening");
        let deltas = |seen: &[slint::Rgb8Pixel]| {
            seen.iter()
                .zip(&library)
                .take(WIDTH * 340)
                .filter(|(a, b)| a != b)
                .count()
        };
        let opening_delta = deltas(&opening);
        assert!(opening_delta > 1_000, "opening must cover the library");

        model.session.phase = "running".into();
        apply_session_progress(window, &weak, Some(model.clone()), true);
        let mut stage = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(1, 1);
        stage.make_mut_slice()[0] = slint::Rgb8Pixel {
            r: 242,
            g: 39,
            b: 51,
        };
        apply_stage_image(
            window,
            slint::Image::from_rgb8(stage),
            (1, 1),
            (1, 1),
            Viewport2D {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
        );
        let running = capture("running");
        assert_eq!(
            running[(HEIGHT / 2) * WIDTH + WIDTH / 2],
            slint::Rgb8Pixel {
                r: 242,
                g: 39,
                b: 51
            },
        );

        // The background poll consumes the terminal model before any runtime
        // timer. Inactive session models still carry the default opening phase.
        model.session = Default::default();
        model.notices.snackbar.text = "Game ended".into();
        model.notices.snackbar.serial += 1;
        apply_session_progress(window, &weak, Some(model), false);
        let returned = capture("returned");
        // The toast and refocused controls can alter pixels even if the
        // underlying library is the same. A stale opening view is full-screen.
        let returned_delta = deltas(&returned);
        assert!(
            returned_delta * 4 < opening_delta,
            "library pixel delta {returned_delta}, opening delta {opening_delta}",
        );
        assert!(!window.global::<Session>().get_active());
        assert_eq!(window.global::<Session>().get_frame().size().width, 0);
        assert_eq!(window.global::<App>().get_page().as_str(), "library-search");
        assert_eq!(
            window
                .global::<shinki_emu_manager_ui_slint::Notices>()
                .get_snackbar_text()
                .as_str(),
            "Game ended"
        );

        // A nonterminal update never tears down a running or fatal session.
        adapter.set_session_active(true);
        apply_fatal(window, "SHINKI_EMU_TEST_FATAL", true);
        apply_session_progress(window, &weak, None, true);
        assert!(window.global::<Dialogs>().get_fatal_active());
        assert!(window.global::<Dialogs>().get_fatal_retryable());
        assert!(window.global::<Session>().get_active());

        // Explicit Leave remains the same route and reveals the same page.
        finish_leave(window, &weak, Ok(ManagerViewModel::default()));
        assert!(!window.global::<Dialogs>().get_fatal_active());
        assert!(!window.global::<Session>().get_active());
        assert_eq!(window.global::<App>().get_page().as_str(), "library-search");
    }

    #[test]
    fn android_game_window_masks_a_mismatched_rotation_frame() {
        use slint::platform::WindowEvent;

        const WIDTH: usize = 800;
        const HEIGHT: usize = 360;
        const GAME: slint::Rgb8Pixel = slint::Rgb8Pixel {
            r: 242,
            g: 39,
            b: 51,
        };
        const BLACK: slint::Rgb8Pixel = slint::Rgb8Pixel { r: 0, g: 0, b: 0 };
        let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(TestPlatform {
            jobs: None,
            window: software.clone(),
        }))
        .unwrap();
        let adapter = SlintManagerAdapter::new().unwrap();
        let window = adapter.window();
        software.set_size(slint::PhysicalSize::new(WIDTH as u32, HEIGHT as u32));
        software.dispatch_event(WindowEvent::Resized {
            size: slint::LogicalSize::new(WIDTH as f32, HEIGHT as f32),
        });
        let session = window.global::<Session>();
        session.set_android_game_window(true);
        session.set_active(true);
        session.set_phase("running".into());
        let mut stage = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(16, 9);
        stage.make_mut_slice().fill(GAME);
        apply_stage_image(
            window,
            slint::Image::from_rgb8(stage),
            (16, 9),
            (16, 9),
            Viewport2D {
                x: 0,
                y: 0,
                width: 16,
                height: 9,
            },
        );
        let mut pixels = vec![slint::Rgb8Pixel::default(); WIDTH * HEIGHT];
        software.request_redraw();
        assert!(software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, WIDTH);
        }));

        // 16:9 at height 360 is exactly 640 pixels wide. Keep the whole
        // source visible, centered with 80 black pixels on each side.
        for line in pixels.chunks_exact(WIDTH) {
            assert!(line[..80].iter().all(|pixel| *pixel == BLACK));
            assert!(line[80..720].iter().all(|pixel| *pixel == GAME));
            assert!(line[720..].iter().all(|pixel| *pixel == BLACK));
        }

        let buffer = slint::PhysicalSize::new(HEIGHT as u32, WIDTH as u32);
        let layout = slint::LogicalSize::new(window.get_layout_width(), window.get_layout_height());
        let cover = window_events::android_resize_cover(buffer, layout, 1.0).unwrap();
        assert_eq!((cover.width, cover.height), (WIDTH as f32, WIDTH as f32));
        window.set_android_resize_cover_width(cover.width);
        window.set_android_resize_cover_height(cover.height);
        assert!(!session_input_open(window));
        software.request_redraw();
        assert!(software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, WIDTH);
        }));
        assert!(pixels.iter().all(|pixel| *pixel == BLACK));

        software.set_size(buffer);
        software.dispatch_event(WindowEvent::Resized {
            size: buffer.to_logical(1.0),
        });
        let layout = slint::LogicalSize::new(window.get_layout_width(), window.get_layout_height());
        assert!(window_events::android_resize_cover(buffer, layout, 1.0).is_none());
        window.set_android_resize_cover_width(0.0);
        window.set_android_resize_cover_height(0.0);
        assert!(session_input_open(window));
        slint::platform::update_timers_and_animations();
        software.request_redraw();
        assert!(software.draw_if_needed(|renderer| {
            renderer.render(&mut pixels, HEIGHT);
        }));
        let mut game_rows = pixels
            .chunks_exact(HEIGHT)
            .enumerate()
            .filter_map(|(y, row)| row.contains(&GAME).then_some(y));
        let top = game_rows.next().expect("portrait frame has no game pixels");
        let bottom = game_rows.last().unwrap_or(top);
        // A 360-pixel-wide 16:9 texture occupies about 203 centered rows.
        assert!((297..=300).contains(&top), "unexpected top row: {top}");
        assert!(
            (499..=502).contains(&bottom),
            "unexpected bottom row: {bottom}"
        );
        let middle = &pixels[HEIGHT * 400..HEIGHT * 401];
        let game_pixels = middle.iter().filter(|pixel| **pixel == GAME).count();
        assert_eq!(middle[HEIGHT / 2], GAME);
        assert!(
            game_pixels >= HEIGHT - 2,
            "the portrait frame should fit the width, found {game_pixels} game pixels"
        );
    }

    #[test]
    fn android_resize_cover_accepts_fractional_dpi_and_rejects_a_missing_surface() {
        use slint::{LogicalSize, PhysicalSize};

        let layout = LogicalSize::new(411.4, 915.5);
        assert!(
            window_events::android_resize_cover(PhysicalSize::new(1080, 2403), layout, 2.625)
                .is_none()
        );
        assert_eq!(
            window_events::android_resize_cover(PhysicalSize::new(0, 0), layout, 2.625),
            Some(layout)
        );
    }
}
