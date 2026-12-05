//! Platform-neutral pad model.
//!
//! The browser speaks layout codes (`SE`, `LT`, `leftX`, ...). Backends speak
//! buttons and axes. This module is the single place where the translation
//! lives, so every backend maps the same codes to the same inputs.

/// A button on a virtual Xbox 360 pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadButton {
    A,
    B,
    X,
    Y,
    LeftShoulder,
    RightShoulder,
    Back,
    Start,
    LeftThumb,
    RightThumb,
}

impl PadButton {
    /// Xbox 360 name, as `ViGEm` and the Linux input subsystem spell it.
    #[must_use]
    pub const fn as_x360_name(self) -> &'static str {
        match self {
            Self::A => "A",
            Self::B => "B",
            Self::X => "X",
            Self::Y => "Y",
            Self::LeftShoulder => "LEFT_SHOULDER",
            Self::RightShoulder => "RIGHT_SHOULDER",
            Self::Back => "BACK",
            Self::Start => "START",
            Self::LeftThumb => "LEFT_THUMB",
            Self::RightThumb => "RIGHT_THUMB",
        }
    }
}

/// An axis or trigger on a virtual Xbox 360 pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PadAxis {
    LeftX,
    LeftY,
    RightX,
    RightY,
    LeftTrigger,
    RightTrigger,
}

impl PadAxis {
    /// Xbox 360 name, as `ViGEm` and the Linux input subsystem spell it.
    #[must_use]
    pub const fn as_x360_name(self) -> &'static str {
        match self {
            Self::LeftX => "leftX",
            Self::LeftY => "leftY",
            Self::RightX => "rightX",
            Self::RightY => "rightY",
            Self::LeftTrigger => "leftTrigger",
            Self::RightTrigger => "rightTrigger",
        }
    }

    /// Whether this axis is a trigger (0.0..=1.0) instead of a stick (-1.0..=1.0).
    #[must_use]
    pub const fn is_trigger(self) -> bool {
        matches!(self, Self::LeftTrigger | Self::RightTrigger)
    }
}

/// One resolved input event, ready to be handed to an input backend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PadInput {
    Button { button: PadButton, pressed: bool },
    Axis { axis: PadAxis, value: f32 },
}

/// Resolves a layout button code plus its state into a pad input.
///
/// Unknown codes return `None`: the caller still records them so the admin panel
/// can show live state, but nothing is emitted to the pad. This matches the
/// current Bun server, which falls through to a passthrough it cannot honour.
#[must_use]
pub fn button_input(code: &str, pressed: bool) -> Option<PadInput> {
    let button = match code {
        "BA" | "A" => PadButton::A,
        "BB" | "B" => PadButton::B,
        "BX" | "X" => PadButton::X,
        "BY" | "Y" => PadButton::Y,
        "LB" => PadButton::LeftShoulder,
        "RB" => PadButton::RightShoulder,
        "SE" => PadButton::Back,
        "ST" => PadButton::Start,
        "L3" => PadButton::LeftThumb,
        "R3" => PadButton::RightThumb,
        // Triggers are buttons in the layout but analog axes on the pad.
        "LT" => {
            return Some(PadInput::Axis {
                axis: PadAxis::LeftTrigger,
                value: if pressed { 1.0 } else { 0.0 },
            });
        }
        "RT" => {
            return Some(PadInput::Axis {
                axis: PadAxis::RightTrigger,
                value: if pressed { 1.0 } else { 0.0 },
            });
        }
        _ => return None,
    };
    Some(PadInput::Button { button, pressed })
}

/// Resolves an axis name sent by a joystick component into a pad input.
///
/// Values are clamped to the axis domain so an out-of-range message can never
/// produce an invalid kernel report.
#[must_use]
pub fn axis_input(name: &str, value: f32) -> Option<PadInput> {
    let axis = match name {
        "leftX" => PadAxis::LeftX,
        "leftY" => PadAxis::LeftY,
        "rightX" => PadAxis::RightX,
        "rightY" => PadAxis::RightY,
        "leftTrigger" => PadAxis::LeftTrigger,
        "rightTrigger" => PadAxis::RightTrigger,
        _ => return None,
    };
    let value = if axis.is_trigger() {
        value.clamp(0.0, 1.0)
    } else {
        value.clamp(-1.0, 1.0)
    };
    Some(PadInput::Axis { axis, value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_buttons_map_to_xbox_names() {
        for (code, expected) in [
            ("BA", PadButton::A),
            ("BB", PadButton::B),
            ("BX", PadButton::X),
            ("BY", PadButton::Y),
        ] {
            assert_eq!(
                button_input(code, true),
                Some(PadInput::Button {
                    button: expected,
                    pressed: true
                })
            );
            assert_eq!(expected.as_x360_name(), &code[1..]);
        }
    }

    #[test]
    fn shoulders_select_start_and_thumb_clicks_map() {
        for (code, expected) in [
            ("LB", PadButton::LeftShoulder),
            ("RB", PadButton::RightShoulder),
            ("SE", PadButton::Back),
            ("ST", PadButton::Start),
            ("L3", PadButton::LeftThumb),
            ("R3", PadButton::RightThumb),
        ] {
            assert_eq!(
                button_input(code, true),
                Some(PadInput::Button {
                    button: expected,
                    pressed: true
                })
            );
        }
    }

    #[test]
    fn layout_trigger_codes_become_analog_axes() {
        assert_eq!(
            button_input("LT", true),
            Some(PadInput::Axis {
                axis: PadAxis::LeftTrigger,
                value: 1.0
            })
        );
        assert_eq!(
            button_input("LT", false),
            Some(PadInput::Axis {
                axis: PadAxis::LeftTrigger,
                value: 0.0
            })
        );
        assert_eq!(
            button_input("RT", true),
            Some(PadInput::Axis {
                axis: PadAxis::RightTrigger,
                value: 1.0
            })
        );
    }

    #[test]
    fn unknown_button_code_is_ignored() {
        assert_eq!(button_input("ZZ", true), None);
        assert_eq!(button_input("", true), None);
    }

    #[test]
    fn joystick_axis_names_map() {
        for (name, expected) in [
            ("leftX", PadAxis::LeftX),
            ("leftY", PadAxis::LeftY),
            ("rightX", PadAxis::RightX),
            ("rightY", PadAxis::RightY),
        ] {
            assert_eq!(
                axis_input(name, 0.5),
                Some(PadInput::Axis {
                    axis: expected,
                    value: 0.5
                })
            );
        }
    }

    #[test]
    fn stick_values_are_clamped_to_unit_range() {
        assert_eq!(
            axis_input("leftX", 4.5),
            Some(PadInput::Axis {
                axis: PadAxis::LeftX,
                value: 1.0
            })
        );
        assert_eq!(
            axis_input("rightY", -3.0),
            Some(PadInput::Axis {
                axis: PadAxis::RightY,
                value: -1.0
            })
        );
    }

    #[test]
    fn trigger_values_are_clamped_to_zero_one() {
        assert_eq!(
            axis_input("leftTrigger", 9.0),
            Some(PadInput::Axis {
                axis: PadAxis::LeftTrigger,
                value: 1.0
            })
        );
        assert_eq!(
            axis_input("rightTrigger", -2.0),
            Some(PadInput::Axis {
                axis: PadAxis::RightTrigger,
                value: 0.0
            })
        );
    }

    #[test]
    fn unknown_axis_name_is_ignored() {
        assert_eq!(axis_input("tilt", 1.0), None);
    }
}
