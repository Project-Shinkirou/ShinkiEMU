use super::*;
use shinki_emu_manager_ui_slint::tr;

fn input_time() -> u64 {
    static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ORIGIN
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u64
}

// An OS resume cannot override an open menu, and closing a menu cannot
// revive a minimized window. Only send transitions to the core.
fn suspension_change(old_os: bool, old_menu: bool, os: bool, menu: bool) -> Option<bool> {
    let suspended = os || menu;
    ((old_os || old_menu) != suspended).then_some(suspended)
}

#[derive(PartialEq)]
pub(super) enum Source {
    Physical(KeyCode),
    Mapped(String),
}
impl ShinkiEmuManagerController {
    // Keep platform lifecycle and menu ownership independent. Only their
    // combined transition belongs on the core's input stream.
    pub(super) fn set_menu_suspended(&mut self, open: bool) -> Result<(), String> {
        let open = open
            && self
                .active
                .as_ref()
                .is_some_and(|active| active.opened && active.closing.is_none());
        let os = self.window_state.is_some_and(|state| state.suspended);
        if let Some(suspended) = suspension_change(os, self.menu_suspended, os, open) {
            self.handle_physical_event(FamilyEvent::WindowSuspended { suspended })?;
        }
        self.menu_suspended = open;
        Ok(())
    }

    pub(super) fn update_window_state(&mut self, mut state: WindowState) -> Result<(), String> {
        if state.width == 0 || state.height == 0 {
            // Keep the last drawable extent while the platform surface is
            // suspended; OS visibility remains an independent fact.
            let previous = self.window_state.ok_or("SHINKI_EMU_WINDOW_NOT_DRAWABLE")?;
            state.width = previous.width;
            state.height = previous.height;
            state.suspended = true;
        }
        state.validate().map_err(|error| error.to_string())?;
        if let Some(previous) = self.window_state {
            if (previous.width, previous.height, previous.scale_factor)
                != (state.width, state.height, state.scale_factor)
            {
                self.game_viewport = None;
            }
            if previous.scale_factor != state.scale_factor {
                self.handle_physical_event(FamilyEvent::WindowScale {
                    factor: state.scale_factor,
                })?;
            }
            if previous.focused != state.focused {
                self.handle_physical_event(FamilyEvent::WindowFocused {
                    focused: state.focused,
                })?;
            }
            if previous.visible != state.visible {
                self.handle_physical_event(FamilyEvent::WindowVisibility {
                    visible: state.visible,
                })?;
            }
            if let Some(suspended) = suspension_change(
                previous.suspended,
                self.menu_suspended,
                state.suspended,
                self.menu_suspended,
            ) {
                self.handle_physical_event(FamilyEvent::WindowSuspended { suspended })?;
            }
            if (previous.width, previous.height) != (state.width, state.height) {
                self.handle_physical_event(FamilyEvent::WindowResized {
                    width: state.width,
                    height: state.height,
                })?;
            }
        }
        self.window_state = Some(state);
        Ok(())
    }

    fn frame_point(
        x: f32,
        y: f32,
        info: shinki_emu_manager_core::model::FrameInfo,
    ) -> Result<(f32, f32), String> {
        let viewport = stage_renderer::content_viewport_for_output(
            info.logical_width,
            info.logical_height,
            info.width,
            info.height,
            info.width,
            info.height,
        )?;
        Ok((
            viewport.x as f32 + x * viewport.width as f32 / info.logical_width as f32,
            viewport.y as f32 + y * viewport.height as f32 / info.logical_height as f32,
        ))
    }

    pub(super) fn cancel_contacts(&mut self) {
        let profile = self.input_profile();
        self.pending_events.extend(
            self.contacts
                .cancel(profile, input_time())
                .map(FamilyEvent::Routed),
        );
    }

    pub(super) fn game_contact(
        &mut self,
        mut event: shinki_emu_abi::RoutedInput,
        position: [f32; 2],
    ) -> Result<(), String> {
        let profile = self.input_profile();
        if event.source == 0 && event.code == shinki_emu_abi::CONTACT_CANCEL {
            self.cancel_contacts();
            return self.flush_owner_events();
        }
        if self.pending_events.len() >= shinki_emu_manager_core::model::MAX_INPUT_EVENTS {
            self.flush_owner_events()?;
        }
        if let Some((identity, info)) = self.mailbox.displayed()? {
            let (x, y) = Self::frame_point(event.x as f32, event.y as f32, info)?;
            event.x = x.into();
            event.y = y.into();
            event.displayed = identity.into();
        } else {
            self.cancel_contacts();
            return self.flush_owner_events();
        }
        event.timestamp_us = input_time();
        if let Some(event) = self.contacts.route(profile, event, position) {
            self.pending_events.push(FamilyEvent::Routed(event));
            self.flush_owner_events()?;
        }
        Ok(())
    }

