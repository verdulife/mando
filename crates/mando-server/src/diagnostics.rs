//! The environment checks behind `mando doctor` and the panel's diagnosis.
//!
//! One set of checks, two renderers. The probes in this module only observe
//! ([`observe`]); [`report`] turns what they found into the checks; [`render_text`]
//! prints them exactly as `mando doctor` prints them; and `GET /api/diagnostics`
//! serves the same `Vec<Check>` to the settings dialog. Neither caller owns a check
//! of its own, so a rule that is added, corrected or reworded changes in both places
//! or in neither.
//!
//! What did *not* move is privilege. Everything here is read-only: it opens
//! `/dev/uinput` for writing to ask the kernel whether this user may, reads files,
//! binds the port the caller names, and runs the read-only queries of
//! [`crate::firewall`]. Nothing in this module starts a process of its own, and the
//! two fixes — `mando doctor --fix-udev` and `--fix-firewall` — live in `mando-app`,
//! reachable only from a terminal. A panel able to run them would be a web page that
//! can write to `/etc`, which is the one thing this product must not have.
//!
//! One check does leave the machine: the published-version one asks GitHub whether a
//! newer Mando exists. It is the reason [`crate::update`] is a module of its own —
//! reading that answer runs a TLS client, and this file stays a file that runs no
//! program. What the answer becomes is still decided here, by [`check_update`], so
//! the terminal and the panel print the same three sentences.
//!
//! The port is the one check whose *fact* differs between the two callers, and it
//! has to: a machine that is not serving asks whether it could bind the port, and
//! the server already holds it. [`PortProbe`] says which of the two is being asked,
//! so the verdict function stays single.

use crate::firewall::{self, Machine, PortAccess};
use crate::update::{self, LatestRelease, ReleaseProbe, Standing};
use serde::Serialize;
use std::io;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tracing::warn;

/// The node the virtual pad backend needs.
pub const UINPUT_DEVICE: &str = "/dev/uinput";

/// The name the published-version check carries in both renderers.
pub const UPDATE_CHECK: &str = "versión";

/// The sysfs entry that exists while the `uinput` module is loaded.
const UINPUT_MODULE: &str = "/sys/module/uinput";

/// How long the discovery daemon is given before it counts as missing.
pub const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(2);

/// The sentence `mando doctor` prints when every check passed.
pub const READY: &str = "Todo listo.";

/// The sentence both renderers end a blocking report with.
///
/// It is the terminal's error message *and* the last line of the text the panel
/// copies, from one constant, so the report a user pastes into a chat says what the
/// terminal said.
pub const BLOCKING: &str =
    "hay comprobaciones bloqueantes en rojo: Mando todavía no puede ejecutarse aquí";

/// How old the panel's diagnosis may be before the next request refreshes it.
///
/// The settings dialog asks every time it opens, and the panel polls while a run is
/// in flight; this window is what keeps that poll from starting one run after
/// another, while still giving a modal reopened a moment later the machine as it is
/// now instead of a stale answer.
const REFRESH_AFTER: Duration = Duration::from_secs(5);

/// Result of a single check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Outcome {
    /// Everything is in place.
    Ok,
    /// Mando works, but a convenience is missing.
    Warn,
    /// Mando cannot work until this is fixed.
    Fail,
}

impl Outcome {
    /// The marker the terminal prints in front of a check.
    const fn marker(self) -> &'static str {
        match self {
            Self::Ok => "OK  ",
            Self::Warn => "WARN",
            Self::Fail => "FAIL",
        }
    }
}

/// One inspected requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// What was inspected.
    pub name: &'static str,
    /// How it went.
    pub outcome: Outcome,
    /// What to do about it, in the user's language, with the exact command when one
    /// would fix it. The panel shows this sentence as it arrives: it is the same one
    /// the terminal prints, and translating it here would be a second version of the
    /// truth.
    pub detail: String,
}

/// What the caller is asking about the port.
///
/// The fact behind the port check is not the same from the two callers, and this is
/// the only place they differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortProbe {
    /// The caller is not serving: bind the port and see whether it could.
    Free(u16),
    /// The caller is the process serving this port.
    Served(u16),
}

