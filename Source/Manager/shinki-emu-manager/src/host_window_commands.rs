use shinki_emu_manager_core::model::FamilyWindowIcon;
use shinki_emu_manager_ui_slint::Session;
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use slint::winit_030::WinitWindowAccessor;
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};

use crate::window_service::{WindowCommand, WindowOutcome};
use shinki_emu_abi as abi;

pub(super) fn warn_ignored(operation: &'static str, reason: &str) {
    tracing::warn!(
        event = "shinki.emu.host.window_operation_ignored",
        platform = env!("SHINKI_EMU_TARGET"),
        operation,
        reason,
        "Window request ignored"
    );
}

// Mutating calls expect feedback for the requested property. On a surface
// without that observable state, report the host surface defaults. A plain
// QUERY_STATE still reports only the fields the backend can observe.
fn acknowledge_window_command(
    command: &WindowCommand,
    mut outcome: WindowOutcome,
    surface_visible: bool,
) -> WindowOutcome {
    match command {
        WindowCommand::Position { .. }
            if outcome.valid_fields & abi::WINDOW_RESULT_POSITION == 0 =>
        {
            outcome.valid_fields |= abi::WINDOW_RESULT_POSITION;
            outcome.x = 0;
            outcome.y = 0;
        }
        WindowCommand::Visibility(_)
            if outcome.valid_fields & abi::WINDOW_RESULT_VISIBILITY == 0 =>
        {
            outcome.valid_fields |= abi::WINDOW_RESULT_VISIBILITY;
            outcome.visible = u32::from(surface_visible);
        }
        WindowCommand::Minimized(_) if outcome.valid_fields & abi::WINDOW_RESULT_MINIMIZED == 0 => {
            outcome.valid_fields |= abi::WINDOW_RESULT_MINIMIZED;
            outcome.minimized = 0;
        }
        _ => {}
    }
    outcome
}

/// Let the window manager fit the initial window when the preferred UI size
/// exceeds the current display, including its native decorations, then bring
/// the newly created window to the foreground.
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
pub(super) fn fit_initial_window(window: &slint::Window) {
    let oversized = window.with_winit_window(|window| {
        window.current_monitor().is_some_and(|monitor| {
            let available = monitor.size();
            let requested = window.outer_size();
            requested.width > available.width || requested.height > available.height
        })
    });
    if oversized == Some(true) {
        window.set_maximized(true);
    }
    window.with_winit_window(|native| {
        native.set_visible(true);
        native.focus_window();
        let size = native.outer_size();
        let position = native.outer_position().ok();
        tracing::info!(
            event = "shinki.emu.host.window_ready",
            visible = native.is_visible(),
            minimized = native.is_minimized(),
            maximized = native.is_maximized(),
            width = size.width,
            height = size.height,
            x = position.map(|pos| pos.x),
            y = position.map(|pos| pos.y),
        );
    });
}

/// None restores the Manager icon on platforms with per-window icons.
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
pub(super) fn set_icon(
    window: &slint::Window,
    icon: Option<FamilyWindowIcon>,
) -> Result<(), String> {
    let custom = icon.is_some();
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    let icon = icon.or_else(|| {
        Some(FamilyWindowIcon {
            width: 64,
            height: 64,
            rgba: include_bytes!(concat!(env!("OUT_DIR"), "/window-icon.rgba")).to_vec(),
        })
    });
    let Some(icon) = icon else {
        return Ok(());
    };
    icon.validate().map_err(|error| error.to_string())?;
    let icon = winit::window::Icon::from_rgba(icon.rgba, icon.width, icon.height)
        .map_err(|_| "SHINKI_EMU_HOST_WINDOW_ICON_INVALID".to_owned())?;
    window
        .with_winit_window(|native| {
            let handle = native
                .window_handle()
                .map_err(|error| format!("SHINKI_EMU_HOST_WINDOW_UNAVAILABLE: {error}"))?;
            if matches!(
                handle.as_raw(),
                RawWindowHandle::Win32(_) | RawWindowHandle::Xlib(_) | RawWindowHandle::Xcb(_)
            ) {
                native.set_window_icon(Some(icon));
            } else if custom {
                warn_ignored("icon", "the window backend has no per-window icon");
            }
            Ok(())
        })
        .or_else(|| super::is_headless_live().then_some(Ok(())))
        .ok_or_else(|| "SHINKI_EMU_HOST_WINDOW_UNAVAILABLE".to_owned())?
}

