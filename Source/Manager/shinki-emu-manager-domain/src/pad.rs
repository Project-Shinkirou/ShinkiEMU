//! Shared analog stick thresholds and logical gamepad events.
use super::{GamepadInput, InputMapping};
#[derive(Debug, Clone, PartialEq)]
pub struct GameInput {
    pub control: String,
    pub pressed: bool,
    pub value: f32,
    /// Physical button; `None` for stick directions.
    pub button: Option<shinki_emu_manager_core::GamepadInput>,
}

#[derive(Debug)]
pub struct DirectionalAxis {
    press_threshold: f32,
    release_threshold: f32,
    negative_pressed: bool,
    positive_pressed: bool,
}

impl DirectionalAxis {
    pub fn new(press_threshold: f32, release_threshold: f32) -> Self {
        Self {
            press_threshold,
            release_threshold,
            negative_pressed: false,
            positive_pressed: false,
        }
    }

    pub fn update(
        &mut self,
        value: f32,
        negative_control: Option<String>,
        positive_control: Option<String>,
        output: &mut Vec<GameInput>,
    ) {
        if !value.is_finite() {
            return;
        }
        let negative = if self.negative_pressed {
            value <= -self.release_threshold
        } else {
            value <= -self.press_threshold
        };
        let positive = if self.positive_pressed {
            value >= self.release_threshold
        } else {
            value >= self.press_threshold
        };
        update_button(
            &mut self.negative_pressed,
            negative,
            negative_control,
            output,
        );
        update_button(
            &mut self.positive_pressed,
            positive,
            positive_control,
            output,
        );
    }
}

fn update_button(
    previous: &mut bool,
    next: bool,
    control: Option<String>,
    output: &mut Vec<GameInput>,
) {
    if *previous == next {
        return;
    }
    *previous = next;
    if let Some(control) = control {
        output.push(GameInput {
            control,
            pressed: next,
            value: if next { 1.0 } else { 0.0 },
            button: None,
        });
    }
}

pub struct StandardPad {
    mapping: InputMapping,
    horizontal: DirectionalAxis,
    vertical: DirectionalAxis,
    buttons: [bool; 16],
}
impl StandardPad {
    pub fn mapping(&self) -> &InputMapping {
        &self.mapping
    }
    pub fn direct_pad(&self) -> bool {
        self.mapping.direct_pad()
    }

    pub fn new(mapping: InputMapping) -> Self {
        let (press, release) = mapping.deadzone.thresholds();
        Self {
            mapping,
            horizontal: DirectionalAxis::new(press, release),
            vertical: DirectionalAxis::new(press, release),
            buttons: [false; 16],
        }
    }
    pub fn sample(&mut self, buttons: u32, x: f32, y: f32) -> Vec<GameInput> {
        use GamepadInput::*;
        let mut events = vec![];
        if !self.mapping.gamepad_enabled {
            return events;
        }
        let mapped = |button| self.mapping.gamepad.get(&button).cloned();
        for (i, button) in [
            South,
            East,
            West,
            North,
            LeftShoulder,
            RightShoulder,
            LeftTrigger,
            RightTrigger,
            Select,
            Start,
            LeftThumb,
            RightThumb,
            DpadUp,
            DpadDown,
            DpadLeft,
            DpadRight,
        ]
        .into_iter()
        .enumerate()
        {
            let pressed = buttons & (1 << i) != 0;
            if self.buttons[i] != pressed {
                self.buttons[i] = pressed;
                events.push(GameInput {
                    button: Some(button),
                    control: mapped(button).unwrap_or_default(),
                    pressed,
                    value: if pressed { 1. } else { 0. },
                });
            }
        }
        self.horizontal.update(
            x,
            mapped(LeftStickLeft),
            mapped(LeftStickRight),
            &mut events,
        );
        self.vertical
            .update(y, mapped(LeftStickUp), mapped(LeftStickDown), &mut events);
        events
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn held_buttons_and_hysteresis() {
        let mut p = StandardPad::new(InputMapping::default());
        assert_eq!(p.sample(1, -1., 0.).len(), 2);
        assert!(p.sample(1, -0.45, 0.).is_empty());
        assert_eq!(p.sample(0, 0., 0.).len(), 2);
    }
}

#[cfg(test)]
mod axis_tests {
    use super::*;

