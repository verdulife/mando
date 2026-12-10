//! HTTP and WebSocket surface of Mando.
//!
//! The router is built separately from the listener so tests can drive it with
//! an in-memory request, or over a real socket, without duplicating setup.

pub mod admin;
pub mod assets;
pub mod clock;
pub mod config;
pub mod diagnostics;
pub mod discovery;
pub mod firewall;
pub mod layouts;
pub mod messages;
pub mod network;
pub mod session;
pub mod update;

use axum::extract::rejection::JsonRejection;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Extension, Path, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use mando_core::{ClientMessage, ServerMessage, parse_client_message};
use mando_input::{NullFactory, PadFactory};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;
use tokio::sync::{Notify, mpsc};
use tracing::{debug, info, warn};

use crate::admin::{AdminChannel, PadEvent};
use crate::config::{ConfigStore, Defaults, DefaultsChange, Remembered, supports_language};
use crate::discovery::{Announcement, Publication, Publisher};
use crate::layouts::{LayoutDraft, LayoutEdit, LayoutSummary};
use crate::messages::{Locale, Message};
use crate::session::{ClientSummary, Session, SessionManager, clean_name};

/// Port Mando listens on when nothing else is configured.
pub const DEFAULT_PORT: u16 = 7355;

/// The version this binary reports, and the one the update check compares with.
///
/// One literal for the whole program: `mando --version`, `/health`, the panel's
/// settings footer and the published-version check all name the same string, which
/// is `[workspace.package] version` because every crate takes it from there.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Layout used for clients that have not chosen one.
pub const DEFAULT_LAYOUT: &str = config::DEFAULT_LAYOUT;

/// Configuration the server is created with.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Binary version, reported by `/health`.
    pub version: &'static str,
    /// Port the server believes it serves on.
    pub port: u16,
    /// Layout handed to new clients, pinning it over the one in the config file.
    /// [`None`] means "read it from the config file", which is what production
    /// does.
    pub default_layout: Option<&'static str>,
    /// Directory the user layouts live in, or [`None`] to resolve it from the
    /// environment. Tests pin it so a save never lands in the real data
    /// directory.
    pub layouts_directory: Option<PathBuf>,
    /// Directory `config.toml` lives in, or [`None`] to resolve it from the
    /// environment. Tests pin it for the same reason.
    pub config_directory: Option<PathBuf>,
    /// LAN address the panel hands to phones, or [`None`] to detect it at
    /// startup.
    pub local_ip: Option<&'static str>,
    /// Interface that owns [`Self::local_ip`], or [`None`] to detect it at
    /// startup. Discovery announces on it so the record does not also appear on
    /// loopback and on every VPN interface.
    pub local_interface: Option<&'static str>,
    /// Factory that creates the pad of each new client, or [`None`] when this
    /// server was built without a pad backend: clients still connect and
    /// `/api/status` reports no pads.
    pub pad_factory: Option<Arc<dyn PadFactory>>,
    /// The machine `GET /api/firewall` asks, or [`None`] for the real one.
    ///
    /// Injected so no test ever spawns `ufw`, and so a test can state a machine
    /// that has no firewall without configuring one.
    pub firewall: Option<Arc<dyn firewall::Machine>>,
    /// Where `GET /api/diagnostics` gets its facts, or [`None`] for this machine.
    ///
    /// Injected for the same reason as [`Self::firewall`]: the panel's checks must be
    /// drivable over a stated machine, and never against the `ufw` of whoever runs
    /// the suite.
    pub diagnostics: Option<Arc<dyn diagnostics::Source>>,
}

impl AppState {
    /// Builds the state for a given version and port.
    ///
    /// No pad backend is installed: this is the deterministic state that tests
    /// drive through [`router`] and [`router_with_state`], and `mando serve`
    /// adds the real backend with [`AppState::with_pad_factory`].
    #[must_use]
    pub const fn new(version: &'static str, port: u16) -> Self {
        Self {
            version,
            port,
            default_layout: None,
            layouts_directory: None,
            config_directory: None,
            local_ip: None,
            local_interface: None,
            pad_factory: None,
            firewall: None,
            diagnostics: None,
        }
    }

    /// Pins the layout handed to new clients instead of reading it from the
    /// config file.
    #[must_use]
    pub const fn with_default_layout(mut self, layout: &'static str) -> Self {
        self.default_layout = Some(layout);
        self
    }

    /// Pins the directory user layouts are written to and read from.
    #[must_use]
    pub fn with_layouts_directory(mut self, directory: PathBuf) -> Self {
        self.layouts_directory = Some(directory);
        self
    }

    /// Pins the directory `config.toml` is read from and written to.
    #[must_use]
    pub fn with_config_directory(mut self, directory: PathBuf) -> Self {
        self.config_directory = Some(directory);
        self
    }

    /// Fixes the LAN address instead of detecting it, so a test or a supervisor
    /// can pin it.
    #[must_use]
    pub const fn with_local_ip(mut self, local_ip: &'static str) -> Self {
        self.local_ip = Some(local_ip);
        self
    }

    /// Fixes the interface that owns the pinned LAN address, for a test or a
    /// supervisor that knows the topology.
    #[must_use]
    pub const fn with_local_interface(mut self, local_interface: &'static str) -> Self {
        self.local_interface = Some(local_interface);
        self
    }

    /// Installs the factory that creates the pad of each new client.
    ///
    /// [`None`] is how a platform with no real backend says so: the server
    /// serves with no pads rather than refusing to start.
    #[must_use]
    pub fn with_pad_factory(mut self, pad_factory: Option<Arc<dyn PadFactory>>) -> Self {
        self.pad_factory = pad_factory;
        self
    }

    /// Answers `/api/firewall` from `machine` instead of asking this host.
    #[must_use]
    pub fn with_firewall_machine(mut self, machine: Arc<dyn firewall::Machine>) -> Self {
        self.firewall = Some(machine);
        self
    }

    /// Answers `/api/diagnostics` from `source` instead of running the checks on
    /// this host.
    #[must_use]
    pub fn with_diagnostics_source(mut self, source: Arc<dyn diagnostics::Source>) -> Self {
        self.diagnostics = Some(source);
        self
    }
}

/// Asks the server to stop, from inside the process.
///
/// `SIGTERM`, `SIGINT` and the tray own their process and stop it themselves. A bar
/// widget does not: it is only a client, so a request is the only way it can stop
/// Mando. This is what that request reaches — the future [`serve_listener_until`]
/// polls beside the signal, so a stop asked for over the wire runs the graceful
/// shutdown that withdraws `mando.local` instead of leaving a stale record behind.
///
/// One permit is kept when nobody is waiting yet, so a request that arrives before
/// the serve loop polls this is not lost.
#[derive(Debug, Clone, Default)]
pub struct Shutdown {
    asked: Arc<Notify>,
}

impl Shutdown {
    /// A stop nobody has asked for yet.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks for the stop, and returns at once: the server stops on its own task.
    pub fn request(&self) {
        self.asked.notify_one();
    }

    /// Resolves once a stop has been asked for.
    pub async fn requested(&self) {
        self.asked.notified().await;
    }
}

