//! Mando command line entry point.

mod doctor;
mod firewall;
mod instance;
mod local;
mod tray;
mod udev;
mod uninstall;

use anyhow::Result;
use clap::{Parser, Subcommand};
use mando_server::{AppState, DEFAULT_PORT};
use std::net::{Ipv4Addr, SocketAddr};

/// The version this binary reports: the same constant the update check compares
/// with, so the sentence `mando doctor` prints about the published release is about
/// the version `mando --version` says this is.
const VERSION: &str = mando_server::VERSION;

#[derive(Debug, Parser)]
#[command(
    name = "mando",
    version,
    about = "Mandos Xbox 360 virtuales sobre Wi-Fi"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Start the HTTP and WebSocket server. This is the default subcommand.
    Serve {
        /// TCP port to listen on.
        #[arg(long, short, env = "MANDO_PORT", default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Do not register a tray icon.
        ///
        /// The Omarchy bar panel in `packaging/omarchy-plugin/mando-panel` draws its own
        /// helmet and opens the same things on a left click. With both, the bar shows two
        /// Mando icons and each one answers only one of the two buttons, which reads as a
        /// broken tray. An installation on Omarchy therefore writes this flag into the
        /// autostart entry, and this switch is the explicit override for a shell that has
        /// no panel: without one, the tray is the only icon Mando has.
        #[arg(long = "no-tray", env = "MANDO_NO_TRAY")]
        no_tray: bool,
    },
    /// Check whether this machine can run Mando. Exits non-zero if it cannot.
    Doctor {
        /// Install the udev rule and the module file that make /dev/uinput usable.
        #[arg(long = "fix-udev")]
        fix_udev: bool,
        /// Allow the port Mando serves on through the firewall that is active, if
        /// there is one. Never installs, disables or rewrites anybody else's rule.
        #[arg(long = "fix-firewall")]
        fix_firewall: bool,
        /// Print what --fix-udev/--fix-firewall would do, without writing or
        /// escalating anything.
        #[arg(long)]
        dry_run: bool,
        /// Create a real pad, write one button and one axis, destroy it and fail
        /// if any step fails or the device survives. This is the installer's gate
        /// (ADR 0004) and it touches nothing on disk.
        #[arg(long = "probe-pad")]
        probe_pad: bool,
        /// Port to report on: the one `mando serve` listens on.
        #[arg(long, env = "MANDO_PORT", default_value_t = DEFAULT_PORT)]
        port: u16,
    },
    /// Deshace lo que instaló el instalador: el binario, la regla de udev, el
    /// fichero del módulo, la entrada de autostart, el enlace del panel de la barra
    /// de Omarchy y la copia que ese panel dejó al descomprimirse. No borra tu
    /// configuración ni los layouts que hayas creado salvo con «--purge».
    Uninstall {
        /// Desinstala una instalación escalonada: toma las rutas de este
        /// directorio en vez de las del sistema.
        #[arg(long, value_name = "DIR")]
        prefix: Option<std::path::PathBuf>,
        /// Borra también tu configuración y los layouts que hayas creado. Antes
        /// de borrarlos, dice exactamente lo que se pierde.
        #[arg(long)]
        purge: bool,
        /// Imprime lo que se borraría y no toca nada.
        #[arg(long)]
        dry_run: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    match cli.command.unwrap_or(Command::Serve {
        port: DEFAULT_PORT,
        no_tray: false,
    }) {
        Command::Serve { port, no_tray } => serve(port, no_tray),
        Command::Doctor {
            fix_udev,
            fix_firewall,
            dry_run,
            probe_pad,
            port,
        } => doctor::run(doctor::Request {
            fix: match (fix_udev, fix_firewall) {
                (true, true) => doctor::Fix::Both,
                (true, false) => doctor::Fix::Udev,
                (false, true) => doctor::Fix::Firewall,
                (false, false) => doctor::Fix::None,
            },
            dry_run,
            probe_pad,
            port,
        }),
        Command::Uninstall {
            prefix,
            purge,
            dry_run,
        } => uninstall::run(&uninstall::Request {
            prefix,
            purge,
            dry_run,
        }),
    }
}

fn serve(port: u16, no_tray: bool) -> Result<()> {
    init_tracing();
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(run(port, no_tray))
}

/// Serves until the process is asked to stop, or says why it will not.
async fn run(port: u16, no_tray: bool) -> Result<()> {
    let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    // A port another Mando already serves is not a failure: what the user asked
    // for is running. Anything else on the port keeps the transport error below.
    if instance::occupant(port).await == instance::Occupant::Mando {
        println!("{}", instance::already_running(port));
        return Ok(());
    }
    println!("Mando {VERSION} — http://localhost:{port}/");
    // The real pad backend is installed here, not in `AppState::new`: a server
    // built by a test keeps its deterministic, device-free default. When this
    // platform has no backend, or the machine cannot create one, the server
    // falls back to no pads and keeps serving the webapp.
    let state = AppState::new(VERSION, port).with_pad_factory(mando_input::platform_factory());
    // The tray stops the server through this handle, so "Salir" runs the same
    // shutdown path a signal runs: the graceful one that withdraws `mando.local`.
    // `quit` stays owned here as well: a tray that could not start drops its clone,
    // and a notification nobody sent must never stop the server.
    let quit = std::sync::Arc::new(tokio::sync::Notify::new());
    let _tray = if no_tray {
        tracing::info!("bandeja desactivada: el panel de la barra dibuja el icono");
        None
    } else {
        Some(tray::start(port, VERSION, std::sync::Arc::clone(&quit)).await)
    };
    mando_server::serve_until(state, addr, async move {
        quit.notified().await;
    })
    .await
    .map_err(|error| anyhow::anyhow!("no se pudo servir en {addr}: {error}"))
}

fn init_tracing() {
    use tracing_subscriber::EnvFilter;

    let filter = EnvFilter::try_from_env("MANDO_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}
