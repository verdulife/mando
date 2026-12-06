//! Environment checks.
//!
//! The same code backs `mando doctor` and the post-install verification, so the
//! installer fails for exactly the reasons the user would see.

use anyhow::{Result, bail};
use std::net::TcpListener;
use std::path::Path;
use std::time::Duration;

/// How long `doctor` waits for the discovery daemon before calling it missing.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(2);

/// Result of a single check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Everything is in place.
    Ok,
    /// Mando works, but a convenience is missing.
    Warn,
    /// Mando cannot work until this is fixed.
    Fail,
}

impl Outcome {
    const fn marker(self) -> &'static str {
        match self {
            Self::Ok => "OK  ",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }
}

/// One inspected requirement.
#[derive(Debug)]
pub struct Check {
    /// What was inspected.
    pub name: &'static str,
    /// How it went.
    pub outcome: Outcome,
    /// What to do about it, in the user's language.
    pub detail: String,
}

/// Runs every check, prints a report and fails if any is blocking.
///
/// Without `--fix-udev` this is the whole command. With it, [`crate::udev::fix`]
/// takes over: it installs what is missing, reloads udev and reports the
/// resulting state of the device instead of the report below. With
/// `--probe-pad` only the functional probe runs: it is the installer's gate
/// (ADR 0004) and writes nothing.
///
/// # Errors
///
/// Returns an error when at least one check reports [`Outcome::Fail`], when the
/// fix fails, or when the functional probe does not pass.
pub fn run(fix_udev: bool, dry_run: bool, probe_pad: bool) -> Result<()> {
    if probe_pad {
        if fix_udev || dry_run {
            bail!(
                "«--probe-pad» no se combina con «--fix-udev» ni con «--dry-run»: la prueba \
                 funcional no instala nada y no simula nada"
            );
        }
        return run_probe();
    }
    if dry_run && !fix_udev {
        bail!("«--dry-run» solo tiene sentido junto a «--fix-udev»");
    }
    if fix_udev {
        return crate::udev::fix(dry_run);
    }
    report()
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

fn report() -> Result<()> {
    let checks = collect(mando_server::DEFAULT_PORT);
    for check in &checks {
        println!(
            "[{}] {}: {}",
            check.outcome.marker(),
            check.name,
            check.detail
        );
    }

    if checks.iter().any(|check| check.outcome == Outcome::Fail) {
        bail!("hay comprobaciones bloqueantes en rojo: Mando todavía no puede ejecutarse aquí");
    }
    println!("\nTodo listo.");
    Ok(())
}

fn collect(port: u16) -> Vec<Check> {
    vec![
        check_kernel_module(),
        check_device_node(),
        check_device_writable(),
        check_mdns(),
        check_port(port),
    ]
}

/// The `uinput` kernel module must be present; without it no virtual pad exists.
fn check_kernel_module() -> Check {
    if Path::new("/sys/module/uinput").exists() {
        Check {
            name: "módulo uinput",
            outcome: Outcome::Ok,
            detail: "cargado".into(),
        }
    } else {
        Check {
            name: "módulo uinput",
            outcome: Outcome::Fail,
            detail: "no cargado; ejecuta «sudo modprobe uinput» y vuelve a comprobar".into(),
        }
    }
}

fn check_device_node() -> Check {
    if Path::new("/dev/uinput").exists() {
        Check {
            name: "/dev/uinput",
            outcome: Outcome::Ok,
            detail: "presente".into(),
        }
    } else {
        Check {
            name: "/dev/uinput",
            outcome: Outcome::Fail,
            detail: "no existe; el módulo uinput no está activo".into(),
        }
    }
}

fn check_device_writable() -> Check {
    match crate::udev::probe_device() {
        Ok(()) => Check {
            name: "permisos de /dev/uinput",
            outcome: Outcome::Ok,
            detail: "escribible por el usuario actual".into(),
        },
        Err(error) => Check {
            name: "permisos de /dev/uinput",
            outcome: Outcome::Fail,
            detail: format!(
                "no escribible ({error}); el instalador debe añadir la regla udev con TAG+=\"uaccess\""
            ),
        },
    }
}

fn check_mdns() -> Check {
    discovery_check(probe_discovery())
}

/// Turns the discovery probe into the check the installer prints.
///
/// Discovery is never blocking: without it the IP address and the QR code still
/// reach the phone from the admin panel.
fn discovery_check(result: Result<(), String>) -> Check {
    match result {
        Ok(()) => Check {
            name: "descubrimiento",
            outcome: Outcome::Ok,
            detail: "Avahi activo: mando.local disponible además de la IP".into(),
        },
        Err(reason) => Check {
            name: "descubrimiento",
            outcome: Outcome::Warn,
            detail: format!(
                "sin Avahi ({reason}): conecta con la IP o el código QR (mando.local no resolverá)"
            ),
        },
    }
}

/// Asks Avahi through the system bus, with a deadline so `doctor` never hangs.
fn probe_discovery() -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("no se pudo preparar la comprobación de Avahi: {error}"))?;
    runtime.block_on(async {
        match tokio::time::timeout(DISCOVERY_TIMEOUT, mando_server::discovery::probe()).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Err(format!(
                "Avahi no respondió en {} segundos",
                DISCOVERY_TIMEOUT.as_secs()
            )),
        }
    })
}

fn check_port(port: u16) -> Check {
    match TcpListener::bind(("0.0.0.0", port)) {
        Ok(_) => Check {
            name: "puerto",
            outcome: Outcome::Ok,
            detail: format!("{port} libre"),
        },
        Err(error) => Check {
            name: "puerto",
            outcome: Outcome::Warn,
            detail: format!("{port} no disponible ({error}); ¿hay otra instancia en marcha?"),
        },
    }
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
        let error = run(false, true, false).expect_err("--dry-run alone must be refused");
        assert!(error.to_string().contains("--fix-udev"), "{error}");
    }

    #[test]
    fn the_probe_flag_is_not_combined_with_the_other_modes() {
        // Red if `--probe-pad --fix-udev` silently installs (or silently only
        // probes): the installer's gate would then run a command that can write
        // to `/etc`, which is exactly what the flag promises not to do.
        for (fix_udev, dry_run) in [(true, false), (false, true), (true, true)] {
            let error =
                run(fix_udev, dry_run, true).expect_err("probe must not combine with fix/dry-run");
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

    #[test]
    fn a_reachable_discovery_daemon_is_reported_as_ok() {
        // Red if the working case is reported as anything but OK, which is what
        // the user sees when `mando.local` actually resolves.
        let check = discovery_check(Ok(()));
        assert_eq!(check.name, "descubrimiento");
        assert_eq!(check.outcome, Outcome::Ok);
        assert!(check.detail.contains("mando.local"), "{}", check.detail);
    }

    #[test]
    fn a_missing_discovery_daemon_is_only_a_warning() {
        // Red if discovery becomes blocking (Outcome::Fail makes `doctor` exit
        // non-zero and the installer abort) or if the detail stops pointing at
        // the primary path. The probe result is injected, so this runs on any
        // machine, with or without Avahi.
        let check = discovery_check(Err("no hay bus de sistema".to_owned()));
        assert_eq!(check.name, "descubrimiento");
        assert_eq!(check.outcome, Outcome::Warn);
        assert!(
            check.detail.contains("no hay bus de sistema"),
            "{}",
            check.detail
        );
        assert!(check.detail.contains("IP"), "{}", check.detail);
        assert!(check.detail.contains("QR"), "{}", check.detail);
    }
}