/// Mutable state shared by every request.
#[derive(Debug)]
pub struct SharedState {
    /// Binary version.
    pub version: &'static str,
    /// Port in use.
    pub port: u16,
    /// What a device that remembers nothing receives when it joins: the layout it
    /// renders and the two feedbacks. The settings route updates the fields the
    /// panel touched, so a change reaches the next device and never a connected one.
    pub defaults: Defaults,
    /// Directory the user layouts live in, or [`None`] when the environment
    /// names none.
    pub layouts_directory: Option<PathBuf>,
    /// Persisted settings: the default layout and what each device chose last.
    pub config: ConfigStore,
    /// LAN address the admin panel shows and encodes in the primary QR code.
    pub local_ip: String,
    /// Interface that owns [`Self::local_ip`], when it is known. Never part of
    /// `/api/status`: it exists for discovery.
    pub local_interface: Option<String>,
    /// Whether the pad factory installed at startup produced a real device.
    /// When it did not, `/api/status` reports `gamepadClient: false` and the
    /// server keeps serving without pads.
    pub pad_backend_available: bool,
    /// `host:port` of the published `mando.local`, or [`None`] when discovery is
    /// not available.
    pub mdns: Option<String>,
    /// Every connected client.
    pub sessions: SessionManager,
    /// The machine the firewall check asks: the injected one, or the real host.
    pub firewall: Arc<dyn firewall::Machine>,
    /// The environment checks the panel reads, and the answer it kept.
    pub diagnostics: Arc<diagnostics::Book>,
    /// Fan-out of pad changes to the admin panels watching `/ws/admin`.
    ///
    /// Publishing is one write into a fixed-size ring, so the phone's input path
    /// never waits for a browser tab that is slow, hidden or gone.
    pub admin: AdminChannel,
    /// The stop `POST /api/shutdown` asks for, resolved by the serve loop.
    ///
    /// Held in the state rather than handed to the router so every way of building
    /// a server — [`router_with_state`], [`serve_listener_until`] — gets one: a
    /// route that stops nothing would answer `stopping` and lie.
    pub shutdown: Shutdown,
}

/// Handle to the shared state, cloneable into handlers.
pub type Shared = Arc<Mutex<SharedState>>;

impl SharedState {
    /// The language the server writes its own sentences in.
    ///
    /// Read from the stored settings every time one is built, so the answer a
    /// refused route gives follows the language the panel wrote a moment earlier
    /// without a restart, and the phone's greeting follows the same setting.
    /// [`Locale::from_setting`] is where an unknown or absent value lands in
    /// Spanish; the file is already validated when it is written and normalised when
    /// it is loaded, so that is a guard rather than the usual path.
    #[must_use]
    pub fn locale(&self) -> Locale {
        Locale::from_setting(self.config.language())
    }
}

/// Body of `/health`.
#[derive(Debug, Clone, Serialize)]
pub struct Health {
    /// Always `ok`: reaching this payload means the server is alive.
    pub status: &'static str,
    /// Binary version.
    pub version: &'static str,
    /// Port in use.
    pub port: u16,
    /// Wire protocol revision spoken with the browser.
    pub protocol: u32,
}

/// Body of `/api/status`. Every field stays published even though the panel now
/// reads only the address and the port, and only when the connect dialog opens:
/// the pad backend and the controller count are still part of the contract other
/// consumers may rely on.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Always `ok`.
    pub status: &'static str,
    /// Server time, ISO 8601 UTC with milliseconds.
    pub time: String,
    /// LAN address a phone should open.
    pub local_ip: String,
    /// Port in use.
    pub port: u16,
    /// mDNS name once Avahi publication succeeded (task T6), or `null` when
    /// discovery is unavailable: the IP and the QR code keep working.
    pub mdns: Option<String>,
    /// Whether a virtual pad backend is available.
    pub gamepad_client: bool,
    /// Number of pads handed to connected devices.
    pub active_controllers: usize,
    /// Binary version.
    pub version: &'static str,
    /// Wire protocol revision spoken with the browser.
    pub protocol: u32,
}

/// Optional subset of a client's settings.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsPatch {
    sound_enabled: Option<bool>,
    vibration_enabled: Option<bool>,
    layout: Option<String>,
    /// Custom name for this device. An empty string forgets it, which is how the
    /// panel clears a rename and falls back to the automatic label.
    name: Option<String>,
}

/// The global defaults, in the shape the settings modal reads and writes.
///
/// One route answers with the whole contract — the four values plus the count the
/// two reset buttons ask about, nothing else — so the modal never has to merge two
/// reads to draw itself, and one write carries exactly the fields the user touched.
/// `camelCase` is the spelling every other route of this server speaks, and the
/// spelling the panel posts back.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GlobalSettings {
    /// Language of the admin panel, one of [`config::LANGUAGES`].
    language: String,
    /// Whether a device with nothing remembered gets key feedback sounds.
    sound_enabled: bool,
    /// Whether a device with nothing remembered gets haptic feedback.
    vibration_enabled: bool,
    /// Layout handed to a device with none remembered.
    default_layout: String,
    /// How many devices the config remembers, by name and layout.
    ///
    /// Read-only and derived from the file, never written: it is what the dialogs
    /// that forget them name as the loss, so the confirmation counts what the
    /// server will really delete instead of guessing.
    remembered_devices: usize,
}

/// Optional subset of the global defaults: what one write asks to change.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GlobalSettingsPatch {
    language: Option<String>,
    sound_enabled: Option<bool>,
    vibration_enabled: Option<bool>,
    default_layout: Option<String>,
}

/// Builds the application router with fresh state.
///
/// This constructor never publishes `mando.local`: it is the IP-and-QR-only
/// path used by tests and by embedders that build the router by hand.
/// [`router_with_discovery`] is the full one.
pub fn router(app: AppState) -> Router {
    router_with_state(app).0
}

/// Builds the router and returns the shared state beside it, so a test or a
/// supervisor can inspect sessions through the same handle the router uses.
pub fn router_with_state(app: AppState) -> (Router, Shared) {
    let shared = build_shared(app);
    (build_router(&shared), shared)
}

/// Builds the router and publishes `mando.local` through `publisher`.
///
/// The returned publication keeps the record alive: hold it while the server
/// runs and [`Publication::release`] it to withdraw the name. A publisher
/// failure is not an error — `/api/status` reports `mdns: null` and the server
/// serves the IP and the QR code as usual.
pub async fn router_with_discovery(
    app: AppState,
    publisher: &dyn Publisher,
) -> (Router, Shared, Option<Publication>) {
    let shared = build_shared(app);
    let publication = announce(&shared, publisher).await;
    (build_router(&shared), shared, publication)
}

/// Shared state with the LAN address, and the interface that carries it, chosen
/// once at startup.
fn build_shared(app: AppState) -> Shared {
    let (local_ip, local_interface) = match app.local_ip {
        Some(local_ip) => (
            local_ip.to_owned(),
            app.local_interface.map(ToOwned::to_owned),
        ),
        None => network::pick_best_entry(&network::network_entries()).map_or_else(
            || (network::LOOPBACK.to_owned(), None),
            |entry| (entry.address.clone(), Some(entry.name.clone())),
        ),
    };
    let (pad_factory, pad_backend_available) = probe_pad_factory(app.pad_factory);
    let layouts_directory = app.layouts_directory.or_else(layouts::user_directory);
    let mut config = ConfigStore::load(app.config_directory.or_else(config::directory));
    // A default the catalogue cannot serve would leave every phone blank, so the
    // file's value is checked here, once, before anything reads it.
    let known = |id: &str| layouts::exists(layouts_directory.as_deref(), id);
    config.validate_default_layout(known);
    // An explicitly pinned default layout wins over the file; that is how a test
    // or a supervisor states the answer instead of reading a preferences file. The
    // same rule applies to it: a pinned layout the catalogue cannot serve is not a
    // default.
    let layout = match app.default_layout {
        Some(pinned) if known(pinned) => pinned.to_owned(),
        Some(pinned) => {
            warn!(
                layout = %pinned,
                "el layout por defecto no existe: se usa el integrado"
            );
            DEFAULT_LAYOUT.to_owned()
        }
        None => config.default_layout().to_owned(),
    };
    // The two feedbacks come from the file with no override: nothing in the test
    // surface needs to pin them, and a device that remembers nothing has to receive
    // exactly what the panel shows.
    let defaults = Defaults {
        layout,
        ..config.defaults()
    };

    let firewall = app.firewall.unwrap_or_else(|| Arc::new(firewall::System));
    // The panel's checks ask the same machine `/api/firewall` asks: one answer about
    // this computer's packet filter, whichever route it is read through.
    let diagnostics = Arc::new(diagnostics::Book::new(
        app.diagnostics
            .unwrap_or_else(|| Arc::new(diagnostics::Host::new(Arc::clone(&firewall)))),
    ));

    Arc::new(Mutex::new(SharedState {
        version: app.version,
        port: app.port,
        defaults,
        layouts_directory,
        config,
        local_ip,
        local_interface,
        pad_backend_available,
        mdns: None,
        sessions: SessionManager::with_factory(pad_factory),
        firewall,
        diagnostics,
        admin: AdminChannel::new(),
        shutdown: Shutdown::new(),
    }))
}

