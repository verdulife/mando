//! Real virtual pads on Linux, created through `/dev/uinput`.
//!
//! One pad owns one `uinput` file descriptor, and that descriptor lives in its
//! own thread. The handle the session layer holds only sends commands, so
//! kernel writes stay ordered and off the async runtime, and a disconnect that
//! drops the handle ends the thread, which closes the descriptor: the kernel
//! then destroys the device and every held button and axis with it (ADR 0002).
//!
//! The same thread also reads the descriptor, because force feedback only exists
//! in that direction: a game's effect upload, its erase and the play/stop events
//! it writes all arrive as events on the `uinput` device. The descriptor is put
//! in non-blocking mode once, so a read never parks the thread that must keep
//! writing input, and the loop alternates between draining the device, draining
//! its command channel and one bounded wait (ADR 0002, wakeup cost).

use crate::{PadError, PadFactory, PadResult, RumbleSink, VirtualPad};
use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventSummary, EventType, FFEffectCode,
    FFEffectKind, InputEvent, InputId, KeyCode, UInputCode, UInputEvent, UinputAbsSetup,
};
use mando_core::{PadAxis, PadButton};
use nix::fcntl::{FcntlArg, OFlag, fcntl};
use std::collections::BTreeMap;
use std::io;
use std::os::fd::AsRawFd;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Name SDL's built-in mapping keys on to recognise an Xbox 360 pad.
pub const NAME: &str = "Microsoft X-Box 360 pad";

/// Vendor of the Xbox 360 controller.
pub const VENDOR: u16 = 0x045e;

/// Product of the wired Xbox 360 controller.
pub const PRODUCT: u16 = 0x028e;

/// Version reported by the wired Xbox 360 controller.
pub const VERSION: u16 = 0x0114;

/// Lower bound the kernel sees for a stick.
pub const STICK_MIN: i32 = -32768;

/// Upper bound the kernel sees for a stick.
pub const STICK_MAX: i32 = 32767;

/// Lower bound the kernel sees for a trigger.
pub const TRIGGER_MIN: i32 = 0;

/// Upper bound the kernel sees for a trigger.
pub const TRIGGER_MAX: i32 = 255;

/// The device node the kernel exposes for userspace-created input devices.
const UINPUT_PATH: &str = "/dev/uinput";

/// How many force-feedback effects one client may hold at once.
///
/// A game needs a handful at most, and the bound keeps every effect id well below
/// `FF_GAIN` (`0x60`), so an id can never be confused with the device-wide gain
/// the kernel sends on the same event type.
const FF_EFFECTS_MAX: u32 = 16;

/// How long the actor waits when there is nothing to do.
///
/// The command channel wakes the thread immediately, so this timeout bounds one
/// thing only: how late a force-feedback event can be noticed. Four milliseconds
/// is a quarter of a 60 Hz frame, and it costs **250 wakeups per second per idle
/// pad** — one condvar timeout plus one `read` that returns `EAGAIN` each,
/// measured at 245 wakeups/s and 0.35 % of one core for a pad with nothing to do.
/// A press or an axis still lands the moment it is sent, because waiting on the
/// channel ends as soon as a command arrives.
const DEVICE_POLL_INTERVAL: Duration = Duration::from_millis(4);

/// `EV_FF` code the kernel uses for the device-wide gain, not for an effect.
const GAIN_CODE: u16 = FFEffectCode::FF_GAIN.0;

/// The identity SDL, Steam and Proton use to recognise an Xbox 360 pad.
#[must_use]
pub fn input_id() -> InputId {
    InputId::new(BusType::BUS_USB, VENDOR, PRODUCT, VERSION)
}

/// Every key code the device declares, in the order ADR 0002 names them.
///
/// `BTN_TL2` and `BTN_TR2` are declared even though the layout has no trigger
/// buttons: the pad reports triggers as `ABS_Z`/`ABS_RZ`, and SDL's mapping
/// expects the whole Xbox 360 key set to be present. The four `BTN_DPAD_*` keys
/// are what a D-pad press is reported as; SDL maps them to the hat.
pub const KEY_CODES: [KeyCode; 16] = [
    KeyCode::BTN_SOUTH,
    KeyCode::BTN_EAST,
    KeyCode::BTN_NORTH,
    KeyCode::BTN_WEST,
    KeyCode::BTN_TL,
    KeyCode::BTN_TR,
    KeyCode::BTN_TL2,
    KeyCode::BTN_TR2,
    KeyCode::BTN_SELECT,
    KeyCode::BTN_START,
    KeyCode::BTN_THUMBL,
    KeyCode::BTN_THUMBR,
    KeyCode::BTN_DPAD_UP,
    KeyCode::BTN_DPAD_DOWN,
    KeyCode::BTN_DPAD_LEFT,
    KeyCode::BTN_DPAD_RIGHT,
];

