//! `mando uninstall`: undo what the installer wrote, and nothing else.
//!
//! ADR 0004, decision 5, promises it in these words: "`mando uninstall` deshace
//! todo y conserva `~/.config/mando/` salvo `--purge`". "Todo" is the small, known
//! set of paths `install.sh` writes and nothing beyond it:
//!
//! - the binary, `/usr/local/bin/mando`;
//! - the udev rule, `/etc/udev/rules.d/60-mando-uinput.rules`;
//! - the module file, `/etc/modules-load.d/mando-uinput.conf`;
//! - the XDG autostart entry, `~/.config/autostart/mando.desktop`.
//!
//! With `--prefix DIR` the same four are taken from `DIR`, exactly where a staged
//! install put them, and never from `/etc` or `/usr/local`.
//!
//! **Exactly those, never a directory and never a wildcard.** A path that is a
//! directory, or that fails to be removed for a reason other than permissions, is
//! reported and left alone: a maintenance command that deletes a tree it did not
//! create is a foot-gun, not a feature.
//!
//! **The user's data is not the installer's.** `~/.config/mando` (settings, names,
//! remembered layouts) and the layouts the user created are kept unless `--purge`
//! says otherwise, and `--purge` prints what it is about to lose before it loses
//! it.
//!
//! **A running server is stopped first, politely.** Mando reads the process list
//! for processes running this exact binary and sends `SIGTERM`, which is the path
//! `serve` already handles: it withdraws `mando.local` and exits. Nothing is
//! killed with `SIGKILL`; a server that ignores the request is reported and the
//! run continues, because unlinking a running binary is harmless on Linux.
//!
//! **Privileges once, and only where they are needed.** Every target is removed
//! directly first — a system install run as root needs no wrapper at all — and the
//! paths that answer `EACCES` are collected into **one** `pkexec`/`sudo rm`
//! invocation, the same wrapper and the same single request `install.sh` uses.
//!
//! Running it twice is not an error, and running it on a machine where the
//! installer never ran says so and exits `0`: there is nothing left to undo, which
//! is exactly what was asked for.

use crate::udev::{self, Escalation, WRAPPER_DIRECTORIES, find_wrapper};
use anyhow::{Result, bail};
use std::ffi::OsStr;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The installed program name, used for the binary and the autostart entry.
const PROGRAM: &str = "mando";

/// Where `install.sh` puts the binary of a system installation.
const DEFAULT_PREFIX: &str = "/usr/local";

/// How long a server that was asked to stop is given before it is reported.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// How often the process list is re-read while waiting for that.
const STOP_INTERVAL: Duration = Duration::from_millis(100);

/// What `mando uninstall` was asked to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// Take the four paths from this directory instead of the system ones.
    pub prefix: Option<PathBuf>,
    /// Remove the user's settings and uploaded layouts as well.
    pub purge: bool,
    /// Print what would happen and touch nothing.
    pub dry_run: bool,
}

/// The four paths `install.sh` writes, and whether they live under a prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The installed binary.
    pub binary: PathBuf,
    /// The installed udev rule.
    pub rules: PathBuf,
    /// The installed `modules-load.d` file.
    pub module: PathBuf,
    /// The autostart entry, when the environment names a config directory.
    pub autostart: Option<PathBuf>,
    /// Whether these are the paths of a `--prefix` install.
    pub staged: bool,
}

impl Paths {
    /// The four targets that may exist, in the order they are reported.
    #[must_use]
    pub fn targets(&self) -> Vec<&PathBuf> {
        let mut targets = vec![&self.binary, &self.rules, &self.module];
        if let Some(autostart) = self.autostart.as_ref() {
            targets.push(autostart);
        }
        targets
    }

    /// The targets a system installation keeps behind `/usr` or `/etc`.
    ///
    /// Only used to say so in a dry run: the real run asks for authorisation for
    /// the paths that actually refuse, whatever mode it is in.
    #[must_use]
    pub fn privileged(&self) -> Vec<&PathBuf> {
        if self.staged {
            Vec::new()
        } else {
            vec![&self.binary, &self.rules, &self.module]
        }
    }
}