    #[test]
    fn directional_axis_uses_hysteresis_and_ordered_edges() {
        let mut axis = DirectionalAxis::new(0.55, 0.35);
        let mut output = Vec::new();
        axis.update(
            -0.7,
            Some("arrow_left".into()),
            Some("arrow_right".into()),
            &mut output,
        );
        axis.update(
            -0.4,
            Some("arrow_left".into()),
            Some("arrow_right".into()),
            &mut output,
        );
        axis.update(
            0.0,
            Some("arrow_left".into()),
            Some("arrow_right".into()),
            &mut output,
        );
        axis.update(
            0.8,
            Some("arrow_left".into()),
            Some("arrow_right".into()),
            &mut output,
        );
        axis.update(
            -0.8,
            Some("arrow_left".into()),
            Some("arrow_right".into()),
            &mut output,
        );
        assert_eq!(
            output,
            vec![
                GameInput {
                    control: "arrow_left".into(),
                    pressed: true,
                    value: 1.0,
                    button: None,
                },
                GameInput {
                    control: "arrow_left".into(),
                    pressed: false,
                    value: 0.0,
                    button: None,
                },
                GameInput {
                    control: "arrow_right".into(),
                    pressed: true,
                    value: 1.0,
                    button: None,
                },
                GameInput {
                    control: "arrow_left".into(),
                    pressed: true,
                    value: 1.0,
                    button: None,
                },
                GameInput {
                    control: "arrow_right".into(),
                    pressed: false,
                    value: 0.0,
                    button: None,
                },
            ]
        );
    }

    #[test]
    fn directional_axis_rejects_non_finite_values_without_state_change() {
        let mut axis = DirectionalAxis::new(0.55, 0.35);
        let mut output = Vec::new();
        axis.update(
            f32::NAN,
            Some("arrow_left".into()),
            Some("arrow_right".into()),
            &mut output,
        );
        assert!(output.is_empty());
        assert!(!axis.negative_pressed);
        assert!(!axis.positive_pressed);
    }

