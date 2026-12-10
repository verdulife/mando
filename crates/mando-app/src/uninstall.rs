//! `mando uninstall`: undo what the installer wrote, and nothing else.
//!
//! ADR 0004, decision 5, promises it in these words: "`mando uninstall` deshace
//! todo y conserva `~/.config/mando/` salvo `--purge`". "Todo" is the small, known
//! set of paths `install.sh` writes and nothing beyond it:
//!
//! - the binary, `/usr/local/bin/mando`;
//! - the udev rule, `/etc/udev/rules.d/60-mando-uinput.rules`;
//! - the module file, `/etc/modules-load.d/mando-uinput.conf`;
//! - the XDG autostart entry, `~/.config/autostart/mando.desktop`;
//! - the Omarchy bar panel's link, `~/.config/omarchy/plugins/mando-panel`;
//! - the panel's unpacked copy, `~/.local/share/mando/mando-panel`, which only a
//!   download from the release creates.
//!
//! With `--prefix DIR` the same six are taken from `DIR`, exactly where a staged
//! install put them, and never from `/etc`, `/usr/local` or the caller's home.
//!
//! **The panel goes through the shell's own command, and then the link.** Omarchy
//! records which plugins are in the bar in its own configuration, so editing that
//! file from here would be guessing at a format another program owns;
//! `omarchy plugin disable mando.panel` is the honest way and the one the plugin's
//! README documents. It runs only when the link is really there, it is asked for
//! through `PATH` alone, and a shell that refuses it — or is not installed at all —
//! does not keep the removal from finishing: the link is what this command owns,
//! and the file goes either way.
//!
//! **Exactly those, never a wildcard.** A path that fails to be removed for a
//! reason other than permissions is reported and left alone: a maintenance command
//! that deletes a tree it did not create is a foot-gun, not a feature.
//!
//! **One of them is a directory, and it is fenced.** The panel's copy is the plugin
//! folder `install.sh` unpacks, so undoing it takes a recursive delete — and that is
//! the only recursive delete here. It runs only when the target is byte-equal to
//! the copy this run resolved (never a name rebuilt from the target), named
//! `mando-panel` inside a directory named `mando` (which is what excludes
//! `~/.local/share/mando` itself and `~/.local/share/mando/layouts` beside it), and
//! `symlink_metadata` says it is a real directory: a symlink in that position is
//! refused, never followed, because `remove_dir_all` behind a link deletes the tree
//! it points at. Every other directory keeps the plain refusal, and so does a file
//! where the copy goes.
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

/// The Omarchy bar panel: the link's name and the id the shell knows it by.
///
/// The folder and the id differ on purpose (the shell reads the id out of
/// `manifest.json`), so they are named here once each and both `install.sh` and
/// the shell's own command are the ones that use them.
pub const PANEL_NAME: &str = "mando-panel";
pub const PANEL_ID: &str = "mando.panel";

/// The shell command that owns the panel's place in the bar.
const OMARCHY: &str = "omarchy";

/// Where `install.sh` puts the binary of a system installation.
const DEFAULT_PREFIX: &str = "/usr/local";

/// How long a server that was asked to stop is given before it is reported.
const STOP_TIMEOUT: Duration = Duration::from_secs(5);

/// How often the process list is re-read while waiting for that.
const STOP_INTERVAL: Duration = Duration::from_millis(100);

/// What `mando uninstall` was asked to do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// Take the installer's paths from this directory instead of the system ones.
    pub prefix: Option<PathBuf>,
    /// Remove the user's settings and uploaded layouts as well.
    pub purge: bool,
    /// Print what would happen and touch nothing.
    pub dry_run: bool,
}

/// The paths `install.sh` writes, and whether they live under a prefix.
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
    /// The Omarchy bar panel's link, when the environment names a config directory.
    pub panel: Option<PathBuf>,
    /// The panel's unpacked copy, when the environment names a data directory.
    ///
    /// This is the one target that is a directory, removed recursively under the
    /// fence in [`remove_target`]. It sits beside `…/mando/layouts`, which is the
    /// user's, so the fence is about this exact path and never about its parent.
    pub panel_copy: Option<PathBuf>,
    /// Whether these are the paths of a `--prefix` install.
    pub staged: bool,
}