/// Proves the pad factory works once, at startup, before any client connects.
///
/// The probe pad is dropped at the end of the match arm, which also destroys the
/// device it created: it never reaches a client. When the factory cannot create
/// a pad, the server keeps working with [`NullFactory`] — clients connect and
/// the panel reports `gamepadClient: false` — and this is the single warning
/// about it, so a machine without `/dev/uinput` does not spam the log per client.
fn probe_pad_factory(factory: Option<Arc<dyn PadFactory>>) -> (Arc<dyn PadFactory>, bool) {
    let Some(factory) = factory else {
        return (Arc::new(NullFactory), false);
    };
    match factory.create() {
        Ok(_probe) => (factory, true),
        Err(error) => {
            warn!(
                %error,
                "sin mando virtual en este equipo: los clientes se conectan sin mando"
            );
            (Arc::new(NullFactory), false)
        }
    }
}

fn build_router(shared: &Shared) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/status", get(status))
        .route("/api/firewall", get(firewall_report))
        .route("/api/diagnostics", get(diagnostics_report))
        .route("/api/devices/forget", post(forget_devices))
        .route("/api/settings/reset", post(reset_settings))
        // The one route that stops this process, and the only reason it exists: a
        // bar widget cannot own the server the way the tray did.
        .route("/api/shutdown", post(shutdown))
        .route("/api/clients", get(list_clients))
        .route("/api/clients/{player_id}/settings", post(update_settings))
        .route(
            "/api/settings",
            get(get_settings).post(update_global_settings),
        )
        .route("/api/layouts", get(list_layouts).post(save_layout))
        .route(
            "/api/layouts/{id}",
            get(get_layout).put(update_layout).delete(delete_layout),
        )
        .route("/api/qr", get(qr_code))
        // The demo game is an ordinary embedded page; `/demo` is the address a person
        // types and the one the panel links to, so it does not have to know the file.
        .route("/demo", get(demo))
        .route("/ws", get(websocket_upgrade))
        .route("/ws/admin", get(admin_websocket_upgrade))
        .route("/", get(index))
        .route("/admin", get(admin))
        .route("/{*path}", get(static_asset))
        .with_state(Arc::clone(shared))
}

/// Publishes the announcement and records the endpoint the panel will show.
async fn announce(shared: &Shared, publisher: &dyn Publisher) -> Option<Publication> {
    let (local_ip, local_interface, port) = {
        let state = lock(shared);
        (
            state.local_ip.clone(),
            state.local_interface.clone(),
            state.port,
        )
    };
    let Ok(address) = local_ip.parse::<Ipv4Addr>() else {
        warn!(ip = %local_ip, "dirección de LAN desconocida: mando.local no se publica");
        return None;
    };

    let announcement = Announcement::new(address, port).with_interface(local_interface.as_deref());
    match discovery::publish(publisher, &announcement).await {
        Ok(publication) => {
            let endpoint = announcement.endpoint();
            lock(shared).mdns = Some(endpoint.clone());
            info!(%endpoint, "mando.local publicado");
            Some(publication)
        }
        Err(error) => {
            warn!(%error, "sin descubrimiento: sigue la IP y el código QR");
            None
        }
    }
}

fn lock(shared: &Shared) -> MutexGuard<'_, SharedState> {
    shared
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Tells the panels what changed, without holding the state lock.
///
/// Every caller publishes once it has released the guard: the panel is never in
/// the way of a phone's input, and a panel that is not connected costs one write
/// into an empty ring.
fn publish(shared: &Shared, event: PadEvent) {
    lock(shared).admin.publish(event);
}

async fn health(State(shared): State<Shared>) -> Json<Health> {
    let state = lock(&shared);
    Json(Health {
        status: "ok",
        version: state.version,
        port: state.port,
        protocol: mando_core::PROTOCOL_VERSION,
    })
}

/// Everything the admin panel needs about this server.
async fn status(State(shared): State<Shared>) -> Json<Status> {
    let state = lock(&shared);
    let pad_backend_available = state.pad_backend_available;
    Json(Status {
        status: "ok",
        time: clock::iso8601_utc(SystemTime::now()),
        local_ip: state.local_ip.clone(),
        port: state.port,
        mdns: state.mdns.clone(),
        gamepad_client: pad_backend_available,
        // No pad exists before the `uinput` backend lands in T7.
        active_controllers: if pad_backend_available {
            state.sessions.len()
        } else {
            0
        },
        version: state.version,
        protocol: mando_core::PROTOCOL_VERSION,
    })
}

/// How long the firewall probe may take before the answer is "no se pudo
/// comprobar".
///
/// Both programs are local and answer in milliseconds; a deadline is here so a
/// wedged `firewall-cmd` cannot hold a request (or a blocking-pool thread) open
/// forever, not because waiting is expected.
const FIREWALL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// Body of `/api/firewall`: the port Mando serves on and what a firewall does with
/// it.
///
/// A route of its own rather than one more field of `/api/settings`: that document
/// is the four global defaults the modal both reads and writes, and this is host
/// state nothing can be written through. Keeping them apart leaves the settings
/// contract untouched and lets the panel ask this one only while the modal is
/// open, which matters because answering it runs two local programs.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FirewallReport {
    /// Port the server is serving on.
    pub port: u16,
    /// One word: `none`, `allowed`, `blocked` or `unknown`.
    pub state: &'static str,
    /// The firewall that answered, or `null` when there is none.
    pub firewall: Option<&'static str>,
    /// The exact command that allows the port, or `null` when nothing needs
    /// running.
    pub command: Option<String>,
}

impl FirewallReport {
    /// The report one probe answer becomes.
    fn of(access: &firewall::PortAccess, port: u16) -> Self {
        Self {
            port,
            state: access.state(),
            firewall: access.firewall().map(firewall::Firewall::name),
            command: access.command(port),
        }
    }

    /// The report when the probe itself did not finish in time.
    fn unchecked(port: u16) -> Self {
        Self {
            port,
            state: "unknown",
            firewall: None,
            command: None,
        }
    }
}

/// What the local firewall does with the port this server serves on.
///
/// Read-only, and that is a product rule rather than a detail: the probe runs
/// `ufw status` and `firewall-cmd --state`/`--query-port` and nothing else, it never
/// escalates, and nothing here can change the machine. A panel that could run a
/// root command would be the one thing this product must not have.
async fn firewall_report(State(shared): State<Shared>) -> Json<FirewallReport> {
    let (port, machine) = {
        let state = lock(&shared);
        (state.port, Arc::clone(&state.firewall))
    };
    let probed = tokio::time::timeout(
        FIREWALL_TIMEOUT,
        tokio::task::spawn_blocking(move || firewall::probe(machine.as_ref(), port)),
    )
    .await;
    Json(match probed {
        Ok(Ok(access)) => FirewallReport::of(&access, port),
        _ => FirewallReport::unchecked(port),
    })
}

