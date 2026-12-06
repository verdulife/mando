//! Functional pad probe: ADR 0004's blocking check.
//!
//! `mando doctor --probe-pad` creates a real pad through the same factory the
//! server uses, waits for the kernel to publish its identity in sysfs, writes
//! one button and one axis, destroys the pad and fails if the device survives.
//! The installer runs it last and refuses to call the installation good when it
//! does not pass, so a machine where `/dev/uinput` looks fine but no controller
//! can actually be created never passes the gate.
//!
//! The device is found by taking the identity directories published *before*
//! the pad is created and waiting for one that was not there, so a machine that
//! already owns a real Xbox 360 controller cannot make the probe pass.

use crate::PadFactory;
use crate::uinput::{NAME, input_id};
use evdev::InputId;
use mando_core::{PadAxis, PadButton};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Where the kernel publishes every input device.
pub const SYSTEM_SYSFS: &str = "/sys/class/input";

/// How long the kernel gets to publish or destroy the device.
pub const SYSTEM_TIMEOUT: Duration = Duration::from_secs(5);

/// How often sysfs is read again while waiting.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Where to look and how long to wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The sysfs directory that lists input devices.
    pub sysfs: PathBuf,
    /// How long to wait for the device to appear or disappear.
    pub timeout: Duration,
}

impl Settings {
    /// The settings of a real installation.
    #[must_use]
    pub fn system() -> Self {
        Self {
            sysfs: PathBuf::from(SYSTEM_SYSFS),
            timeout: SYSTEM_TIMEOUT,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::system()
    }
}

/// One successful probe, in the user's language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// The sysfs directory the kernel published for the probe pad.
    pub device: PathBuf,
    /// What happened, one sentence per step.
    pub steps: Vec<String>,
}

impl Report {
    /// The sentences `mando doctor --probe-pad` prints, in order.
    pub fn lines(&self) -> impl Iterator<Item = &str> {
        self.steps.iter().map(String::as_str)
    }
}

/// Why the functional probe did not pass.
#[derive(Debug, thiserror::Error)]
pub enum ProbeError {
    /// No pad could be created at all: `/dev/uinput` is missing or locked.
    #[error("no se pudo crear el mando de prueba: {reason}")]
    Create {
        /// What the backend reported.
        reason: String,
    },
    /// The pad was created but the kernel never published the expected identity.
    #[error(
        "el mando de prueba no apareció en {sysfs} con la identidad esperada \
         ({identity}) tras {timeout:?}: el dispositivo no llegó al kernel o no es un \
         mando de Mando"
    )]
    Missing {
        /// The identity the probe looks for.
        identity: String,
        /// The directory it looked in.
        sysfs: PathBuf,
        /// How long it waited.
        timeout: Duration,
    },
    /// The kernel rejected a button or an axis.
    #[error("el kernel rechazó «{step}» en el mando de prueba: {reason}")]
    Write {
        /// The step that failed, in the user's language.
        step: &'static str,
        /// What the backend reported.
        reason: String,
    },
    /// The pad was dropped but the device is still published.
    #[error(
        "el mando de prueba sigue existiendo en {device} después de liberarlo: el dispositivo no se destruyó y se quedaría pegado en el sistema"
    )]
    Survived {
        /// The device that should have disappeared.
        device: PathBuf,
    },
}

/// Creates a real pad, exercises it and destroys it.
///
/// # Errors
///
/// Returns [`ProbeError`] when the pad cannot be created, the kernel never
/// publishes its identity, an event is rejected, or the device survives being
/// dropped.
pub fn probe(factory: &dyn PadFactory) -> Result<Report, ProbeError> {
    probe_with(factory, &Settings::system())
}