/// What happened to one path.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Outcome {
    /// It was there and it is gone.
    Removed,
    /// It was not there, which is not a problem.
    Absent,
    /// This user may not remove it; it goes through one escalation.
    NeedsPrivileges,
    /// It is still there, and this command will not remove it.
    Refused(String),
}

impl Outcome {
    /// Whether the path is gone once the run finishes.
    const fn gone(&self) -> bool {
        matches!(self, Self::Removed | Self::Absent)
    }
}

/// One path with what happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Step {
    path: PathBuf,
    outcome: Outcome,
}

/// The four paths of an installation, resolved from the environment.
///
/// `--prefix DIR` and the system default mirror `choose_paths` in `install.sh`,
/// and the two privileged names come from [`crate::udev`], which is what the
/// doctor checks read too: a rename cannot make the installer write one file and
/// this command remove another.
#[must_use]
pub fn paths(
    prefix: Option<&Path>,
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Paths {
    let (prefix, staged) = match prefix {
        Some(prefix) => (prefix.to_path_buf(), true),
        None => (PathBuf::from(DEFAULT_PREFIX), false),
    };
    // The rule and the module file live in `/etc` for a system installation, not
    // under the prefix the binary does: `/usr/local/etc` is not where udev looks.
    let (rules, module) = if staged {
        (
            prefix.join(format!("etc/udev/rules.d/{}", file_name(udev::RULES_PATH))),
            prefix.join(format!(
                "etc/modules-load.d/{}",
                file_name(udev::MODULE_PATH)
            )),
        )
    } else {
        (
            PathBuf::from(udev::RULES_PATH),
            PathBuf::from(udev::MODULE_PATH),
        )
    };
    let autostart = if staged {
        Some(prefix.join(format!("etc/xdg/autostart/{PROGRAM}.desktop")))
    } else {
        base_directory(xdg_config_home, home, ".config")
            .map(|directory| directory.join(format!("autostart/{PROGRAM}.desktop")))
    };
    Paths {
        binary: prefix.join("bin").join(PROGRAM),
        rules,
        module,
        autostart,
        staged,
    }
}

/// The user's Mando data, which `--purge` removes and nothing else does.
///
/// Settings and uploaded layouts are what the server itself writes, not the
/// installer, so they are never on the uninstall list; the icon the tray publishes
/// into `$XDG_DATA_HOME` goes with them, because nothing else will ever republish
/// or clean it.
#[must_use]
pub fn user_data(
    config_directory: Option<PathBuf>,
    layouts_directory: Option<PathBuf>,
    xdg_data_home: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Vec<PathBuf> {
    let mut paths = Vec::with_capacity(3);
    if let Some(directory) = config_directory {
        paths.push(directory);
    }
    if let Some(directory) = layouts_directory {
        paths.push(directory);
    }
    if let Some(data_home) = base_directory(xdg_data_home, home, ".local/share") {
        paths.push(data_home.join(format!(
            "icons/hicolor/scalable/apps/{PROGRAM}-symbolic.svg"
        )));
    }
    paths
}

/// The file name of one of the paths the installer writes.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// One XDG base directory, with the fallback under `home` for when it is unset or
/// empty — the same rule `mando-server` applies to the config and layout
/// directories.
fn base_directory(
    directory: Option<&OsStr>,
    home: Option<&OsStr>,
    fallback: &str,
) -> Option<PathBuf> {
    directory
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            home.filter(|value| !value.is_empty())
                .map(|home| PathBuf::from(home).join(fallback))
        })
}