impl PortProbe {
    /// The port the report is about.
    #[must_use]
    pub const fn port(self) -> u16 {
        match self {
            Self::Free(port) | Self::Served(port) => port,
        }
    }
}

/// What the port probe found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortState {
    /// The port could be bound: nothing else is on it.
    Free,
    /// The port is held, and this is why the bind failed.
    Busy(String),
    /// This process is the one serving it.
    Served,
}

/// Everything the probes observed, before any verdict is drawn.
///
/// Public so a test can state a machine — and so the panel's route and the terminal
/// can be compared over the very same facts instead of over two runs of the probes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// The port this report is about.
    pub port: u16,
    /// Whether that port could be taken.
    pub port_state: PortState,
    /// Whether the `uinput` module is loaded.
    pub module_loaded: bool,
    /// Whether the device node exists.
    pub device_present: bool,
    /// Why the node cannot be opened for writing, or [`None`] when it can.
    pub device_refused: Option<String>,
    /// Whether the discovery daemon answered, or why it did not.
    pub discovery: Result<(), String>,
    /// What the active firewall does with the port.
    pub firewall: PortAccess,
    /// The autostart mechanisms found, or [`None`] when the home is unknown.
    pub autostart: Option<Autostart>,
    /// The last published release tag, or why it could not be read.
    ///
    /// Read by [`crate::update::ReleaseProbe`], which is the one probe of this
    /// report that leaves the machine. It is an observation like the rest: the
    /// comparison with [`crate::VERSION`] happens in [`report`], once, so the
    /// terminal and the panel cannot disagree about it.
    pub published: Result<String, String>,
}

/// The two mechanisms that can start Mando at login, and whether they are on this
/// machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Autostart {
    /// The XDG autostart entry `install.sh` writes.
    entry: PathBuf,
    /// The `systemd --user` unit older installers wrote beside it.
    unit: PathBuf,
    entry_installed: bool,
    unit_installed: bool,
    /// Whether that unit is switched on: its `default.target.wants` link exists.
    unit_switched_on: bool,
}

impl Autostart {
    /// What the two mechanisms look like under `config_home`.
    #[must_use]
    pub fn at(config_home: &Path) -> Self {
        let entry = config_home.join("autostart/mando.desktop");
        let unit = config_home.join("systemd/user/mando.service");
        let unit_switch = config_home.join("systemd/user/default.target.wants/mando.service");
        Self {
            entry_installed: entry.is_file(),
            unit_installed: unit.is_file(),
            unit_switched_on: unit_switch.is_file(),
            entry,
            unit,
        }
    }
}

/// The autostart mechanisms under the config home this process was given.
fn autostart_state() -> Option<Autostart> {
    let config_home = crate::config::directory()?
        .parent()
        .map(Path::to_path_buf)?;
    Some(Autostart::at(&config_home))
}

/// Opens [`UINPUT_DEVICE`] for writing, which is exactly the permission Mando needs.
///
/// The udev repair in `mando-app` retries this same probe after installing the rule,
/// so the permission the check describes is the one the fix waits for.
pub fn device_writable() -> io::Result<()> {
    std::fs::OpenOptions::new()
        .write(true)
        .open(UINPUT_DEVICE)
        .map(|_file| ())
}

/// Observes this machine.
///
/// Blocking by design, and bounded: the discovery daemon gets
/// [`DISCOVERY_TIMEOUT`], the published-version check gets
/// [`crate::update::UPDATE_TIMEOUT`], the firewall queries answer in milliseconds or
/// are reported as unreadable, and everything else is a file open. A caller inside
/// an async runtime must keep it off the reactor — the panel's route runs it on the
/// blocking pool.
#[must_use]
pub fn observe(probe: PortProbe) -> Facts {
    observe_with(
        probe,
        &firewall::System,
        autostart_state(),
        &ReleaseProbe::system(),
    )
}