/// The environment checks the settings dialog shows: the same ones, from the same
/// code, as `mando doctor` prints.
///
/// Read-only, and it cannot be anything else: the probes only observe, and the two
/// fixes (`--fix-udev`, `--fix-firewall`) live in the binary's command line, where
/// only a person at a terminal reaches them. The section shows the command when a
/// check needs one, and offers the whole report as text to paste when asking for
/// help.
///
/// The checks take seconds, so no request waits for them: the first one starts a run
/// and answers `running`, a request that arrives meanwhile joins that run, and the
/// panel asks again until the answer is `ready`.
async fn diagnostics_report(State(shared): State<Shared>) -> Json<diagnostics::Report> {
    let (book, port) = {
        let state = lock(&shared);
        (Arc::clone(&state.diagnostics), state.port)
    };
    Json(book.ask(port))
}

/// What one of the two resets answers: the whole settings state the panel paints,
/// plus how many remembered devices it destroyed.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ResetReport {
    /// Always `true`: a failure is a `500` with `error`, never a half-applied reset.
    success: bool,
    /// Devices whose name and remembered layout are gone.
    forgotten_devices: usize,
    /// The four global values, in the same shape `/api/settings` answers.
    #[serde(flatten)]
    settings: GlobalSettings,
}

/// Why a stop request was not honoured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopRefusal {
    /// The connection did not come over loopback.
    NotLocal,
    /// A browser sent it: a page cannot stop the server.
    Browser,
    /// The body was not the JSON object a client sends, so no form and no link can.
    NotJson,
}

impl StopRefusal {
    /// The status this refusal answers with.
    #[must_use]
    pub const fn status(self) -> StatusCode {
        match self {
            Self::NotJson => StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Self::NotLocal | Self::Browser => StatusCode::FORBIDDEN,
        }
    }

    /// The server's own sentence, in the language it stored.
    #[must_use]
    pub const fn message(self) -> Message {
        match self {
            Self::NotJson => Message::InvalidBody,
            Self::NotLocal | Self::Browser => Message::ShutdownNotLocal,
        }
    }
}

/// Whether `peer` may stop this server, and why not when it may not.
///
/// Three rules, and each one closes a different way of reaching a loopback port from
/// somewhere else:
///
/// * **the connection comes from this machine.** A phone on the Wi-Fi opens
///   `http://<ip>:7355/admin` and can read the whole panel; it must not be able to
///   stop the server of the person at the desk.
/// * **no `Origin`.** A browser sends one on every cross-origin request, so a page
///   on the internet that posts here from a form is refused even when the packet
///   arrives over loopback — which is exactly how a page reaches `127.0.0.1`.
/// * **a JSON content type.** A form, an `<img>`, a script tag and a navigation can
///   only send three simple types, and none of them is `application/json`; setting
///   it makes the browser preflight the request first, and this server answers no
///   preflight at all.
///
/// What it cannot do: any process on this machine — another local user's, another
/// program's — can open a loopback socket and stop Mando. There is no token to keep
/// and nowhere safe to keep one, so this route is a convenience for local clients,
/// not a security boundary.
///
/// # Errors
///
/// Returns the [`StopRefusal`] that names the rule the request broke.
pub fn stop_refusal(peer: Option<SocketAddr>, headers: &HeaderMap) -> Result<(), StopRefusal> {
    let local = peer.is_some_and(|address| address.ip().to_canonical().is_loopback());
    if !local {
        return Err(StopRefusal::NotLocal);
    }
    if headers.contains_key(header::ORIGIN) {
        return Err(StopRefusal::Browser);
    }
    let json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
        });
    if !json {
        return Err(StopRefusal::NotJson);
    }
    Ok(())
}

/// `POST /api/shutdown`: stop the server, from this machine only.
///
/// The Omarchy panel's «Salir» is what asks: the tray owned the process and could
/// stop it directly, a bar widget does not, and killing `mando` from a bar would
/// skip the shutdown that withdraws `mando.local`. The answer leaves before the
/// server does — the stop runs on the serve loop's own task — and it is the same
/// future `SIGTERM` resolves, so in-flight requests finish and the published name
/// is withdrawn.
///
/// The fence around it is [`stop_refusal`], which also states what it cannot do.
async fn shutdown(
    State(shared): State<Shared>,
    // `ConnectInfo` is inserted as an extension of itself, and `Option<ConnectInfo>`
    // would need `OptionalFromRequestParts`, which it does not implement. Asking for
    // the extension keeps the route answering a sentence when a router was driven
    // without connect info, instead of failing the request with a `500`.
    peer: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
) -> Response {
    let (locale, stop) = {
        let state = lock(&shared);
        (state.locale(), state.shutdown.clone())
    };
    let peer = peer.map(|Extension(ConnectInfo(address))| address);
    if let Err(refusal) = stop_refusal(peer, &headers) {
        warn!(?refusal, ?peer, "parada rechazada");
        return message_response(refusal.status(), locale, refusal.message());
    }
    stop.request();
    info!("parada pedida desde fuera del proceso");
    (
        StatusCode::OK,
        Json(json!({ "status": "ok", "stopping": true })),
    )
        .into_response()
}

/// `POST /api/devices/forget`: forget every remembered device.
///
/// This is the smaller of the two resets on purpose. A device has a name the panel
/// saves and a layout it chose last; both live in one entry of the config, and
/// forgetting them is all this does. The language, the two feedback defaults, the
/// default layout and every layout file stay exactly as they were.
///
/// A connected pad is not touched: its name and its settings are its own for this
/// session, and what was forgotten is the memory behind it — the next connection
/// arrives as a device nobody knows, with the defaults.
async fn forget_devices(State(shared): State<Shared>) -> Response {
    let mut state = lock(&shared);
    let locale = state.locale();
    let settings = match state.config.forget_devices() {
        Ok(forgotten) => {
            let settings = global_settings(&state);
            drop(state);
            info!(forgotten, "dispositivos olvidados desde el panel");
            ResetReport {
                success: true,
                forgotten_devices: forgotten,
                settings,
            }
        }
        Err(error) => {
            drop(state);
            warn!(%error, "no se pudieron olvidar los dispositivos");
            return reset_refused(locale);
        }
    };
    Json(settings).into_response()
}

/// `POST /api/settings/reset`: back to the values a fresh install has.
///
/// The larger reset: every remembered device *and* the four global defaults — the
/// language, both feedbacks and the default layout. A layout file the user created
/// is not a setting: it lives in the user layouts directory, nothing here knows its
/// path, and both resets leave it alone.
///
/// The pads on screen keep their own values, exactly as they do for a single default
/// written through `/api/settings`: a reset changes what the next connection
/// receives, never what a connected one is holding.
async fn reset_settings(State(shared): State<Shared>) -> Response {
    let mut state = lock(&shared);
    let locale = state.locale();
    let settings = match state.config.reset_to_factory() {
        Ok(forgotten) => {
            // The next device receives the factory values; the ones already
            // connected keep theirs.
            state.defaults = state.config.defaults();
            let settings = global_settings(&state);
            drop(state);
            info!(forgotten, "valores de fábrica restaurados desde el panel");
            ResetReport {
                success: true,
                forgotten_devices: forgotten,
                settings,
            }
        }
        Err(error) => {
            drop(state);
            warn!(%error, "no se pudieron restaurar los valores de fábrica");
            return reset_refused(locale);
        }
    };
    Json(settings).into_response()
}