/// Runs the uninstall for the environment this process was started in.
///
/// # Errors
///
/// Returns an error when a target the installer wrote is still there afterwards:
/// a path that would not be removed, or one that needs privileges this machine
/// cannot ask for.
pub fn run(request: &Request) -> Result<()> {
    let paths = paths(
        request.prefix.as_deref(),
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    );
    let user_data = user_data(
        mando_server::config::directory(),
        mando_server::layouts::user_directory(),
        std::env::var_os("XDG_DATA_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    );

    println!("Mando — desinstalación");
    if paths.staged {
        println!("Modo escalonado: solo se toca lo que hay bajo el prefijo de la instalación.");
    }
    if request.dry_run {
        println!("Simulación: se imprime lo que se haría y no se toca nada.");
    }
    if paths.autostart.is_none() {
        println!(
            "Aviso: no hay «XDG_CONFIG_HOME» ni «HOME», así que no sé dónde estaría la entrada de \
             autostart; ejecútame con el usuario que instaló Mando."
        );
    }

    println!("\n1. Detener un Mando que esté en marcha");
    let running = servers(&paths.binary);
    if running.is_empty() {
        println!("   no hay ningún Mando en marcha.");
    } else if request.dry_run {
        println!(
            "   se le pediría que se detenga: {} (SIGTERM, la misma salida que «Salir»).",
            process_list(&running)
        );
    } else {
        println!(
            "   {} en marcha: se le pide que se detenga.",
            process_list(&running)
        );
        stop(&running);
        let survivors = servers(&paths.binary);
        if survivors.is_empty() {
            println!("   ha salido.");
        } else {
            println!(
                "   no ha salido en {} s: {} sigue en marcha. Se continúa; la próxima vez que \
                 arranques el equipo ya no estará.",
                STOP_TIMEOUT.as_secs(),
                process_list(&survivors)
            );
        }
    }

    println!("\n2. Borrar lo que instaló el instalador");
    if request.dry_run {
        plan(&paths, &user_data, request.purge);
        println!("\nNo se ha borrado nada: es una simulación.");
        return Ok(());
    }
    let steps = remove(&paths);

    println!("\n3. Tu configuración");
    let purged = if request.purge {
        purge(&user_data)
    } else {
        keep(&user_data)
    };

    summary(&steps, &purged);
    if steps.iter().any(|step| !step.outcome.gone()) {
        bail!(
            "la desinstalación no se ha completado: quedan ficheros que el instalador escribió \
             (el detalle está arriba)"
        );
    }
    Ok(())
}

/// Prints what a real run would do, with the same targets, the same escalation and
/// the same purge list.
fn plan(paths: &Paths, user_data: &[PathBuf], purge: bool) {
    let privileged = paths.privileged();
    let mut existing = 0_usize;
    for target in paths.targets() {
        let detail = match std::fs::symlink_metadata(target) {
            Err(_) => "no existe, no hay nada que borrar".to_owned(),
            Ok(metadata) if metadata.is_dir() => {
                "no se tocaría: es un directorio, y aquí solo se borran ficheros".to_owned()
            }
            Ok(_) if privileged.contains(&target) => {
                "se borraría, con autorización (una sola vez, con «pkexec» o «sudo»)".to_owned()
            }
            Ok(_) => "se borraría".to_owned(),
        };
        if std::fs::symlink_metadata(target).is_ok() {
            existing += 1;
        }
        println!("   {}: {detail}", target.display());
    }
    if existing == 0 {
        println!("   ninguna de las rutas del instalador existe: no hay nada que borrar.");
    }

    println!("\n3. Tu configuración");
    if purge {
        println!(
            "   se borraría, como pediste, todo lo que Mando guardó de ti: los nombres de tus \
             dispositivos, los layouts que recordaba, el idioma, el sonido, la vibración, el \
             layout por defecto y los layouts que hayas creado. Esto no se puede deshacer."
        );
        for path in user_data {
            println!("   se borraría: {}", path.display());
        }
    } else {
        for path in user_data {
            if std::fs::symlink_metadata(path).is_ok() {
                println!("   conservado: {}", path.display());
            }
        }
        println!(
            "   Ninguna de esas rutas es del instalador: son tuyas. Para borrarlas también, repite \
             el comando con «--purge»."
        );
    }
}

/// Removes the targets, and returns what happened to each one.
fn remove(paths: &Paths) -> Vec<Step> {
    let mut steps: Vec<Step> = paths
        .targets()
        .into_iter()
        .map(|target| Step {
            path: target.clone(),
            outcome: remove_one(target),
        })
        .collect();

    let refused: Vec<PathBuf> = steps
        .iter()
        .filter(|step| step.outcome == Outcome::NeedsPrivileges)
        .map(|step| step.path.clone())
        .collect();
    if !refused.is_empty() {
        match escalate(&refused) {
            Ok(()) => {
                for step in &mut steps {
                    if step.outcome == Outcome::NeedsPrivileges {
                        step.outcome = if std::fs::symlink_metadata(&step.path).is_ok() {
                            Outcome::Refused("sigue ahí después de pedir autorización".to_owned())
                        } else {
                            Outcome::Removed
                        };
                    }
                }
            }
            Err(error) => {
                for step in &mut steps {
                    if step.outcome == Outcome::NeedsPrivileges {
                        step.outcome = Outcome::Refused(format!("{error:#}"));
                    }
                }
            }
        }
    }

    for step in &steps {
        match &step.outcome {
            Outcome::Removed => println!("   borrado: {}", step.path.display()),
            Outcome::Absent => println!("   no estaba: {}", step.path.display()),
            Outcome::NeedsPrivileges | Outcome::Refused(_) => {
                println!("   no se ha borrado: {}", step.path.display());
            }
        }
    }
    steps
}

/// Removes one path, or says why it will not.
fn remove_one(path: &Path) -> Outcome {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return Outcome::Absent;
    };
    if metadata.is_dir() {
        return Outcome::Refused("es un directorio, y aquí solo se borran ficheros".to_owned());
    }
    match std::fs::remove_file(path) {
        Ok(()) => Outcome::Removed,
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => Outcome::NeedsPrivileges,
        Err(error) => Outcome::Refused(error.to_string()),
    }
}

/// Removes the paths that refused, in one privileged invocation.
fn escalate(targets: &[PathBuf]) -> Result<()> {
    let Some(wrapper) = escalation() else {
        bail!(
            "para borrar {} hacen falta privilegios y este equipo no tiene «pkexec» ni «sudo»: \
             ejecuta «sudo rm -f -- {}»",
            join(targets),
            join(targets)
        );
    };
    println!(
        "   se pide autorización una sola vez con «{}» para {}",
        wrapper.program(),
        join(targets)
    );
    let status = std::process::Command::new(wrapper.program())
        .arg("rm")
        .arg("-f")
        .arg("--")
        .args(targets)
        .status()?;
    if !status.success() {
        bail!(
            "«{} rm» terminó con error: los ficheros que necesitan privilegios siguen ahí",
            wrapper.program()
        );
    }
    Ok(())
}

/// The wrapper this machine has, preferring the one the installer prefers.
fn escalation() -> Option<Escalation> {
    let path = std::env::var_os("PATH");
    let path = path.as_deref();
    if find_wrapper(Escalation::Pkexec.program(), path, &WRAPPER_DIRECTORIES) {
        Some(Escalation::Pkexec)
    } else if find_wrapper(Escalation::Sudo.program(), path, &WRAPPER_DIRECTORIES) {
        Some(Escalation::Sudo)
    } else {
        None
    }
}

/// Deletes the user's data, saying first what it is about to lose.
fn purge(user_data: &[PathBuf]) -> Vec<PathBuf> {
    println!(
        "   se borra, como pediste con «--purge», todo lo que Mando guardó de ti: los nombres de \
         tus dispositivos, los layouts que recordaba, el idioma, el sonido, la vibración, el layout \
         por defecto y los layouts que hayas creado. Esto no se puede deshacer."
    );
    let mut purged = Vec::with_capacity(user_data.len());
    for path in user_data {
        let Ok(metadata) = std::fs::symlink_metadata(path) else {
            continue;
        };
        let removed = if metadata.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        match removed {
            Ok(()) => {
                purged.push(path.clone());
                println!("   borrado: {}", path.display());
            }
            Err(error) => println!("   no se pudo borrar {}: {error}", path.display()),
        }
    }
    purged
}

/// Keeps the user's data, and says where it is.
fn keep(user_data: &[PathBuf]) -> Vec<PathBuf> {
    for path in user_data {
        if std::fs::symlink_metadata(path).is_ok() {
            println!("   conservado: {}", path.display());
        }
    }
    println!(
        "   Ninguna de esas rutas la escribió el instalador: son tuyas. Para borrarlas también, \
         repite el comando con «--purge»."
    );
    Vec::new()
}

/// The last block: what was removed, what was already gone, what was kept.
fn summary(steps: &[Step], purged: &[PathBuf]) {
    println!("\n4. Resumen");
    let removed: Vec<&Step> = steps
        .iter()
        .filter(|step| step.outcome == Outcome::Removed)
        .collect();
    let absent = steps
        .iter()
        .filter(|step| step.outcome == Outcome::Absent)
        .count();
    let refused: Vec<&Step> = steps.iter().filter(|step| !step.outcome.gone()).collect();

    if removed.is_empty() && purged.is_empty() && refused.is_empty() {
        println!(
            "   Mando no está instalado en este equipo: ninguna de las rutas del instalador existe, \
             así que no había nada que borrar."
        );
        return;
    }
    if removed.is_empty() {
        println!("   no se ha borrado ninguno de los ficheros del instalador.");
    } else {
        println!("   borrado:");
        for step in &removed {
            println!("     {}", step.path.display());
        }
    }
    if absent > 0 {
        println!("   ya no estaba: {absent} ruta(s) de la lista");
    }
    if !purged.is_empty() {
        println!("   borrado también, porque lo pediste con «--purge»:");
        for path in purged {
            println!("     {}", path.display());
        }
    }
    for step in refused {
        println!("   quedó sin borrar: {}", step.path.display());
    }
    println!(
        "   la entrada de autostart, la regla de udev y el fichero del módulo dejan de aplicarse al \
         recargar udev o al reiniciar el equipo; no se ha tocado ningún otro fichero."
    );
}

/// Every process running the binary at `binary`, this one excluded.
///
/// The comparison is against `/proc/<pid>/exe`, the file the kernel is really
/// executing, so a process that only carries the same name in its arguments is not
/// touched. This process is excluded: `mando uninstall` may well be running from
/// the very binary it is about to remove.
fn servers(binary: &Path) -> Vec<u32> {
    let Ok(target) = std::fs::canonicalize(binary) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        if pid == std::process::id() {
            continue;
        }
        if std::fs::read_link(entry.path().join("exe")).is_ok_and(|exe| exe == target) {
            found.push(pid);
        }
    }
    found.sort_unstable();
    found
}

