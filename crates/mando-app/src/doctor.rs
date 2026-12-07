//! Environment checks.
//!
//! The same code backs `mando doctor` and the post-install verification, so the
//! installer fails for exactly the reasons the user would see.

use anyhow::{Result, bail};
use mando_server::firewall::PortAccess;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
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
/// Without a fix flag this is the whole command. With `--fix-udev`,
/// [`crate::udev::fix`] takes over: it installs what is missing, reloads udev and
/// reports the resulting state of the device. With `--fix-firewall`,
/// [`crate::firewall::fix`] allows `port` in whichever firewall is active. With
/// `--probe-pad` only the functional probe runs: it is the installer's gate
/// (ADR 0004) and writes nothing.
///
/// # Errors
///
/// Returns an error when at least one check reports [`Outcome::Fail`], when a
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

fn report(port: u16) -> Result<()> {
    let checks = collect(port);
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
        check_firewall(port),
        check_autostart(),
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

/// Whether a firewall lets a phone reach `port`.
///
/// The probe is the same one `GET /api/firewall` serves, so the panel and this
/// report can never disagree. It runs two read-only local programs and never
/// escalates: opening the port is `--fix-firewall`'s job.
fn check_firewall(port: u16) -> Check {
    firewall_check(
        port,
        mando_server::firewall::probe(&mando_server::firewall::System, port),
    )
}

/// The firewall check for one probe answer, which is what a test injects.
///
/// A blocked port is [`Outcome::Fail`] and not a warning: the panel can say the
/// server is online, the phone can even load the page, and the socket will still
/// never open. A machine with no firewall at all is [`Outcome::Ok`], because there
/// the port needs no permission.
fn firewall_check(port: u16, access: PortAccess) -> Check {
    match access {
        PortAccess::NoFirewall => Check {
            name: "cortafuegos",
            outcome: Outcome::Ok,
            detail: format!("sin cortafuegos activo: el puerto {port} no necesita permiso"),
        },
        PortAccess::Allowed { firewall } => Check {
            name: "cortafuegos",
            outcome: Outcome::Ok,
            detail: format!("{} permite el puerto {port}/tcp", firewall.name()),
        },
        PortAccess::Blocked { firewall } => Check {
            name: "cortafuegos",
            outcome: Outcome::Fail,
            detail: format!(
                "{} no permite el puerto {port}/tcp, así que el móvil no podrá conectar; ejecuta \
                 «{}» o «mando doctor --fix-firewall»",
                firewall.name(),
                firewall.allow_command(port)
            ),
        },
        PortAccess::Unknown { firewall, reason } => Check {
            name: "cortafuegos",
            outcome: Outcome::Warn,
            detail: format!(
                "no se pudo comprobar si {} permite el puerto {port}/tcp ({reason}); si el móvil \
                 no conecta, ejecuta «mando doctor --fix-firewall»",
                firewall.name()
            ),
        },
    }
}

fn check_autostart() -> Check {
    autostart_check(autostart_state().as_ref())
}

/// The two mechanisms that can start Mando at login, and whether they are on
/// this machine.
#[derive(Debug)]
struct Autostart {
    /// The XDG autostart entry `install.sh` writes.
    entry: PathBuf,
    /// The `systemd --user` unit older installers wrote beside it.
    unit: PathBuf,
    entry_installed: bool,
    unit_installed: bool,
    /// Whether that unit is switched on: its `default.target.wants` link exists.
    unit_switched_on: bool,
}

fn autostart_state() -> Option<Autostart> {
    let config_home = mando_server::config::directory()?
        .parent()
        .map(Path::to_path_buf)?;
    Some(autostart_at(&config_home))
}

fn autostart_at(config_home: &Path) -> Autostart {
    let entry = config_home.join("autostart/mando.desktop");
    let unit = config_home.join("systemd/user/mando.service");
    let unit_switch = config_home.join("systemd/user/default.target.wants/mando.service");
    Autostart {
        entry_installed: entry.is_file(),
        unit_installed: unit.is_file(),
        unit_switched_on: unit_switch.is_file(),
        entry,
        unit,
    }
}

fn autostart_check(state: Option<&Autostart>) -> Check {
    let Some(state) = state else {
        return Check {
            name: "autostart",
            outcome: Outcome::Warn,
            detail:
                "no se pudo comprobar: ni «XDG_CONFIG_HOME» ni «HOME» están definidos, así que \
                     no se sabe dónde buscar la entrada de autostart"
                    .into(),
        };
    };

    let entry = state.entry.display();
    let unit = state.unit.display();
    // The installer writes one mechanism, the XDG entry. A unit left behind by an
    // older installer, or a second entry, is reported instead of fixed: the file
    // is the user's, and deleting somebody else's autostart is not `doctor`'s job.
    match (state.entry_installed, state.unit_installed) {
        (true, false) => Check {
            name: "autostart",
            outcome: Outcome::Ok,
            detail: format!(
                "instalada una sola vez: la entrada XDG de {entry} arranca el servidor al entrar en el escritorio"
            ),
        },
        (false, false) => Check {
            name: "autostart",
            outcome: Outcome::Warn,
            detail: "no instalada: el servidor no arranca solo al entrar en el escritorio; vuelve \
                     a ejecutar el instalador (o arranca «mando serve» a mano)"
                .into(),
        },
        (true, true) => Check {
            name: "autostart",
            outcome: Outcome::Warn,
            detail: format!(
                "instalada dos veces: la entrada XDG de {entry} y la unidad systemd --user de \
                 {unit}, así que dos mecanismos piden arrancar Mando; sobra la unidad, y se \
                 retira con «systemctl --user disable --now mando.service» y borrando {unit}"
            ),
        },
        (false, true) if state.unit_switched_on => Check {
            name: "autostart",
            outcome: Outcome::Ok,
            detail: format!(
                "instalada una sola vez, con la unidad systemd --user de {unit}; el instalador \
                 escribe la entrada XDG de autostart, no esta unidad"
            ),
        },
        (false, true) => Check {
            name: "autostart",
            outcome: Outcome::Warn,
            detail: format!(
                "instalada, pero sin activar: la unidad {unit} existe y nada la habilita, así \
                 que el servidor no arranca solo; borra esa unidad y vuelve a ejecutar el \
                 instalador"
            ),
        },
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

    /// A machine whose firewall programs answer what a test wrote.
    ///
    /// The check is driven through the same trait the real probe uses, so no test
    /// ever runs the `ufw` of the machine it happens to be on.
    #[derive(Debug, Default)]
    struct FakeMachine {
        installed: Vec<&'static str>,
        answers: std::collections::BTreeMap<&'static str, mando_server::firewall::Answer>,
    }

    impl FakeMachine {
        fn with(mut self, call: &'static str, answer: mando_server::firewall::Answer) -> Self {
            let program = call.split_whitespace().next().expect("a program name");
            if !self.installed.contains(&program) {
                self.installed.push(program);
            }
            self.answers.insert(call, answer);
            self
        }
    }

    impl mando_server::firewall::Machine for FakeMachine {
        fn has(&self, program: &str) -> bool {
            self.installed.contains(&program)
        }

        fn run(&self, program: &str, args: &[&str]) -> mando_server::firewall::Answer {
            let call = format!("{program} {}", args.join(" "));
            self.answers
                .get(call.trim_end())
                .cloned()
                .unwrap_or_else(|| {
                    mando_server::firewall::Answer::failed(format!("no se encontró «{call}»"))
                })
        }

        fn read(&self, _path: &str) -> Option<String> {
            None
        }
    }

    #[test]
    fn a_firewall_that_allows_the_port_is_reported_as_allowed() {
        // Red if an allowing firewall is reported as anything else: the user would
        // run a command that changes nothing, or believe the phone is blocked when
        // it is not.
        let machine = FakeMachine::default().with(
            "ufw status",
            mando_server::firewall::Answer::succeeded(
                "Status: active\n\nTo   Action   From\n7355/tcp   ALLOW   Anywhere\n",
            ),
        );
        let access = mando_server::firewall::probe(&machine, mando_server::DEFAULT_PORT);
        let check = firewall_check(mando_server::DEFAULT_PORT, access);
        assert_eq!(check.name, "cortafuegos");
        assert_eq!(check.outcome, Outcome::Ok);
        assert!(check.detail.contains("ufw"), "{}", check.detail);
        assert!(check.detail.contains("7355/tcp"), "{}", check.detail);
    }

    #[test]
    fn a_firewall_that_blocks_the_port_is_reported_as_not_allowed_and_fails() {
        // Red if a blocked port is a warning instead of a failure: the phone cannot
        // reach the socket, which is exactly the defect this check exists for, and
        // `doctor` must not print "Todo listo." there.
        let machine = FakeMachine::default().with(
            "ufw status",
            mando_server::firewall::Answer::succeeded(
                "Status: active\n\nTo   Action   From\n22/tcp   ALLOW   Anywhere\n",
            ),
        );
        let access = mando_server::firewall::probe(&machine, mando_server::DEFAULT_PORT);
        let check = firewall_check(mando_server::DEFAULT_PORT, access);
        assert_eq!(check.outcome, Outcome::Fail);
        assert!(check.detail.contains("no permite"), "{}", check.detail);
        assert!(
            check.detail.contains("sudo ufw allow 7355/tcp"),
            "the check must name the exact command: {}",
            check.detail
        );
        assert!(
            check.detail.contains("mando doctor --fix-firewall"),
            "{}",
            check.detail
        );
    }

    #[test]
    fn a_machine_with_no_firewall_is_ok_and_never_claims_the_port_is_open() {
        // Red if the report of a machine that filters nothing says "puerto
        // permitido": nothing is filtering it, and claiming a rule exists is the
        // false reassurance this check is meant to end.
        let access = mando_server::firewall::probe(&FakeMachine::default(), 7355);
        let check = firewall_check(7355, access);
        assert_eq!(check.outcome, Outcome::Ok);
        assert!(
            check.detail.contains("sin cortafuegos activo"),
            "{}",
            check.detail
        );
        assert!(
            !check.detail.contains("permite el puerto"),
            "{}",
            check.detail
        );
    }

    #[test]
    fn a_firewall_whose_rules_cannot_be_read_is_a_warning_not_a_verdict() {
        // Red if an unreadable configuration is reported as blocked or allowed: one
        // invents a rule, the other promises a port nobody checked.
        let access = PortAccess::Unknown {
            firewall: mando_server::firewall::Firewall::Ufw,
            reason: String::from("/etc/ufw/user.rules no es legible sin privilegios"),
        };
        let check = firewall_check(7355, access);
        assert_eq!(check.outcome, Outcome::Warn);
        assert!(
            check.detail.contains("no se pudo comprobar"),
            "{}",
            check.detail
        );
        assert!(!check.detail.contains("no permite"), "{}", check.detail);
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

    /// A file the test writes under its own scratch directory.
    fn install(path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().expect("a parent directory"))
            .expect("create the scratch directory");
        std::fs::write(path, content).expect("write the scratch file");
    }

    #[test]
    fn the_autostart_check_reports_the_single_xdg_entry() {
        // Red if a machine that does start Mando at login is reported as not
        // installed — the user reinstalls a working install and, if the second
        // mechanism came back, arms a second start — or if the answer stops
        // naming the file the desktop will run.
        let scratch = Scratch::new("autostart-one");
        let config = scratch.path.join("config");
        install(
            &config.join("autostart/mando.desktop"),
            "[Desktop Entry]\nExec=/usr/local/bin/mando serve\n",
        );

        let check = autostart_check(Some(&autostart_at(&config)));
        assert_eq!(check.name, "autostart");
        assert_eq!(check.outcome, Outcome::Ok, "{}", check.detail);
        assert!(
            check.detail.contains("autostart/mando.desktop"),
            "the check must name the entry that starts the server: {}",
            check.detail
        );
    }

    #[test]
    fn the_autostart_check_reports_a_machine_where_nothing_starts_mando() {
        // Red if an empty machine is reported as installed: the user believes
        // the server comes up at login and never starts it by hand.
        let scratch = Scratch::new("autostart-none");
        let config = scratch.path.join("config");
        std::fs::create_dir_all(&config).expect("create the scratch directory");

        let check = autostart_check(Some(&autostart_at(&config)));
        assert_eq!(check.name, "autostart");
        assert_eq!(check.outcome, Outcome::Warn, "{}", check.detail);
        assert!(check.detail.contains("no instalada"), "{}", check.detail);
        assert!(
            check.detail.contains("instalador"),
            "the check must say how to fix it: {}",
            check.detail
        );
    }

    #[test]
    fn the_autostart_check_reports_the_two_mechanisms() {
        // Red if the leftover unit of the previous installer is counted as the
        // same mechanism: that machine starts Mando at login twice, and this
        // report is the only place that says so. Red too if nothing tells the
        // user which of the two to remove.
        let scratch = Scratch::new("autostart-two");
        let config = scratch.path.join("config");
        install(
            &config.join("autostart/mando.desktop"),
            "[Desktop Entry]\nExec=/usr/local/bin/mando serve\n",
        );
        install(
            &config.join("systemd/user/mando.service"),
            "[Service]\nExecStart=/usr/local/bin/mando serve\n",
        );

        let check = autostart_check(Some(&autostart_at(&config)));
        assert_eq!(check.name, "autostart");
        assert_eq!(check.outcome, Outcome::Warn, "{}", check.detail);
        assert!(check.detail.contains("dos veces"), "{}", check.detail);
        assert!(
            check
                .detail
                .contains("systemctl --user disable --now mando.service"),
            "the check must name the command that removes the extra start: {}",
            check.detail
        );
    }

    #[test]
    fn the_autostart_check_reports_a_unit_that_nothing_activates() {
        // Red if a unit without its `default.target.wants` link is reported as a
        // working autostart: nothing starts it, and the user is told the server
        // comes up at login when it does not.
        let scratch = Scratch::new("autostart-dormant");
        let config = scratch.path.join("config");
        install(
            &config.join("systemd/user/mando.service"),
            "[Service]\nExecStart=/usr/local/bin/mando serve\n",
        );

        let check = autostart_check(Some(&autostart_at(&config)));
        assert_eq!(check.name, "autostart");
        assert_eq!(check.outcome, Outcome::Warn, "{}", check.detail);
        assert!(
            check.detail.contains("sin activar"),
            "the detail must say the unit never runs: {}",
            check.detail
        );
    }

    #[test]
    fn the_autostart_check_reports_a_home_it_cannot_resolve() {
        // Red if an unknown home is reported as installed or as not installed:
        // both make a claim the check never verified.
        let check = autostart_check(None);
        assert_eq!(check.name, "autostart");
        assert_eq!(check.outcome, Outcome::Warn, "{}", check.detail);
        assert!(
            check.detail.contains("no se pudo comprobar"),
            "{}",
            check.detail
        );
    }
}
