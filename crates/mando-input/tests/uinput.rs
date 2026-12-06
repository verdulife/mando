//! Integration tests for the real `/dev/uinput` pad.
//!
//! Every test here needs a writable `/dev/uinput` and fails with the exact fix
//! when this machine cannot create virtual pads: skipping silently would hide
//! the only thing that proves a client gets a real controller.
//!
//! Each test states, in its own comment, the environment that turns it red.

#![cfg(target_os = "linux")]

use evdev::{
    AbsoluteAxisCode, Device, FFEffectCode, FFEffectData, FFEffectKind, FFReplay, FFTrigger,
    KeyCode,
};
use mando_core::{PadAxis, PadButton};
use mando_input::uinput::{
    NAME, PRODUCT, STICK_MAX, STICK_MIN, TRIGGER_MAX, TRIGGER_MIN, UinputPad, VENDOR,
};
use mando_input::{RumbleSink, VirtualPad};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How long a kernel change is allowed to take before the test calls it absent.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Serialises the tests of this file.
///
/// They all look for *the* Xbox 360 pad in sysfs, so two running at once would
/// each see the other's device and fail for the wrong reason.
fn exclusive() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Fails with the exact fix when this machine cannot create virtual pads.
///
/// Red environment: `/dev/uinput` missing, the `uinput` module not loaded, or
/// no udev rule (ADR 0004) granting this user write access to the node.
fn require_uinput() {
    if let Err(error) = std::fs::OpenOptions::new().write(true).open("/dev/uinput") {
        panic!(
            "these tests create real virtual pads and need a writable /dev/uinput: {error}\n\
             run `sudo modprobe uinput`, install the udev rule from ADR 0004 \
             (or run the tests as root) and rerun `cargo test -p mando-input`"
        );
    }
}

fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

/// Sysfs directories, one per Xbox 360 pad the kernel currently knows.
///
/// The kernel publishes `name`, `id/vendor` and `id/product` under
/// `/sys/class/input/<node>/device/`.
fn xbox360_directories() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir("/sys/class/input") else {
        return Vec::new();
    };
    let mut directories = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let device = entry.path().join("device");
        if read_text(&device.join("name")).as_deref() != Some(NAME) {
            continue;
        }
        let Ok(canonical) = device.canonicalize() else {
            continue;
        };
        if !directories.contains(&canonical) {
            directories.push(canonical);
        }
    }
    directories
}