/// Asks every one of `pids` to stop with `SIGTERM`, and waits for them.
///
/// `SIGTERM` is the signal `serve` already handles, so the server withdraws
/// `mando.local` and exits `0` instead of dying. It goes through the system's
/// `kill`: this workspace forbids `unsafe`, so there is no `kill(2)` of its own, and
/// adding a dependency for one signal is a worse trade than the program every Linux
/// carries — `procps` on the distributions of ADR 0004, `busybox` elsewhere. A
/// missing `kill` is said out loud and does not abort the removal of the files.
fn stop(pids: &[u32]) {
    for pid in pids {
        // A process that exited between the scan and this line is not an error: it
        // is exactly what was asked for.
        let signalled = i32::try_from(*pid).is_ok_and(|pid| {
            std::process::Command::new("kill")
                .arg("-TERM")
                .arg(pid.to_string())
                .status()
                .is_ok_and(|status| status.success())
        });
        if !signalled {
            println!(
                "   no se pudo pedir la salida al PID {pid} (¿no hay «kill» en el PATH?): \
                 ejecuta «kill -TERM {pid}» tú mismo."
            );
        }
    }
    let deadline = Instant::now() + STOP_TIMEOUT;
    while Instant::now() < deadline {
        if pids.iter().all(|pid| !is_running(*pid)) {
            return;
        }
        std::thread::sleep(STOP_INTERVAL);
    }
}