/// [`observe`] with the parts a test or an embedder states instead of reading.
#[must_use]
pub fn observe_with(
    probe: PortProbe,
    machine: &dyn Machine,
    autostart: Option<Autostart>,
    release: &dyn LatestRelease,
) -> Facts {
    let port = probe.port();
    Facts {
        port,
        port_state: match probe {
            PortProbe::Served(_) => PortState::Served,
            PortProbe::Free(port) => match TcpListener::bind(("0.0.0.0", port)) {
                Ok(_listener) => PortState::Free,
                Err(error) => PortState::Busy(error.to_string()),
            },
        },
        module_loaded: Path::new(UINPUT_MODULE).exists(),
        device_present: Path::new(UINPUT_DEVICE).exists(),
        device_refused: device_writable().err().map(|error| error.to_string()),
        discovery: probe_discovery(),
        firewall: firewall::probe(machine, port),
        autostart,
        published: release.latest(),
    }
}

/// Asks Avahi through the system bus, with a deadline so a report never hangs.
///
/// The probe is asynchronous and this function is not, so it owns a small runtime
/// for the duration of the question; [`observe`] is called from a blocking context in
/// both callers, never from the reactor.
fn probe_discovery() -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("no se pudo preparar la comprobación de Avahi: {error}"))?;
    runtime.block_on(async {
        match tokio::time::timeout(DISCOVERY_TIMEOUT, crate::discovery::probe()).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(error)) => Err(error.to_string()),
            Err(_) => Err(format!(
                "Avahi no respondió en {} segundos",
                DISCOVERY_TIMEOUT.as_secs()
            )),
        }
    })
}

/// The checks one set of facts becomes.
///
/// The order is the terminal's and the panel's at once: the pad backend first
/// because it is what makes Mando Mando, then the things a phone needs, then the two
/// conveniences, and last the one check that is news rather than a requirement.
#[must_use]
pub fn report(facts: &Facts) -> Vec<Check> {
    vec![
        check_kernel_module(facts.module_loaded),
        check_device_node(facts.device_present),
        check_device_writable(facts.device_refused.as_deref()),
        discovery_check(facts.discovery.clone()),
        check_port(facts.port, &facts.port_state),
        firewall_check(facts.port, &facts.firewall),
        autostart_check(facts.autostart.as_ref()),
        check_update(&facts.published),
    ]
}

/// Whether `checks` carries anything Mando cannot run without.
#[must_use]
pub fn is_blocking(checks: &[Check]) -> bool {
    checks.iter().any(|check| check.outcome == Outcome::Fail)
}

/// The report as the terminal prints it: one line per check, a blank line, the
/// verdict.
///
/// This is what the panel copies, so what a user pastes into a chat is exactly what
/// `mando doctor` shows them.
#[must_use]
pub fn render_text(checks: &[Check]) -> String {
    let mut text = render_lines(checks);
    text.push_str("\n\n");
    text.push_str(verdict(checks));
    text
}

/// The check lines alone, which is what `mando doctor` prints before its own
/// verdict: the error it exits with is that verdict, and printing it twice would be
/// noise.
#[must_use]
pub fn render_lines(checks: &[Check]) -> String {
    let lines: Vec<String> = checks
        .iter()
        .map(|check| {
            format!(
                "[{}] {}: {}",
                check.outcome.marker(),
                check.name,
                check.detail
            )
        })
        .collect();
    lines.join("\n")
}

/// The last line of a report.
fn verdict(checks: &[Check]) -> &'static str {
    if is_blocking(checks) { BLOCKING } else { READY }
}