fn wait_for_identity() -> PathBuf {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if let Some(directory) = xbox360_directories().into_iter().next() {
            return directory;
        }
        assert!(
            Instant::now() < deadline,
            "no device named {NAME} appeared in /sys/class/input within {TIMEOUT:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_until_gone(directory: &Path) {
    let deadline = Instant::now() + TIMEOUT;
    while directory.exists() {
        assert!(
            Instant::now() < deadline,
            "{} still exists: the device was not destroyed",
            directory.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Opens `/dev/input/eventN` of the pad whose sysfs directory is `directory`.
///
/// The node appears before udev has granted this user access to it, so the open
/// is retried. Red environment: no udev rule (ADR 0004) for Mando's pads and not
/// running as root, which leaves the node unreadable however long we wait.
fn open_event_node(directory: &Path) -> Device {
    let deadline = Instant::now() + TIMEOUT;
    let mut last_error = None;
    while Instant::now() < deadline {
        if let Ok(entries) = std::fs::read_dir(directory) {
            for entry in entries.filter_map(Result::ok) {
                let name = entry.file_name();
                if !name.to_string_lossy().starts_with("event") {
                    continue;
                }
                let node = Path::new("/dev/input").join(&name);
                if !node.exists() {
                    continue;
                }
                match Device::open(&node) {
                    Ok(device) => return device,
                    Err(error) => last_error = Some((node, error)),
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!(
        "the pad's event node never became readable: {last_error:?}\n\
         install the udev rule from ADR 0004 (or run the tests as root) so this user \
         can read /dev/input/event*"
    );
}

/// Waits until the kernel reports `key` in the requested state.
fn wait_for_key_state(device: &Device, key: KeyCode, pressed: bool) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let state = device.get_key_state().unwrap_or_default();
        if state.contains(key) == pressed {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until the kernel reports `value` for `axis`.
fn wait_for_axis(device: &Device, axis: AbsoluteAxisCode, value: i32) -> bool {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let current = device.get_absinfo().ok().and_then(|mut info| {
            info.find(|(code, _)| *code == axis)
                .map(|(_, info)| info.value())
        });
        if current == Some(value) {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Red environment: a machine without a writable `/dev/uinput` (see
/// [`require_uinput`]). Red also when the pad does not declare `BTN_DPAD_*` —
/// `supported_keys` does not contain it — or when `button_code` sends a D-pad
/// direction to another key, which is what happened before the fix: the four
/// directions were accepted by the browser and silently dropped, so a user
/// pressing the D-pad got no input at all.
#[test]
fn every_dpad_direction_reaches_the_kernel_as_its_own_btndpad_key() {
    let _guard = exclusive();
    require_uinput();

    let mut pad = UinputPad::open().expect("a pad");
    let directory = wait_for_identity();
    let device = open_event_node(&directory);

    let declared = device
        .supported_keys()
        .expect("the pad declares the keys it can report");
    for (button, key) in [
        (PadButton::Up, KeyCode::BTN_DPAD_UP),
        (PadButton::Down, KeyCode::BTN_DPAD_DOWN),
        (PadButton::Left, KeyCode::BTN_DPAD_LEFT),
        (PadButton::Right, KeyCode::BTN_DPAD_RIGHT),
    ] {
        assert!(
            declared.contains(key),
            "{key:?} must be declared, the kernel refuses a key it was not told about"
        );
        pad.set_button(button, true).expect("the press is sent");
        assert!(
            wait_for_key_state(&device, key, true),
            "{button:?} must arrive as {key:?} in the kernel"
        );
        pad.set_button(button, false).expect("the release is sent");
        assert!(
            wait_for_key_state(&device, key, false),
            "releasing {button:?} must release {key:?}"
        );
    }

    drop(pad);
    wait_until_gone(&directory);
}

/// Red environment: a machine without a writable `/dev/uinput` (see
/// [`require_uinput`]). Red also when the two D-pad axes resolve to the wrong pair
/// or the wrong state: a reading of `-1.0` that presses down without releasing up
/// leaves both directions held, and a neutral reading that only releases one of
/// them leaves the other stuck after the user lets go.
#[test]
fn the_edges_a_dpad_axis_resolves_to_reach_the_kernel() {
    // What the session does with one absolute D-pad reading: every edge of the
    // pair goes to the device, in order, in the same report.
    fn apply(pad: &mut UinputPad, name: &str, value: f32) {
        for (button, pressed) in mando_core::dpad_edges(name, value).expect("a D-pad axis") {
            pad.set_button(button, pressed).expect("the edge is sent");
        }
    }

    let _guard = exclusive();
    require_uinput();

    let mut pad = UinputPad::open().expect("a pad");
    let directory = wait_for_identity();
    let device = open_event_node(&directory);

    apply(&mut pad, "dpadVert", 1.0);
    assert!(
        wait_for_key_state(&device, KeyCode::BTN_DPAD_UP, true),
        "up must reach the kernel"
    );
    assert!(
        wait_for_key_state(&device, KeyCode::BTN_DPAD_DOWN, false),
        "and down must not be held at the same time"
    );

    apply(&mut pad, "dpadVert", -1.0);
    assert!(
        wait_for_key_state(&device, KeyCode::BTN_DPAD_DOWN, true),
        "the opposite reading presses down"
    );
    assert!(
        wait_for_key_state(&device, KeyCode::BTN_DPAD_UP, false),
        "and releases up in the same reading"
    );

    apply(&mut pad, "dpadHorz", -1.0);
    assert!(
        wait_for_key_state(&device, KeyCode::BTN_DPAD_LEFT, true),
        "left must reach the kernel"
    );
    assert!(
        wait_for_key_state(&device, KeyCode::BTN_DPAD_RIGHT, false),
        "and right must not be held at the same time"
    );

    apply(&mut pad, "dpadVert", 0.0);
    apply(&mut pad, "dpadHorz", 0.0);
    for key in [
        KeyCode::BTN_DPAD_UP,
        KeyCode::BTN_DPAD_DOWN,
        KeyCode::BTN_DPAD_LEFT,
        KeyCode::BTN_DPAD_RIGHT,
    ] {
        assert!(
            wait_for_key_state(&device, key, false),
            "a neutral reading must release {key:?}"
        );
    }

    drop(pad);
    wait_until_gone(&directory);
}

/// Red when the identity drifts from ADR 0002: SDL's built-in mapping is keyed
/// on this exact name, vendor and product, so a real steam session would show
/// `unknown device` instead of an Xbox 360 pad.
#[test]
fn the_created_device_reports_the_xbox_360_identity() {
    let _guard = exclusive();
    require_uinput();

    let pad = UinputPad::open().expect("the kernel accepts a new virtual pad");
    let directory = wait_for_identity();

    assert_eq!(read_text(&directory.join("name")).as_deref(), Some(NAME));
    assert_eq!(
        read_text(&directory.join("id/vendor")),
        Some(format!("{VENDOR:04x}"))
    );
    assert_eq!(
        read_text(&directory.join("id/product")),
        Some(format!("{PRODUCT:04x}"))
    );
    assert_eq!(
        read_text(&directory.join("id/product")).as_deref(),
        Some("028e")
    );
    assert_eq!(
        read_text(&directory.join("id/bustype")).as_deref(),
        Some("0003"),
        "BUS_USB is what makes it look like a wired controller"
    );
    assert_eq!(
        read_text(&directory.join("id/version")).as_deref(),
        Some("0114")
    );

    // The client-side view agrees: this is what a game opening the node sees.
    let device = open_event_node(&directory);
    assert_eq!(device.name(), Some(NAME));
    let id = device.input_id();
    assert_eq!(u32::from(id.vendor()), 0x045e);
    assert_eq!(u32::from(id.product()), 0x028e);

    drop(pad);
    wait_until_gone(&directory);
}

/// Red when the handle stops owning the descriptor: a pad that outlives its
/// client is the phantom controller ADR 0002 promises cannot exist.
#[test]
fn dropping_the_pad_destroys_the_device() {
    let _guard = exclusive();
    require_uinput();

    let pad = UinputPad::open().expect("a pad");
    let directory = wait_for_identity();
    assert!(directory.exists());

    drop(pad);

    wait_until_gone(&directory);
    assert!(
        xbox360_directories().is_empty(),
        "no Xbox 360 device may survive its pad"
    );
}

/// Red when the press is only recorded in userspace, or when the release on
/// disconnect depends on a "release all" call instead of the device teardown:
/// a client that disappears with A held must not leave A pressed.
#[test]
fn dropping_a_pad_while_a_button_is_held_leaves_no_pressed_button() {
    let _guard = exclusive();
    require_uinput();

    let mut pad = UinputPad::open().expect("a pad");
    let directory = wait_for_identity();
    let device = open_event_node(&directory);

    pad.set_button(PadButton::A, true)
        .expect("the press is sent");
    assert!(
        wait_for_key_state(&device, KeyCode::BTN_SOUTH, true),
        "the press must reach the kernel before the drop"
    );

    drop(pad);
    wait_until_gone(&directory);

    // The device is gone, so the descriptor that saw the press can no longer
    // report any key state: nothing can be left pressed behind it.
    let state = device.get_key_state();
    assert!(
        state.is_err(),
        "the destroyed device must not report a held key: {state:?}"
    );
}

/// Red when the declared ranges or the scale drift from ADR 0002: a game would
/// read a trigger that cannot reach full travel, or a stick that cannot reach
/// its rails.
#[test]
fn the_kernel_sees_the_declared_ranges_and_full_scale_values() {
    let _guard = exclusive();
    require_uinput();

    let mut pad = UinputPad::open().expect("a pad");
    let directory = wait_for_identity();
    let device = open_event_node(&directory);

    let info = |axis: AbsoluteAxisCode| {
        device
            .get_absinfo()
            .expect("the device reports its axes")
            .find(|(code, _)| *code == axis)
            .map(|(_, info)| info)
            .expect("the axis is declared")
    };

    let stick = info(AbsoluteAxisCode::ABS_X);
    assert_eq!((stick.minimum(), stick.maximum()), (STICK_MIN, STICK_MAX));
    let trigger = info(AbsoluteAxisCode::ABS_Z);
    assert_eq!(
        (trigger.minimum(), trigger.maximum()),
        (TRIGGER_MIN, TRIGGER_MAX)
    );
    let trigger = info(AbsoluteAxisCode::ABS_RZ);
    assert_eq!(
        (trigger.minimum(), trigger.maximum()),
        (TRIGGER_MIN, TRIGGER_MAX)
    );

    pad.set_axis(PadAxis::LeftX, 1.0).expect("a full stick");
    pad.set_axis(PadAxis::LeftTrigger, 1.0)
        .expect("a full trigger");

    assert!(
        wait_for_axis(&device, AbsoluteAxisCode::ABS_X, STICK_MAX),
        "leftX at 1.0 must reach {STICK_MAX}"
    );
    assert!(
        wait_for_axis(&device, AbsoluteAxisCode::ABS_Z, TRIGGER_MAX),
        "left trigger at 1.0 must reach {TRIGGER_MAX}"
    );

    pad.reset().expect("the reset is sent");
    assert!(
        wait_for_axis(&device, AbsoluteAxisCode::ABS_X, 0),
        "a reset must centre the stick"
    );
    assert!(
        wait_for_axis(&device, AbsoluteAxisCode::ABS_Z, 0),
        "a reset must release the trigger"
    );

    drop(pad);
    wait_until_gone(&directory);
}

/// Red when the factory hands the same device to two clients, or when one
/// client's drop takes the other's pad with it.
#[test]
fn each_pad_is_its_own_device() {
    let _guard = exclusive();
    require_uinput();

    let first = UinputPad::open().expect("a pad");
    let second = UinputPad::open().expect("a second pad");

    let deadline = Instant::now() + TIMEOUT;
    while xbox360_directories().len() < 2 {
        assert!(
            Instant::now() < deadline,
            "two pads must be two devices, saw {:?}",
            xbox360_directories()
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    drop(first);
    let deadline = Instant::now() + TIMEOUT;
    while xbox360_directories().len() != 1 {
        assert!(
            Instant::now() < deadline,
            "dropping one pad must leave exactly one device, saw {:?}",
            xbox360_directories()
        );
        std::thread::sleep(Duration::from_millis(20));
    }

    drop(second);
    let deadline = Instant::now() + TIMEOUT;
    while !xbox360_directories().is_empty() {
        assert!(
            Instant::now() < deadline,
            "both devices must be gone, saw {:?}",
            xbox360_directories()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The effect a game uploads when it wants the pad to rumble.
fn rumble_effect(magnitude: u16) -> FFEffectData {
    FFEffectData {
        direction: 0,
        trigger: FFTrigger::default(),
        replay: FFReplay::default(),
        kind: FFEffectKind::Rumble {
            strong_magnitude: magnitude,
            weak_magnitude: magnitude,
        },
    }
}

/// The next strength the pad reported to its sink.
fn next_rumble(values: &mpsc::Receiver<f32>) -> f32 {
    values
        .recv_timeout(TIMEOUT)
        .expect("the pad must report the force feedback the kernel told it to render")
}

/// Red environment: drop `with_ff`/`with_ff_effects_max` from the builder and the
/// pad stops advertising FF, so this test fails at the capability check (and a
/// client's `EVIOCSFF` would answer `ENOSYS`, errno 38); stop answering
/// `UI_FF_UPLOAD` in the actor and `upload_ff_effect` blocks until the kernel
/// gives up; stop decoding `EV_FF` and the sink stays silent, so the first wait
/// times out. The magnitudes are the ones the client uploaded, so a decoder that
/// ignores them reports the wrong strength.
#[test]
fn a_game_that_uploads_and_plays_a_rumble_effect_reaches_the_sink() {
    let _guard = exclusive();
    require_uinput();

    let (reported, values) = mpsc::channel::<f32>();
    let mut pad = UinputPad::open().expect("the kernel accepts a new virtual pad");
    pad.attach_rumble(RumbleSink::new(move |value| {
        // The actor reports from its own thread; a closed channel only means the
        // test already finished, which is not an error for the pad.
        let _dropped = reported.send(value);
    }));
    let directory = wait_for_identity();
    let mut client = open_event_node(&directory);

    let supported = client
        .supported_ff()
        .expect("the pad must advertise force feedback to its clients");
    assert!(
        supported.contains(FFEffectCode::FF_RUMBLE),
        "a client must see usable rumble, saw {supported:?}"
    );

    // Half strength, as a game would upload it: the magnitude the client chose
    // is the magnitude the phone must feel.
    let mut half = client
        .upload_ff_effect(rumble_effect(0x8000))
        .expect("the kernel accepts the effect once the pad answers the upload");
    half.play(1).expect("the effect plays");
    let value = next_rumble(&values);
    assert!(
        (value - 0.5).abs() < 0.01,
        "a half-strength effect must reach the sink as ~0.5, got {value}"
    );

    half.stop().expect("the effect stops");
    assert_eq!(
        next_rumble(&values),
        0.0,
        "stopping the effect must silence the phone"
    );

    // Full strength is exactly the top of the domain, and never above it.
    let mut full = client
        .upload_ff_effect(rumble_effect(u16::MAX))
        .expect("the kernel accepts a full effect");
    full.play(1).expect("the effect plays");
    assert_eq!(
        next_rumble(&values),
        1.0,
        "full strength is exactly 1.0, never above"
    );

    full.stop().expect("the effect stops");
    assert_eq!(next_rumble(&values), 0.0);

    drop(full);
    drop(half);
    drop(client);
    drop(pad);
    wait_until_gone(&directory);
}