/// Whether `pid` is still a process.
fn is_running(pid: u32) -> bool {
    std::fs::read_link(format!("/proc/{pid}/exe")).is_ok()
}

/// One PID, or a list of them, in the user's language.
fn process_list(pids: &[u32]) -> String {
    match pids {
        [only] => format!("Mando (PID {only})"),
        many => {
            let list: Vec<String> = many.iter().map(u32::to_string).collect();
            format!("Mando (PIDs {})", list.join(", "))
        }
    }
}

/// Paths as one comma-separated line.
fn join(paths: &[PathBuf]) -> String {
    let list: Vec<String> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    list.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paths_are_the_four_the_installer_writes() {
        // Red environment: build any of them from a second literal instead of the
        // constant the doctor checks share, and a rename leaves a file installed
        // that `mando uninstall` cannot find.
        let paths = paths(None, Some(OsStr::new("/home/tester/.config")), None);

        assert_eq!(paths.binary, PathBuf::from("/usr/local/bin/mando"));
        assert_eq!(paths.rules, PathBuf::from(udev::RULES_PATH));
        assert_eq!(paths.module, PathBuf::from(udev::MODULE_PATH));
        assert_eq!(
            paths.autostart,
            Some(PathBuf::from(
                "/home/tester/.config/autostart/mando.desktop"
            ))
        );
        assert!(!paths.staged);
        assert_eq!(paths.privileged().len(), 3);
    }

    #[test]
    fn a_staged_uninstall_never_looks_outside_the_prefix() {
        // Red environment: keep the `/etc` and `/usr/local` paths in a staged run and
        // running it against a prefix deletes the machine's own configuration while
        // claiming to have touched only the prefix.
        let paths = paths(Some(Path::new("/tmp/mando-prueba")), None, None);

        assert_eq!(
            paths.targets(),
            vec![
                &PathBuf::from("/tmp/mando-prueba/bin/mando"),
                &PathBuf::from("/tmp/mando-prueba/etc/udev/rules.d/60-mando-uinput.rules"),
                &PathBuf::from("/tmp/mando-prueba/etc/modules-load.d/mando-uinput.conf"),
                &PathBuf::from("/tmp/mando-prueba/etc/xdg/autostart/mando.desktop"),
            ]
        );
        assert!(paths.staged);
        assert!(
            paths.privileged().is_empty(),
            "a staged install asks for no privileges"
        );
    }

    #[test]
    fn the_autostart_entry_falls_back_to_the_home_directory() {
        assert_eq!(
            paths(None, None, Some(OsStr::new("/home/tester"))).autostart,
            Some(PathBuf::from(
                "/home/tester/.config/autostart/mando.desktop"
            ))
        );
        assert_eq!(paths(None, None, None).autostart, None);
        // An empty variable is absence, never a relative path.
        assert_eq!(
            paths(None, Some(OsStr::new("")), Some(OsStr::new("/home/tester"))).autostart,
            Some(PathBuf::from(
                "/home/tester/.config/autostart/mando.desktop"
            ))
        );
    }

    #[test]
    fn the_purge_targets_are_the_ones_the_server_writes() {
        // Red environment: purge `~/.config/mando` only and the layouts the panel
        // created survive the "purge", which is the half of the user's work nobody
        // would think to look for.
        assert_eq!(
            user_data(
                Some(PathBuf::from("/home/tester/.config/mando")),
                Some(PathBuf::from("/home/tester/.local/share/mando/layouts")),
                None,
                Some(OsStr::new("/home/tester")),
            ),
            vec![
                PathBuf::from("/home/tester/.config/mando"),
                PathBuf::from("/home/tester/.local/share/mando/layouts"),
                PathBuf::from(
                    "/home/tester/.local/share/icons/hicolor/scalable/apps/mando-symbolic.svg"
                ),
            ]
        );
    }

    #[test]
    fn a_directory_is_refused_and_a_missing_file_is_not_a_problem() {
        // Red environment: `remove_dir_all` on the targets, and a path that happens
        // to be a directory takes an unrelated tree with it.
        let scratch =
            std::env::temp_dir().join(format!("mando-uninstall-unit-{}", std::process::id()));
        std::fs::create_dir_all(scratch.join("bin/mando"))
            .expect("a directory where the binary goes");

        assert_eq!(
            remove_one(&scratch.join("bin/mando")),
            Outcome::Refused("es un directorio, y aquí solo se borran ficheros".to_owned())
        );
        assert!(scratch.join("bin/mando").is_dir(), "the directory survives");
        assert_eq!(remove_one(&scratch.join("bin/otro")), Outcome::Absent);

        let _ = std::fs::remove_dir_all(&scratch);
    }
}