    pub(super) fn handle_physical_event(&mut self, mut event: FamilyEvent) -> Result<(), String> {
        if self
            .active
            .as_ref()
            .is_none_or(|active| active.closing.is_some())
        {
            return Ok(());
        }
        if matches!(
            event,
            FamilyEvent::WindowFocused { focused: false }
                | FamilyEvent::WindowVisibility { visible: false }
                | FamilyEvent::WindowSuspended { suspended: true }
        ) {
            self.release_inputs()?;
        }
        if self.pending_events.len() >= shinki_emu_manager_core::model::MAX_INPUT_EVENTS {
            return Err("SHINKI_EMU_INPUT_QUEUE_FULL".into());
        }
        if let FamilyEvent::Key {
            code,
            state,
            modifiers,
            logical,
        } = &mut event
        {
            let original = *code;
            if let Some(name) = shinki_emu_manager_core::input_key_name(original)
                && let Some(target) = self
                    .session_mapping
                    .as_ref()
                    .and_then(|map| map.remapped(&format!("key.{name}")))
            {
                *code = target;
                *logical = None;
            }
            self.key_modifiers = *modifiers;
            if *code != KeyCode::Unknown
                && *state != KeyState::Repeated
                && self
                    .physical_keys
                    .transition(
                        Source::Physical(original),
                        *code,
                        *state == KeyState::Pressed,
                    )
                    .is_none()
            {
                return Ok(());
            }
        }
        let lifecycle = matches!(
            event,
            FamilyEvent::WindowFocused { .. }
                | FamilyEvent::WindowVisibility { .. }
                | FamilyEvent::WindowSuspended { .. }
        );
        self.pending_events.push(event);
        if lifecycle {
            self.flush_owner_events()?;
        }
        Ok(())
    }
    pub(super) fn set_physical_control(&mut self, control: &str, pressed: bool) {
        if pressed {
            self.held_controls.insert(control.to_owned());
        } else {
            self.held_controls.remove(control);
        }
        match control {
            "shift" | "shift_left" | "shift_right" => self.key_modifiers.shift = pressed,
            "control" | "control_left" | "control_right" => self.key_modifiers.control = pressed,
            "alt" | "alt_left" | "alt_right" => self.key_modifiers.alt = pressed,
            "super" | "super_left" | "super_right" | "meta" => {
                self.key_modifiers.super_key = pressed
            }
            _ => {}
        }
    }

