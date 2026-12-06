//! End-to-end test of `mando doctor --probe-pad` against this machine.
//!
//! The test creates a real pad through `/dev/uinput`, lets the binary exercise
//! it and destroy it, and asserts the exit code and the Spanish report. It
//! fails, with the exact fix, on a machine that cannot create virtual pads:
//! skipping silently would hide the only thing the installer gate promises.

#![cfg(target_os = "linux")]

use std::process::Command;

/// Fails with the exact fix when this machine cannot create virtual pads.
///
/// Red environment: `/dev/uinput` missing, the `uinput` module not loaded, or no
/// udev rule (ADR 0004) granting this user write access to the node.
fn require_uinput() {
    if let Err(error) = std::fs::OpenOptions::new().write(true).open("/dev/uinput") {
        panic!(
            "this test creates a real virtual pad and needs a writable /dev/uinput: {error}\n\
             run `sudo modprobe uinput`, install the udev rule from ADR 0004 \
             (or run the test as root) and rerun `cargo test -p mando-app`"
        );
    }
}

#[test]
fn the_probe_creates_exercises_and_destroys_a_real_pad() {
    // Red environment: a probe that returns success without a device, without
    // writing the button and the axis, or without destroying the pad. The same
    // test fails outright on a machine where `/dev/uinput` is not writable.
    require_uinput();
    let output = Command::new(env!("CARGO_BIN_EXE_mando"))
        .args(["doctor", "--probe-pad"])
        .output()
        .expect("the mando binary must run");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "the probe must pass on a machine with a writable /dev/uinput\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("mando de prueba creado: Microsoft X-Box 360 pad"),
        "the report must name the real device:\n{stdout}"
    );
    assert!(
        stdout.contains("el kernel aceptó el botón A y el eje X"),
        "the report must prove both events were written:\n{stdout}"
    );
    assert!(
        stdout.contains("mando de prueba destruido"),
        "the report must prove the device was destroyed:\n{stdout}"
    );
    assert!(
        stdout.contains("El mando virtual funciona en este equipo."),
        "{stdout}"
    );
}