    #[test]
    fn unmapped_direction_emits_nothing_but_tracks_state() {
        let mut axis = DirectionalAxis::new(0.55, 0.35);
        let mut output = Vec::new();
        axis.update(-0.7, None, Some("arrow_right".into()), &mut output);
        assert!(output.is_empty());
        assert!(axis.negative_pressed);
        // Releasing the unmapped direction also emits nothing.
        axis.update(0.0, None, Some("arrow_right".into()), &mut output);
        assert!(output.is_empty());
        assert!(!axis.negative_pressed);
    }
}

use shinki_emu_manager_ui_slint::{App, Session};
use slint::ComponentHandle;
/// Track held gamepad buttons by binding id; true when the set changed.
pub fn update_pad_state(pressed: &mut Vec<String>, events: &[GameInput]) -> bool {
    let mut changed = false;
    for event in events {
        let Some(button) = event.button else {
            continue;
        };
        let id = button.as_str();
        let held = pressed.iter().position(|value| value == id);
        match (event.pressed, held) {
            (true, None) => pressed.push(id.to_owned()),
            (false, Some(index)) => {
                pressed.remove(index);
            }
            _ => continue,
        }
        changed = true;
    }
    changed
}
/// Session-menu navigation key for a gamepad button.
pub fn menu_key(button: shinki_emu_manager_core::GamepadInput) -> Option<slint::platform::Key> {
    use shinki_emu_manager_core::GamepadInput as Pad;
    use slint::platform::Key;
    Some(match button {
        Pad::DpadUp | Pad::LeftStickUp => Key::UpArrow,
        Pad::DpadDown | Pad::LeftStickDown => Key::DownArrow,
        Pad::DpadLeft | Pad::LeftStickLeft => Key::LeftArrow,
        Pad::DpadRight | Pad::LeftStickRight => Key::RightArrow,
        Pad::LeftShoulder => Key::Backtab,
        Pad::RightShoulder => Key::Tab,
        Pad::South => Key::Return,
        Pad::East => Key::Escape,
        _ => return None,
    })
}

pub fn dispatch_menu_keys(
    window: &shinki_emu_manager_ui_slint::ManagerWindow,
    keys: &[(slint::platform::Key, bool)],
) {
    let session = window.global::<Session>();
    let page = window.global::<App>().get_page();
    let active = session.get_active();
    let menu = session.get_menu_page();
    for &(key, pressed) in keys {
        // Do not carry the tail of a polled batch across a launch or confirmation.
        if session.get_active() != active
            || (active && (!session.get_menu_open() || session.get_menu_page() != menu))
            || window.global::<App>().get_page() != page
        {
            break;
        }
        let text = slint::SharedString::from(key);
        window.window().dispatch_event(if pressed {
            slint::platform::WindowEvent::KeyPressed { text }
        } else {
            slint::platform::WindowEvent::KeyReleased { text }
        });
    }
}

/// Editing and placement are shared by all Slint hosts.
pub fn bind_overlay(
    w: &shinki_emu_manager_ui_slint::ManagerWindow,
    mapping: InputMapping,
    save: impl Fn(bool, Vec<shinki_emu_manager_core::OverlayBinding>) + 'static,
) {
    use shinki_emu_manager_core::OverlayBinding;
    use shinki_emu_manager_ui_slint::{Session, VirtualKey};
    use slint::{ComponentHandle, Model, VecModel};
    use std::rc::Rc;
    fn deliver(session: &Session<'_>, output: TouchOutput) {
        match output {
            TouchOutput::Key(name, down) => {
                session.invoke_input(name.into(), down, if down { 1. } else { 0. })
            }
            TouchOutput::Stick(x, y) => {
                session.invoke_input("stick.x".into(), x != 0., x);
                session.invoke_input("stick.y".into(), y != 0., y);
            }
            TouchOutput::Menu => {
                session.set_menu_page("main".into());
                session.set_menu_open(true);
            }
        }
    }
    let weak = w.as_weak();
    let router = std::cell::RefCell::new(ContactRouter::default());
    w.global::<Session>()
        .on_pad_contact(move |index, finger, phase, x, y, size| {
            let Some(w) = weak.upgrade() else { return };
            let session = w.global::<Session>();
            let mut router = router.borrow_mut();
            if index < 0 {
                for output in router.reset() {
                    deliver(&session, output)
                }
                return;
            }
            let Some(key) = session.get_virtual_keys().row_data(index as usize) else {
                return;
            };
            let phase = match phase {
                0 => Phase::Down,
                1 => Phase::Move,
                2 => Phase::Up,
                _ => Phase::Cancel,
            };
            if let Some(output) = router.route(
                (index as usize, finger),
                phase,
                key.command.as_str(),
                x,
                y,
                size,
            ) {
                deliver(&session, output)
            }
        });
    const BINDINGS: &[(&str, &str)] = &[
        ("x", "X"),
        ("y", "Y"),
        ("z", "Z"),
        ("a", "A"),
        ("s", "S"),
        ("q", "L"),
        ("e", "R"),
        ("enter", "↵"),
        ("escape", "Esc"),
        ("space", "␣"),
        ("arrow_up", "↑"),
        ("arrow_down", "↓"),
        ("arrow_left", "←"),
        ("arrow_right", "→"),
        ("stick.left", "◎"),
    ];

    let actions = std::cell::RefCell::new(Vec::<String>::new());
    let keys = Rc::new(VecModel::<VirtualKey>::default());
    let load = |layout: &[OverlayBinding]| {
        layout
            .iter()
            .map(|key| {
                let label = if key.command == "gesture.menu" {
                    "↑ ☰"
                } else {
                    BINDINGS
                        .iter()
                        .find(|(id, _)| *id == key.command)
                        .map_or_else(
                            || InputMapping::action_label(&key.command).unwrap_or(&key.command),
                            |(_, label)| *label,
                        )
                };
                VirtualKey {
                    command: key.command.as_str().into(),
                    label: label.into(),
                    x: key.x,
                    y: key.y,
                    size: key.size,
                    opacity: key.opacity,
                }
            })
            .collect::<Vec<_>>()
    };
    keys.set_vec(load(&mapping.overlay));
    let layouts = std::cell::RefCell::new((mapping.overlay, mapping.portrait_overlay));
    let portrait = std::cell::Cell::new(false);
    let custom = std::cell::Cell::new(false);
    let dirty = Rc::new(std::cell::Cell::new(false));
    let timer = slint::Timer::default();
    let save = Rc::new(save);
    let session = w.global::<Session>();
    session.set_virtual_keys(keys.clone().into());
    session.on_edit_key(move |index, op, x, y| {
        if let Some(names) = op.strip_prefix("actions:") {
            let mut available = actions.borrow_mut();
            *available = names
                .split(',')
                .filter(|s| InputMapping::action_label(s).is_some())
                .take(128)
                .map(str::to_owned)
                .collect();
            available.sort();
            available.dedup();
            return;
        }
        let current = keys.clone();
        let write = save.clone();
        let vertical = portrait.get();
        let pending = dirty.clone();
        let snapshot = move || {
            current
                .iter()
                .map(|k| OverlayBinding {
                    command: k.command.to_string(),
                    x: k.x,
                    y: k.y,
                    size: k.size,
                    opacity: k.opacity,
                })
                .collect::<Vec<_>>()
        };
        if op == "orientation" {
            if x <= 0. || y <= 0. || vertical == (y > x) {
                return;
            }
            timer.stop();
            let mut pair = layouts.borrow_mut();
            let old = snapshot();
            if dirty.replace(false) {
                write(vertical, old.clone());
            }
            if vertical {
                if pair.1.is_some() || custom.get() {
                    pair.1 = Some(old);
                }
            } else {
                pair.0 = old;
            }
            portrait.set(!vertical);
            keys.set_vec(load(if vertical {
                &pair.0
            } else {
                pair.1.as_ref().unwrap_or(&pair.0)
            }));
            return;
        }
        let persist = move || {
            if pending.replace(false) {
                write(vertical, snapshot())
            }
        };
        if op == "save" {
            timer.stop();
            persist();
            return;
        }
        if vertical {
            custom.set(true);
        }
        dirty.set(true);
        timer.start(
            slint::TimerMode::SingleShot,
            std::time::Duration::from_millis(180),
            persist,
        );
        let index = index as usize;
        if matches!(op.as_str(), "add" | "gesture" | "stick") {
            let count = keys.row_count();
            if count >= 32 {
                return;
            }
            let (command, label) = if op == "gesture" {
                ("gesture.menu", "↑ ☰")
            } else if op == "stick" {
                ("stick.left", "◎")
            } else {
                BINDINGS[count % BINDINGS.len()]
            };
            keys.push(VirtualKey {
                command: command.into(),
                label: label.into(),
                x: 0.2 + 0.2 * (count % 4) as f32,
                y: 0.35 + 0.15 * ((count / 4) % 3) as f32,
                size: if op == "stick" { 112. } else { 60. },
                opacity: 0.85,
            });
            return;
        }
        if index >= keys.row_count() {
            return;
        }
        let Some(mut key) = keys.row_data(index) else {
            return;
        };
        match op.as_str() {
            "delete" => {
                keys.remove(index);
                return;
            }
            "move" if x.is_finite() && y.is_finite() => {
                key.x = x.clamp(0., 1.);
                key.y = y.clamp(0., 1.)
            }
            "size" => {
                key.size = if key.size >= 108. {
                    44.
                } else {
                    key.size + 16.
                }
            }
            "opacity" => {
                key.opacity = if key.opacity < 0.4 {
                    1.
                } else {
                    key.opacity - 0.2
                }
            }
            "next" => {
                let available = actions.borrow();
                let targets = BINDINGS.iter().copied().chain(available.iter().map(|name| {
                    (
                        name.as_str(),
                        InputMapping::action_label(name).unwrap_or(name),
                    )
                }));
                let next = targets
                    .clone()
                    .enumerate()
                    .find(|(_, (id, _))| *id == key.command.as_str())
                    .map_or(0, |(i, _)| i + 1);
                let (id, label) = targets.cycle().nth(next).unwrap_or(BINDINGS[0]);
                key.command = id.into();
                key.label = label.into();
            }
            _ => return,
        }
        keys.set_row_data(index, key);
    });
}

pub use shinki_emu_input::{ContactRouter, KeyHolds, Phase, TouchOutput};