/// Every button of the pad, in the order of [`KEY_CODES`].
pub const ALL_BUTTONS: [PadButton; 14] = [
    PadButton::A,
    PadButton::B,
    PadButton::X,
    PadButton::Y,
    PadButton::LeftShoulder,
    PadButton::RightShoulder,
    PadButton::Back,
    PadButton::Start,
    PadButton::LeftThumb,
    PadButton::RightThumb,
    PadButton::Up,
    PadButton::Down,
    PadButton::Left,
    PadButton::Right,
];

/// Every axis of the pad, sticks first.
pub const ALL_AXES: [PadAxis; 6] = [
    PadAxis::LeftX,
    PadAxis::LeftY,
    PadAxis::RightX,
    PadAxis::RightY,
    PadAxis::LeftTrigger,
    PadAxis::RightTrigger,
];

/// Kernel key code of one pad button.
#[must_use]
pub const fn button_code(button: PadButton) -> KeyCode {
    match button {
        PadButton::A => KeyCode::BTN_SOUTH,
        PadButton::B => KeyCode::BTN_EAST,
        // Two conventions disagree here. The kernel header names these codes after
        // positions and defines `BTN_X == BTN_NORTH`, which is what this mapping used
        // to follow. But the consumers that matter read the *left* button as
        // `BTN_WEST`: reported from use, with the header's naming, pressing X showed up
        // as Y in a gamepad tester and in games. So the phone's X, drawn on the left,
        // goes to `BTN_WEST`, and Y, drawn on top, to `BTN_NORTH`.
        // Do not restore the header naming without testing in a real consumer first.
        PadButton::X => KeyCode::BTN_WEST,
        PadButton::Y => KeyCode::BTN_NORTH,
        PadButton::LeftShoulder => KeyCode::BTN_TL,
        PadButton::RightShoulder => KeyCode::BTN_TR,
        PadButton::Back => KeyCode::BTN_SELECT,
        PadButton::Start => KeyCode::BTN_START,
        PadButton::LeftThumb => KeyCode::BTN_THUMBL,
        PadButton::RightThumb => KeyCode::BTN_THUMBR,
        PadButton::Up => KeyCode::BTN_DPAD_UP,
        PadButton::Down => KeyCode::BTN_DPAD_DOWN,
        PadButton::Left => KeyCode::BTN_DPAD_LEFT,
        PadButton::Right => KeyCode::BTN_DPAD_RIGHT,
    }
}

/// Kernel absolute axis code of one stick or trigger.
#[must_use]
pub const fn axis_code(axis: PadAxis) -> AbsoluteAxisCode {
    match axis {
        PadAxis::LeftX => AbsoluteAxisCode::ABS_X,
        PadAxis::LeftY => AbsoluteAxisCode::ABS_Y,
        PadAxis::RightX => AbsoluteAxisCode::ABS_RX,
        PadAxis::RightY => AbsoluteAxisCode::ABS_RY,
        PadAxis::LeftTrigger => AbsoluteAxisCode::ABS_Z,
        PadAxis::RightTrigger => AbsoluteAxisCode::ABS_RZ,
    }
}

/// Range declared to the kernel for one axis.
#[must_use]
pub const fn axis_range(axis: PadAxis) -> (i32, i32) {
    if axis.is_trigger() {
        (TRIGGER_MIN, TRIGGER_MAX)
    } else {
        (STICK_MIN, STICK_MAX)
    }
}

/// Maps a stick position `-1.0..=1.0` to `-32768..=32767`.
///
/// [`stick_value`] and [`trigger_value`] are the only place the browser domain
/// becomes the kernel domain. Each half of the travel owns its own range, so
/// both endpoints are exact, and a reading that is not a finite number leaves
/// the stick centred instead of pinning it to a rail.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to the axis range and rounded, so the cast cannot truncate"
)]
pub fn stick_value(value: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    let clamped = value.clamp(-1.0, 1.0);
    if clamped >= 1.0 {
        return STICK_MAX;
    }
    if clamped <= -1.0 {
        return STICK_MIN;
    }
    let scaled = if clamped >= 0.0 {
        clamped * 32767.0
    } else {
        clamped * 32768.0
    };
    scaled.round() as i32
}

/// Maps a trigger position `0.0..=1.0` to `0..=255`, rounded to the nearest
/// step so a half-pressed trigger is `128` and not `127`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped to the trigger range and rounded, so the cast cannot truncate"
)]
pub fn trigger_value(value: f32) -> i32 {
    if !value.is_finite() {
        return TRIGGER_MIN;
    }
    let clamped = value.clamp(0.0, 1.0);
    if clamped >= 1.0 {
        return TRIGGER_MAX;
    }
    if clamped <= 0.0 {
        return TRIGGER_MIN;
    }
    (clamped * 255.0).round() as i32
}