/// The answer of a reset whose write failed.
///
/// `500` and nothing changed: the write of the config is all or nothing, and a
/// failure restores what the process was reading, so a panel that shows this
/// sentence is still looking at the values the file holds.
fn reset_refused(locale: Locale) -> Response {
    message_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        locale,
        Message::ResetNotSaved,
    )
}

/// The layout catalogue: built-in layouts plus the user directory.
async fn list_layouts(State(shared): State<Shared>) -> Json<Vec<LayoutSummary>> {
    let directory = lock(&shared).layouts_directory.clone();
    Json(layouts::list(directory.as_deref()))
}

/// One layout, exactly as stored, so the frontend can render it unchanged.
async fn get_layout(State(shared): State<Shared>, Path(id): Path<String>) -> Response {
    let (locale, directory) = {
        let state = lock(&shared);
        (state.locale(), state.layouts_directory.clone())
    };
    let Some(bytes) = layouts::find(directory.as_deref(), &id) else {
        debug!(%id, "layout no encontrado");
        return layout_not_found(locale);
    };
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        bytes,
    )
        .into_response()
}

/// A `status` carrying the server's own sentence for `message`, in `locale`.
///
/// Every refusal the server answers with is built here: the body shape
/// (`{"error": …}`) has one home, and the wording comes from [`messages`], so a
/// route can neither invent its own sentence nor mismatch a language.
fn message_response(status: StatusCode, locale: Locale, message: Message) -> Response {
    (status, Json(json!({ "error": message.text(locale) }))).into_response()
}

/// The `404` every layout route answers with, in the shape the admin panel reads
/// (`err.error`).
fn layout_not_found(locale: Locale) -> Response {
    message_response(StatusCode::NOT_FOUND, locale, Message::LayoutNotFound)
}

/// The `400` the layout writes answer with when the request itself is refused, in
/// the same shape the panel reads (`err.error`).
fn layout_refused(locale: Locale, message: Message) -> Response {
    message_response(StatusCode::BAD_REQUEST, locale, message)
}

/// Body of a layout write, in the shape `web/layout-builder.js` posts.
async fn save_layout(
    State(shared): State<Shared>,
    body: Result<Json<LayoutDraft>, JsonRejection>,
) -> Response {
    let locale = lock(&shared).locale();
    let Ok(Json(draft)) = body else {
        return layout_refused(locale, Message::InvalidBody);
    };
    if !layouts::is_valid_id(&draft.id) {
        warn!(id = %draft.id, "identificador de layout rechazado");
        return layout_refused(locale, Message::InvalidLayoutId);
    }
    if !layouts::is_valid_name(&draft.name) {
        warn!(id = %draft.id, "nombre de layout rechazado");
        return layout_refused(locale, Message::BlankLayoutName);
    }

    let directory = lock(&shared).layouts_directory.clone();
    let Some(directory) = directory else {
        warn!(id = %draft.id, "sin directorio de layouts donde guardar");
        return layout_not_saved(locale);
    };

    match layouts::save(&directory, &draft) {
        Ok(()) => {
            // Allowed on purpose: the user file shadows the embedded layout, which
            // is how someone clones a built-in one. It is still worth a line.
            if layouts::is_builtin(&draft.id) {
                warn!(
                    id = %draft.id,
                    "el layout guardado tapa el integrado con el mismo identificador"
                );
            }
            info!(id = %draft.id, "layout guardado");
            (
                StatusCode::CREATED,
                Json(json!({ "success": true, "id": draft.id })),
            )
                .into_response()
        }
        Err(error) => {
            warn!(id = %draft.id, %error, "no se pudo guardar el layout");
            layout_not_saved(locale)
        }
    }
}

/// The `500` both write routes answer with when the file cannot be written.
fn layout_not_saved(locale: Locale) -> Response {
    message_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        locale,
        Message::LayoutNotSaved,
    )
}

/// Saves an edit over the entry the path names — `PUT /api/layouts/{id}`.
///
/// The identity of a save is the entry the editor opened, and that entry is here in
/// the path: the body carries the name and the areas, never an identifier. A name
/// is data, so renaming rewrites this very file and creates nothing beside it.
///
/// An edit of an identifier the catalogue cannot serve is a `404`: creating entries
/// is `POST`'s job, and letting an edit create one is the same accident — a derived
/// identifier materialising as a second layout — in another shape.
async fn update_layout(
    State(shared): State<Shared>,
    Path(id): Path<String>,
    body: Result<Json<LayoutEdit>, JsonRejection>,
) -> Response {
    let locale = lock(&shared).locale();
    let Ok(Json(edit)) = body else {
        return layout_refused(locale, Message::InvalidBody);
    };
    if !layouts::is_valid_id(&id) {
        warn!(%id, "identificador de layout rechazado");
        return layout_refused(locale, Message::InvalidLayoutId);
    }
    if !layouts::is_valid_name(&edit.name) {
        warn!(%id, "nombre de layout rechazado");
        return layout_refused(locale, Message::BlankLayoutName);
    }

    let directory = lock(&shared).layouts_directory.clone();
    let Some(directory) = directory else {
        warn!(%id, "sin directorio de layouts donde guardar");
        return layout_not_saved(locale);
    };
    if !layouts::exists(Some(&directory), &id) {
        debug!(%id, "layout no encontrado");
        return layout_not_found(locale);
    }

    let draft = LayoutDraft {
        id: id.clone(),
        name: edit.name,
        areas: edit.areas,
    };
    match layouts::save(&directory, &draft) {
        Ok(()) => {
            if layouts::is_builtin(&id) {
                warn!(
                    %id,
                    "el layout guardado tapa el integrado con el mismo identificador"
                );
            }
            info!(%id, "layout actualizado");
            (StatusCode::OK, Json(json!({ "success": true, "id": id }))).into_response()
        }
        Err(error) => {
            warn!(%id, %error, "no se pudo guardar el layout");
            layout_not_saved(locale)
        }
    }
}

/// Removes a user layout. An embedded one is never touched, so deleting an id that
/// only exists in the binary answers `404`.
async fn delete_layout(State(shared): State<Shared>, Path(id): Path<String>) -> Response {
    let locale = lock(&shared).locale();
    if !layouts::is_valid_id(&id) {
        warn!(%id, "identificador de layout rechazado");
        return layout_refused(locale, Message::InvalidLayoutId);
    }

    let directory = lock(&shared).layouts_directory.clone();
    let Some(directory) = directory else {
        warn!(%id, "sin directorio de layouts donde borrar");
        return layout_not_deleted(locale);
    };
    match layouts::delete(&directory, &id) {
        Ok(true) => {
            info!(%id, "layout borrado");
            Json(json!({ "success": true })).into_response()
        }
        Ok(false) => {
            debug!(%id, "layout no encontrado");
            layout_not_found(locale)
        }
        Err(error) => {
            warn!(%id, %error, "no se pudo borrar el layout");
            layout_not_deleted(locale)
        }
    }
}

/// The `500` a deletion answers with when the file could not be removed.
fn layout_not_deleted(locale: Locale) -> Response {
    message_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        locale,
        Message::LayoutNotDeleted,
    )
}

async fn list_clients(State(shared): State<Shared>) -> Json<Vec<ClientSummary>> {
    Json(lock(&shared).sessions.summaries())
}

/// Frontend entry point, served at the root of the site.
async fn index() -> Response {
    asset_response("index.html")
}

/// Administration panel, served at `/admin`.
async fn admin() -> Response {
    asset_response("admin.html")
}

/// The demo game: an embedded page that reads the virtual pads through the browser's
/// own Gamepad API, so nothing about the protocol is involved.
async fn demo() -> Response {
    asset_response("pixel-brawl.html")
}

