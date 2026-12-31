use std::{cell::RefCell, rc::Rc};

use shinki_emu_manager_core::model::WindowState;
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use shinki_emu_manager_core::model::{FamilyEvent, KeyCode, KeyModifiers, KeyState};
use shinki_emu_manager_ui_slint::{App, ManagerWindow, SlintManagerAdapter, report_error};
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use shinki_emu_manager_ui_slint::{GameSettings, ManagerViewModel, Settings};
use slint::ComponentHandle;
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use slint::winit_030::{EventResult, WinitWindowAccessor};
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
use winit::event::{ElementState, WindowEvent};

use super::ManagerController;
use crate::gamepad::GameInputPump;

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
pub(super) fn system_theme(window: &slint::Window) -> Result<bool, String> {
    window
        .with_winit_window(|window| window.theme())
        .flatten()
        .map(|theme| theme == winit::window::Theme::Dark)
        .ok_or_else(|| "SHINKI_EMU_SYSTEM_THEME_UNAVAILABLE".into())
}

/// Android reports dark mode through the activity configuration.
#[cfg(target_os = "android")]
pub(super) fn system_theme(_window: &slint::Window) -> Result<bool, String> {
    let app = crate::platform::android::app()?;
    Ok(app.config().ui_mode_night() == ndk::configuration::UiModeNight::Yes)
}