    pub(super) fn game_input(
        &mut self,
        control: &str,
        pressed: bool,
        value: f32,
    ) -> Result<(), String> {
        if self
            .active
            .as_ref()
            .is_none_or(|active| active.closing.is_some())
        {
            return Err("SHINKI_EMU_FAMILY_SESSION_NOT_ACTIVE".into());
        }
        if control == "navigation.back" && self.input_profile().back() {
            return self.handle_physical_event(FamilyEvent::Routed(shinki_emu_abi::RoutedInput {
                kind: shinki_emu_abi::INPUT_BACK,
                timestamp_us: input_time(),
                ..Default::default()
            }));
        }
        let name = control.rsplit_once(':').map_or(control, |(_, name)| name);
        if shinki_emu_manager_core::InputMapping::action_label(name).is_some() {
            if pressed && let Some(active) = &self.active {
                self.registry.extension_action(active.epoch, name)?;
            }
            return Ok(());
        }
        if let Some(target) = self
            .session_mapping
            .as_ref()
            .and_then(|map| map.remap.get(control))
        {
            let destination = format!("mouse.{control}:{target}");
            return self.game_input(&destination, pressed, value);
        }
        if control == "pointer.cancel" {
            for id in ["pointer.primary", "pointer.secondary", "pointer.middle"] {
                if self
                    .session_mapping
                    .as_ref()
                    .is_some_and(|map| map.remap.contains_key(id))
                {
                    self.game_input(id, false, 0.)?;
                }
            }
            let controls = ["pointer.primary", "pointer.secondary", "pointer.middle"];
            let count = controls
                .iter()
                .filter(|&&id| self.held_controls.contains(id))
                .count();
            if self.pending_events.len() + count > shinki_emu_manager_core::model::MAX_INPUT_EVENTS
            {
                return Err("SHINKI_EMU_INPUT_QUEUE_FULL".into());
            }
            let displayed = self.mailbox.displayed_identity()?;
            for id in controls {
                if self.held_controls.remove(id) {
                    self.pending_events.push(FamilyEvent::PointerCancel {
                        button: pointer_button(id).expect("pointer cancel control"),
                        legacy_position: None,
                        displayed,
                    });
                }
            }
            return Ok(());
        }
        if self.pending_events.len() >= shinki_emu_manager_core::model::MAX_INPUT_EVENTS {
            return Err("SHINKI_EMU_INPUT_QUEUE_FULL".into());
        }
        if matches!(control, "stick.x" | "stick.y") {
            if self.active.as_ref().is_some_and(|a| a.direct_pad) && value.is_finite() {
                self.pending_events.push(FamilyEvent::Gamepad {
                    control: if control == "stick.x" { 16 } else { 17 },
                    value: value.clamp(-1., 1.),
                });
            }
            return Ok(());
        }
        if let Some((_, destination)) = control.split_once(':')
            && control.starts_with("pad.")
        {
            let direct = self.active.as_ref().is_some_and(|a| a.direct_pad);
            if let Some(index) = destination.strip_prefix("raw.") {
                if direct {
                    let control = index
                        .parse::<u32>()
                        .map_err(|_| "invalid controller index")?;
                    self.pending_events
                        .push(FamilyEvent::Gamepad { control, value });
                }
                return Ok(());
            }
            if direct {
                return Ok(());
            }
        }
        let mut event = match control {
            "pointer.x" => {
                if !value.is_finite() {
                    return Err("SHINKI_EMU_INPUT_POINTER_INVALID".into());
                }
                self.pointer_position.0 = value;
                FamilyEvent::PointerMove {
                    x: self.pointer_position.0,
                    y: self.pointer_position.1,
                    displayed: None,
                }
            }
            "pointer.y" => {
                if !value.is_finite() {
                    return Err("SHINKI_EMU_INPUT_POINTER_INVALID".into());
                }
                self.pointer_position.1 = value;
                FamilyEvent::PointerMove {
                    x: self.pointer_position.0,
                    y: self.pointer_position.1,
                    displayed: None,
                }
            }
            "pointer.primary" | "pointer.secondary" | "pointer.middle" => {
                if pressed {
                    self.held_controls.insert(control.into());
                } else {
                    self.held_controls.remove(control);
                }
                FamilyEvent::PointerButton {
                    button: pointer_button(control).expect("pointer control checked above"),
                    state: if pressed {
                        KeyState::Pressed
                    } else {
                        KeyState::Released
                    },
                    displayed: None,
                }
            }
            "wheel" => {
                if !value.is_finite() {
                    return Err("SHINKI_EMU_INPUT_WHEEL_INVALID".into());
                }
                FamilyEvent::Wheel {
                    delta_x: 0.0,
                    delta_y: value,
                }
            }
            _ => {
                let source = Source::Mapped(control.to_owned());
                let control = control.rsplit_once(':').map_or(control, |(_, name)| name);
                let code = key_code(control)
                    .ok_or_else(|| "SHINKI_EMU_INPUT_CONTROL_INVALID".to_owned())?;
                let Some(code) = self.physical_keys.transition(source, code, pressed) else {
                    return Ok(());
                };
                if pressed {
                    self.set_physical_control(control, true);
                }
                let event = FamilyEvent::Key {
                    logical: None,
                    code,
                    state: if pressed {
                        KeyState::Pressed
                    } else {
                        KeyState::Released
                    },
                    modifiers: self.key_modifiers,
                };
                if !pressed {
                    self.set_physical_control(control, false);
                }
                event
            }
        };
        if matches!(
            &event,
            FamilyEvent::PointerMove { .. } | FamilyEvent::PointerButton { .. }
        ) {
            let Some((identity, info)) = self.mailbox.displayed()? else {
                return Ok(());
            };
            match &mut event {
                FamilyEvent::PointerMove { x, y, displayed } => {
                    (*x, *y) = Self::frame_point(*x, *y, info)?;
                    *displayed = Some(identity);
                }
                FamilyEvent::PointerButton { displayed, .. } => *displayed = Some(identity),
                _ => {}
            }
        }
        self.pending_events.push(event);
        Ok(())
    }