/// Any other path is an embedded asset, or a `404`.
async fn static_asset(Path(path): Path<String>) -> Response {
    asset_response(path.trim_start_matches('/'))
}

/// Builds a `200` with the asset at `path`, or a bare `404`.
///
/// `no-cache` and not a long `max-age`: the assets carry no version in their URL,
/// so a browser that cached `styles.css` heuristically keeps serving the old sheet
/// after an upgrade and the panel looks unchanged until a hard reload. Revalidating
/// costs one conditional-free refetch of a 24 KB file served from memory.
fn asset_response(path: &str) -> Response {
    let Some(asset) = assets::get(path) else {
        debug!(path, "estático no encontrado");
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, asset.content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        asset.bytes,
    )
        .into_response()
}

/// Query string of `/api/qr`.
#[derive(Debug, Deserialize)]
struct QrQuery {
    url: Option<String>,
}

/// SVG QR code for the URL a device should open.
///
/// Without `?url=` it encodes the loopback address and the port the server
/// believes it serves on.
async fn qr_code(State(shared): State<Shared>, Query(query): Query<QrQuery>) -> Response {
    let url = query.url.unwrap_or_else(|| {
        let state = lock(&shared);
        format!("http://localhost:{}/", state.port)
    });

    match render_qr(&url) {
        Ok(svg) => ([(header::CONTENT_TYPE, "image/svg+xml")], svg).into_response(),
        Err(error) => {
            warn!(%error, "no se pudo generar el QR");
            (StatusCode::INTERNAL_SERVER_ERROR, "Error generando QR").into_response()
        }
    }
}

/// Renders `url` as an SVG QR code.
///
/// The renderer prepends an XML declaration, which an SVG served inline as
/// `image/svg+xml` does not need; dropping it lets the markup start at `<svg`.
fn render_qr(url: &str) -> Result<String, qrcode::types::QrError> {
    const XML_DECLARATION: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

    let code = qrcode::QrCode::new(url.as_bytes())?;
    let svg = code.render::<qrcode::render::svg::Color>().build();
    Ok(svg.strip_prefix(XML_DECLARATION).unwrap_or(&svg).to_owned())
}

/// What a settings patch asks about the custom name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NameChange {
    /// The patch did not carry a name.
    Untouched,
    /// The panel sent an empty field: forget the custom name.
    Forget,
    /// A name, already trimmed and validated.
    Set(String),
}

impl NameChange {
    /// Whether this patch said anything about the name.
    fn is_untouched(&self) -> bool {
        matches!(self, Self::Untouched)
    }
}

/// The device values one patch has to persist after it was applied.
///
/// A value only lands here when the device has a fingerprint: without one there is
/// nothing stable to key it on, and the caller is told instead of being promised a
/// persistence that cannot happen.
#[derive(Debug, Default)]
struct PendingSettings {
    /// Fingerprint and the layout the device chose.
    layout: Option<(String, String)>,
    /// Fingerprint and the custom name, or [`None`] to forget it.
    name: Option<(String, Option<String>)>,
}

/// Whether each write of one patch reached the config file.
///
/// [`None`] means the patch did not touch that setting.
#[derive(Debug, Default)]
struct SavedSettings {
    layout: Option<bool>,
    name: Option<bool>,
}

/// Records one settings patch in its session and returns the values to persist.
fn apply_settings(
    session: &mut Session,
    patch: SettingsPatch,
    name: &NameChange,
) -> PendingSettings {
    let mut pending = PendingSettings::default();
    if let Some(value) = patch.sound_enabled {
        session.set_sound_enabled(value);
    }
    if let Some(value) = patch.vibration_enabled {
        session.set_vibration_enabled(value);
    }
    if let Some(layout) = patch.layout {
        session.set_layout(layout.clone());
        if let Some(fingerprint) = session.fingerprint() {
            pending.layout = Some((fingerprint.to_owned(), layout));
        }
    }
    match name {
        NameChange::Untouched => {}
        NameChange::Forget => {
            session.set_name(None);
            if let Some(fingerprint) = session.fingerprint() {
                pending.name = Some((fingerprint.to_owned(), None));
            }
        }
        NameChange::Set(value) => {
            session.set_name(Some(value.clone()));
            if let Some(fingerprint) = session.fingerprint() {
                pending.name = Some((fingerprint.to_owned(), Some(value.clone())));
            }
        }
    }
    pending
}

/// Writes what the panel changed, reporting whether each write reached the file.
///
/// A failed write leaves the value in memory — the panel shows it now — but the file
/// keeps its previous contents, so the caller is told instead of being promised a
/// persistence that did not happen.
fn persist_settings(config: &mut ConfigStore, pending: PendingSettings) -> SavedSettings {
    let layout = pending.layout.map(|(fingerprint, layout)| {
        match config.remember_layout(&fingerprint, &layout) {
            Ok(()) => true,
            Err(error) => {
                warn!(%error, "no se pudo guardar el layout del dispositivo");
                false
            }
        }
    });
    let name = pending.name.map(|(fingerprint, device_name)| {
        match config.remember_name(&fingerprint, device_name.as_deref()) {
            Ok(()) => true,
            Err(error) => {
                warn!(%error, "no se pudo guardar el nombre del dispositivo");
                false
            }
        }
    });
    SavedSettings { layout, name }
}

/// The answer to a settings patch.
///
/// The shape of a request that saved is unchanged: `{"success": true}`, plus
/// `nameRemembered` when the patch carried a name. Fields about a failed write
/// appear only when the write failed, and each carries the sentence the panel shows
/// as it is, in `locale`.
fn settings_response(
    name: &NameChange,
    saved: &SavedSettings,
    locale: Locale,
) -> serde_json::Value {
    let mut response = json!({ "success": true });
    if saved.layout == Some(false) {
        response["layoutRemembered"] = json!(false);
        response["layoutNotice"] = json!(Message::LayoutNotSurvivingRestart.text(locale));
    }
    if !name.is_untouched() {
        let remembered = saved.name == Some(true);
        response["nameRemembered"] = json!(remembered);
        if !remembered {
            if saved.name == Some(false) {
                // The write failed: the name is live but will not survive a restart.
                response["notice"] = json!(Message::NameNotSaved.text(locale));
            } else if matches!(name, NameChange::Set(_)) {
                // There is no fingerprint to key the name on: session only.
                response["notice"] = json!(Message::NameWithoutDevice.text(locale));
            }
        }
    }
    response
}

