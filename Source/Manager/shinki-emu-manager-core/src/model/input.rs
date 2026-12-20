use super::{FamilyError, FamilyResult, MAX_INPUT_EVENTS, MAX_TEXT_BYTES, validate_dimensions};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowState {
    pub width: u32,
    pub height: u32,
    pub scale_factor: f64,
    pub focused: bool,
    pub visible: bool,
    pub suspended: bool,
}

impl WindowState {
    pub fn validate(&self) -> FamilyResult<()> {
        if !self.scale_factor.is_finite() || self.scale_factor <= 0.0 {
            return Err(FamilyError::invalid(
                "SHINKI_EMU_WINDOW_SCALE",
                "invalid window scale factor",
            ));
        }
        validate_dimensions(self.width, self.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyModifiers {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub super_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    Pressed,
    Released,
    Repeated,
}

pub use crate::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FamilyEvent {
    Routed(shinki_emu_abi::RoutedInput),
    Gamepad { control:u32, value:f32 },
    Control {
        command: u32,
    },
    Key {
        code: KeyCode,
        state: KeyState,
        modifiers: KeyModifiers,
        logical: Option<String>,
    },
    /// Game-frame pixel coordinates after the host's letterbox/scaling
    /// transform. If the host uses Anime4K or another output scale, it maps
    /// pointer coordinates back to the original game-frame size first.
    PointerMove {
        x: f32,
        y: f32,
        displayed: Option<super::FrameIdentity>,
    },
    PointerButton {
        button: PointerButton,
        state: KeyState,
        displayed: Option<super::FrameIdentity>,
    },
    /// Withdraw a held button without completing a click. The position is
    /// used only to synthesize a normal move/release for older cores.
    PointerCancel {
        button: PointerButton,
        legacy_position: Option<(f32, f32)>,
        displayed: Option<super::FrameIdentity>,
    },
    /// Horizontal and vertical wheel units; one unit is one OS wheel detent,
    /// and high-resolution wheel input may use fractional values.
    Wheel {
        delta_x: f32,
        delta_y: f32,
    },
    TextInput {
        text: String,
    },
    WindowFocused {
        focused: bool,
    },
    /// Physical client-pixel dimensions of the host window.
    WindowResized {
        width: u32,
        height: u32,
    },
    WindowScale {
        factor: f64,
    },
    WindowVisibility {
        visible: bool,
    },
    WindowSuspended {
        suspended: bool,
    },
}

impl FamilyEvent {
    pub(crate) fn validate(&self) -> FamilyResult<()> {
        match self {
            Self::Gamepad { control, value } if *control >= 20 || !(-1.0..=1.0).contains(value) => Err(FamilyError::invalid("SHINKI_EMU_GAMEPAD_INVALID","invalid gamepad control or value")),
            Self::PointerMove { x, y, .. }
            | Self::PointerCancel {
                legacy_position: Some((x, y)),
                ..
            }
            | Self::Wheel {
                delta_x: x,
                delta_y: y,
            } if !x.is_finite() || !y.is_finite() => Err(FamilyError::invalid(
                "SHINKI_EMU_FAMILY_INPUT_VALUE",
                "pointer and wheel values must be finite",
            )),
            Self::TextInput { text } if text.len() > MAX_TEXT_BYTES => Err(FamilyError::invalid(
                "SHINKI_EMU_FAMILY_TEXT_BOUNDS",
                "text input exceeds the ABI bound",
            )),
            Self::WindowResized { width, height } => validate_dimensions(*width, *height),
            Self::WindowScale { factor } if !factor.is_finite() || *factor <= 0.0 => Err(
                FamilyError::invalid("SHINKI_EMU_WINDOW_SCALE", "invalid window scale factor"),
            ),
            _ => Ok(()),
        }
    }
}

pub fn validate_events(events: &[FamilyEvent]) -> FamilyResult<()> {
    if events.len() > MAX_INPUT_EVENTS {
        return Err(FamilyError::invalid(
            "SHINKI_EMU_FAMILY_EVENTS",
            "input count exceeds the host bound",
        ));
    }
    for event in events {
        event.validate()?;
    }
    Ok(())
}