/// The ArkTS shell forwards the ability's color mode.
#[cfg(target_env = "ohos")]
pub(super) fn system_theme(_window: &slint::Window) -> Result<bool, String> {
    Ok(crate::platform::ohos::system_dark())
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
pub(super) fn current_window_state(window: &slint::Window) -> Result<WindowState, String> {
    static MISSING_VISIBILITY: std::sync::Once = std::sync::Once::new();
    window
        .with_winit_window(|window| {
            let size = window.inner_size();
            let visible = window.is_visible().unwrap_or_else(|| {
                MISSING_VISIBILITY.call_once(|| {
                    super::window_commands::warn_ignored(
                        "query_visibility",
                        "the window backend does not report visibility; using window lifecycle events",
                    );
                });
                true
            });
            WindowState {
                width: size.width,
                height: size.height,
                scale_factor: window.scale_factor(),
                focused: window.has_focus(),
                visible,
                suspended: window.is_minimized() == Some(true),
            }
        })
        .or_else(|| {
            super::is_headless_live().then(|| {
                let size = window.size();
                WindowState {
                    width: size.width,
                    height: size.height,
                    scale_factor: f64::from(window.scale_factor()).max(1.0),
                    focused: true,
                    visible: true,
                    suspended: false,
                }
            })
        })
        .ok_or_else(|| "SHINKI_EMU_WINDOW_UNAVAILABLE".to_owned())
}

#[cfg(any(target_os = "android", test))]
pub(super) fn android_resize_cover(
    native: slint::PhysicalSize,
    layout: slint::LogicalSize,
    scale: f32,
) -> Option<slint::LogicalSize> {
    if !scale.is_finite() || scale <= 0.0 {
        return Some(layout);
    }
    let ready = layout_matches_surface(native, layout, f64::from(scale));
    let native = native.to_logical(scale);
    (!ready).then_some(slint::LogicalSize::new(
        layout.width.max(native.width),
        layout.height.max(native.height),
    ))
}

fn layout_matches_surface(
    native: slint::PhysicalSize,
    layout: slint::LogicalSize,
    scale: f64,
) -> bool {
    scale.is_finite()
        && scale > 0.0
        && native.width > 0
        && native.height > 0
        && (f64::from(layout.width) * scale - f64::from(native.width)).abs() <= 1.0
        && (f64::from(layout.height) * scale - f64::from(native.height)).abs() <= 1.0
}

fn physical_game_viewport(
    native: slint::PhysicalSize,
    layout: slint::LogicalSize,
    viewport: slint::LogicalSize,
    scale: f64,
) -> Option<(u32, u32)> {
    if !layout_matches_surface(native, layout, scale) {
        return None;
    }
    let width = ((f64::from(viewport.width) * scale).round() as u32).min(native.width);
    let height = ((f64::from(viewport.height) * scale).round() as u32).min(native.height);
    (width > 0 && height > 0).then_some((width, height))
}

/// Winit reports the current monitor's nominal period. This is an estimate
/// for render pacing, not a display presentation timestamp.
pub(super) fn estimated_refresh_period_ns(_window: &slint::Window) -> u64 {
    #[cfg(not(any(target_os = "android", target_env = "ohos")))]
    {
        return _window
            .with_winit_window(|window| {
                window
                    .current_monitor()
                    .and_then(|monitor| monitor.refresh_rate_millihertz())
            })
            .flatten()
            .filter(|rate| *rate > 0)
            .map_or(0, |rate| 1_000_000_000_000 / u64::from(rate));
    }
    #[cfg(any(target_os = "android", target_env = "ohos"))]
    0
}

pub(super) fn game_viewport_pixels(
    window: &ManagerWindow,
    state: WindowState,
) -> Option<(u32, u32)> {
    physical_game_viewport(
        slint::PhysicalSize::new(state.width, state.height),
        slint::LogicalSize::new(window.get_layout_width(), window.get_layout_height()),
        slint::LogicalSize::new(
            window.get_game_viewport_width(),
            window.get_game_viewport_height(),
        ),
        f64::from(window.window().scale_factor()),
    )
}

pub(super) fn sync_game_window(
    window: &ManagerWindow,
    controller: &mut impl ManagerController,
    state: WindowState,
) -> Result<(), String> {
    let viewport = game_viewport_pixels(window, state);
    controller.set_window_state(state)?;
    controller.set_game_viewport(viewport);
    Ok(())
}

#[cfg(target_os = "android")]
pub(super) fn prepare_android_frame(window: &shinki_emu_manager_ui_slint::ManagerWindow) -> bool {
    let cover = android_resize_cover(
        window.window().size(),
        slint::LogicalSize::new(window.get_layout_width(), window.get_layout_height()),
        window.window().scale_factor(),
    );
    let (width, height) = cover.map_or((0.0, 0.0), |size| (size.width, size.height));
    if window.get_android_resize_cover_width() != width {
        window.set_android_resize_cover_width(width);
    }
    if window.get_android_resize_cover_height() != height {
        window.set_android_resize_cover_height(height);
    }
    cover.is_none()
}

/// The activity surface is never hidden by the Manager, so it stays visible;
/// a paused activity or minimized window suspends the game instead.
#[cfg(target_os = "android")]
pub(super) fn current_window_state(window: &slint::Window) -> Result<WindowState, String> {
    let (focused, resumed) = crate::platform::android::lifecycle_state();
    let size = window.size();
    Ok(WindowState {
        width: size.width,
        height: size.height,
        scale_factor: f64::from(window.scale_factor()),
        focused,
        visible: true,
        suspended: !resumed || window.is_minimized(),
    })
}

/// The XComponent surface exists only while the page is shown; a backgrounded
/// ability or a destroyed surface suspends the game.
#[cfg(target_env = "ohos")]
pub(super) fn current_window_state(window: &slint::Window) -> Result<WindowState, String> {
    let (foreground, surface) = crate::platform::ohos::lifecycle_state();
    let size = window.size();
    Ok(WindowState {
        width: size.width,
        height: size.height,
        scale_factor: f64::from(window.scale_factor()),
        focused: foreground,
        visible: surface,
        suspended: !foreground || !surface,
    })
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
pub(super) fn install<C: ManagerController>(
    adapter: &Rc<SlintManagerAdapter>,
    controller: Rc<RefCell<C>>,
    pointer: Rc<RefCell<super::pointer::HostPointer>>,
    gamepad: Rc<RefCell<GameInputPump>>,
) {
    let weak = adapter.window().as_weak();
    let weak_adapter = Rc::downgrade(adapter);
    let mut modifiers = KeyModifiers {
        shift: false,
        control: false,
        alt: false,
        super_key: false,
    };
    let mut occluded = false;
    // Capture before Slint folds multiple fingers into a single mouse stream.
    let mut fingers = std::collections::HashMap::new();
    let mut next_finger = 0i32;
    adapter
        .window()
        .window()
        .on_winit_window_event(move |native_window, event| {
            let Some(window) = weak.upgrade() else {
                return EventResult::Propagate;
            };
            let settings = window.global::<Settings>();
            if settings.get_listening()
                && let WindowEvent::KeyboardInput { event, .. } = event
            {
                if event.state == ElementState::Pressed && !event.repeat
                    && let winit::keyboard::PhysicalKey::Code(key) = event.physical_key
                    && let Some(name) = family_key(key).and_then(shinki_emu_manager_core::input_key_name)
                {
                    settings.set_detected_input(format!("key.{name}").into());
                }
                return EventResult::PreventDefault;
            }
            let target = capture_target(&window);
            match sync_capture(&controller, target.as_ref()) {
                Ok(Some(model)) => super::apply_model(&weak_adapter, &model),
                Ok(None) => {}
                Err(error) => {
                    clear_capture(&window);
                    report_error(&window, &error);
                }
            }
            if let (Some(target), WindowEvent::KeyboardInput { event, .. }) = (&target, event) {
                if event.state == ElementState::Pressed && !event.repeat {
                    let code = match event.physical_key {
                        winit::keyboard::PhysicalKey::Code(code) => family_key(code),
                        winit::keyboard::PhysicalKey::Unidentified(_) => None,
                    };
                    let result = controller
                        .borrow_mut()
                        .capture_key(code.unwrap_or(KeyCode::Unknown))
                        .and_then(|model| {
                            let mapping = controller.borrow().input_mapping();
                            gamepad.borrow_mut().set_mapping(mapping)?;
                            Ok(model)
                        });
                    match result {
                        Ok(model) => super::apply_model(&weak_adapter, &model),
                        Err(error) => report_error(&window, &error),
                    }
                    let hint = controller
                        .borrow()
                        .key_capture()
                        .map(|state| slint::SharedString::from(state.hint));
                    match hint {
                        Some(hint) if target.game_id.is_some() => {
                            window.global::<GameSettings>().set_capture_hint(hint)
                        }
                        Some(hint) => window.global::<Settings>().set_capture_hint(hint),
                        None => clear_capture(&window),
                    }
                }
                // Every key, Esc included, is a binding candidate rather than a UI shortcut.
                return EventResult::PreventDefault;
            }
            let input_active = super::session_input_open(&window);
            if matches!(event, WindowEvent::Focused(false)) {
                fingers.clear();
                window.global::<shinki_emu_manager_ui_slint::Session>()
                    .invoke_pad_contact(-1,0,3,0.,0.,0.);
            }
            if let WindowEvent::Touch(touch) = event {
                use slint::Model;
                use winit::event::TouchPhase::*;
                let session = window.global::<shinki_emu_manager_ui_slint::Session>();
                let point = touch
                    .location
                    .to_logical::<f32>(f64::from(native_window.scale_factor()));
                let (x, y) = (point.x, point.y);
                let key = (touch.device_id, touch.id);
                if touch.phase == Started
                    && input_active
                    && session.get_native_touch()
                    && !session.get_editing_controls()
                {
                    let (w, h) = (
                        window.get_game_viewport_width(),
                        window.get_game_viewport_height(),
                    );
                    let corner = window.get_menu_corner();
                    if y >= corner || x <= w - corner {
                        let keys = session.get_virtual_keys();
                        let pad = if session.get_pad_visible() {
                            (0..keys.row_count()).rev().find_map(|i| {
                                let k = keys.row_data(i)?;
                                let size = k.size.min(w).min(h);
                                let (left, top) = (k.x * (w - size), k.y * (h - size));
                                ((left..left+size).contains(&x) && (top..top+size).contains(&y))
                                    .then_some((i as i32,left,top,size))
                            })
                        } else { None };
                        next_finger = next_finger.wrapping_sub(1);
                        fingers.insert(key, (next_finger, pad));
                    }
                }
                if let Some(&(id, pad)) = fingers.get(&key) {
                    let phase = match touch.phase {
                        Started => 0,
                        Moved => 1,
                        Ended => 2,
                        Cancelled => 3,
                    };
                    if phase >= 2 {
                        fingers.remove(&key);
                    }
                    if let Some((index,left,top,size))=pad {
                        session.invoke_pad_contact(index,id,phase,x-left,y-top,size);
                    } else {
                        session.invoke_contact(id, phase, x, y, 1);
                    }
                    return EventResult::PreventDefault;
                }
            }
            super::pointer::HostPointer::observe(&pointer, &window, event);
            let mut consumed = false;
            let keyboard = matches!(event, WindowEvent::KeyboardInput { .. });
            let result = match event {
                WindowEvent::ThemeChanged(_) => {
                    if let Ok(dark) = system_theme(native_window) {
                        window.global::<App>().set_system_dark(dark);
                    }
                    Ok(())
                }
                WindowEvent::Focused(focused) => {
                    current_window_state(native_window).and_then(|mut state| {
                        state.suspended |= occluded;
                        state.focused = *focused;
                        sync_game_window(&window, &mut *controller.borrow_mut(), state)
                    })
                }
                WindowEvent::Resized(_)
                | WindowEvent::Occluded(_)
                | WindowEvent::ScaleFactorChanged { .. } => current_window_state(native_window)
                    .and_then(|mut state| {
                        if let WindowEvent::Occluded(value) = event {
                            occluded = *value;
                        }
                        state.suspended |= occluded;
                        sync_game_window(&window, &mut *controller.borrow_mut(), state)
                    }),
                WindowEvent::ModifiersChanged(value) => {
                    let state = value.state();
                    modifiers = KeyModifiers {
                        shift: state.shift_key(),
                        control: state.control_key(),
                        alt: state.alt_key(),
                        super_key: state.super_key(),
                    };
                    Ok(())
                }
                WindowEvent::KeyboardInput { event, .. } if input_active => {
                    if let winit::keyboard::PhysicalKey::Code(code) = event.physical_key {
                        if let Some(code) = family_key(code) {
                            consumed = true;
                            controller.borrow_mut().physical_event(FamilyEvent::Key {
                                logical: match &event.logical_key {
                                    winit::keyboard::Key::Character(text) => Some(text.to_string()),
                                    _ => None,
                                },
                                code,
                                modifiers,
                                state: match (event.state, event.repeat) {
                                    (ElementState::Released, _) => KeyState::Released,
                                    (ElementState::Pressed, true) => KeyState::Repeated,
                                    (ElementState::Pressed, false) => KeyState::Pressed,
                                },
                            })
                        } else {
                            Ok(())
                        }
                    } else {
                        Ok(())
                    }
                }
                _ => Ok(()),
            };
            if let Err(error) = result {
                if keyboard {
                    super::report_input_error(&window, &error);
                } else if controller.borrow().is_game_active() {
                    super::terminate_game(&controller, &weak_adapter, &window, error);
                } else {
                    report_error(&window, &error);
                }
            }
            if consumed {
                EventResult::PreventDefault
            } else {
                EventResult::Propagate
            }
        });
}

/// Android forwards activity lifecycle changes from `android_main`'s event
/// listener; OHOS forwards lifecycle and session input from the ArkTS shell
/// and XComponent. Binding key capture still uses desktop winit codes.
#[cfg(any(target_os = "android", target_env = "ohos"))]
pub(super) fn install<C: ManagerController>(
    adapter: &Rc<SlintManagerAdapter>,
    controller: Rc<RefCell<C>>,
    pointer: Rc<RefCell<super::pointer::HostPointer>>,
    _gamepad: Rc<RefCell<GameInputPump>>,
) {
    #[cfg(target_os = "android")]
    use crate::platform::android::{LifecycleEvent, set_lifecycle_handler};
    #[cfg(target_env = "ohos")]
    use crate::platform::ohos::{LifecycleEvent, set_lifecycle_handler};
    let weak_adapter = Rc::downgrade(adapter);
    let weak_controller = Rc::downgrade(&controller);
    let weak_pointer = Rc::downgrade(&pointer);
    #[cfg(target_env = "ohos")]
    {
        let window = adapter.window().as_weak();
        let controller = weak_controller.clone();
        crate::platform::ohos::set_input_handler(move |epoch, event| {
            let (Some(window), Some(controller)) = (window.upgrade(), controller.upgrade()) else {
                return false;
            };
            if !super::session_input_open(&window) {
                return false;
            }
            let result = {
                let mut controller = controller.borrow_mut();
                let Some(active_epoch) = controller.input_session_epoch() else {
                    return false;
                };
                if epoch.is_some_and(|epoch| epoch != active_epoch) {
                    return false;
                }
                controller
                    .physical_event(event)
                    .and_then(|()| controller.flush_game_input())
            };
            if let Err(error) = result {
                super::report_input_error(&window, &error);
            }
            true
        });
    }
    set_lifecycle_handler(Box::new(move |event| {
        let weak_adapter = weak_adapter.clone();
        let weak_controller = weak_controller.clone();
        let weak_pointer = weak_pointer.clone();
        // The listener runs inside the Slint event loop's poll; settle state
        // on the next turn so no UI callback borrows overlap.
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            let (Some(adapter), Some(controller)) =
                (weak_adapter.upgrade(), weak_controller.upgrade())
            else {
                return;
            };
            let window = adapter.window();
            #[cfg(target_os = "android")]
            if event == LifecycleEvent::Resumed(true)
                && let Ok((available, granted)) = crate::platform::android::storage_access()
            {
                let settings = window.global::<shinki_emu_manager_ui_slint::Settings>();
                let changed = settings.get_android_storage_access_available()
                    && settings.get_android_storage_access_granted() != granted;
                settings.set_android_storage_access_available(available);
                settings.set_android_storage_access_granted(granted);
                if changed {
                    match controller.borrow_mut().android_storage_access_changed() {
                        Ok(model) => adapter.apply(&model),
                        Err(error) => report_error(window, &error),
                    }
                }
            }
            if event == LifecycleEvent::ConfigChanged
                && let Ok(dark) = system_theme(window.window())
            {
                window.global::<App>().set_system_dark(dark);
            }
            let result = current_window_state(window.window()).and_then(|state| {
                // Before the first surface exists there is no drawable extent to
                // record; launching queries the state again.
                if (state.width == 0 || state.height == 0) && !controller.borrow().is_game_active()
                {
                    return Ok(());
                }
                sync_game_window(window, &mut *controller.borrow_mut(), state)
            });
            if let Err(error) = result {
                if controller.borrow().is_game_active() {
                    super::terminate_game(&controller, &weak_adapter, window, error);
                } else {
                    report_error(window, &error);
                }
            }
            if let Some(pointer) = weak_pointer.upgrade() {
                super::pointer::HostPointer::synchronize(&pointer, window);
            }
        });
    }));
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn family_key(code: winit::keyboard::KeyCode) -> Option<KeyCode> {
    use winit::keyboard::KeyCode as W;
    Some(match code {
        W::KeyA => KeyCode::A,
        W::KeyB => KeyCode::B,
        W::KeyC => KeyCode::C,
        W::KeyD => KeyCode::D,
        W::KeyE => KeyCode::E,
        W::KeyF => KeyCode::F,
        W::KeyG => KeyCode::G,
        W::KeyH => KeyCode::H,
        W::KeyI => KeyCode::I,
        W::KeyJ => KeyCode::J,
        W::KeyK => KeyCode::K,
        W::KeyL => KeyCode::L,
        W::KeyM => KeyCode::M,
        W::KeyN => KeyCode::N,
        W::KeyO => KeyCode::O,
        W::KeyP => KeyCode::P,
        W::KeyQ => KeyCode::Q,
        W::KeyR => KeyCode::R,
        W::KeyS => KeyCode::S,
        W::KeyT => KeyCode::T,
        W::KeyU => KeyCode::U,
        W::KeyV => KeyCode::V,
        W::KeyW => KeyCode::W,
        W::KeyX => KeyCode::X,
        W::KeyY => KeyCode::Y,
        W::KeyZ => KeyCode::Z,
        W::Digit0 => KeyCode::Digit0,
        W::Digit1 => KeyCode::Digit1,
        W::Digit2 => KeyCode::Digit2,
        W::Digit3 => KeyCode::Digit3,
        W::Digit4 => KeyCode::Digit4,
        W::Digit5 => KeyCode::Digit5,
        W::Digit6 => KeyCode::Digit6,
        W::Digit7 => KeyCode::Digit7,
        W::Digit8 => KeyCode::Digit8,
        W::Digit9 => KeyCode::Digit9,
        W::Escape => KeyCode::Escape,
        W::Enter => KeyCode::Enter,
        W::Tab => KeyCode::Tab,
        W::Backspace => KeyCode::Backspace,
        W::Space => KeyCode::Space,
        W::Insert => KeyCode::Insert,
        W::Delete => KeyCode::Delete,
        W::Home => KeyCode::Home,
        W::End => KeyCode::End,
        W::PageUp => KeyCode::PageUp,
        W::PageDown => KeyCode::PageDown,
        W::ArrowLeft => KeyCode::ArrowLeft,
        W::ArrowRight => KeyCode::ArrowRight,
        W::ArrowUp => KeyCode::ArrowUp,
        W::ArrowDown => KeyCode::ArrowDown,
        W::ControlLeft => KeyCode::ControlLeft,
        W::ControlRight => KeyCode::ControlRight,
        W::ShiftLeft => KeyCode::ShiftLeft,
        W::ShiftRight => KeyCode::ShiftRight,
        W::AltLeft => KeyCode::AltLeft,
        W::AltRight => KeyCode::AltRight,
        W::F1 => KeyCode::F1,
        W::F2 => KeyCode::F2,
        W::F3 => KeyCode::F3,
        W::F4 => KeyCode::F4,
        W::F5 => KeyCode::F5,
        W::F6 => KeyCode::F6,
        W::F7 => KeyCode::F7,
        W::F8 => KeyCode::F8,
        W::F9 => KeyCode::F9,
        W::F10 => KeyCode::F10,
        W::F11 => KeyCode::F11,
        W::F12 => KeyCode::F12,
        W::Numpad0 => KeyCode::Numpad0,
        W::Numpad1 => KeyCode::Numpad1,
        W::Numpad2 => KeyCode::Numpad2,
        W::Numpad3 => KeyCode::Numpad3,
        W::Numpad4 => KeyCode::Numpad4,
        W::Numpad5 => KeyCode::Numpad5,
        W::Numpad6 => KeyCode::Numpad6,
        W::Numpad7 => KeyCode::Numpad7,
        W::Numpad8 => KeyCode::Numpad8,
        W::Numpad9 => KeyCode::Numpad9,
        W::NumpadEnter => KeyCode::NumpadEnter,
        W::NumpadAdd => KeyCode::NumpadAdd,
        W::NumpadSubtract => KeyCode::NumpadSubtract,
        W::NumpadMultiply => KeyCode::NumpadMultiply,
        W::NumpadDivide => KeyCode::NumpadDivide,
        W::Minus => KeyCode::Minus,
        W::Equal => KeyCode::Equals,
        W::Comma => KeyCode::Comma,
        W::Period => KeyCode::Period,
        W::Slash => KeyCode::Slash,
        W::Semicolon => KeyCode::Semicolon,
        W::Quote => KeyCode::Apostrophe,
        W::BracketLeft => KeyCode::BracketLeft,
        W::BracketRight => KeyCode::BracketRight,
        W::Backslash => KeyCode::Backslash,
        W::Backquote => KeyCode::Grave,
        _ => return None,
    })
}

/// The binding row Slint is capturing for; per-game when the game settings page owns it.
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
struct CaptureTarget {
    button: slint::SharedString,
    game_id: Option<slint::SharedString>,
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn capture_target(window: &ManagerWindow) -> Option<CaptureTarget> {
    let game = window.global::<GameSettings>();
    let button = game.get_capture_button();
    if !button.is_empty() {
        return Some(CaptureTarget {
            button,
            game_id: Some(game.get_game_id()),
        });
    }
    let button = window.global::<Settings>().get_capture_button();
    (!button.is_empty()).then_some(CaptureTarget {
        button,
        game_id: None,
    })
}

/// Mirror Slint's capture row (started, moved or cancelled by the UI) into the controller.
#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn sync_capture<C: ManagerController>(
    controller: &RefCell<C>,
    target: Option<&CaptureTarget>,
) -> Result<Option<ManagerViewModel>, String> {
    let current = controller.borrow();
    let same = match (current.key_capture(), target) {
        (None, None) => true,
        (Some(state), Some(target)) => {
            state.button == target.button.as_str() && state.game_id == target.game_id.as_deref()
        }
        _ => false,
    };
    drop(current);
    if same {
        return Ok(None);
    }
    let mut controller = controller.borrow_mut();
    match target {
        Some(target) => controller
            .begin_key_capture(target.button.as_str(), target.game_id.as_deref())
            .map(Some),
        None => controller.cancel_key_capture().map(Some),
    }
}

#[cfg(not(any(target_os = "android", target_env = "ohos")))]
fn clear_capture(window: &ManagerWindow) {
    let game = window.global::<GameSettings>();
    game.set_capture_button("".into());
    game.set_capture_hint("".into());
    let settings = window.global::<Settings>();
    settings.set_capture_button("".into());
    settings.set_capture_hint("".into());
}

#[cfg(test)]
mod viewport_tests {
    use super::*;

    #[test]
    fn game_safe_area_is_converted_to_physical_pixels_once() {
        assert_eq!(
            physical_game_viewport(
                slint::PhysicalSize::new(2400, 1080),
                slint::LogicalSize::new(800.0, 360.0),
                slint::LogicalSize::new(776.0, 348.0),
                3.0,
            ),
            Some((2328, 1044))
        );
        assert_eq!(
            physical_game_viewport(
                slint::PhysicalSize::new(2000, 1000),
                slint::LogicalSize::new(1600.0, 800.0),
                slint::LogicalSize::new(1600.0, 800.0),
                1.25,
            ),
            Some((2000, 1000))
        );
    }

    #[test]
    fn old_layout_cannot_supply_the_rotated_viewport() {
        assert_eq!(
            physical_game_viewport(
                slint::PhysicalSize::new(2400, 1080),
                slint::LogicalSize::new(360.0, 800.0),
                slint::LogicalSize::new(360.0, 776.0),
                3.0,
            ),
            None
        );
    }
}
