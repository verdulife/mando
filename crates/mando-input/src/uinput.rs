//! Real virtual pads on Linux, created through `/dev/uinput`.
//!
//! One pad owns one `uinput` file descriptor, and that descriptor lives in its
//! own thread. The handle the session layer holds only sends commands, so
//! kernel writes stay ordered and off the async runtime, and a disconnect that
//! drops the handle ends the thread, which closes the descriptor: the kernel
//! then destroys the device and every held button and axis with it (ADR 0002).

use crate::{PadError, PadFactory, PadResult, VirtualPad};
use evdev::uinput::VirtualDevice;
use evdev::{
    AbsInfo, AbsoluteAxisCode, AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode,
    UinputAbsSetup,
};
use mando_core::{PadAxis, PadButton};
use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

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

/// The identity SDL, Steam and Proton use to recognise an Xbox 360 pad.
#[must_use]
pub fn input_id() -> InputId {
    InputId::new(BusType::BUS_USB, VENDOR, PRODUCT, VERSION)
}

/// Every key code the device declares, in the order ADR 0002 names them.
///
/// `BTN_TL2` and `BTN_TR2` are declared even though the layout has no trigger
/// buttons: the pad reports triggers as `ABS_Z`/`ABS_RZ`, and SDL's mapping
/// expects the whole Xbox 360 key set to be present.
pub const KEY_CODES: [KeyCode; 12] = [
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
];

/// Every button of the pad, in the order of [`KEY_CODES`].
pub const ALL_BUTTONS: [PadButton; 10] = [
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
        PadButton::X => KeyCode::BTN_NORTH,
        PadButton::Y => KeyCode::BTN_WEST,
        PadButton::LeftShoulder => KeyCode::BTN_TL,
        PadButton::RightShoulder => KeyCode::BTN_TR,
        PadButton::Back => KeyCode::BTN_SELECT,
        PadButton::Start => KeyCode::BTN_START,
        PadButton::LeftThumb => KeyCode::BTN_THUMBL,
        PadButton::RightThumb => KeyCode::BTN_THUMBR,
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

/// Kernel value of one axis reading, scaled by that axis' own range.
#[must_use]
pub fn axis_value(axis: PadAxis, value: f32) -> i32 {
    if axis.is_trigger() {
        trigger_value(value)
    } else {
        stick_value(value)
    }
}

/// One command for the thread that owns the device.
#[derive(Debug, Clone, Copy)]
enum Command {
    Button { button: PadButton, pressed: bool },
    Axis { axis: PadAxis, value: f32 },
    Reset,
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
    if ready.send(Ok(())).is_err() {
        return;
    }
    while let Ok(command) = receiver.recv() {
        emit(&mut device, command);
    }
}

fn create_device() -> PadResult<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for key in KEY_CODES {
        keys.insert(key);
    }

    let mut builder = VirtualDevice::builder()
        .map_err(|error| failure(&error))?
        .name(NAME)
        .input_id(input_id())
        .with_keys(&keys)?;
    for axis in ALL_AXES {
        let (minimum, maximum) = axis_range(axis);
        let info = AbsInfo::new(0, minimum, maximum, 0, 0, 0);
        builder = builder.with_absolute_axis(&UinputAbsSetup::new(axis_code(axis), info))?;
    }
    builder.build().map_err(|error| failure(&error))
}

/// Reports a uinput failure in the user's language, naming the node.
fn failure(error: &io::Error) -> PadError {
    PadError::Unavailable(format!(
        "no se pudo crear el mando virtual en {UINPUT_PATH}: {error}"
    ))
}

/// Writes one command as a single batch, which `emit` closes with `SYN_REPORT`.
fn emit(device: &mut VirtualDevice, command: Command) {
    if let Err(error) = device.emit(&events_for(command)) {
        tracing::warn!(
            %error,
            "no se pudo escribir en el mando virtual: el cliente sigue conectado"
        );
    }
}

fn events_for(command: Command) -> Vec<InputEvent> {
    match command {
        Command::Button { button, pressed } => vec![key_event(button, pressed)],
        Command::Axis { axis, value } => vec![axis_event(axis, axis_value(axis, value))],
        Command::Reset => neutral_events(),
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
    /// key codes an Xbox 360 pad must declare, triggers included.
    #[test]
    fn the_declared_key_capabilities_are_the_twelve_xbox_360_buttons() {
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
            ]
        );
    }

    /// Red when a button maps to the wrong key code or two buttons collide.
    #[test]
    fn every_pad_button_maps_to_its_kernel_key_code() {
        let expected = [
            (PadButton::A, KeyCode::BTN_SOUTH),
            (PadButton::B, KeyCode::BTN_EAST),
            (PadButton::X, KeyCode::BTN_NORTH),
            (PadButton::Y, KeyCode::BTN_WEST),
            (PadButton::LeftShoulder, KeyCode::BTN_TL),
            (PadButton::RightShoulder, KeyCode::BTN_TR),
            (PadButton::Back, KeyCode::BTN_SELECT),
            (PadButton::Start, KeyCode::BTN_START),
            (PadButton::LeftThumb, KeyCode::BTN_THUMBL),
            (PadButton::RightThumb, KeyCode::BTN_THUMBR),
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
    #[test]
    fn each_axis_reading_uses_the_scale_of_its_own_range() {
        for axis in ALL_AXES {
            let (_, maximum) = axis_range(axis);
            assert_eq!(axis_value(axis, 0.0), 0, "{axis:?} must rest at zero");
            assert_eq!(axis_value(axis, 1.0), maximum, "{axis:?}");
        }
        assert_eq!(axis_value(PadAxis::LeftX, -1.0), STICK_MIN);
        assert_eq!(axis_value(PadAxis::LeftTrigger, 1.0), TRIGGER_MAX);
    }
}