/// The `uinput` kernel module must be present; without it no virtual pad exists.
fn check_kernel_module(loaded: bool) -> Check {
    if loaded {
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

fn check_device_node(present: bool) -> Check {
    if present {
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

fn check_device_writable(refused: Option<&str>) -> Check {
    match refused {
        None => Check {
            name: "permisos de /dev/uinput",
            outcome: Outcome::Ok,
            detail: "escribible por el usuario actual".into(),
        },
        Some(reason) => Check {
            name: "permisos de /dev/uinput",
            outcome: Outcome::Fail,
            detail: format!(
                "no escribible ({reason}); el instalador debe añadir la regla udev con TAG+=\"uaccess\""
            ),
        },
    }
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

/// The port check for one probe answer.
///
/// A port somebody else holds is a warning and not a failure: Mando can serve on
/// another one, and an installed Mando that is already running is what usually holds
/// it. From inside the server the same fact is good news — the port is held by the
/// process writing this report.
fn check_port(port: u16, state: &PortState) -> Check {
    match state {
        PortState::Free => Check {
            name: "puerto",
            outcome: Outcome::Ok,
            detail: format!("{port} libre"),
        },
        PortState::Busy(error) => Check {
            name: "puerto",
            outcome: Outcome::Warn,
            detail: format!("{port} no disponible ({error}); ¿hay otra instancia en marcha?"),
        },
        PortState::Served => Check {
            name: "puerto",
            outcome: Outcome::Ok,
            detail: format!("{port} en uso por este servidor"),
        },
    }
}

/// The firewall check for one probe answer, which is what a test injects.
///
/// A blocked port is [`Outcome::Fail`] and not a warning: the panel can say the
/// server is online, the phone can even load the page, and the socket will still
/// never open. A machine with no firewall at all is [`Outcome::Ok`], because there
/// the port needs no permission.
fn firewall_check(port: u16, access: &PortAccess) -> Check {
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

/// The published-version check: news, never a requirement.
///
/// The three outcomes are "al día", "hay una versión más nueva" and "no se pudo
/// comprobar". None of them is [`Outcome::Fail`], and that is the whole point of the
/// check: a machine with no network, a DNS failure, a timeout, a proxy that eats the
/// request or an answer nobody understands is not a machine with a problem, so an
/// air-gapped computer must never see a red line here — nor an exit code — for
/// being offline.
///
/// A newer release is [`Outcome::Warn`] for the same reason: Mando works, and what
/// is missing is an update the user chooses to run.
fn check_update(published: &Result<String, String>) -> Check {
    let current = crate::VERSION;
    match update::compare(current, published) {
        Standing::UpToDate { latest } => Check {
            name: UPDATE_CHECK,
            outcome: Outcome::Ok,
            detail: format!("al día: la última versión publicada es {latest} (esta es {current})"),
        },
        Standing::Newer { latest } => Check {
            name: UPDATE_CHECK,
            outcome: Outcome::Warn,
            detail: format!(
                "hay una versión más nueva publicada ({latest}); esta es {current}, y se \
                 actualiza volviendo a ejecutar el instalador o bajando el AppImage nuevo"
            ),
        },
        Standing::Unknown { reason } => Check {
            name: UPDATE_CHECK,
            outcome: Outcome::Warn,
            detail: format!(
                "no se pudo comprobar si hay una versión más nueva ({reason}); esta es \
                 {current} y Mando funciona sin conexión, así que no hay nada que arreglar"
            ),
        },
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

/// Where a run of the checks gets its facts from.
///
/// Injected so the panel's route can be driven over a stated machine instead of this
/// one, and so the test that compares the two renderers compares them over identical
/// facts rather than over two runs of the probes.
pub trait Source: std::fmt::Debug + Send + Sync {
    /// Observes the machine as the given port probe asks.
    fn observe(&self, probe: PortProbe) -> Facts;
}

/// This machine, with the firewall the server was given.
#[derive(Debug, Clone)]
pub struct Host {
    machine: Arc<dyn Machine>,
    release: Arc<dyn LatestRelease>,
}

impl Host {
    /// The real machine: `machine` answers about the firewall and the shipped
    /// release probe asks the repository.
    #[must_use]
    pub fn new(machine: Arc<dyn Machine>) -> Self {
        Self {
            machine,
            release: Arc::new(ReleaseProbe::system()),
        }
    }

    /// [`Host::new`] with the published-version probe stated instead of the real
    /// one, so a test never reaches the network.
    #[must_use]
    pub fn with_release(machine: Arc<dyn Machine>, release: Arc<dyn LatestRelease>) -> Self {
        Self { machine, release }
    }
}

impl Source for Host {
    fn observe(&self, probe: PortProbe) -> Facts {
        observe_with(
            probe,
            self.machine.as_ref(),
            autostart_state(),
            self.release.as_ref(),
        )
    }
}

/// What one request to `GET /api/diagnostics` answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// `running` while the checks are being run, `ready` when these are the answer.
    ///
    /// A settings dialog that opens on a slow probe shows that it is working. It
    /// never waits on a request that has not finished, because no request waits: the
    /// first one starts the run and answers, and the panel asks again.
    pub state: &'static str,
    /// The port the report is about.
    pub port: u16,
    /// Every check, in the order the terminal prints them.
    pub checks: Vec<Check>,
    /// [`render_text`] of [`Self::checks`], empty while running.
    pub text: String,
}

impl Report {
    /// The answer of a finished run.
    #[must_use]
    pub fn ready(port: u16, checks: Vec<Check>) -> Self {
        Self {
            state: "ready",
            port,
            text: render_text(&checks),
            checks,
        }
    }

    /// The answer while a run is in flight, keeping what was known before it.
    #[must_use]
    pub fn running(port: u16, previous: Option<&Self>) -> Self {
        Self {
            state: "running",
            port,
            checks: previous.map_or_else(Vec::new, |previous| previous.checks.clone()),
            text: String::new(),
        }
    }
}

/// The panel's diagnosis: one run at a time, and the last answer kept.
///
/// The checks take seconds — the discovery daemon alone gets two — so the route
/// cannot run them inside the request and then answer: the dialog would sit there.
/// Instead the first request starts a run and answers immediately, a request that
/// arrives while it is in flight joins it, and the panel paints the finished report
/// as soon as one is there. A report younger than [`REFRESH_AFTER`] answers without
/// touching the machine, which is what lets the panel poll for the result without
/// starting a run per poll.
#[derive(Debug)]
pub struct Book {
    source: Arc<dyn Source>,
    slot: Mutex<Slot>,
}

/// What the book holds.
#[derive(Debug)]
struct Slot {
    running: bool,
    last: Option<(Report, Instant)>,
    /// How old [`Self::last`] may be before the next request runs the checks again.
    refresh_after: Duration,
}

impl Book {
    /// A book over `source`, refreshing a report older than [`REFRESH_AFTER`].
    #[must_use]
    pub fn new(source: Arc<dyn Source>) -> Self {
        Self::with_refresh(source, REFRESH_AFTER)
    }

    /// [`Book::new`] with the freshness window stated instead of the shipped one.
    ///
    /// A test that has to see a second run without sleeping five seconds states a
    /// window it can wait out.
    #[must_use]
    pub fn with_refresh(source: Arc<dyn Source>, refresh_after: Duration) -> Self {
        Self {
            source,
            slot: Mutex::new(Slot {
                running: false,
                last: None,
                refresh_after,
            }),
        }
    }

    /// The current answer, starting a run when the last one is stale.
    ///
    /// Must be called from an async context: the run goes to the blocking pool,
    /// because [`observe`] blocks.
    pub fn ask(self: &Arc<Self>, port: u16) -> Report {
        let mut slot = self.lock();
        if slot.running {
            return Report::running(port, slot.last.as_ref().map(|(report, _)| report));
        }
        if let Some((last, when)) = &slot.last
            && last.port == port
            && when.elapsed() < slot.refresh_after
        {
            return last.clone();
        }
        slot.running = true;
        let previous = slot.last.as_ref().map(|(report, _)| report.clone());
        let book = Arc::clone(self);
        tokio::spawn(async move {
            let source = Arc::clone(&book.source);
            let checks = tokio::task::spawn_blocking(move || {
                report(&source.observe(PortProbe::Served(port)))
            })
            .await
            .ok();
            book.finish(port, checks);
        });
        Report::running(port, previous.as_ref())
    }

    fn lock(&self) -> MutexGuard<'_, Slot> {
        self.slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Stores the answer of a run, or releases the slot when the run panicked.
    fn finish(&self, port: u16, checks: Option<Vec<Check>>) {
        let mut slot = self.lock();
        slot.running = false;
        if let Some(checks) = checks {
            slot.last = Some((Report::ready(port, checks), Instant::now()));
        } else {
            warn!("la comprobación del equipo no terminó: se conserva la anterior");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firewall::Answer;
    use std::collections::BTreeMap;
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
                "mando-diagnostics-{label}-{}-{unique}",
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

    /// A machine whose firewall programs answer what a test wrote.
    ///
    /// The check is driven through the same trait the real probe uses, so no test
    /// ever runs the `ufw` of the machine it happens to be on.
    #[derive(Debug, Default)]
    struct FakeMachine {
        installed: Vec<&'static str>,
        answers: BTreeMap<&'static str, Answer>,
    }

    impl FakeMachine {
        fn with(mut self, call: &'static str, answer: Answer) -> Self {
            let program = call.split_whitespace().next().expect("a program name");
            if !self.installed.contains(&program) {
                self.installed.push(program);
            }
            self.answers.insert(call, answer);
            self
        }
    }

    impl Machine for FakeMachine {
        fn has(&self, program: &str) -> bool {
            self.installed.contains(&program)
        }

        fn run(&self, program: &str, args: &[&str]) -> Answer {
            let call = format!("{program} {}", args.join(" "));
            self.answers
                .get(call.trim_end())
                .cloned()
                .unwrap_or_else(|| Answer::failed(format!("no se encontró «{call}»")))
        }

        fn read(&self, _path: &str) -> Option<String> {
            None
        }
    }

    /// A file the test writes under its own scratch directory.
    fn install(path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().expect("a parent directory"))
            .expect("create the scratch directory");
        std::fs::write(path, content).expect("write the scratch file");
    }

    #[test]
    fn a_firewall_that_allows_the_port_is_reported_as_allowed() {
        // Red if an allowing firewall is reported as anything else: the user would
        // run a command that changes nothing, or believe the phone is blocked when
        // it is not.
        let machine = FakeMachine::default().with(
            "ufw status",
            Answer::succeeded(
                "Status: active\n\nTo   Action   From\n7355/tcp   ALLOW   Anywhere\n",
            ),
        );
        let access = firewall::probe(&machine, crate::DEFAULT_PORT);
        let check = firewall_check(crate::DEFAULT_PORT, &access);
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
            Answer::succeeded("Status: active\n\nTo   Action   From\n22/tcp   ALLOW   Anywhere\n"),
        );
        let access = firewall::probe(&machine, crate::DEFAULT_PORT);
        let check = firewall_check(crate::DEFAULT_PORT, &access);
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
        let access = firewall::probe(&FakeMachine::default(), 7355);
        let check = firewall_check(7355, &access);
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
            firewall: crate::firewall::Firewall::Ufw,
            reason: String::from("/etc/ufw/user.rules no es legible sin privilegios"),
        };
        let check = firewall_check(7355, &access);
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

    #[test]
    fn the_port_check_says_who_holds_it() {
        // Red if the server's own port is reported as somebody else's — the panel
        // would tell the user to look for a second instance that does not exist — or
        // if a held port stops being a warning for a machine that is not serving.
        let served = check_port(7355, &PortState::Served);
        assert_eq!(served.outcome, Outcome::Ok);
        assert!(served.detail.contains("este servidor"), "{}", served.detail);

        let busy = check_port(7355, &PortState::Busy("Address in use".into()));
        assert_eq!(busy.outcome, Outcome::Warn);
        assert!(busy.detail.contains("Address in use"), "{}", busy.detail);

        let free = check_port(7355, &PortState::Free);
        assert_eq!(free.outcome, Outcome::Ok);
        assert_eq!(free.detail, "7355 libre");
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

        let check = autostart_check(Some(&Autostart::at(&config)));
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

        let check = autostart_check(Some(&Autostart::at(&config)));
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

        let check = autostart_check(Some(&Autostart::at(&config)));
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

        let check = autostart_check(Some(&Autostart::at(&config)));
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

    #[test]
    fn the_published_version_check_says_when_the_binary_is_the_latest() {
        // Red if the working case stops being OK: a user on the newest release would
        // read a warning that is not one, and the check would be noise in every
        // report that is otherwise clean.
        let check = check_update(&Ok(format!("v{}", crate::VERSION)));
        assert_eq!(check.name, UPDATE_CHECK);
        assert_eq!(check.outcome, Outcome::Ok, "{}", check.detail);
        assert!(check.detail.contains("al día"), "{}", check.detail);
        assert!(
            check.detail.contains(crate::VERSION),
            "the check must name the version this binary is: {}",
            check.detail
        );
        assert!(!is_blocking(std::slice::from_ref(&check)));
    }

    #[test]
    fn a_newer_published_version_is_a_warning_that_names_it() {
        // Red if a newer release is reported as a failure — `doctor` would exit
        // non-zero and the installer's gate would refuse a machine that works — or as
        // being up to date, which hides the update this check exists for.
        // Derived from the version this binary is, not written by hand: a literal here
        // stopped being "newer" the moment the project reached it, and the test failed
        // on a version bump that had nothing wrong with it.
        let parts: Vec<u64> = crate::VERSION
            .split('.')
            .filter_map(|part| part.parse().ok())
            .collect();
        let newer = format!("v{}.{}.0", parts[0], parts[1] + 1);
        let check = check_update(&Ok(newer.clone()));
        assert_eq!(check.name, UPDATE_CHECK);
        assert_eq!(check.outcome, Outcome::Warn, "{}", check.detail);
        assert!(
            check.detail.contains(&newer[1..]),
            "the check must name the published version {newer}: {}",
            check.detail
        );
        assert!(
            check.detail.contains("instalador"),
            "the check must say how to update: {}",
            check.detail
        );
        assert!(
            !is_blocking(std::slice::from_ref(&check)),
            "an available update never blocks Mando"
        );
    }

    #[test]
    fn a_timeout_and_a_malformed_answer_both_land_in_unknown() {
        // Red environment: an offline machine or a captive portal turning the check
        // red. Nothing about the machine is broken in either case, so both answers
        // are the same warning, and neither makes `doctor` fail.
        for reason in [
            "«curl» no respondió en 2 s".to_owned(),
            crate::update::tag_from_body(r#"{"message": "Not Found"}"#)
                .expect_err("a 404 carries no release"),
            crate::update::tag_from_body("<html>portal</html>")
                .expect_err("a captive portal is not an answer"),
        ] {
            let check = check_update(&Err(reason.clone()));
            assert_eq!(check.name, UPDATE_CHECK);
            assert_eq!(check.outcome, Outcome::Warn, "{}", check.detail);
            assert!(
                check.detail.contains("no se pudo comprobar"),
                "{}",
                check.detail
            );
            assert!(check.detail.contains(&reason), "{}", check.detail);
            assert!(
                check.detail.contains("sin conexión"),
                "the user must be told that being offline costs nothing: {}",
                check.detail
            );
            assert!(!is_blocking(std::slice::from_ref(&check)));
        }

        // A published tag nobody can compare is the third way into the same answer.
        let unreadable = check_update(&Ok("nightly".to_owned()));
        assert_eq!(unreadable.outcome, Outcome::Warn, "{}", unreadable.detail);
        assert!(
            unreadable.detail.contains("no se pudo comprobar"),
            "{}",
            unreadable.detail
        );
    }

    /// Facts of a machine that can run Mando, with the port held by whoever asks.
    fn healthy_facts(port: u16) -> Facts {
        Facts {
            port,
            port_state: PortState::Served,
            module_loaded: true,
            device_present: true,
            device_refused: None,
            discovery: Ok(()),
            firewall: PortAccess::NoFirewall,
            autostart: None,
            published: Ok(format!("v{}", crate::VERSION)),
        }
    }

    /// A source that answers the facts a test states and records what it was asked.
    #[derive(Debug)]
    struct Stated {
        facts: Mutex<Facts>,
        asked: Mutex<Vec<PortProbe>>,
    }

    impl Stated {
        fn new(facts: Facts) -> Self {
            Self {
                facts: Mutex::new(facts),
                asked: Mutex::new(Vec::new()),
            }
        }

        fn state(&self, facts: Facts) {
            *self.facts.lock().unwrap() = facts;
        }
    }

    impl Source for Stated {
        fn observe(&self, probe: PortProbe) -> Facts {
            self.asked.lock().unwrap().push(probe);
            self.facts.lock().unwrap().clone()
        }
    }

    #[tokio::test]
    async fn the_panel_and_the_terminal_read_the_same_checks_from_the_same_facts() {
        // Red environment: a second verdict function behind the panel's route — the
        // two would drift the first time a sentence or an outcome changed, and a user
        // asking for help would paste a report that disagrees with the terminal.
        let facts = healthy_facts(7355);
        let stated = Arc::new(Stated::new(facts.clone()));
        let source: Arc<dyn Source> = Arc::clone(&stated) as Arc<dyn Source>;
        let book = Arc::new(Book::with_refresh(source, WINDOW));
        let answer = wait_ready(&book, 7355).await;

        let terminal = report(&facts);
        assert_eq!(answer.checks, terminal, "the panel and doctor must agree");
        assert_eq!(answer.text, render_text(&terminal));
        assert_eq!(
            answer.text.lines().next(),
            Some("[OK  ] módulo uinput: cargado"),
            "the copied text is the terminal's, marker and all: {}",
            answer.text
        );
        assert!(
            answer.text.ends_with(READY),
            "a healthy report ends with the terminal's verdict: {}",
            answer.text
        );

        // The server asks its own question about the port, and only about the port.
        assert_eq!(
            stated.asked.lock().unwrap().clone(),
            vec![PortProbe::Served(7355)]
        );
    }

    #[tokio::test]
    async fn a_check_that_changes_changes_both_renderers() {
        // Red environment: cache the verdicts in one renderer, or compute them once at
        // startup: the panel would keep saying the pad backend is missing after the
        // rule was installed, and the terminal would already say it works.
        let facts = healthy_facts(7355);
        let stated = Arc::new(Stated::new(facts));
        let source: Arc<dyn Source> = Arc::clone(&stated) as Arc<dyn Source>;
        let book = Arc::new(Book::with_refresh(source, WINDOW));
        let before = wait_ready(&book, 7355).await;
        assert_eq!(before.checks[0].outcome, Outcome::Ok);

        let mut broken = healthy_facts(7355);
        broken.module_loaded = false;
        broken.device_present = false;
        broken.device_refused = Some("Permission denied (os error 13)".into());
        broken.firewall = PortAccess::Blocked {
            firewall: crate::firewall::Firewall::Ufw,
        };
        broken.discovery = Err("no hay bus de sistema".into());
        stated.state(broken.clone());

        // The freshness window the shipped book keeps is five seconds; this one is
        // waited out, so the next request runs the checks again.
        tokio::time::sleep(WINDOW + Duration::from_millis(20)).await;
        let after = wait_ready(&book, 7355).await;
        assert_ne!(after.checks, before.checks, "the panel must see the change");
        assert_eq!(after.checks, report(&broken), "and so must the terminal");
        assert!(is_blocking(&after.checks));
        assert!(
            after.text.ends_with(BLOCKING),
            "a blocking report says so in the text it copies: {}",
            after.text
        );
        assert_eq!(stated.asked.lock().unwrap().len(), 2);
    }

    /// The freshness window the two book tests state, short enough to wait out.
    const WINDOW: Duration = Duration::from_millis(50);

    /// Asks the book until it answers a finished report.
    ///
    /// A stale report is refreshed by the next request, which is the behaviour the
    /// panel relies on, so the loop asks at most a handful of times.
    async fn wait_ready(book: &Arc<Book>, port: u16) -> Report {
        for _ in 0..200 {
            let report = book.ask(port);
            if report.state == "ready" {
                return report;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("the book never finished its run");
    }
}