/// [`probe`] with the sysfs directory and the deadline injected.
///
/// # Errors
///
/// Same as [`probe`].
pub fn probe_with(factory: &dyn PadFactory, settings: &Settings) -> Result<Report, ProbeError> {
    let identity = input_id();
    let before = published(&settings.sysfs, &identity);

    let mut pad = create_with_retry(factory, settings.timeout)?;

    let device = wait_for_new(&settings.sysfs, &identity, &before, settings.timeout)?;

    pad.set_button(PadButton::A, true)
        .map_err(|error| rejected("pulsar el botón A", &error))?;
    pad.set_axis(PadAxis::LeftX, 1.0)
        .map_err(|error| rejected("llevar el eje X a tope", &error))?;
    pad.set_button(PadButton::A, false)
        .map_err(|error| rejected("soltar el botón A", &error))?;

    drop(pad);
    wait_until_gone(&device, settings.timeout)?;

    Ok(Report {
        steps: vec![
            format!(
                "mando de prueba creado: {NAME} ({}) en {}",
                identity_label(&identity),
                device.display()
            ),
            "el kernel aceptó el botón A y el eje X del mando de prueba".to_owned(),
            format!(
                "mando de prueba destruido: {} ya no existe",
                device.display()
            ),
        ],
        device,
    })
}

/// Creates the pad, retrying while the node is still being unlocked.
///
/// Right after `udevadm trigger` the ACL can land milliseconds later, exactly
/// like the retry [`crate::udev`] needs: one failed open must not turn a correct
/// installation into a rejected one. The retry is bounded by the same deadline
/// the rest of the probe uses.
fn create_with_retry(
    factory: &dyn PadFactory,
    timeout: Duration,
) -> Result<Box<dyn crate::VirtualPad>, ProbeError> {
    let deadline = Instant::now() + timeout;
    loop {
        match factory.create() {
            Ok(pad) => return Ok(pad),
            Err(error) => {
                if Instant::now() >= deadline {
                    return Err(ProbeError::Create {
                        reason: error.to_string(),
                    });
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        }
    }
}

/// Identity as sysfs prints it: vendor, product, version and bus.
fn identity_label(identity: &InputId) -> String {
    format!(
        "{:04x}:{:04x}:{:04x} bus {:02x}",
        identity.vendor(),
        identity.product(),
        identity.version(),
        identity.bus_type().0
    )
}

fn rejected(step: &'static str, error: &crate::PadError) -> ProbeError {
    ProbeError::Write {
        step,
        reason: error.to_string(),
    }
}

/// Every currently published device that carries the expected identity.
fn published(sysfs: &Path, identity: &InputId) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(sysfs) else {
        return found;
    };
    for entry in entries.filter_map(Result::ok) {
        let device = entry.path().join("device");
        if !is_expected(&device, identity) {
            continue;
        }
        // `/sys/class/input/<node>` is a symlink to the real device directory;
        // comparing the targets makes the before/after sets stable even when
        // the kernel publishes several nodes for the same device.
        let Ok(canonical) = device.canonicalize() else {
            continue;
        };
        if !found.contains(&canonical) {
            found.push(canonical);
        }
    }
    found
}

fn is_expected(device: &Path, identity: &InputId) -> bool {
    read_text(&device.join("name")).as_deref() == Some(NAME)
        && read_hex(&device.join("id/bustype")) == Some(identity.bus_type().0)
        && read_hex(&device.join("id/vendor")) == Some(identity.vendor())
        && read_hex(&device.join("id/product")) == Some(identity.product())
        && read_hex(&device.join("id/version")) == Some(identity.version())
}

fn read_text(path: &Path) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|text| text.trim().to_owned())
}

fn read_hex(path: &Path) -> Option<u16> {
    u16::from_str_radix(&read_text(path)?, 16).ok()
}

