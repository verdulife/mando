//! The `mando doctor` command: the checks are in `mando_server::diagnostics`.
//!
//! The checks themselves are not here. `mando doctor` and the panel's settings
//! dialog read the same ones from the same code, so a machine that passes here
//! passes there and a sentence that changes changes in both places — including the
//! eighth one, the published version, which is read by `mando_server::update` and
//! compared here only through the same `report`. What stays in this file is the part
//! that is only the terminal's: parsing the request, printing the report, and the two
//! fixes — [`crate::udev::fix`] and [`crate::firewall::fix`] — which no panel can
//! reach, because a web page able to write to `/etc` is the one thing this product
//! must not have.

use anyhow::{Result, bail};
use mando_server::diagnostics::{self, PortProbe};

/// Runs every check, prints a report and fails if any is blocking.
///
/// Without a fix flag this is the whole command. With `--fix-udev`,
/// [`crate::udev::fix`] takes over: it installs what is missing, reloads udev and
/// reports the resulting state of the device. With `--fix-firewall`,
/// [`crate::firewall::fix`] allows `port` in whichever firewall is active. With
/// `--probe-pad` only the functional probe runs: it is the installer's gate
/// (ADR 0004) and writes nothing.
///
/// # Errors
///
/// Returns an error when at least one check reports `Outcome::Fail`, when a
/// fix fails, or when the functional probe does not pass.
pub fn run(request: Request) -> Result<()> {
    if request.probe_pad {
        if request.fix != Fix::None || request.dry_run {
            bail!(
                "«--probe-pad» no se combina con «--fix-udev», «--fix-firewall» ni \
                 «--dry-run»: la prueba funcional no instala nada y no simula nada"
            );
        }
        return run_probe();
    }
    if request.dry_run && request.fix == Fix::None {
        bail!("«--dry-run» solo tiene sentido junto a «--fix-udev» o «--fix-firewall»");
    }
    match request.fix {
        Fix::None => report(request.port),
        // Both fixes run, and the first failure is the one reported: a machine that
        // needs both must not stop at the first one to be satisfied.
        fix => {
            let udev = matches!(fix, Fix::Udev | Fix::Both);
            let firewall = matches!(fix, Fix::Firewall | Fix::Both);
            let mut failure: Option<anyhow::Error> = None;
            if udev {
                failure = crate::udev::fix(request.dry_run).err();
            }
            if firewall && let Err(error) = crate::firewall::fix(request.dry_run, request.port) {
                failure = failure.or(Some(error));
            }
            match failure {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }
    }
}

/// What the command line asked `doctor` for.
///
/// A struct instead of five arguments: the flags read the same at a call site, and
/// a test that passed them in the wrong order would still compile.
#[derive(Debug, Clone, Copy)]
pub struct Request {
    /// Which fix was asked for, if any.
    pub fix: Fix,
    /// Print what the fix would do, without writing or escalating anything.
    pub dry_run: bool,
    /// Run only the functional probe.
    pub probe_pad: bool,
    /// Port the server serves on: the one the firewall check reports.
    pub port: u16,
}

/// The fix `doctor` was asked to apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fix {
    /// The plain report.
    None,
    /// The udev rule and the module file.
    Udev,
    /// The firewall rule for the port Mando serves on.
    Firewall,
    /// Both, in that order.
    Both,
}

/// The functional probe the installer runs last.
#[cfg(target_os = "linux")]
fn run_probe() -> Result<()> {
    let Some(factory) = mando_input::platform_factory() else {
        bail!(
            "esta plataforma no tiene backend de mandos virtuales: la prueba funcional no \
             puede ejecutarse"
        );
    };
    run_probe_with(factory.as_ref(), &mando_input::probe::Settings::system())
}

#[cfg(not(target_os = "linux"))]
fn run_probe() -> Result<()> {
    bail!(
        "esta plataforma no tiene backend de mandos virtuales: la prueba funcional no puede ejecutarse"
    )
}

/// [`run_probe`] with the factory and its settings injected.
#[cfg(target_os = "linux")]
fn run_probe_with(
    factory: &dyn mando_input::PadFactory,
    settings: &mando_input::probe::Settings,
) -> Result<()> {
    let report = mando_input::probe::probe_with(factory, settings)
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    for line in report.lines() {
        println!("[OK  ] {line}");
    }
    println!("\nEl mando virtual funciona en este equipo.");
    Ok(())
}

/// Prints the checks and fails when one of them is blocking.
///
/// The checks come from `mando_server::diagnostics`, which is the same function the
/// panel reads through `GET /api/diagnostics`; the questions about this machine are
/// never serving, so it asks whether the port could be bound.
fn report(port: u16) -> Result<()> {
    let checks = diagnostics::report(&diagnostics::observe(PortProbe::Free(port)));
    println!("{}", diagnostics::render_lines(&checks));
    if diagnostics::is_blocking(&checks) {
        bail!("{}", diagnostics::BLOCKING);
    }
    println!("\n{}", diagnostics::READY);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mando_input::{PadFactory, PadResult, VirtualPad};
    use std::path::PathBuf;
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
                "mando-doctor-{label}-{}-{unique}",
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

    /// The answer of a machine without a writable `/dev/uinput`.
    #[derive(Debug, Default, Clone, Copy)]
    struct MissingDevice;

    impl PadFactory for MissingDevice {
        fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
            Err(mando_input::PadError::Unavailable(
                "no se pudo crear el mando virtual en /dev/uinput: Permission denied (os error 13)"
                    .to_owned(),
            ))
        }
    }

    #[test]
    fn a_dry_run_without_the_fix_flag_is_rejected() {
        // Red if `--dry-run` alone is silently ignored: a user who believes they
        // asked for a simulation would get the plain report, and a user who
        // typo'd the fix flag would never learn why nothing was installed.
        let error = run(Request {
            fix: Fix::None,
            dry_run: true,
            probe_pad: false,
            port: mando_server::DEFAULT_PORT,
        })
        .expect_err("--dry-run alone must be refused");
        let text = error.to_string();
        assert!(text.contains("--fix-udev"), "{text}");
        assert!(text.contains("--fix-firewall"), "{text}");
    }

    #[test]
    fn the_probe_flag_is_not_combined_with_the_other_modes() {
        // Red if `--probe-pad --fix-udev` silently installs (or silently only
        // probes): the installer's gate would then run a command that can write
        // to `/etc`, which is exactly what the flag promises not to do.
        for (fix, dry_run) in [
            (Fix::Udev, false),
            (Fix::Firewall, false),
            (Fix::None, true),
            (Fix::Both, true),
        ] {
            let error = run(Request {
                fix,
                dry_run,
                probe_pad: true,
                port: mando_server::DEFAULT_PORT,
            })
            .expect_err("probe must not combine with fix/dry-run");
            assert!(error.to_string().contains("--probe-pad"), "{error}");
        }
    }

    #[test]
    fn a_probe_without_a_device_reports_the_backend_diagnosis() {
        // Red environment: a gate that swallows the backend error or exits zero
        // when no pad can be created. Uses a factory that fails exactly like a
        // machine without a writable `/dev/uinput`, so it needs no device.
        let scratch = Scratch::new("doctor-probe");
        let settings = mando_input::probe::Settings {
            sysfs: scratch.path.clone(),
            timeout: std::time::Duration::from_millis(50),
        };
        let error = run_probe_with(&MissingDevice, &settings)
            .expect_err("a machine without /dev/uinput must fail the probe");
        let text = error.to_string();
        assert!(text.contains("mando de prueba"), "{text}");
        assert!(text.contains("/dev/uinput"), "{text}");
    }
}