    pub(super) fn release_inputs(&mut self) -> Result<(), String> {
        if self.contacts.active() {
            self.cancel_contacts();
            self.flush_owner_events()?;
        }
        if self.held_controls.is_empty() && self.physical_keys.targets().is_empty() {
            return Ok(());
        }
        let held = self
            .held_controls
            .iter()
            .filter(|c| pointer_button(c).is_some())
            .cloned()
            .collect::<Vec<_>>();
        let keys = self.physical_keys.targets();
        let required = held.len() + keys.len();
        if self.pending_events.len().saturating_add(required)
            > shinki_emu_manager_core::model::MAX_INPUT_EVENTS
        {
            return Err("SHINKI_EMU_INPUT_QUEUE_FULL".into());
        }
        self.physical_keys.clear();
        for code in keys {
            self.pending_events.push(FamilyEvent::Key {
                logical: None,
                code,
                state: KeyState::Released,
                modifiers: self.key_modifiers,
            });
        }
        for control in held {
            let event = if let Some(button) = pointer_button(&control) {
                let displayed = self.mailbox.displayed()?;
                FamilyEvent::PointerCancel {
                    button,
                    legacy_position: displayed.map(|(_, info)| {
                        (
                            self.pointer_position.0 * info.width as f32 / info.logical_width as f32,
                            self.pointer_position.1 * info.height as f32
                                / info.logical_height as f32,
                        )
                    }),
                    displayed: displayed.map(|(identity, _)| identity),
                }
            } else {
                let code = key_code(&control)
                    .ok_or_else(|| "SHINKI_EMU_INPUT_CONTROL_INVALID".to_owned())?;
                FamilyEvent::Key {
                    logical: None,
                    code,
                    state: KeyState::Released,
                    modifiers: self.key_modifiers,
                }
            };
            self.pending_events.push(event);
            self.set_physical_control(&control, false);
        }
        self.held_controls.clear();
        self.key_modifiers = KeyModifiers {
            shift: false,
            control: false,
            alt: false,
            super_key: false,
        };
        Ok(())
    }

    /// Mapping for the gamepad pump: the running game's mapping, else the global one.
    pub(super) fn input_mapping(&self) -> shinki_emu_manager_core::InputMapping {
        match &self.session_mapping {
            Some(mapping) if self.session_running() => mapping.clone(),
            _ => self.input_mapping.clone(),
        }
    }

    pub(super) fn game_input_mapping(
        &self,
        game_id: &str,
    ) -> Result<shinki_emu_manager_core::InputMapping, String> {
        Ok(self
            .library
            .game_settings(game_id)
            .map_err(|e| e.to_string())?
            .and_then(|settings| settings.input_mapping)
            .unwrap_or_else(|| self.input_mapping.clone()))
    }

    fn update_global_mapping(
        &mut self,
        change: impl FnOnce(&mut shinki_emu_manager_core::InputMapping) -> Result<(), String>,
    ) -> Result<ManagerViewModel, String> {
        self.ensure_no_session()?;
        let mut mapping = self.input_mapping.clone();
        change(&mut mapping)?;
        self.library
            .save_input_mapping(&mapping)
            .map_err(|e| e.to_string())?;
        self.input_mapping = mapping;
        self.model()
    }

    fn update_game_settings(
        &mut self,
        game_id: &str,
        change: impl FnOnce(&mut shinki_emu_manager_core::GameSettings) -> Result<(), String>,
    ) -> Result<ManagerViewModel, String> {
        self.ensure_no_session()?;
        let mut settings = self
            .library
            .game_settings(game_id)
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        change(&mut settings)?;
        self.library
            .set_game_settings(game_id, &settings)
            .map_err(|e| e.to_string())?;
        self.model()
    }

    pub(super) fn set_gamepad_enabled(
        &mut self,
        enabled: bool,
    ) -> Result<ManagerViewModel, String> {
        self.update_global_mapping(|mapping| {
            mapping.gamepad_enabled = enabled;
            Ok(())
        })
    }

    pub(super) fn set_gamepad_deadzone(
        &mut self,
        deadzone: &str,
    ) -> Result<ManagerViewModel, String> {
        self.update_global_mapping(|mapping| {
            shinki_emu_manager_domain::lifecycle::set_deadzone(mapping, deadzone)
        })
    }

    pub(super) fn set_gamepad_binding(
        &mut self,
        button: &str,
        key: &str,
    ) -> Result<ManagerViewModel, String> {
        self.update_global_mapping(|mapping| bind(mapping, button, key))
    }