fn wait_for_new(
    sysfs: &Path,
    identity: &InputId,
    before: &[PathBuf],
    timeout: Duration,
) -> Result<PathBuf, ProbeError> {
    let deadline = Instant::now() + timeout;
    loop {
        for device in published(sysfs, identity) {
            if !before.contains(&device) {
                return Ok(device);
            }
        }
        if Instant::now() >= deadline {
            return Err(ProbeError::Missing {
                identity: format!("{NAME} ({})", identity_label(identity)),
                sysfs: sysfs.to_path_buf(),
                timeout,
            });
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn wait_until_gone(device: &Path, timeout: Duration) -> Result<(), ProbeError> {
    let deadline = Instant::now() + timeout;
    while device.exists() {
        if Instant::now() >= deadline {
            return Err(ProbeError::Survived {
                device: device.to_path_buf(),
            });
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NullFactory, PadError, PadResult, VirtualPad};
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A scratch directory outside the worktree, removed when the test ends.
    struct Scratch {
        path: PathBuf,
    }

    impl Scratch {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mando-probe-{label}-{}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create the scratch directory");
            Self { path }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn settings(root: &Path) -> Settings {
        Settings {
            sysfs: root.to_path_buf(),
            timeout: Duration::from_millis(80),
        }
    }

    /// The backend a machine without `/dev/uinput` returns.
    #[derive(Debug, Default, Clone, Copy)]
    struct MissingDevice;

    impl PadFactory for MissingDevice {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            Err(PadError::Unavailable(
                "no se pudo crear el mando virtual en /dev/uinput: No such file or directory \
                 (os error 2)"
                    .to_owned(),
            ))
        }
    }

    /// Publishes the expected identity by hand, so no device node is needed.
    #[derive(Debug)]
    struct FixtureFactory {
        sysfs: PathBuf,
        label: &'static str,
    }

    impl FixtureFactory {
        fn new(sysfs: &Path, label: &'static str) -> Self {
            Self {
                sysfs: sysfs.to_path_buf(),
                label,
            }
        }
    }

    impl PadFactory for FixtureFactory {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            let device = publish_fixture(&self.sysfs, self.label);
            Ok(Box::new(FixturePad {
                node: device
                    .parent()
                    .expect("the fixture device always has a node directory")
                    .to_path_buf(),
                keep_on_drop: false,
            }))
        }
    }

    /// Writes one fake sysfs entry with the identity the probe expects.
    fn publish_fixture(sysfs: &Path, label: &str) -> PathBuf {
        let node = sysfs.join(label);
        let device = node.join("device");
        std::fs::create_dir_all(device.join("id")).expect("create the fixture directory");
        let identity = input_id();
        std::fs::write(device.join("name"), format!("{NAME}\n")).expect("write the fixture name");
        for (file, value) in [
            ("bustype", identity.bus_type().0),
            ("vendor", identity.vendor()),
            ("product", identity.product()),
            ("version", identity.version()),
        ] {
            std::fs::write(device.join("id").join(file), format!("{value:04x}\n"))
                .expect("write one fixture identity field");
        }
        device
    }

    /// A pad that publishes nothing; it only exists to exercise the factory.
    #[derive(Debug)]
    struct FixturePad {
        node: PathBuf,
        keep_on_drop: bool,
    }

    impl VirtualPad for FixturePad {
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

    impl Drop for FixturePad {
        fn drop(&mut self) {
            if !self.keep_on_drop {
                let _ = std::fs::remove_dir_all(&self.node);
            }
        }
    }

    #[test]
    fn a_factory_that_cannot_create_a_pad_is_a_failure() {
        // Red environment: a probe that answers Ok without a device, or that
        // hides the backend error, would make the installer's gate pass on a
        // machine where `/dev/uinput` is missing or not writable.
        let scratch = Scratch::new("missing");
        let error = probe_with(&MissingDevice, &settings(&scratch.path))
            .expect_err("a factory without a device cannot pass");
        assert!(matches!(error, ProbeError::Create { .. }), "{error:?}");
        let text = error.to_string();
        assert!(text.contains("mando de prueba"), "{text}");
        assert!(text.contains("/dev/uinput"), "{text}");
    }

    #[test]
    fn a_pad_that_never_reaches_sysfs_is_a_failure() {
        // Red environment: a probe that accepts any created pad without waiting
        // for its identity. `NullPad` is exactly what a backend that silently
        // does nothing would hand back.
        let scratch = Scratch::new("absent");
        let error = probe_with(&NullFactory, &settings(&scratch.path))
            .expect_err("a pad the kernel never publishes cannot pass");
        assert!(matches!(error, ProbeError::Missing { .. }), "{error:?}");
        let text = error.to_string();
        assert!(text.contains(NAME), "{text}");
        assert!(text.contains("045e:028e"), "{text}");
    }

    #[test]
    fn a_device_that_survives_being_dropped_is_a_failure() {
        // Red environment: a probe that drops the pad and returns Ok without
        // checking that the kernel destroyed the device. A pad that outlives its
        // owner stays in the system with every button it held.
        let scratch = Scratch::new("survivor");
        let factory = LeakingFactory::new(&scratch.path);
        let error = probe_with(&factory, &settings(&scratch.path))
            .expect_err("a surviving device cannot pass");
        assert!(matches!(error, ProbeError::Survived { .. }), "{error:?}");
        assert!(
            error.to_string().contains("después de liberarlo"),
            "{error}"
        );
        assert!(
            scratch.path.join("event9/device").exists(),
            "the fixture stays behind, exactly like a backend that never destroys its device"
        );
    }

    /// A factory that publishes a device the caller cannot destroy: the pad it
    /// returns has no effect on sysfs, so the device survives `drop`.
    #[derive(Debug)]
    struct LeakingFactory {
        sysfs: PathBuf,
    }

    impl LeakingFactory {
        fn new(sysfs: &Path) -> Self {
            Self {
                sysfs: sysfs.to_path_buf(),
            }
        }
    }

    impl PadFactory for LeakingFactory {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            let device = publish_fixture(&self.sysfs, "event9");
            Ok(Box::new(FixturePad {
                node: device
                    .parent()
                    .expect("the fixture device always has a node directory")
                    .to_path_buf(),
                keep_on_drop: true,
            }))
        }
    }

    /// Fails twice before creating the pad, like a node whose ACL lands late.
    #[derive(Debug)]
    struct LateDevice {
        sysfs: PathBuf,
        attempts: AtomicU32,
    }

    impl PadFactory for LateDevice {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            if self.attempts.fetch_add(1, Ordering::Relaxed) < 2 {
                return Err(PadError::Unavailable(
                    "no se pudo crear el mando virtual en /dev/uinput: Permission denied \
                     (os error 13)"
                        .to_owned(),
                ));
            }
            let device = publish_fixture(&self.sysfs, "event5");
            Ok(Box::new(FixturePad {
                node: device
                    .parent()
                    .expect("the fixture device always has a node directory")
                    .to_path_buf(),
                keep_on_drop: false,
            }))
        }
    }

    #[test]
    fn a_device_that_arrives_after_a_first_failure_is_not_a_false_alarm() {
        // Red environment: no retry around `factory.create()`. Right after
        // `udevadm trigger` the ACL can land milliseconds later, so a correct
        // installation would be rejected on the first failed open.
        let scratch = Scratch::new("late");
        let factory = LateDevice {
            sysfs: scratch.path.clone(),
            attempts: AtomicU32::new(0),
        };
        let settings = Settings {
            sysfs: scratch.path.clone(),
            timeout: Duration::from_secs(2),
        };
        let report = probe_with(&factory, &settings).expect("the late device must pass");
        assert_eq!(factory.attempts.load(Ordering::Relaxed), 3);
        assert!(report.steps[0].contains(NAME), "{report:?}");
    }

    #[test]
    fn a_pad_that_appears_answers_and_disappears_passes() {
        // Red environment: a probe that stops checking after the identity
        // appears (the events are never written) or never removes its device.
        let scratch = Scratch::new("pass");
        let factory = FixtureFactory::new(&scratch.path, "event4");
        let report =
            probe_with(&factory, &settings(&scratch.path)).expect("the fixture passes the probe");
        assert_eq!(report.steps.len(), 3, "{report:?}");
        assert!(report.steps[0].contains(NAME), "{report:?}");
        assert!(report.steps[1].contains("botón A"), "{report:?}");
        assert!(report.steps[2].contains("destruido"), "{report:?}");
        assert!(
            !report.device.exists(),
            "{} must be gone once the pad is dropped",
            report.device.display()
        );
    }

    #[test]
    fn a_pad_that_was_already_there_is_not_mistaken_for_the_probe() {
        // Red environment: a probe that takes the first identity directory it
        // finds instead of a new one. On a machine with a real Xbox controller
        // it would report the wrong device and could never prove destruction.
        let scratch = Scratch::new("preexisting");
        let old = publish_fixture(&scratch.path, "event1");
        let old = old.canonicalize().expect("the fixture exists");
        let factory = FixtureFactory::new(&scratch.path, "event2");
        let report =
            probe_with(&factory, &settings(&scratch.path)).expect("the new fixture passes");
        assert_ne!(report.device, old);
        assert!(old.exists(), "the pre-existing device must be untouched");
    }
}