async fn update_settings(
    State(shared): State<Shared>,
    Path(player_id): Path<u8>,
    body: Result<Json<SettingsPatch>, JsonRejection>,
) -> Response {
    // The language and the catalogue are read before any refusal: both early exits
    // below answer with a sentence, and that sentence speaks the stored language.
    let (locale, directory) = {
        let state = lock(&shared);
        (state.locale(), state.layouts_directory.clone())
    };
    let Ok(Json(patch)) = body else {
        return layout_refused(locale, Message::InvalidBody);
    };

    // A layout the catalogue cannot serve is refused before anything changes: the
    // phone would drop its current layout, fetch a `404` and draw nothing. Refusing
    // the whole patch keeps sound and vibration from being applied behind a layout
    // change that never happened.
    if let Some(layout) = patch.layout.as_deref() {
        if !layouts::exists(directory.as_deref(), layout) {
            warn!(%layout, "layout desconocido en los ajustes de un cliente");
            return message_response(
                StatusCode::BAD_REQUEST,
                locale,
                Message::LayoutUnknown(layout.to_owned()),
            );
        }
    }

    // A name that cannot be stored is refused the same way: the owner typed it, so
    // a silent truncation would leave the panel showing a name the server never
    // saved. An empty string is not an error: it is how the panel clears the name.
    let name = match patch.name.as_deref() {
        None => NameChange::Untouched,
        Some(raw) => match clean_name(raw) {
            Ok(Some(value)) => NameChange::Set(value),
            Ok(None) => NameChange::Forget,
            Err(error) => {
                warn!(reason = ?error, "nombre de dispositivo rechazado");
                return message_response(StatusCode::BAD_REQUEST, locale, error.notice());
            }
        },
    };

    let named = !name.is_untouched();
    let mut state = lock(&shared);
    let pending = {
        let Some(session) = state.sessions.get_mut(player_id) else {
            drop(state);
            return message_response(StatusCode::NOT_FOUND, locale, Message::ClientNotFound);
        };
        apply_settings(session, patch, &name)
    };
    let saved = persist_settings(&mut state.config, pending);

    let summary = state.sessions.summary_of(player_id);
    let delivered = state.sessions.send_settings(player_id);
    drop(state);
    // A panel shows these three settings and the device name, and it is not polling
    // any more.
    publish(&shared, PadEvent::Now { player_id });

    if let Some(summary) = summary {
        info!(
            player_id,
            sound_enabled = summary.sound_enabled,
            vibration_enabled = summary.vibration_enabled,
            layout = %summary.layout,
            named,
            delivered,
            "ajustes actualizados"
        );
    }

    Json(settings_response(&name, &saved, locale)).into_response()
}

/// The four values the settings modal shows.
///
/// Read from the config, not from the live pad: these are the defaults offered to
/// the next device, and a pad that is already connected keeps its own values.
fn global_settings(state: &SharedState) -> GlobalSettings {
    GlobalSettings {
        language: state.config.language().to_owned(),
        sound_enabled: state.config.sound_enabled(),
        vibration_enabled: state.config.vibration_enabled(),
        default_layout: state.defaults.layout.clone(),
        remembered_devices: state.config.device_count(),
    }
}

/// Reads the global defaults: the language of the panel and what a device with
/// nothing remembered receives.
async fn get_settings(State(shared): State<Shared>) -> Json<GlobalSettings> {
    let state = lock(&shared);
    Json(global_settings(&state))
}

/// Writes any subset of the global defaults and answers with all four.
///
/// The same two refusals the per-device route makes apply here, before anything
/// changes: an unknown layout would leave every new phone asking for a `404`, and a
/// language outside the dictionary would leave the panel with no strings to paint.
/// A refused write never reaches the file. A write that fails is rolled back in
/// memory too, so a `500` never leaves the server serving a default the file does
/// not hold.
async fn update_global_settings(
    State(shared): State<Shared>,
    body: Result<Json<GlobalSettingsPatch>, JsonRejection>,
) -> Response {
    let (locale, directory) = {
        let state = lock(&shared);
        (state.locale(), state.layouts_directory.clone())
    };
    let Ok(Json(patch)) = body else {
        return layout_refused(locale, Message::InvalidBody);
    };

    if let Some(language) = patch.language.as_deref() {
        if !supports_language(language) {
            warn!(%language, "idioma desconocido en los ajustes globales");
            return message_response(
                StatusCode::BAD_REQUEST,
                locale,
                Message::LanguageNotAvailable(language.to_owned()),
            );
        }
    }

    if let Some(layout) = patch.default_layout.as_deref() {
        if !layouts::exists(directory.as_deref(), layout) {
            warn!(%layout, "layout por defecto desconocido en los ajustes globales");
            return message_response(
                StatusCode::BAD_REQUEST,
                locale,
                Message::LayoutUnknown(layout.to_owned()),
            );
        }
    }

    let change = DefaultsChange {
        language: patch.language,
        sound_enabled: patch.sound_enabled,
        vibration_enabled: patch.vibration_enabled,
        layout: patch.default_layout,
    };

    let mut state = lock(&shared);
    if let Err(error) = state.config.update_defaults(change.clone()) {
        warn!(%error, "no se pudieron guardar los ajustes globales");
        drop(state);
        return message_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            locale,
            Message::SettingsNotSurvivingRestart,
        );
    }
    // Only what the patch really changed moves: a value the modal did not touch
    // keeps whatever this server was started with.
    if let Some(layout) = change.layout {
        state.defaults.layout = layout;
    }
    if let Some(enabled) = change.sound_enabled {
        state.defaults.sound_enabled = enabled;
    }
    if let Some(enabled) = change.vibration_enabled {
        state.defaults.vibration_enabled = enabled;
    }
    let settings = global_settings(&state);
    drop(state);

    info!(
        language = %settings.language,
        sound_enabled = settings.sound_enabled,
        vibration_enabled = settings.vibration_enabled,
        layout = %settings.default_layout,
        "ajustes globales actualizados"
    );
    // No pad is touched on purpose: these are the values of the next connection.
    Json(settings).into_response()
}

/// Upgrades a request to a WebSocket.
///
/// Requires `ConnectInfo<SocketAddr>`, which [`serve`] always provides. A router
/// built by hand without it answers `500` on `/ws` rather than pretending the
/// peer is unknown.
async fn websocket_upgrade(
    State(shared): State<Shared>,
    ConnectInfo(address): ConnectInfo<SocketAddr>,
    ws: WebSocketUpgrade,
) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, shared, address.to_string()))
}

/// Upgrades the admin panel's read-only socket.
///
/// It needs no peer address: nothing about this socket is per-connection state in
/// the server, and a panel is not a pad.
async fn admin_websocket_upgrade(State(shared): State<Shared>, ws: WebSocketUpgrade) -> Response {
    ws.on_upgrade(move |socket| admin::serve(socket, shared))
}

