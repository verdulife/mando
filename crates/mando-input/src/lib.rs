//! Platform input backends.
//!
//! The server owns one [`VirtualPad`] per connected client and never knows how
//! the pad is implemented. Linux uses `/dev/uinput`; the trait exists so a
//! later backend can be added without touching the server.

use mando_core::{PadAxis, PadButton};
use std::fmt;
use std::sync::Arc;

#[cfg(target_os = "linux")]
pub mod probe;
#[cfg(target_os = "linux")]
pub mod uinput;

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

/// Where a pad reports the force feedback the system asked it to render.
///
/// A pad learns the request from the platform — on Linux the kernel hands a
/// `uinput` device the effect a game uploaded and the `EV_FF` events that start
/// and stop it — and reports it as one strength in `0.0..=1.0`. The session
/// layer only sees that number, so it never learns where it came from and a
/// backend can be added without touching it.
///
/// The sink is passed to the pad through [`VirtualPad::attach_rumble`], which is
/// why a fake pad can emit a request in a test: it keeps the sink it was given
/// and calls [`RumbleSink::report`] whenever it likes. There is deliberately no
/// polling method on the trait: a pad that has nothing to report costs nothing.
#[derive(Clone, Default)]
pub struct RumbleSink {
    callback: Option<Arc<dyn Fn(f32) + Send + Sync>>,
}

impl fmt::Debug for RumbleSink {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RumbleSink")
            .field("wired", &self.callback.is_some())
            .finish()
    }
}

impl RumbleSink {
    /// Wires the callback that receives every report.
    pub fn new(callback: impl Fn(f32) + Send + Sync + 'static) -> Self {
        Self {
            callback: Some(Arc::new(callback)),
        }
    }

    /// A sink nothing listens to, for a pad with no client behind it.
    #[must_use]
    pub const fn silent() -> Self {
        Self { callback: None }
    }

    /// Reports one request, exactly as the pad learned it.
    ///
    /// The value is passed through untouched: the `0.0..=1.0` domain is
    /// enforced once, where the wire message is built
    /// (`mando_core::ServerMessage::rumble`), so a pad cannot invent a second
    /// scale and the clamp cannot be forgotten here.
    pub fn report(&self, value: f32) {
        if let Some(callback) = &self.callback {
            callback(value);
        }
    }
}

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

    /// Wires the sink this pad reports force feedback to.
    ///
    /// The session calls this once, right after the factory creates the pad, so
    /// the sink belongs to that client's connection. The default does nothing:
    /// a backend that cannot feel the kernel asking for rumble simply never
    /// reports it, which is what [`NullPad`] needs.
    fn attach_rumble(&mut self, _sink: RumbleSink) {}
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

/// Where the server gets the pads it hands to its clients.
///
/// One factory lives for the whole server process and creates one pad per
/// connected client, which is also the moment the kernel device is created.
pub trait PadFactory: Send + Sync + std::fmt::Debug {
    /// Creates one pad, ready to receive events.
    ///
    /// # Errors
    ///
    /// Returns [`PadError`] when no device can be created on this machine.
    fn create(&self) -> PadResult<Box<dyn VirtualPad>>;
}

/// The fallback factory: every pad is a [`NullPad`].
///
/// Used when the platform has no real backend or the real one cannot create a
/// device, so clients still connect and report their state.
#[derive(Debug, Default, Clone, Copy)]
pub struct NullFactory;

impl PadFactory for NullFactory {
    fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
        Ok(Box::new(NullPad))
    }
}

/// The real pad backend of this platform, or [`None`] when it has none.
#[must_use]
pub fn platform_factory() -> Option<Arc<dyn PadFactory>> {
    #[cfg(target_os = "linux")]
    {
        Some(Arc::new(uinput::UinputFactory))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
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
    use std::sync::Mutex;

    #[test]
    fn a_wired_sink_reports_every_request_in_order() {
        // Red environment: make `RumbleSink::report` drop the value (or skip the
        // callback) and nothing reaches this list, so a pad can never tell the
        // server that the system asked for rumble.
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = RumbleSink::new({
            let seen = Arc::clone(&seen);
            move |value| seen.lock().unwrap().push(value)
        });

        sink.report(0.25);
        sink.report(0.0);
        sink.report(1.0);

        assert_eq!(seen.lock().unwrap().as_slice(), [0.25, 0.0, 1.0]);
        assert!(format!("{sink:?}").contains("wired: true"));
    }

    #[test]
    fn a_silent_sink_accepts_reports_and_defaults_to_silent() {
        // Red environment: make a sink without a callback panic (or require one)
        // and `NullPad`, which is wired to a silent sink by default, becomes a
        // pad that cannot be attached to a client at all.
        let silent = RumbleSink::silent();
        silent.report(0.5);
        RumbleSink::default().report(0.5);
        assert!(format!("{silent:?}").contains("wired: false"));

        // The trait's default is a no-op: a pad that cannot rumble ignores it.
        let mut pad = NullPad;
        pad.attach_rumble(RumbleSink::new(|_| unreachable!("NullPad must not report")));
        assert!(pad.set_button(PadButton::A, true).is_ok());
    }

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