/// Whether this axis is one of the two vertical sticks.
///
/// The pair is where the browser's convention and the kernel's meet, and the only
/// two axes whose reading has to change sign on the way to the device.
#[must_use]
pub const fn is_vertical_stick(axis: PadAxis) -> bool {
    matches!(axis, PadAxis::LeftY | PadAxis::RightY)
}

/// Kernel value of one axis reading, scaled by that axis' own range.
///
/// This is the single place the two conventions meet, and the only place one
/// becomes the other:
///
/// * the browser sends `leftY`/`rightY` **positive upwards** — `mando-joystick`
///   negates the pointer delta before dispatching — and `leftX`/`rightX` positive
///   to the right;
/// * the kernel's `ABS_Y`/`ABS_RY` on an Xbox 360 pad run from **minimum at the
///   top** to maximum at the bottom, which is how SDL and the Gamepad API read
///   them, while `ABS_X`/`ABS_RX` run minimum left, maximum right.
///
/// So a positive vertical reading is the axis minimum and is negated here, once,
/// before the scale is applied (negating first keeps both rails exact: `-1.0` must
/// reach `STICK_MAX`). The horizontal axes already agree and are passed through,
/// and the D-pad is not an axis at all: it resolves to `BTN_DPAD_*` in
/// `mando_core::pad`.
#[must_use]
pub fn axis_value(axis: PadAxis, value: f32) -> i32 {
    if axis.is_trigger() {
        return trigger_value(value);
    }
    if is_vertical_stick(axis) {
        return stick_value(-value);
    }
    stick_value(value)
}

/// One command for the thread that owns the device.
#[derive(Debug, Clone)]
enum Command {
    Button {
        button: PadButton,
        pressed: bool,
    },
    Axis {
        axis: PadAxis,
        value: f32,
    },
    Reset,
    /// The sink this pad reports the kernel's force feedback to.
    AttachRumble(RumbleSink),
}

/// A virtual pad whose `/dev/uinput` descriptor is owned by its own thread.
#[derive(Debug)]
pub struct UinputPad {
    commands: Option<Sender<Command>>,
    thread: Option<JoinHandle<()>>,
}

impl UinputPad {
    /// Creates the kernel device and starts the thread that owns it.
    ///
    /// Returns only once the device exists, so a handle that comes back can
    /// always be written to, and returns [`PadError`] when this machine cannot
    /// create virtual pads at all.
    pub fn open() -> PadResult<Self> {
        let (commands, receiver) = mpsc::channel();
        let (ready, created) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("mando-uinput".to_owned())
            .spawn(move || run(&receiver, &ready))
            .map_err(|error| {
                PadError::Unavailable(format!(
                    "no se pudo arrancar el hilo del mando virtual: {error}"
                ))
            })?;
        match created.recv() {
            Ok(Ok(())) => Ok(Self {
                commands: Some(commands),
                thread: Some(thread),
            }),
            Ok(Err(error)) => {
                let _ = thread.join();
                Err(error)
            }
            Err(_) => {
                let _ = thread.join();
                Err(PadError::Unavailable(
                    "el hilo del mando virtual terminó antes de crear el dispositivo".to_owned(),
                ))
            }
        }
    }

    fn send(&self, command: Command) -> PadResult<()> {
        match &self.commands {
            Some(sender) => sender.send(command).map_err(|_| {
                PadError::Unavailable("el hilo del mando virtual ya no escucha".to_owned())
            }),
            None => Err(PadError::Unavailable(
                "el mando virtual ya está cerrado".to_owned(),
            )),
        }
    }
}

impl VirtualPad for UinputPad {
    fn set_button(&mut self, button: PadButton, pressed: bool) -> PadResult<()> {
        self.send(Command::Button { button, pressed })
    }

    fn set_axis(&mut self, axis: PadAxis, value: f32) -> PadResult<()> {
        self.send(Command::Axis { axis, value })
    }

    fn reset(&mut self) -> PadResult<()> {
        self.send(Command::Reset)
    }

    fn attach_rumble(&mut self, sink: RumbleSink) {
        // A closed actor means the pad is already being destroyed, so there is
        // nobody left to tell and nothing the caller could do about it.
        let _dropped = self.send(Command::AttachRumble(sink));
    }
}

