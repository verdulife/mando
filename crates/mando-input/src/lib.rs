//! Platform input backends.
//!
//! The server owns one [`VirtualPad`] per connected client and never knows how
//! the pad is implemented. Linux uses `/dev/uinput`; the trait exists so a
//! later backend can be added without touching the server.

use mando_core::{PadAxis, PadButton};

/// A backend failure.
#[derive(Debug, thiserror::Error)]
pub enum PadError {
    /// The platform cannot provide virtual pads on this machine.
    #[error("el backend de entrada no está disponible: {0}")]
    Unavailable(String),
    /// The device node rejected an operation.
    #[error("fallo de E/S con el dispositivo virtual: {0}")]
    Io(#[from] std::io::Error),
}

/// Result alias for backend operations.
pub type PadResult<T> = Result<T, PadError>;

/// A virtual gamepad owned by exactly one client.
///
/// Dropping the implementation must release every held button and axis: that is
/// how a disconnect becomes harmless by construction.
pub trait VirtualPad: Send {
    /// Presses or releases one button.
    ///
    /// # Errors
    ///
    /// Returns [`PadError`] when the underlying device cannot accept the event.
    fn set_button(&mut self, button: PadButton, pressed: bool) -> PadResult<()>;

    /// Sets one axis or trigger.
    ///
    /// # Errors
    ///
    /// Returns [`PadError`] when the underlying device cannot accept the event.
    fn set_axis(&mut self, axis: PadAxis, value: f32) -> PadResult<()>;

    /// Returns the pad to its neutral state.
    ///
    /// # Errors
    ///
    /// Returns [`PadError`] when the underlying device cannot accept the events.
    fn reset(&mut self) -> PadResult<()>;
}

/// A backend that accepts every event and emits nothing.
///
/// Used while the real device backend is unavailable and by `mando doctor`.
/// It deliberately keeps no state: a long-lived server must not grow a buffer
/// it will never read.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullPad;

impl VirtualPad for NullPad {
    fn set_button(&mut self, _button: PadButton, _pressed: bool) -> PadResult<()> {
        Ok(())
    }

    fn set_axis(&mut self, _axis: PadAxis, _value: f32) -> PadResult<()> {
        Ok(())
    }

    fn reset(&mut self) -> PadResult<()> {
        Ok(())
    }
}

/// A backend that records events instead of emitting them.
///
/// Bounded by the caller: meant for tests and diagnostics, not for serving.
#[derive(Debug, Default)]
pub struct RecordingPad {
    buttons: Vec<(PadButton, bool)>,
    axes: Vec<(PadAxis, f32)>,
}

impl RecordingPad {
    /// Recorded button events, oldest first.
    pub fn buttons(&self) -> &[(PadButton, bool)] {
        &self.buttons
    }

    /// Recorded axis events, oldest first.
    pub fn axes(&self) -> &[(PadAxis, f32)] {
        &self.axes
    }
}

impl VirtualPad for RecordingPad {
    fn set_button(&mut self, button: PadButton, pressed: bool) -> PadResult<()> {
        self.buttons.push((button, pressed));
        Ok(())
    }

    fn set_axis(&mut self, axis: PadAxis, value: f32) -> PadResult<()> {
        self.axes.push((axis, value));
        Ok(())
    }

    fn reset(&mut self) -> PadResult<()> {
        self.buttons.clear();
        self.axes.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_pad_records_button_events_in_order() {
        let mut pad = RecordingPad::default();
        pad.set_button(PadButton::A, true).unwrap();
        pad.set_button(PadButton::A, false).unwrap();
        assert_eq!(
            pad.buttons(),
            &[(PadButton::A, true), (PadButton::A, false)]
        );
    }

    #[test]
    fn recording_pad_records_axis_events() {
        let mut pad = RecordingPad::default();
        pad.set_axis(PadAxis::LeftX, -0.5).unwrap();
        assert_eq!(pad.axes(), &[(PadAxis::LeftX, -0.5)]);
    }

    #[test]
    fn recording_pad_reset_clears_the_pad() {
        let mut pad = RecordingPad::default();
        pad.set_button(PadButton::Start, true).unwrap();
        pad.set_axis(PadAxis::RightTrigger, 1.0).unwrap();
        pad.reset().unwrap();
        assert_eq!(pad.buttons().len(), 0);
        assert_eq!(pad.axes().len(), 0);
    }

    #[test]
    fn null_pad_accepts_every_event_without_storing_it() {
        let mut pad = NullPad;
        assert!(pad.set_button(PadButton::A, true).is_ok());
        assert!(pad.set_axis(PadAxis::LeftX, 1.0).is_ok());
        assert!(pad.reset().is_ok());
    }
}