/// The activity has no per-window icon; None is the default state.
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(super) fn set_icon(
    _window: &slint::Window,
    icon: Option<FamilyWindowIcon>,
) -> Result<(), String> {
    if let Some(icon) = icon {
        icon.validate().map_err(|error| error.to_string())?;
        warn_ignored("icon", "the app surface has no per-window icon");
    }
    Ok(())
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn unsupported_winit_operation(
    handle: Option<RawWindowHandle>,
    command: &WindowCommand,
) -> Option<(&'static str, &'static str)> {
    match (handle, command) {
        (Some(RawWindowHandle::Wayland(_)), WindowCommand::Position { .. }) => {
            Some(("position", "Wayland manages window placement"))
        }
        (Some(RawWindowHandle::Wayland(_)), WindowCommand::Visibility(_)) => {
            Some(("visibility", "Wayland manages window visibility"))
        }
        (Some(RawWindowHandle::Wayland(_)), WindowCommand::Minimized(false)) => Some((
            "restore",
            "Wayland clients cannot restore a minimized window",
        )),
        (
            Some(RawWindowHandle::Wayland(_)),
            WindowCommand::Fullscreen {
                mode: abi::FULLSCREEN_EXCLUSIVE,
                ..
            },
        ) => Some((
            "exclusive_fullscreen",
            "Wayland supports borderless fullscreen only",
        )),
        (Some(RawWindowHandle::UiKit(_)), WindowCommand::Size { .. }) => {
            Some(("size", "UIKit owns the window size"))
        }
        (Some(RawWindowHandle::UiKit(_)), WindowCommand::Minimized(_)) => {
            Some(("minimize", "UIKit does not provide window minimization"))
        }
        _ => None,
    }
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
pub(super) fn execute(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    pointer: &std::rc::Rc<std::cell::RefCell<super::pointer::HostPointer>>,
    command: &crate::window_service::WindowCommand,
) -> Result<WindowOutcome, String> {
    use slint::ComponentHandle;
    match command {
        WindowCommand::Icon(icon) => set_icon(window.window(), Some(icon.clone()))?,
        WindowCommand::Pointer(request) => {
            super::pointer::HostPointer::apply(pointer, window, request.clone())?
        }
        _ => {}
    }
    window
        .window()
        .with_winit_window(|native| {
            let handle = native.window_handle().ok().map(|handle| handle.as_raw());
            if let Some((operation, reason)) = unsupported_winit_operation(handle, command) {
                warn_ignored(operation, reason);
            } else {
                match command {
                    WindowCommand::Title(title) => {
                        if matches!(handle, Some(RawWindowHandle::UiKit(_))) {
                            warn_ignored("title", "UIKit windows have no title bar");
                        } else {
                            native.set_title(title);
                        }
                        window.global::<Session>().set_title(title.as_str().into());
                    }
                    WindowCommand::Fullscreen {
                        mode,
                        width,
                        height,
                    } => {
                        let fullscreen = match *mode {
                            abi::FULLSCREEN_WINDOWED => Some(None),
                            abi::FULLSCREEN_BORDERLESS => Some(Some(
                                winit::window::Fullscreen::Borderless(native.current_monitor()),
                            )),
                            abi::FULLSCREEN_EXCLUSIVE => {
                                native.current_monitor().and_then(|monitor| {
                                    monitor
                                        .video_modes()
                                        .filter(|mode| {
                                            mode.size()
                                                == winit::dpi::PhysicalSize::new(*width, *height)
                                        })
                                        .max_by_key(|mode| {
                                            (mode.refresh_rate_millihertz(), mode.bit_depth())
                                        })
                                        .map(|mode| {
                                            Some(winit::window::Fullscreen::Exclusive(mode))
                                        })
                                })
                            }
                            _ => return Err("SHINKI_EMU_WINDOW_FULLSCREEN".into()),
                        };
                        if let Some(fullscreen) = fullscreen {
                            window
                                .global::<Session>()
                                .set_fullscreen(fullscreen.is_some());
                            native.set_fullscreen(fullscreen);
                        } else {
                            warn_ignored(
                                "exclusive_fullscreen",
                                "the current monitor has no matching display mode",
                            );
                        }
                    }
                    WindowCommand::Size { width, height } => {
                        let _ = native
                            .request_inner_size(winit::dpi::PhysicalSize::new(*width, *height));
                    }
                    WindowCommand::Position { x, y } => {
                        native.set_outer_position(winit::dpi::PhysicalPosition::new(*x, *y))
                    }
                    WindowCommand::Visibility(value) => native.set_visible(*value),
                    WindowCommand::Minimized(value) => native.set_minimized(*value),
                    WindowCommand::QueryState
                    | WindowCommand::Icon(_)
                    | WindowCommand::Pointer(_) => {}
                }
            }
            let size = native.inner_size();
            let mut result = WindowOutcome {
                valid_fields: abi::WINDOW_RESULT_SIZE | abi::WINDOW_RESULT_MODE,
                width: size.width,
                height: size.height,
                fullscreen: match native.fullscreen() {
                    None => abi::FULLSCREEN_WINDOWED,
                    Some(winit::window::Fullscreen::Borderless(_)) => abi::FULLSCREEN_BORDERLESS,
                    Some(winit::window::Fullscreen::Exclusive(_)) => abi::FULLSCREEN_EXCLUSIVE,
                },
                ..WindowOutcome::default()
            };
            if let Ok(position) = native.outer_position() {
                result.valid_fields |= abi::WINDOW_RESULT_POSITION;
                result.x = position.x;
                result.y = position.y;
            }
            if let Some(visible) = native.is_visible() {
                result.valid_fields |= abi::WINDOW_RESULT_VISIBILITY;
                result.visible = u32::from(visible);
            }
            if let Some(minimized) = native.is_minimized() {
                result.valid_fields |= abi::WINDOW_RESULT_MINIMIZED;
                result.minimized = u32::from(minimized);
            }
            Ok(acknowledge_window_command(command, result, true))
        })
        .or_else(|| {
            super::is_headless_live().then(|| {
                let size = window.window().size();
                let mut result = WindowOutcome {
                    valid_fields: abi::WINDOW_RESULT_SIZE | abi::WINDOW_RESULT_VISIBILITY,
                    width: size.width,
                    height: size.height,
                    visible: 1,
                    ..WindowOutcome::default()
                };
                result.fullscreen = abi::FULLSCREEN_WINDOWED;
                Ok(acknowledge_window_command(command, result, true))
            })
        })
        .ok_or_else(|| "SHINKI_EMU_HOST_WINDOW_UNAVAILABLE".to_owned())?
}

pub(super) fn set_game_fullscreen(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    fullscreen: bool,
) -> Result<(), String> {
    use slint::ComponentHandle;
    #[cfg(target_os = "android")]
    crate::platform::android::set_game_window(true, fullscreen)?;
    window.window().set_fullscreen(fullscreen);
    window.global::<Session>().set_fullscreen(fullscreen);
    Ok(())
}

#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(super) use execute_activity as execute;

/// The OS owns the activity window. Keep reporting the host's actual surface and mode.
#[cfg(any(test, target_os = "android", target_env = "ohos"))]
pub(super) fn execute_activity(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    pointer: &std::rc::Rc<std::cell::RefCell<super::pointer::HostPointer>>,
    command: &crate::window_service::WindowCommand,
) -> Result<WindowOutcome, String> {
    use slint::ComponentHandle;
    let native = window.window();
    match command {
        WindowCommand::Icon(_) => warn_ignored("icon", "the app surface has no per-window icon"),
        WindowCommand::Size { .. } => warn_ignored("size", "the system owns the app surface size"),
        WindowCommand::Position { .. } => {
            warn_ignored("position", "the system positions the app surface")
        }
        WindowCommand::Visibility(_) => {
            warn_ignored("visibility", "the activity lifecycle controls visibility")
        }
        WindowCommand::Minimized(_) => {
            warn_ignored("minimize", "the activity lifecycle controls minimization")
        }
        WindowCommand::Pointer(request) => {
            super::pointer::HostPointer::apply(pointer, window, request.clone())?
        }
        WindowCommand::Title(title) => {
            window.global::<Session>().set_title(title.as_str().into());
        }
        WindowCommand::Fullscreen { mode, .. } => match *mode {
            abi::FULLSCREEN_WINDOWED => set_game_fullscreen(window, false)?,
            abi::FULLSCREEN_BORDERLESS => set_game_fullscreen(window, true)?,
            abi::FULLSCREEN_EXCLUSIVE => warn_ignored(
                "exclusive_fullscreen",
                "the app surface has no exclusive fullscreen mode",
            ),
            _ => return Err("SHINKI_EMU_WINDOW_FULLSCREEN".into()),
        },
        WindowCommand::QueryState => {}
    }
    let size = native.size();
    let result = WindowOutcome {
        valid_fields: abi::WINDOW_RESULT_SIZE
            | abi::WINDOW_RESULT_MODE
            | abi::WINDOW_RESULT_MINIMIZED,
        width: size.width,
        height: size.height,
        fullscreen: if native.is_fullscreen() {
            abi::FULLSCREEN_BORDERLESS
        } else {
            abi::FULLSCREEN_WINDOWED
        },
        minimized: u32::from(native.is_minimized()),
        ..WindowOutcome::default()
    };
    #[cfg(target_env = "ohos")]
    let surface_visible = crate::platform::ohos::lifecycle_state().1;
    #[cfg(not(target_env = "ohos"))]
    let surface_visible = true;
    Ok(acknowledge_window_command(command, result, surface_visible))
}

#[cfg(test)]
mod tests {
    use shinki_emu_render::HostWake;
    use super::*;
    use crate::{
        modal_service::ModalBridge,
        window_service::{WindowBridge, WindowOutcome},
    };
    use shinki_emu_abi as abi;
    use shinki_emu_manager_ui_slint::SlintManagerAdapter;
    use slint::{
        ComponentHandle, PhysicalSize, PlatformError,
        platform::{
            Platform, WindowAdapter,
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
        },
    };
    use std::{
        rc::Rc,
        sync::{Arc, mpsc},
        time::Duration,
    };

    struct SoftwarePlatform(Rc<MinimalSoftwareWindow>);

    impl Platform for SoftwarePlatform {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
            Ok(self.0.clone())
        }
    }

    fn raw(kind: u32) -> abi::WindowRequest {
        let mut request: abi::WindowRequest = unsafe { std::mem::zeroed() };
        request.kind = kind;
        request.session_epoch = 1;
        request.context_epoch = 1;
        request.request_id = 1;
        request
    }

    fn call(bridge: &WindowBridge, request: &abi::WindowRequest) -> (abi::Status, WindowOutcome) {
        let sink = bridge.sink();
        let mut result: abi::WindowResult = unsafe { std::mem::zeroed() };
        let status = unsafe {
            sink.request.unwrap()(
                sink.context,
                request,
                &mut result,
                &mut abi::Error::default(),
            )
        };
        (
            status,
            WindowOutcome {
                valid_fields: result.valid_fields,
                width: result.width,
                height: result.height,
                fullscreen: result.fullscreen,
                x: result.x,
                y: result.y,
                visible: result.visible,
                minimized: result.minimized,
                ..WindowOutcome::default()
            },
        )
    }

    #[test]
    fn unsupported_activity_requests_keep_actual_window_state() {
        let _logging = tracing::subscriber::set_default(
            tracing_subscriber::fmt()
                .with_test_writer()
                .with_max_level(tracing::Level::WARN)
                .without_time()
                .finish(),
        );
        let software = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(SoftwarePlatform(software.clone()))).unwrap();
        let adapter = Rc::new(SlintManagerAdapter::new().unwrap());
        let pointer = super::super::pointer::HostPointer::install(&adapter);
        let window = adapter.window();
        let actual = PhysicalSize::new(900, 600);
        software.set_size(actual);

        let (sender, wakes) = mpsc::channel();
        let wake: HostWake = Arc::new(move || {
            let _ = sender.send(());
        });
        let bridge = WindowBridge::new(1, ModalBridge::new(1, wake.clone()).unwrap(), wake);
        let dispatch = |kind| {
            let worker_bridge = bridge.clone();
            let worker = std::thread::spawn(move || {
                let mut request = raw(kind);
                if kind == abi::WINDOW_ICON {
                    request.width = 1;
                    request.height = 1;
                    request.pixels = abi::Bytes::new(&[255, 0, 0, 255]);
                } else {
                    request.width = 320;
                    request.height = 240;
                }
                request.flags = match kind {
                    abi::WINDOW_FULLSCREEN => abi::FULLSCREEN_EXCLUSIVE,
                    abi::WINDOW_MINIMIZED => 1,
                    _ => 0,
                };
                request.x = 80;
                request.y = 40;
                call(&worker_bridge, &request)
            });
            wakes.recv_timeout(Duration::from_secs(5)).unwrap();
            let presentation = bridge.take().unwrap();
            let response = execute_activity(window, &pointer, &presentation.command);
            bridge.respond(&presentation, response).unwrap();
            worker.join().unwrap()
        };

        let (status, before) = dispatch(abi::WINDOW_QUERY_STATE);
        assert_eq!(status, abi::OK);
        assert_eq!(
            before.valid_fields,
            abi::WINDOW_RESULT_SIZE | abi::WINDOW_RESULT_MODE | abi::WINDOW_RESULT_MINIMIZED,
        );
        for kind in [
            abi::WINDOW_ICON,
            abi::WINDOW_SIZE,
            abi::WINDOW_POSITION,
            abi::WINDOW_VISIBILITY,
            abi::WINDOW_MINIMIZED,
            abi::WINDOW_FULLSCREEN,
        ] {
            let (status, after) = dispatch(kind);
            assert_eq!(status, abi::OK);
            assert_eq!(window.window().size(), actual);
            assert_eq!((after.width, after.height), (actual.width, actual.height));
            let expected_fields = before.valid_fields
                | match kind {
                    abi::WINDOW_POSITION => abi::WINDOW_RESULT_POSITION,
                    abi::WINDOW_VISIBILITY => abi::WINDOW_RESULT_VISIBILITY,
                    _ => 0,
                };
            assert_eq!(after.valid_fields, expected_fields);
            assert_eq!((after.x, after.y), (0, 0));
            if kind == abi::WINDOW_VISIBILITY {
                #[cfg(not(target_env = "ohos"))]
                assert_eq!(after.visible, 1);
            }
            assert_eq!(after.fullscreen, before.fullscreen);
            assert_eq!(after.minimized, before.minimized);
        }

        let mut invalid_icon = raw(abi::WINDOW_ICON);
        invalid_icon.width = 1;
        invalid_icon.height = 1;
        invalid_icon.pixels = abi::Bytes::new(&[255, 0, 0]);
        assert_eq!(call(&bridge, &invalid_icon).0, abi::INVALID_ARGUMENT);
        assert_eq!(call(&bridge, &raw(abi::WINDOW_SIZE)).0, abi::UNSUPPORTED);
        assert_eq!(call(&bridge, &raw(u32::MAX)).0, abi::UNSUPPORTED);
        assert!(wakes.try_recv().is_err());

        let worker_bridge = bridge.clone();
        let worker = std::thread::spawn(move || {
            let mut request = raw(abi::WINDOW_SIZE);
            request.width = 320;
            request.height = 240;
            call(&worker_bridge, &request).0
        });
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();
        let presentation = bridge.take().unwrap();
        let sink = bridge.sink();
        unsafe { sink.invalidate.unwrap()(sink.context, 1, 2) };
        assert_eq!(worker.join().unwrap(), abi::CANCELLED);
        assert!(bridge.respond(&presentation, Ok(before)).is_err());
        assert_eq!(window.window().size(), actual);
        bridge.close();
    }

    /// Cursor warps must not cost the script a UI round trip: the game's
    /// cursor-follow animation sends one per frame, and waiting for the UI
    /// thread to apply each step is what made the glide stutter.
    #[test]
    fn cursor_requests_are_acknowledged_without_waiting_for_the_ui_thread() {
        let (sender, wakes) = mpsc::channel();
        let wake: HostWake = Arc::new(move || {
            let _ = sender.send(());
        });
        let bridge = WindowBridge::new(1, ModalBridge::new(1, wake.clone()).unwrap(), wake);
        let pointer = |flags: u32, x: i32, y: i32, id: u64| {
            let mut request = raw(abi::WINDOW_POINTER);
            request.flags = flags;
            request.x = x;
            request.y = y;
            request.request_id = id;
            request
        };

        // A visibility request, then three animation steps, all with no UI
        // consumer in between.
        assert_eq!(
            call(
                &bridge,
                &pointer(abi::POINTER_SET_VISIBILITY, 0, 0, 1)
            )
            .0,
            abi::OK
        );
        for (index, (x, y)) in [(10, 20), (30, 40), (50, 60)].into_iter().enumerate() {
            assert_eq!(
                call(
                    &bridge,
                    &pointer(abi::POINTER_SET_X | abi::POINTER_SET_Y, x, y, index as u64 + 2)
                )
                .0,
                abi::OK,
                "a cursor warp must return without waiting for the host"
            );
        }

        let delivered = std::iter::from_fn(|| bridge.take()).collect::<Vec<_>>();
        assert_eq!(delivered.len(), 1, "cursor requests coalesce into one");
        match &delivered[0].command {
            WindowCommand::Pointer(request) => {
                assert_eq!(
                    (request.logical_x, request.logical_y),
                    (Some(50), Some(60)),
                    "the newest position wins"
                );
                assert_eq!(
                    request.visible,
                    Some(false),
                    "the earlier visibility request must not be dropped"
                );
            }
            other => panic!("expected a pointer command, got {other:?}"),
        }
        bridge.close();
    }

    /// A queued cursor request must survive a blocking command draining first.
    #[test]
    fn draining_a_blocking_command_keeps_the_queued_cursor_request() {
        let (sender, wakes) = mpsc::channel();
        let wake: HostWake = Arc::new(move || {
            let _ = sender.send(());
        });
        let bridge = WindowBridge::new(1, ModalBridge::new(1, wake.clone()).unwrap(), wake);

        let mut warp = raw(abi::WINDOW_POINTER);
        warp.flags = abi::POINTER_SET_X | abi::POINTER_SET_Y;
        warp.x = 120;
        warp.y = 80;
        warp.request_id = 1;
        assert_eq!(call(&bridge, &warp).0, abi::OK);
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();

        let blocking_bridge = bridge.clone();
        let worker = std::thread::spawn(move || {
            let mut request = raw(abi::WINDOW_SIZE);
            request.width = 320;
            request.height = 240;
            request.request_id = 2;
            call(&blocking_bridge, &request).0
        });
        wakes.recv_timeout(Duration::from_secs(5)).unwrap();

        let first = bridge.take().expect("the answerable command comes first");
        assert!(matches!(first.command, WindowCommand::Size { .. }));
        let second = bridge.take().expect("the cursor request must survive");
        assert!(matches!(second.command, WindowCommand::Pointer(_)));

        bridge.respond(&first, Ok(WindowOutcome::default())).unwrap();
        assert_eq!(worker.join().unwrap(), abi::OK);
        bridge.close();
    }

    #[cfg(not(any(target_os = "android", target_env = "ohos")))]
    #[test]
    fn wayland_only_ignores_actions_the_compositor_does_not_allow() {
        use std::ptr::NonNull;
        use winit::raw_window_handle::WaylandWindowHandle;

        let handle = Some(RawWindowHandle::Wayland(WaylandWindowHandle::new(
            NonNull::dangling(),
        )));
        for command in [
            WindowCommand::Position { x: 5, y: 5 },
            WindowCommand::Visibility(false),
            WindowCommand::Minimized(false),
            WindowCommand::Fullscreen {
                mode: abi::FULLSCREEN_EXCLUSIVE,
                width: 800,
                height: 600,
            },
        ] {
            assert!(unsupported_winit_operation(handle, &command).is_some());
        }
        for command in [
            WindowCommand::QueryState,
            WindowCommand::Minimized(true),
            WindowCommand::Size {
                width: 800,
                height: 600,
            },
            WindowCommand::Fullscreen {
                mode: abi::FULLSCREEN_BORDERLESS,
                width: 0,
                height: 0,
            },
        ] {
            assert_eq!(unsupported_winit_operation(handle, &command), None);
        }
    }

    #[test]
    fn mutating_command_defaults_never_replace_observed_state() {
        let command = WindowCommand::Position { x: 80, y: 40 };
        let observed = WindowOutcome {
            valid_fields: abi::WINDOW_RESULT_POSITION,
            x: 7,
            y: 9,
            ..WindowOutcome::default()
        };
        let response = acknowledge_window_command(&command, observed, true);
        assert_eq!((response.x, response.y), (7, 9));

        let response = acknowledge_window_command(
            &WindowCommand::Minimized(true),
            WindowOutcome::default(),
            true,
        );
        assert_eq!(response.valid_fields, abi::WINDOW_RESULT_MINIMIZED);
        assert_eq!(response.minimized, 0);
    }
}