impl Paths {
    /// The targets that may exist, in the order they are reported.
    #[must_use]
    pub fn targets(&self) -> Vec<&PathBuf> {
        let mut targets = vec![&self.binary, &self.rules, &self.module];
        if let Some(autostart) = self.autostart.as_ref() {
            targets.push(autostart);
        }
        if let Some(panel) = self.panel.as_ref() {
            targets.push(panel);
        }
        if let Some(copy) = self.panel_copy.as_ref() {
            targets.push(copy);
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

/// The six categories of path an installation has, resolved from the environment.
///
/// `--prefix DIR` and the system default mirror `choose_paths` in `install.sh`,
/// and the two privileged names come from [`crate::udev`], which is what the
/// doctor checks read too: a rename cannot make the installer write one file and
/// this command remove another.
#[must_use]
pub fn paths(
    prefix: Option<&Path>,
    xdg_config_home: Option<&OsStr>,
    xdg_data_home: Option<&OsStr>,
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
    // The panel is a link in the user's config directory, not under `/etc`: a
    // staged install writes it under its prefix instead, exactly where a staged
    // `install.sh` put it, and never into the caller's home.
    let panel = if staged {
        Some(prefix.join(format!("etc/omarchy/plugins/{PANEL_NAME}")))
    } else {
        base_directory(xdg_config_home, home, ".config")
            .map(|directory| directory.join(format!("omarchy/plugins/{PANEL_NAME}")))
    };
    // The copy the plugin leaves behind when it came from the release: the same
    // directory `install.sh` unpacks it into (`panel_home` plus the plugin's name),
    // under the prefix of a staged install and under the data home otherwise.
    let panel_copy = if staged {
        Some(prefix.join(format!("share/{PROGRAM}/{PANEL_NAME}")))
    } else {
        base_directory(xdg_data_home, home, ".local/share")
            .map(|directory| directory.join(format!("{PROGRAM}/{PANEL_NAME}")))
    };
    Paths {
        binary: prefix.join("bin").join(PROGRAM),
        rules,
        module,
        autostart,
        panel,
        panel_copy,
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
        std::env::var_os("XDG_DATA_HOME").as_deref(),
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
    if let Some(panel) = paths.panel.as_deref() {
        disable_panel(panel);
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
            Ok(metadata)
                if metadata.file_type().is_symlink()
                    && is_panel_copy(target, paths.panel_copy.as_deref()) =>
            {
                "no se tocaría: es un enlace, y esta orden solo borra la copia del panel, \
                 nunca lo que un enlace señala"
                    .to_owned()
            }
            Ok(_) if is_panel_copy(target, paths.panel_copy.as_deref()) => {
                "se borraría con todo su contenido: es la copia del panel que descomprimió el \
                 instalador, y es el único directorio que esta orden borra"
                    .to_owned()
            }
            Ok(metadata) if metadata.is_dir() => {
                "no se tocaría: es un directorio, y aquí solo se borran ficheros".to_owned()
            }
            Ok(_) if paths.panel.as_deref() == Some(target.as_path()) => format!(
                "se borraría el enlace, y se le pediría a Omarchy que deje de dibujarlo \
                 («{OMARCHY} plugin disable {PANEL_ID}»)"
            ),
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

/// Tells the Omarchy shell to stop drawing the panel, through its own command.
///
/// Only when the link is really there, and only through `PATH`: this looks for
/// `omarchy` nowhere else on purpose, so a machine without the shell runs no
/// command at all and a test that hands the process a `PATH` of its own cannot
/// reach the one this machine has.
///
/// Nothing that happens here decides the command's exit status. What this command
/// owns is the link, and the link goes either way; a shell that refused is named
/// with the command that fixes it, which is the same shape the firewall block of
/// `install.sh` uses.
fn disable_panel(panel: &Path) {
    if std::fs::symlink_metadata(panel).is_err() {
        return;
    }
    let path = std::env::var_os("PATH");
    if !find_wrapper(OMARCHY, path.as_deref(), &[]) {
        println!(
            "   panel de la barra: no hay «{OMARCHY}» en este equipo, así que solo se borra el enlace; \
             la barra dejará de ver el panel al recargar sus plugins."
        );
        return;
    }
    println!(
        "   panel de la barra: se le pide a Omarchy que deje de dibujarlo («{OMARCHY} plugin disable {PANEL_ID}»)."
    );
    match std::process::Command::new(OMARCHY)
        .args(["plugin", "disable", PANEL_ID])
        .status()
    {
        Ok(status) if status.success() => {
            println!("   panel de la barra: Omarchy lo ha sacado de la barra.");
        }
        Ok(status) => println!(
            "   panel de la barra: Omarchy no ha aceptado quitar el plugin ({status}): el enlace se borra \
             igualmente, y quítalo de la barra con «{OMARCHY} plugin disable {PANEL_ID}» cuando puedas."
        ),
        Err(error) => println!(
            "   panel de la barra: no se pudo ejecutar «{OMARCHY} plugin disable {PANEL_ID}» ({error}): \
             el enlace se borra igualmente."
        ),
    }
}

/// Removes the targets, and returns what happened to each one.
fn remove(paths: &Paths) -> Vec<Step> {
    let panel_copy = paths.panel_copy.as_deref();
    let mut steps: Vec<Step> = paths
        .targets()
        .into_iter()
        .map(|target| Step {
            path: target.clone(),
            outcome: remove_target(target, panel_copy),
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
            Outcome::NeedsPrivileges => println!("   no se ha borrado: {}", step.path.display()),
            Outcome::Refused(reason) => {
                println!("   no se ha borrado: {} ({reason})", step.path.display());
            }
        }
    }
    steps
}

/// Whether `target` is the panel's unpacked copy, the one target that is a tree.
///
/// Both halves matter, and both are needed before anything recursive happens:
/// identity (this run's resolved copy, compared to the target itself, never a name
/// built again from it) and shape (`mando-panel` inside a directory called
/// `mando`). The shape is what keeps `~/.local/share/mando` and the user's
/// `~/.local/share/mando/layouts` beside it out of reach even if the resolution
/// above were ever wrong.
fn is_panel_copy(target: &Path, panel_copy: Option<&Path>) -> bool {
    panel_copy.is_some_and(|copy| {
        copy == target
            && target.file_name() == Some(OsStr::new(PANEL_NAME))
            && target.parent().and_then(Path::file_name) == Some(OsStr::new(PROGRAM))
    })
}

/// Removes one target, allowing the panel's copy — and only it — to be a directory.
///
/// The recursive branch is fenced on every side: see [`is_panel_copy`] for the
/// identity and shape, and the module documentation for why `remove_dir_all` may
/// not happen anywhere else. A path that is a file where the copy goes takes the
/// ordinary route, and a **symlink** in that position is refused and left alone: a
/// recursive delete behind a link would remove the tree it points at, which is the
/// one thing this command must never do.
///
/// A copy this user may not delete is refused rather than escalated: the one
/// escalation in this file runs `rm -f`, which cannot remove a directory, and a
/// privileged recursive delete is not something a desinstalador should grow for a
/// folder it owns.
fn remove_target(target: &Path, panel_copy: Option<&Path>) -> Outcome {
    if !is_panel_copy(target, panel_copy) {
        return remove_one(target);
    }
    let Ok(metadata) = std::fs::symlink_metadata(target) else {
        return Outcome::Absent;
    };
    if metadata.file_type().is_symlink() {
        return Outcome::Refused(
            "es un enlace, y ahí solo se borra la copia que descomprimió el instalador: no se \
             sigue un enlace para borrar lo que hay detrás"
                .to_owned(),
        );
    }
    if !metadata.is_dir() {
        return remove_one(target);
    }
    match std::fs::remove_dir_all(target) {
        Ok(()) => Outcome::Removed,
        Err(error) => Outcome::Refused(error.to_string()),
    }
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
         recargar udev o al reiniciar el equipo, y el panel de la barra deja de dibujarse cuando \
         Omarchy recargue sus plugins; no se ha tocado ningún otro fichero."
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
    fn the_paths_are_the_six_the_installer_writes() {
        // Red environment: build any of them from a second literal instead of the
        // constant the doctor checks share, and a rename leaves a file installed
        // that `mando uninstall` cannot find.
        let paths = paths(
            None,
            Some(OsStr::new("/home/tester/.config")),
            Some(OsStr::new("/home/tester/.local/share")),
            None,
        );

        assert_eq!(paths.binary, PathBuf::from("/usr/local/bin/mando"));
        assert_eq!(paths.rules, PathBuf::from(udev::RULES_PATH));
        assert_eq!(paths.module, PathBuf::from(udev::MODULE_PATH));
        assert_eq!(
            paths.autostart,
            Some(PathBuf::from(
                "/home/tester/.config/autostart/mando.desktop"
            ))
        );
        assert_eq!(
            paths.panel,
            Some(PathBuf::from(
                "/home/tester/.config/omarchy/plugins/mando-panel"
            )),
            "the bar panel's link is user-scoped, like the autostart entry"
        );
        assert_eq!(
            paths.panel_copy,
            Some(PathBuf::from("/home/tester/.local/share/mando/mando-panel")),
            "the unpacked copy lives in the data directory, beside the user's layouts"
        );
        assert!(!paths.staged);
        assert_eq!(paths.privileged().len(), 3);
        assert_eq!(paths.targets().len(), 6);
    }

    #[test]
    fn the_panel_link_is_under_the_prefix_of_a_staged_install() {
        // Red environment: leaving the plugin link in the caller's own config
        // directory for a staged run removes something a staged install never
        // wrote, from outside the prefix it promised to stay in.
        let staged = paths(Some(Path::new("/tmp/mando-prueba")), None, None, None);
        assert_eq!(
            staged.panel,
            Some(PathBuf::from(
                "/tmp/mando-prueba/etc/omarchy/plugins/mando-panel"
            ))
        );
        assert_eq!(
            staged.panel_copy,
            Some(PathBuf::from("/tmp/mando-prueba/share/mando/mando-panel")),
            "a staged copy lives under the prefix, like everything else it writes"
        );

        let system = paths(None, None, None, Some(OsStr::new("/home/tester")));
        assert_eq!(
            system.panel,
            Some(PathBuf::from(
                "/home/tester/.config/omarchy/plugins/mando-panel"
            ))
        );
        assert_eq!(
            system.panel_copy,
            Some(PathBuf::from("/home/tester/.local/share/mando/mando-panel")),
            "and a system copy falls back to `~/.local/share`"
        );
        // No config directory, no data directory and no home: no link and no copy
        // to remove, and no `~/…` built out of nothing.
        let nowhere = paths(None, None, None, None);
        assert_eq!(nowhere.panel, None);
        assert_eq!(nowhere.panel_copy, None);
    }

    #[test]
    fn a_staged_uninstall_never_looks_outside_the_prefix() {
        // Red environment: keep the `/etc` and `/usr/local` paths in a staged run and
        // running it against a prefix deletes the machine's own configuration while
        // claiming to have touched only the prefix.
        let paths = paths(Some(Path::new("/tmp/mando-prueba")), None, None, None);

        assert_eq!(
            paths.targets(),
            vec![
                &PathBuf::from("/tmp/mando-prueba/bin/mando"),
                &PathBuf::from("/tmp/mando-prueba/etc/udev/rules.d/60-mando-uinput.rules"),
                &PathBuf::from("/tmp/mando-prueba/etc/modules-load.d/mando-uinput.conf"),
                &PathBuf::from("/tmp/mando-prueba/etc/xdg/autostart/mando.desktop"),
                &PathBuf::from("/tmp/mando-prueba/etc/omarchy/plugins/mando-panel"),
                &PathBuf::from("/tmp/mando-prueba/share/mando/mando-panel"),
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
            paths(None, None, None, Some(OsStr::new("/home/tester"))).autostart,
            Some(PathBuf::from(
                "/home/tester/.config/autostart/mando.desktop"
            ))
        );
        assert_eq!(paths(None, None, None, None).autostart, None);
        // An empty variable is absence, never a relative path.
        assert_eq!(
            paths(
                None,
                Some(OsStr::new("")),
                Some(OsStr::new("")),
                Some(OsStr::new("/home/tester"))
            )
            .autostart,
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

    #[test]
    fn only_the_copy_itself_may_be_removed_recursively() {
        // Red environment: decide by file name alone, or accept "any directory
        // under the data home", and `~/.local/share/mando` — the directory the
        // user's layouts live in — becomes deletable by a maintenance command.
        let scratch =
            std::env::temp_dir().join(format!("mando-uninstall-fence-{}", std::process::id()));
        let data = scratch.join("mando");
        let copy = data.join(PANEL_NAME);
        std::fs::create_dir_all(copy.join("i18n")).expect("the copy's tree");
        std::fs::create_dir_all(data.join("layouts")).expect("the user's catalogue");
        std::fs::write(data.join("layouts/mio.json"), "{}\n").expect("a layout");
        std::fs::write(copy.join("manifest.json"), "{}\n").expect("a plugin file");

        // The directory the copy lives in, and the catalogue beside it, are not
        // the copy: both keep the plain refusal, and both survive.
        assert!(matches!(
            remove_target(&data, Some(&copy)),
            Outcome::Refused(_)
        ));
        assert!(matches!(
            remove_target(&data.join("layouts"), Some(&copy)),
            Outcome::Refused(_)
        ));
        assert!(data.join("layouts/mio.json").is_file());

        // A directory with the copy's own name, somewhere else, is not the copy
        // either: identity decides, not the last component.
        let impostor = scratch.join("otro").join(PANEL_NAME);
        std::fs::create_dir_all(&impostor).expect("a directory with the copy's name");
        assert!(matches!(
            remove_target(&impostor, Some(&copy)),
            Outcome::Refused(_)
        ));
        assert!(impostor.is_dir());

        // The copy itself goes, contents and all, and nothing of the tree above it.
        assert_eq!(remove_target(&copy, Some(&copy)), Outcome::Removed);
        assert!(!copy.exists());
        assert!(data.is_dir(), "the directory the copy lives in stays");
        assert!(data.join("layouts/mio.json").is_file());

        let _ = std::fs::remove_dir_all(&scratch);
    }
}
