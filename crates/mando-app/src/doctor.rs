//! Environment checks.
//!
//! The same code backs `mando doctor` and the post-install verification, so the
//! installer fails for exactly the reasons the user would see.

use anyhow::{Result, bail};
use std::net::TcpListener;
use std::path::Path;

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
/// # Errors
///
/// Returns an error when at least one check reports [`Outcome::Fail`].
pub fn run() -> Result<()> {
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
    match std::fs::OpenOptions::new().write(true).open("/dev/uinput") {
        Ok(_) => Check {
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
    if Path::new("/run/avahi-daemon/socket").exists() {
        Check {
            name: "descubrimiento",
            outcome: Outcome::Ok,
            detail: "Avahi activo: mando.local disponible además de la IP".into(),
        }
    } else {
        Check {
            name: "descubrimiento",
            outcome: Outcome::Warn,
            detail: "sin Avahi: conecta con la IP o el código QR (mando.local no resolverá)".into(),
        }
    }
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
