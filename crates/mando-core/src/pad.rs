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
    Up,
    Down,
    Left,
    Right,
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
            // The D-pad is a hat on ViGEm and four `BTN_DPAD_*` keys on Linux;
            // both call the direction by its name.
            Self::Up => "UP",
            Self::Down => "DOWN",
            Self::Left => "LEFT",
            Self::Right => "RIGHT",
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
        // The D-pad is four buttons, not a hat: `mando-pad` sends one code per
        // direction in `dpad` mode, and each one owns its `BTN_DPAD_*` key.
        "UP" => PadButton::Up,
        "DOWN" => PadButton::Down,
        "LEFT" => PadButton::Left,
        "RIGHT" => PadButton::Right,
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

/// Name the shipped `dpad` mode uses for the vertical half of the D-pad.
pub const DPAD_VERTICAL: &str = "dpadVert";

/// Name the shipped `dpad` mode uses for the horizontal half of the D-pad.
pub const DPAD_HORIZONTAL: &str = "dpadHorz";

/// The two button edges one D-pad axis reading implies.
pub type DpadEdges = [(PadButton, bool); 2];

/// Whether this axis name is one half of the D-pad.
///
/// A caller that only needs to tell a D-pad reading from an analog one — the
/// server, to decide whether a change is discrete — asks here instead of matching
/// the names a second time.
#[must_use]
pub fn is_dpad_axis(name: &str) -> bool {
    name == DPAD_VERTICAL || name == DPAD_HORIZONTAL
}

/// Resolves a D-pad axis reading into the button edges it implies.
///
/// The shipped `dpad` mode sends two absolute axes — `dpadVert` and `dpadHorz` —
/// rather than four buttons, so `1.0` is not "up pressed": it is "up pressed and
/// down released". Both edges are returned because the release must reach the pad
/// in the same report as the press; otherwise a direction would stay held while
/// its opposite is.
///
/// The sign decides, not equality: a phone at full travel sends `0.9999`, and a
/// reading that is not a finite number is neutral instead of a direction. Any
/// other name is not a D-pad axis and returns [`None`], which leaves the analog
/// axis path exactly as it was.
#[must_use]
pub fn dpad_edges(name: &str, value: f32) -> Option<DpadEdges> {
    let (positive, negative) = if name == DPAD_VERTICAL {
        (PadButton::Up, PadButton::Down)
    } else if name == DPAD_HORIZONTAL {
        (PadButton::Right, PadButton::Left)
    } else {
        return None;
    };
    Some(if value > 0.0 {
        [(positive, true), (negative, false)]
    } else if value < 0.0 {
        [(negative, true), (positive, false)]
    } else {
        // Zero, and anything the pad could not read: nothing is held.
        [(positive, false), (negative, false)]
    })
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
    fn dpad_codes_map_to_the_four_directions() {
        // Red when the D-pad codes are not mapped at all: `mando-pad` sends
        // `UP`/`DOWN`/`LEFT`/`RIGHT` in `dpad` mode, and an unmapped code is
        // recorded in the session but never reaches the pad.
        for (code, expected) in [
            ("UP", PadButton::Up),
            ("DOWN", PadButton::Down),
            ("LEFT", PadButton::Left),
            ("RIGHT", PadButton::Right),
        ] {
            assert_eq!(
                button_input(code, true),
                Some(PadInput::Button {
                    button: expected,
                    pressed: true
                }),
                "{code} must reach the pad as {expected:?}"
            );
            assert_eq!(
                button_input(code, false),
                Some(PadInput::Button {
                    button: expected,
                    pressed: false
                }),
                "releasing {code} must release {expected:?}"
            );
            assert_eq!(expected.as_x360_name(), code);
        }
    }

    #[test]
    fn dpad_axes_become_the_two_edges_they_imply() {
        // Red when the two D-pad axes are unknown: the shipped `dpad` mode sends
        // `dpadVert`/`dpadHorz`, so an unmapped name leaves the pad untouched and
        // the preview showing nothing while the user presses the D-pad.
        assert_eq!(
            dpad_edges("dpadVert", 1.0),
            Some([(PadButton::Up, true), (PadButton::Down, false)])
        );
        assert_eq!(
            dpad_edges("dpadVert", -1.0),
            Some([(PadButton::Down, true), (PadButton::Up, false)])
        );
        // One reading is absolute, so it can release a direction and press its
        // opposite in the same event.
        assert_eq!(
            dpad_edges("dpadVert", 0.0),
            Some([(PadButton::Up, false), (PadButton::Down, false)])
        );
        assert_eq!(
            dpad_edges("dpadHorz", 1.0),
            Some([(PadButton::Right, true), (PadButton::Left, false)])
        );
        assert_eq!(
            dpad_edges("dpadHorz", -1.0),
            Some([(PadButton::Left, true), (PadButton::Right, false)])
        );
        assert_eq!(
            dpad_edges("dpadHorz", 0.0),
            Some([(PadButton::Right, false), (PadButton::Left, false)])
        );
    }

    #[test]
    fn a_dpad_reading_is_resolved_by_its_sign() {
        // Red when the function compares against exactly `1.0`/`-1.0`: a phone
        // sends `0.9999`, and a direction that is almost full travel must still
        // press its button instead of releasing both.
        assert_eq!(
            dpad_edges("dpadVert", 0.9999),
            Some([(PadButton::Up, true), (PadButton::Down, false)])
        );
        assert_eq!(
            dpad_edges("dpadHorz", -0.2),
            Some([(PadButton::Left, true), (PadButton::Right, false)])
        );
        // A reading the pad could not measure is neutral, never a direction.
        assert_eq!(
            dpad_edges("dpadVert", f32::NAN),
            Some([(PadButton::Up, false), (PadButton::Down, false)])
        );
    }

    #[test]
    fn no_other_axis_name_is_a_dpad() {
        // Red when the D-pad branch claims names it does not own: the analog
        // sticks must keep reaching `axis_input` and never a button.
        for name in [
            "leftX",
            "leftY",
            "rightX",
            "rightY",
            "leftTrigger",
            "rightTrigger",
            "tilt",
            "",
        ] {
            assert_eq!(dpad_edges(name, 1.0), None, "{name} is not a D-pad axis");
            assert_eq!(dpad_edges(name, 0.0), None, "{name} is not a D-pad axis");
        }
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