async fn handle_socket(socket: WebSocket, shared: Shared, remote_address: String) {
    let (mut sender, mut receiver) = socket.split();
    // Everything the server sends this client: settings pushed by the admin
    // panel and the rumble its own pad reports.
    let (outbound, mut messages) = mpsc::unbounded_channel::<ServerMessage>();

    let assigned = {
        let mut state = lock(&shared);
        // The defaults are read once, here: a change made while this pad is on
        // screen belongs to the next device, never to this one.
        let defaults = state.defaults.clone();
        state
            .sessions
            .assign(&defaults, remote_address.clone(), outbound)
    };

    let Some(player_id) = assigned else {
        warn!(%remote_address, "no quedan identificadores de mando libres");
        let _ = sender.close().await;
        return;
    };
    // The panel learns about the new card before the phone's greeting: a pad that
    // a user can see connecting appears as soon as the server knows about it.
    publish(&shared, PadEvent::Now { player_id });

    let hello = {
        let state = lock(&shared);
        let number = state.sessions.number_of(player_id);
        let locale = state.locale();
        // The greeting names the pad by the number it has right now. It is sent
        // once; a pad that later moves up keeps this sentence, and the phone has
        // nothing else to update because it never displays its number again. It
        // speaks the language the server stored, which is the one the phone app
        // reads from `/api/settings` for its own words.
        state
            .sessions
            .get(player_id)
            .zip(number)
            .map(|(session, number)| session.hello(number, locale))
    };
    if let Some(hello) = hello {
        let _ = sender.send(WsMessage::Text(hello.to_json().into())).await;
    }
    info!(player_id, %remote_address, "cliente conectado");

    loop {
        tokio::select! {
            incoming = receiver.next() => match incoming {
                Some(Ok(WsMessage::Text(text))) => handle_client_text(&shared, player_id, text.as_str()),
                Some(Ok(WsMessage::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            outgoing = messages.recv() => {
                if let Some(message) = outgoing {
                    if sender.send(WsMessage::Text(message.to_json().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    }

    let released = {
        let mut state = lock(&shared);
        state.sessions.release(player_id)
    };
    // After the release, so a panel can never see a `gone` for a pad that is still
    // in the snapshot it asked for.
    publish(&shared, PadEvent::Gone { player_id });
    let released = released.map_or(0, |events| events.len());
    info!(player_id, released, "cliente desconectado");
}

fn handle_client_text(shared: &Shared, player_id: u8, text: &str) {
    let message = match parse_client_message(text) {
        Ok(message) => message,
        Err(error) => {
            warn!(player_id, %error, "mensaje de cliente descartado");
            return;
        }
    };
    debug!(player_id, ?message, "mensaje de cliente");

    // A press, a release, a D-pad direction or what the device says about itself is
    // a discrete change and reaches the panel as it happens; analog motion is one
    // of hundreds per second and is coalesced per panel.
    let event = PadEvent::for_message(player_id, &message);

    apply_client_message(shared, player_id, message);

    // Published after the state lock is released: the phone's input never waits for
    // a panel, and the panel reads the state the session just recorded.
    publish(shared, event);
}

/// Records one client message in its session and emits it to that pad.
fn apply_client_message(shared: &Shared, player_id: u8, message: ClientMessage) {
    let mut state = lock(shared);
    let introduced = matches!(message, ClientMessage::DeviceInfo { .. });
    let (fingerprint, before, claimed) = {
        let Some(session) = state.sessions.get_mut(player_id) else {
            return;
        };
        let before = session.layout().to_owned();
        let events = session.apply(message);
        session.emit(&events);
        if !introduced {
            return;
        }
        (
            session.fingerprint().map(ToOwned::to_owned),
            before,
            session.layout().to_owned(),
        )
    };

    let Some(fingerprint) = fingerprint else {
        return;
    };
    // The name comes back before the layout is reconciled: it is what the panel
    // shows, and a phone that reconnects must appear under the name its owner gave
    // it, not under the one its browser reports. The `device_info` event already
    // published a change, so the card updates without a reload.
    if let Some(name) = state.config.name_for(&fingerprint).map(ToOwned::to_owned) {
        if let Some(session) = state.sessions.get_mut(player_id) {
            session.set_name(Some(name));
        }
    }
    let directory = state.layouts_directory.clone();
    let known = |id: &str| layouts::exists(directory.as_deref(), id);

    // The fourth crossing: the layout the page claims in `device_info` is the one it
    // rendered, and it is only applied when the catalogue can serve it. A phone
    // whose stored choice points at a layout the admin deleted claims it on every
    // connection; applying it would leave the page with a `404` it cannot draw. The
    // client is not answered with an error — this is a message stream, not a
    // request — and the remembered entry is not touched because of a bad claim.
    let mut current = claimed;
    if current != before && !known(&current) {
        warn!(
            player_id,
            layout = %current,
            "el layout que reclama el cliente no existe: se mantiene el actual"
        );
        if let Some(session) = state.sessions.get_mut(player_id) {
            session.set_layout(before.clone());
        }
        current = before;
    }

    // The phone has just said which device it is: if this one chose a layout last
    // time, that is the layout it gets, not the default and not what the browser
    // remembered for itself. Only a real change is pushed, so a reconnect that
    // already agrees with the file does not re-render the page.
    //
    // A remembered layout whose file is gone is not applied: it is dropped from the
    // config and the default takes its place, which is the only answer the pad can
    // actually render.
    let remembered = match state.config.remembered_layout(&fingerprint, known) {
        Remembered::Nothing => return,
        Remembered::Layout(layout) => layout,
        Remembered::Gone => state.defaults.layout.clone(),
    };
    if current == remembered {
        return;
    }
    if let Some(session) = state.sessions.get_mut(player_id) {
        session.set_layout(remembered.clone());
    }
    let delivered = state.sessions.send_settings(player_id);
    info!(player_id, layout = %remembered, delivered, "layout recordado aplicado");
}

/// Binds `addr` and serves until the process ends.
///
/// # Errors
///
/// Returns the bind or accept error from the underlying listener.
pub async fn serve(state: AppState, addr: SocketAddr) -> std::io::Result<()> {
    serve_until(state, addr, std::future::pending()).await
}

/// Binds `addr`, publishes `mando.local` through Avahi and serves until the
/// process is asked to stop or `stop` resolves.
///
/// `stop` is how a supervisor inside the process — the desktop tray's "Salir" —
/// reaches the graceful shutdown a signal reaches: the same path that withdraws
/// the published name. `SIGTERM`, `SIGINT` and `stop` are one shutdown, whichever
/// arrives first.
///
/// # Errors
///
/// Returns the bind or accept error from the underlying listener. A discovery
/// failure is not an error: the server runs with the IP and QR path alone.
pub async fn serve_until<S>(state: AppState, addr: SocketAddr, stop: S) -> std::io::Result<()>
where
    S: Future<Output = ()> + Send + 'static,
{
    serve_with_discovery_until(state, addr, &discovery::Avahi::new(), stop).await
}

/// Binds `addr`, publishes `mando.local` through `publisher` and serves until
/// the process is asked to stop.
///
/// # Errors
///
/// Returns the bind or accept error from the underlying listener. A discovery
/// failure is not an error: the server runs with the IP and QR path alone.
pub async fn serve_with_discovery(
    state: AppState,
    addr: SocketAddr,
    publisher: &dyn Publisher,
) -> std::io::Result<()> {
    serve_with_discovery_until(state, addr, publisher, std::future::pending()).await
}

/// [`serve_with_discovery`] with an in-process stop signal.
///
/// The stop is one of three things the graceful shutdown waits on, beside `SIGTERM`
/// and the [`Shutdown`] `POST /api/shutdown` asks for, so a supervisor and a bar
/// widget reach the same path a signal does.
pub async fn serve_with_discovery_until<S>(
    state: AppState,
    addr: SocketAddr,
    publisher: &dyn Publisher,
    stop: S,
) -> std::io::Result<()>
where
    S: Future<Output = ()> + Send + 'static,
{
    let listener = tokio::net::TcpListener::bind(addr).await?;
    serve_listener_until(state, listener, publisher, stop).await
}

/// [`serve_with_discovery_until`] on a listener the caller bound.
///
/// The caller binding first is what lets a test — or a supervisor that must know the
/// port before the server answers — drive the real serve loop instead of
/// re-assembling the graceful shutdown beside it.
///
/// # Errors
///
/// Returns the accept error from the underlying listener.
pub async fn serve_listener_until<S>(
    state: AppState,
    listener: tokio::net::TcpListener,
    publisher: &dyn Publisher,
    stop: S,
) -> std::io::Result<()>
where
    S: Future<Output = ()> + Send + 'static,
{
    let local = listener.local_addr()?;
    let (router, shared, publication) = router_with_discovery(state, publisher).await;
    // Cloned before the router takes the state: this is the handle the shutdown
    // route notifies, and the future below is where the notification lands.
    let asked = lock(&shared).shutdown.clone();
    info!(%local, "servidor escuchando");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        tokio::select! {
            () = shutdown_signal() => {}
            () = stop => {}
            () = asked.requested() => {}
        }
    })
    .await?;

    if let Some(publication) = publication {
        if let Err(error) = publication.release().await {
            warn!(%error, "no se pudo retirar mando.local del bus");
        }
    }
    Ok(())
}

/// Resolves when the process is asked to stop, so the published name can be
/// withdrawn instead of lingering as a stale record.
async fn shutdown_signal() {
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut handle) => {
                handle.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = terminate => {}
        _ = tokio::signal::ctrl_c() => {}
    }
    info!("parando el servidor");
}