/// Dropping the handle ends the thread and destroys the device.
///
/// The actor drops the [`VirtualDevice`], which closes the `/dev/uinput`
/// descriptor; the kernel's `uinput_release` then destroys the device together
/// with every pressed key and axis. That is what `UI_DEV_DESTROY` asks for, and
/// closing the descriptor is the only way to reach it from safe Rust: the ioctl
/// itself is `unsafe` and this workspace forbids `unsafe_code` (ADR 0002).
///
/// The release does not depend on the caller sending a "release all" first: it
/// is the close that guarantees a disconnected client cannot leave a phantom
/// controller or a stuck button behind.
impl Drop for UinputPad {
    fn drop(&mut self) {
        // Closing the channel is what stops the loop, so the descriptor is
        // dropped there, in the thread that wrote to it, and never here.
        self.commands = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Owns the device for its whole life and applies commands in arrival order.
fn run(receiver: &Receiver<Command>, ready: &Sender<PadResult<()>>) {
    let mut device = match create_device() {
        Ok(device) => device,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    if let Err(error) = set_nonblocking(&device) {
        let _ = ready.send(Err(error));
        return;
    }
    if ready.send(Ok(())).is_err() {
        return;
    }

    let mut decoder = RumbleDecoder::default();
    let mut sink = RumbleSink::silent();
    loop {
        // 1. Commands first. The sink this pad reports to must be in place
        //    before the first effect can be reported, and a press must never
        //    wait behind a device read.
        while let Ok(command) = receiver.try_recv() {
            apply(&mut device, command, &mut sink);
        }
        // 2. Everything the kernel has for this pad: the effects a game uploads
        //    and erases, and the play/stop events it writes from its side.
        drain_device(&mut device, &mut decoder, &sink);
        // 3. Sleep until a command arrives, bounded so nothing the kernel writes
        //    waits longer than one tick.
        match receiver.recv_timeout(DEVICE_POLL_INTERVAL) {
            Ok(command) => apply(&mut device, command, &mut sink),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn create_device() -> PadResult<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for key in KEY_CODES {
        keys.insert(key);
    }

    // Rumble is the only effect this pad can render, and `FF_GAIN` is the global
    // volume a game may turn down; both are decoded in `RumbleDecoder`.
    let mut effects = AttributeSet::<FFEffectCode>::new();
    effects.insert(FFEffectCode::FF_RUMBLE);
    effects.insert(FFEffectCode::FF_GAIN);

    let mut builder = VirtualDevice::builder()
        .map_err(|error| failure(&error))?
        .name(NAME)
        .input_id(input_id())
        .with_keys(&keys)?
        .with_ff(&effects)?
        .with_ff_effects_max(FF_EFFECTS_MAX);
    for axis in ALL_AXES {
        let (minimum, maximum) = axis_range(axis);
        let info = AbsInfo::new(0, minimum, maximum, 0, 0, 0);
        builder = builder.with_absolute_axis(&UinputAbsSetup::new(axis_code(axis), info))?;
    }
    builder.build().map_err(|error| failure(&error))
}

/// Puts the descriptor in non-blocking mode, so one thread can own both
/// directions.
///
/// The kernel's force-feedback requests only exist on the read side, and a
/// blocking read would park the thread that must keep writing input. `nix`
/// wraps the two `fcntl` calls, so this stays safe Rust: the alternative is the
/// raw `unsafe` ioctl the workspace forbids.
fn set_nonblocking(device: &VirtualDevice) -> PadResult<()> {
    let fd = device.as_raw_fd();
    fcntl(fd, FcntlArg::F_GETFL)
        .and_then(|flags| {
            fcntl(
                fd,
                FcntlArg::F_SETFL(OFlag::from_bits_retain(flags) | OFlag::O_NONBLOCK),
            )
        })
        .map_err(|error| {
            PadError::Unavailable(format!(
                "no se pudo preparar {UINPUT_PATH} para leer la vibración: {error}"
            ))
        })?;
    Ok(())
}

/// Reports a uinput failure in the user's language, naming the node.
fn failure(error: &io::Error) -> PadError {
    PadError::Unavailable(format!(
        "no se pudo crear el mando virtual en {UINPUT_PATH}: {error}"
    ))
}

/// Applies one command: pad events go to the kernel, the rumble sink is kept.
fn apply(device: &mut VirtualDevice, command: Command, sink: &mut RumbleSink) {
    match command {
        Command::AttachRumble(attached) => *sink = attached,
        Command::Button { button, pressed } => write(device, &[key_event(button, pressed)]),
        Command::Axis { axis, value } => {
            write(device, &[axis_event(axis, axis_value(axis, value))]);
        }
        Command::Reset => write(device, &neutral_events()),
    }
}

/// Writes one command as a single batch, which `emit` closes with `SYN_REPORT`.
fn write(device: &mut VirtualDevice, events: &[InputEvent]) {
    if let Err(error) = device.emit(events) {
        tracing::warn!(
            %error,
            "no se pudo escribir en el mando virtual: el cliente sigue conectado"
        );
    }
}

fn key_event(button: PadButton, pressed: bool) -> InputEvent {
    InputEvent::new(EventType::KEY.0, button_code(button).0, i32::from(pressed))
}

fn axis_event(axis: PadAxis, value: i32) -> InputEvent {
    InputEvent::new(EventType::ABSOLUTE.0, axis_code(axis).0, value)
}

/// Every button released and every axis centred, in one batch.
fn neutral_events() -> Vec<InputEvent> {
    let mut events = Vec::with_capacity(ALL_BUTTONS.len() + ALL_AXES.len());
    for button in ALL_BUTTONS {
        events.push(key_event(button, false));
    }
    for axis in ALL_AXES {
        events.push(axis_event(axis, axis_value(axis, 0.0)));
    }
    events
}

/// Reads everything the kernel has for this pad, without ever blocking.
///
/// The descriptor is non-blocking, so an empty ring buffer is `EAGAIN` and not a
/// reason to log anything. Batches are drained until the kernel has nothing
/// more, so a burst of force-feedback events is handled in one pass.
fn drain_device(device: &mut VirtualDevice, decoder: &mut RumbleDecoder, sink: &RumbleSink) {
    loop {
        let events = match read_events(device) {
            Ok(events) => events,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return,
            Err(error) => {
                tracing::warn!(%error, "no se pudo leer del mando virtual");
                return;
            }
        };
        if events.is_empty() {
            return;
        }
        for event in events {
            handle_device_event(device, event, decoder, sink);
        }
    }
}

fn read_events(device: &mut VirtualDevice) -> io::Result<Vec<InputEvent>> {
    Ok(device.fetch_events()?.collect())
}

/// Turns one event the kernel wrote to the `uinput` descriptor into what it
/// means for this pad.
fn handle_device_event(
    device: &mut VirtualDevice,
    event: InputEvent,
    decoder: &mut RumbleDecoder,
    sink: &RumbleSink,
) {
    match event.destructure() {
        EventSummary::UInput(_, UInputCode::UI_FF_UPLOAD, request) => {
            let request = UInputEvent::new(UInputCode::UI_FF_UPLOAD, request);
            match device.process_ff_upload(request) {
                Ok(upload) => {
                    let effect_id = upload.effect_id();
                    match upload.effect().kind {
                        FFEffectKind::Rumble {
                            strong_magnitude,
                            weak_magnitude,
                        } => decoder.uploaded(effect_id, strong_magnitude.max(weak_magnitude)),
                        _ => decoder.erased(effect_id),
                    }
                    // Dropping `upload` is what answers the kernel with
                    // `UI_END_FF_UPLOAD`: without it the game's `EVIOCSFF` stays
                    // blocked and the effect never exists.
                }
                Err(error) => tracing::warn!(%error, "no se pudo aceptar un efecto de vibración"),
            }
        }
        EventSummary::UInput(_, UInputCode::UI_FF_ERASE, request) => {
            let request = UInputEvent::new(UInputCode::UI_FF_ERASE, request);
            match device.process_ff_erase(request) {
                Ok(erase) => {
                    if let Ok(effect_id) = i16::try_from(erase.effect_id()) {
                        decoder.erased(effect_id);
                    }
                }
                Err(error) => tracing::warn!(%error, "no se pudo borrar un efecto de vibración"),
            }
        }
        EventSummary::ForceFeedback(_, code, value) => {
            if let Some(strength) = decoder.playback(code.0, value) {
                sink.report(strength);
            }
        }
        _ => {}
    }
}

/// What the pad learned from the kernel about force feedback.
///
/// Pure on purpose: it turns the events a `uinput` device receives into the one
/// strength the phone must feel, so the decoding is tested without a device.
#[derive(Debug)]
struct RumbleDecoder {
    /// Every rumble effect the client uploaded, by effect id, in kernel units.
    effects: BTreeMap<i16, u16>,
    /// Device-wide gain, `0xFFFF` (neutral) until a client changes it.
    gain: u16,
}

impl Default for RumbleDecoder {
    fn default() -> Self {
        Self {
            effects: BTreeMap::new(),
            gain: u16::MAX,
        }
    }
}

impl RumbleDecoder {
    /// Remembers an uploaded rumble effect, as its strongest motor.
    fn uploaded(&mut self, effect_id: i16, magnitude: u16) {
        self.effects.insert(effect_id, magnitude);
    }

    /// Forgets an effect that was erased or replaced by another kind.
    fn erased(&mut self, effect_id: i16) {
        self.effects.remove(&effect_id);
    }

    /// Decodes one `EV_FF` event into the strength to report, if any.
    ///
    /// Play and stop are gated by the effect's own magnitude, which is what a
    /// game uploaded, scaled by `FF_GAIN` and by nothing else. The result cannot
    /// leave `0.0..=1.0` by construction; the wire clamp stays in the single
    /// place that builds the message (`mando_core::ServerMessage::rumble`).
    fn playback(&mut self, code: u16, value: i32) -> Option<f32> {
        if code == GAIN_CODE {
            // The kernel's gain is `0..=0xFFFF`; a value outside that scale is
            // unusable, so it is fitted to the kernel's own domain here. This is
            // not the browser domain: that one is clamped where the message is
            // built.
            self.gain = u16::try_from(value.clamp(0, i32::from(u16::MAX))).unwrap_or(u16::MAX);
            return None;
        }
        let effect_id = i16::try_from(code).ok()?;
        let magnitude = *self.effects.get(&effect_id)?;
        if value == 0 {
            return Some(0.0);
        }
        let full = f32::from(u16::MAX);
        Some(f32::from(magnitude) / full * f32::from(self.gain) / full)
    }
}

/// Creates one real pad per connected client.
#[derive(Debug, Default, Clone, Copy)]
pub struct UinputFactory;

impl PadFactory for UinputFactory {
    fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
        UinputPad::open().map(|pad| Box::new(pad) as Box<dyn VirtualPad>)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use evdev::{AbsoluteAxisCode, BusType, KeyCode};

    /// Red when the decoder stops scaling an effect by the magnitude the client
    /// uploaded: a half-strength rumble would reach the phone as full strength.
    #[test]
    fn playing_a_rumble_effect_reports_the_uploaded_magnitude() {
        let mut decoder = RumbleDecoder::default();
        decoder.uploaded(3, 0x8000);
        let half = decoder.playback(3, 1).expect("a played effect is reported");
        assert!((half - 0.5).abs() < 0.001, "{half}");

        decoder.uploaded(4, 0);
        assert_eq!(
            decoder.playback(4, 1),
            Some(0.0),
            "an effect uploaded with no strength reports silence"
        );
    }

    /// Red when stopping is decoded as anything but silence, or the stop is not
    /// reported at all and the phone keeps buzzing after the game let go.
    #[test]
    fn stopping_a_rumble_effect_reports_silence() {
        let mut decoder = RumbleDecoder::default();
        decoder.uploaded(3, u16::MAX);
        assert_eq!(decoder.playback(3, 1), Some(1.0));
        assert_eq!(decoder.playback(3, 0), Some(0.0));
    }

    /// Red when `FF_GAIN` is treated as an effect id (which would report a
    /// strength for "effect 96"), when the gain stops scaling playback, or when
    /// the decoded value escapes `0.0..=1.0`.
    #[test]
    fn the_gain_scales_playback_and_is_not_a_request_of_its_own() {
        let mut decoder = RumbleDecoder::default();
        decoder.uploaded(1, u16::MAX);
        let full = decoder.playback(1, 1).expect("a played effect is reported");
        assert_eq!(full, 1.0, "full strength is the top of the domain");
        assert!(full <= 1.0, "the decoded value cannot leave the domain");

        assert_eq!(
            decoder.playback(GAIN_CODE, 0x4000),
            None,
            "the gain changes the volume, it is not a request of its own"
        );
        let scaled = decoder.playback(1, 1).expect("still playing");
        assert!((scaled - 0.25).abs() < 0.001, "{scaled}");

        // A gain outside the kernel's own scale cannot lift the value over 1.0.
        assert_eq!(decoder.playback(GAIN_CODE, 1_048_576), None);
        assert_eq!(decoder.playback(1, 1), Some(1.0));
    }

    /// Red when an unknown or already erased effect reports something: the phone
    /// would buzz for an effect the game removed.
    #[test]
    fn an_unknown_or_erased_effect_reports_nothing() {
        let mut decoder = RumbleDecoder::default();
        assert_eq!(decoder.playback(7, 1), None, "no effect was uploaded");
        decoder.uploaded(7, u16::MAX);
        assert!(decoder.playback(7, 1).is_some());
        decoder.erased(7);
        assert_eq!(decoder.playback(7, 1), None);
    }

    /// Red when the declared identity drifts from the one in ADR 0002: SDL's
    /// built-in mapping is keyed on exactly these four values.
    #[test]
    fn the_device_identity_is_the_one_sdl_maps_to_an_xbox_360_pad() {
        assert_eq!(NAME, "Microsoft X-Box 360 pad");
        let id = input_id();
        assert_eq!(id.bus_type(), BusType::BUS_USB);
        assert_eq!(id.vendor(), 0x045e);
        assert_eq!(id.product(), 0x028e);
        assert_eq!(id.version(), 0x0114);
    }

    /// Red when a capability is dropped or reordered: ADR 0002 lists the twelve
    /// Xbox 360 keys a pad must declare, and the four `BTN_DPAD_*` keys are what
    /// a D-pad press is reported as.
    #[test]
    fn the_declared_key_capabilities_are_the_sixteen_xbox_360_keys() {
        assert_eq!(
            KEY_CODES,
            [
                KeyCode::BTN_SOUTH,
                KeyCode::BTN_EAST,
                KeyCode::BTN_NORTH,
                KeyCode::BTN_WEST,
                KeyCode::BTN_TL,
                KeyCode::BTN_TR,
                KeyCode::BTN_TL2,
                KeyCode::BTN_TR2,
                KeyCode::BTN_SELECT,
                KeyCode::BTN_START,
                KeyCode::BTN_THUMBL,
                KeyCode::BTN_THUMBR,
                KeyCode::BTN_DPAD_UP,
                KeyCode::BTN_DPAD_DOWN,
                KeyCode::BTN_DPAD_LEFT,
                KeyCode::BTN_DPAD_RIGHT,
            ]
        );
    }

    /// Red when a button maps to the wrong key code or two buttons collide.
    #[test]
    fn every_pad_button_maps_to_its_kernel_key_code() {
        let expected = [
            (PadButton::A, KeyCode::BTN_SOUTH),
            (PadButton::B, KeyCode::BTN_EAST),
            // Positional convention, see `button_code`: X is the left button and the
            // consumers read that as `BTN_WEST`.
            (PadButton::X, KeyCode::BTN_WEST),
            (PadButton::Y, KeyCode::BTN_NORTH),
            (PadButton::LeftShoulder, KeyCode::BTN_TL),
            (PadButton::RightShoulder, KeyCode::BTN_TR),
            (PadButton::Back, KeyCode::BTN_SELECT),
            (PadButton::Start, KeyCode::BTN_START),
            (PadButton::LeftThumb, KeyCode::BTN_THUMBL),
            (PadButton::RightThumb, KeyCode::BTN_THUMBR),
            (PadButton::Up, KeyCode::BTN_DPAD_UP),
            (PadButton::Down, KeyCode::BTN_DPAD_DOWN),
            (PadButton::Left, KeyCode::BTN_DPAD_LEFT),
            (PadButton::Right, KeyCode::BTN_DPAD_RIGHT),
        ];
        for (button, code) in expected {
            assert_eq!(button_code(button), code, "{button:?}");
        }
        assert_eq!(expected.len(), ALL_BUTTONS.len());
        for (index, button) in ALL_BUTTONS.into_iter().enumerate() {
            assert_eq!(button_code(button), expected[index].1, "{button:?}");
        }
        for code in expected.map(|(_, code)| code) {
            assert!(
                KEY_CODES.contains(&code),
                "{code:?} must be declared to the kernel"
            );
        }
    }

    /// Red when an axis maps to the wrong code or declares a range the frontend
    /// cannot reach: sticks span `-32768..=32767`, triggers `0..=255`.
    #[test]
    fn every_pad_axis_maps_to_its_kernel_axis_and_range() {
        let expected = [
            (
                PadAxis::LeftX,
                AbsoluteAxisCode::ABS_X,
                STICK_MIN,
                STICK_MAX,
            ),
            (
                PadAxis::LeftY,
                AbsoluteAxisCode::ABS_Y,
                STICK_MIN,
                STICK_MAX,
            ),
            (
                PadAxis::RightX,
                AbsoluteAxisCode::ABS_RX,
                STICK_MIN,
                STICK_MAX,
            ),
            (
                PadAxis::RightY,
                AbsoluteAxisCode::ABS_RY,
                STICK_MIN,
                STICK_MAX,
            ),
            (
                PadAxis::LeftTrigger,
                AbsoluteAxisCode::ABS_Z,
                TRIGGER_MIN,
                TRIGGER_MAX,
            ),
            (
                PadAxis::RightTrigger,
                AbsoluteAxisCode::ABS_RZ,
                TRIGGER_MIN,
                TRIGGER_MAX,
            ),
        ];
        for (axis, code, minimum, maximum) in expected {
            assert_eq!(axis_code(axis), code, "{axis:?}");
            assert_eq!(axis_range(axis), (minimum, maximum), "{axis:?}");
        }
        assert_eq!(expected.len(), ALL_AXES.len());
        for axis in ALL_AXES {
            assert_eq!(
                axis_range(axis),
                if axis.is_trigger() {
                    (TRIGGER_MIN, TRIGGER_MAX)
                } else {
                    (STICK_MIN, STICK_MAX)
                },
                "{axis:?}"
            );
        }
    }

    /// Red when a stick endpoint is off by one (`* 32767.0` for both halves
    /// gives `-32767` at `-1.0`) or the value escapes the declared range.
    #[test]
    fn stick_endpoints_are_exact() {
        assert_eq!(stick_value(-1.0), STICK_MIN);
        assert_eq!(stick_value(-1.0), -32768);
        assert_eq!(stick_value(0.0), 0);
        assert_eq!(stick_value(1.0), STICK_MAX);
        assert_eq!(stick_value(1.0), 32767);

        // Out of domain values are clamped, not wrapped.
        assert_eq!(stick_value(-9.0), STICK_MIN);
        assert_eq!(stick_value(9.0), STICK_MAX);
        // A missing or corrupt reading leaves the stick centred, never pinned.
        assert_eq!(stick_value(f32::NAN), 0);
        assert_eq!(stick_value(f32::INFINITY), 0);
        assert_eq!(stick_value(f32::NEG_INFINITY), 0);

        let mut previous = STICK_MIN;
        for step in 0..=40 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "small sample count, exact in f32"
            )]
            let value = (step as f32) / 20.0 - 1.0;
            let kernel = stick_value(value);
            assert!(
                (STICK_MIN..=STICK_MAX).contains(&kernel),
                "{value} produced {kernel}"
            );
            assert!(kernel >= previous, "{value} broke monotonicity");
            previous = kernel;
        }
    }

    /// Red when a trigger endpoint is off by one: truncating instead of
    /// rounding gives `127` at `0.5` and cannot reach `255` smoothly.
    #[test]
    fn trigger_endpoints_are_exact() {
        assert_eq!(trigger_value(0.0), TRIGGER_MIN);
        assert_eq!(trigger_value(0.0), 0);
        assert_eq!(trigger_value(1.0), TRIGGER_MAX);
        assert_eq!(trigger_value(1.0), 255);
        assert_eq!(trigger_value(0.5), 128);

        assert_eq!(trigger_value(-4.0), TRIGGER_MIN);
        assert_eq!(trigger_value(4.0), TRIGGER_MAX);
        assert_eq!(trigger_value(f32::NAN), 0);

        let mut previous = TRIGGER_MIN;
        for step in 0..=20 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "small sample count, exact in f32"
            )]
            let value = (step as f32) / 20.0;
            let kernel = trigger_value(value);
            assert!(
                (TRIGGER_MIN..=TRIGGER_MAX).contains(&kernel),
                "{value} produced {kernel}"
            );
            assert!(kernel >= previous, "{value} broke monotonicity");
            previous = kernel;
        }
    }

    /// Red when a trigger reading is scaled as a stick, or a stick as a
    /// trigger, which is what happens if the range choice stops following
    /// `PadAxis::is_trigger`.
    ///
    /// The two vertical sticks are left out of the "full reading reaches the
    /// maximum" half on purpose: their sign is inverted between the browser and
    /// the kernel, and
    /// `the_vertical_sticks_are_inverted_between_browser_and_kernel` pins that
    /// direction exactly instead of allowing either rail here.
    #[test]
    fn each_axis_reading_uses_the_scale_of_its_own_range() {
        for axis in ALL_AXES {
            let (_, maximum) = axis_range(axis);
            assert_eq!(axis_value(axis, 0.0), 0, "{axis:?} must rest at zero");
            if matches!(axis, PadAxis::LeftY | PadAxis::RightY) {
                continue;
            }
            assert_eq!(axis_value(axis, 1.0), maximum, "{axis:?}");
        }
        assert_eq!(axis_value(PadAxis::LeftX, -1.0), STICK_MIN);
        assert_eq!(axis_value(PadAxis::LeftTrigger, 1.0), TRIGGER_MAX);
    }

    /// Red when the two conventions are left to meet without a translation: the
    /// browser sends `leftY`/`rightY` positive upwards (`mando-joystick` negates
    /// the pointer delta) while the kernel's `ABS_Y`/`ABS_RY` run from minimum at
    /// the top, so a positive reading has to become the minimum. Red also when the
    /// horizontal axes are caught by the same rule — X is positive to the right on
    /// both sides — and when the inversion loses the scale: only the sign may
    /// change.
    #[test]
    fn the_vertical_sticks_are_inverted_between_browser_and_kernel() {
        for axis in [PadAxis::LeftY, PadAxis::RightY] {
            assert_eq!(
                axis_value(axis, 1.0),
                STICK_MIN,
                "{axis:?} at 1.0 is up, which is the minimum"
            );
            assert_eq!(
                axis_value(axis, -1.0),
                STICK_MAX,
                "{axis:?} at -1.0 is down, which is the maximum"
            );
            assert_eq!(axis_value(axis, 0.0), 0, "{axis:?} must rest in the middle");
        }
        for axis in [PadAxis::LeftX, PadAxis::RightX] {
            assert_eq!(
                axis_value(axis, 1.0),
                STICK_MAX,
                "{axis:?} at 1.0 is right, which is the maximum"
            );
            assert_eq!(
                axis_value(axis, -1.0),
                STICK_MIN,
                "{axis:?} at -1.0 is left, which is the minimum"
            );
        }
        assert_eq!(
            axis_value(PadAxis::LeftY, 0.5),
            STICK_MIN / 2,
            "half travel keeps the scale and only flips the sign"
        );
    }
}