    pub(super) fn reset_gamepad_bindings(&mut self) -> Result<ManagerViewModel, String> {
        self.update_global_mapping(shinki_emu_manager_domain::lifecycle::reset_bindings)
    }

    pub(super) fn set_game_input_override(
        &mut self,
        game_id: &str,
        enabled: bool,
    ) -> Result<ManagerViewModel, String> {
        let global = self.input_mapping.clone();
        self.update_game_settings(game_id, |settings| {
            settings.input_mapping = enabled.then_some(global);
            Ok(())
        })
    }

    pub(super) fn set_game_gamepad_binding(
        &mut self,
        game_id: &str,
        button: &str,
        key: &str,
    ) -> Result<ManagerViewModel, String> {
        let global = self.input_mapping.clone();
        self.update_game_settings(game_id, |settings| {
            bind(settings.input_mapping.get_or_insert(global), button, key)
        })
    }

    /// Wait for the next keyboard key to bind to `button`, globally or for one game.
    pub(super) fn begin_key_capture(
        &mut self,
        button: &str,
        game_id: Option<&str>,
    ) -> Result<ManagerViewModel, String> {
        self.ensure_no_session()?;
        if !shinki_emu_manager_core::InputMapping::sources().any(|s| s == button) {
            GamepadInput::parse(button).ok_or("SHINKI_EMU_GAMEPAD_BUTTON_INVALID")?;
        }
        if let Some(game_id) = game_id {
            self.game(game_id)?;
        }
        self.key_capture = Some(KeyCapture {
            button: button.to_owned(),
            game_id: game_id.map(str::to_owned),
            hint: String::new(),
        });
        self.model()
    }

    pub(super) fn cancel_key_capture(&mut self) -> Result<ManagerViewModel, String> {
        self.key_capture = None;
        self.model()
    }

    pub(super) fn key_capture(&self) -> Option<shinki_emu_manager::KeyCaptureState<'_>> {
        self.key_capture
            .as_ref()
            .map(|capture| shinki_emu_manager::KeyCaptureState {
                button: &capture.button,
                game_id: capture.game_id.as_deref(),
                hint: &capture.hint,
            })
    }

    /// Bind the captured key; keys without a mapping name keep the capture waiting.
    pub(super) fn capture_key(&mut self, code: KeyCode) -> Result<ManagerViewModel, String> {
        let capture = self
            .key_capture
            .as_mut()
            .ok_or("SHINKI_EMU_KEY_CAPTURE_INACTIVE")?;
        let Some(key) = shinki_emu_manager_core::input_key_name(code) else {
            capture.hint = tr!("这个键不能用于映射").into();
            return self.model();
        };
        let KeyCapture {
            button, game_id, ..
        } = self.key_capture.take().expect("capture checked above");
        match game_id {
            Some(game_id) => self.set_game_gamepad_binding(&game_id, &button, key),
            None => self.set_gamepad_binding(&button, key),
        }
    }
}

pub(super) struct KeyCapture {
    button: String,
    game_id: Option<String>,
    hint: String,
}

use shinki_emu_manager_domain::lifecycle::bind;

fn pointer_button(control: &str) -> Option<shinki_emu_manager_core::model::PointerButton> {
    use shinki_emu_manager_core::model::PointerButton;
    match control {
        "pointer.primary" => Some(PointerButton::Primary),
        "pointer.secondary" => Some(PointerButton::Secondary),
        "pointer.middle" => Some(PointerButton::Middle),
        _ => None,
    }
}

#[test]
fn menu_and_platform_suspend_independently() {
    assert_eq!(suspension_change(false, false, false, true), Some(true));
    assert_eq!(suspension_change(false, true, true, true), None);
    assert_eq!(suspension_change(true, true, true, false), None);
    assert_eq!(suspension_change(true, true, false, true), None);
    assert_eq!(suspension_change(false, true, false, false), Some(false));
    assert_eq!(suspension_change(true, false, false, false), Some(false));
}

#[test]
fn pointer_and_touch_use_the_same_displayed_frame_pixels() {
    use shinki_emu_manager_core::model::{FrameAlpha, FrameFormat, FrameInfo, FrameRowOrder};
    let frame = FrameInfo {
        width: 1920, height: 1080, logical_width: 640, logical_height: 360,
        stride: 1920 * 4,
        format: FrameFormat::Rgba8Srgb { alpha: FrameAlpha::Opaque },
        rows: FrameRowOrder::TopToBottom,
    };
    assert_eq!(
        ShinkiEmuManagerController::frame_point(160., 180., frame).unwrap(),
        (480., 540.)
    );
}
