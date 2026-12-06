//! HTTP and WebSocket surface of Mando.
//!
//! The router is built separately from the listener so tests can drive it with
//! an in-memory request, or over a real socket, without duplicating setup.

pub mod assets;
pub mod clock;
pub mod discovery;
pub mod layouts;
pub mod network;
pub mod session;

use axum::extract::rejection::JsonRejection;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use mando_core::{ServerMessage, parse_client_message};
use mando_input::{NullFactory, PadFactory};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::SystemTime;
use tokio::sync::mpsc;
use tracing::{debug, info, warn};

use crate::discovery::{Announcement, Publication, Publisher};
use crate::layouts::LayoutSummary;
use crate::session::{ClientSummary, Session, SessionManager};

/// Port Mando listens on when nothing else is configured.
pub const DEFAULT_PORT: u16 = 7355;

/// Layout used for clients that have not chosen one.
pub const DEFAULT_LAYOUT: &str = "default";

/// Configuration the server is created with.
#[derive(Debug, Clone)]
pub struct AppState {
    /// Binary version, reported by `/health`.
    pub version: &'static str,
    /// Port the server believes it serves on.
    pub port: u16,
    /// Layout handed to new clients.
    pub default_layout: &'static str,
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
            default_layout: DEFAULT_LAYOUT,
            local_ip: None,
            local_interface: None,
            pad_factory: None,
        }
    }

    /// Replaces the layout handed to new clients.
    #[must_use]
    pub const fn with_default_layout(mut self, layout: &'static str) -> Self {
        self.default_layout = layout;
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
}

/// Mutable state shared by every request.
#[derive(Debug)]
pub struct SharedState {
    /// Binary version.
    pub version: &'static str,
    /// Port in use.
    pub port: u16,
    /// Layout handed to new clients.
    pub default_layout: String,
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
}

/// Handle to the shared state, cloneable into handlers.
pub type Shared = Arc<Mutex<SharedState>>;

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

/// Body of `/api/status`, which the admin panel reads.
///
/// Every field here is used by `web/admin.html`: the panel takes the local IP
/// and the port to build the primary URL, and shows the pad backend and the
/// number of active controllers.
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

    Arc::new(Mutex::new(SharedState {
        version: app.version,
        port: app.port,
        default_layout: app.default_layout.to_owned(),
        local_ip,
        local_interface,
        pad_backend_available,
        mdns: None,
        sessions: SessionManager::with_factory(pad_factory),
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
        .route("/api/clients", get(list_clients))
        .route("/api/clients/{player_id}/settings", post(update_settings))
        .route("/api/layouts", get(list_layouts))
        .route("/api/layouts/{id}", get(get_layout))
        .route("/api/qr", get(qr_code))
        .route("/ws", get(websocket_upgrade))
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

/// The layout catalogue: built-in layouts plus the user directory.
async fn list_layouts() -> Json<Vec<LayoutSummary>> {
    Json(layouts::list(layouts::user_directory().as_deref()))
}

/// One layout, exactly as stored, so the frontend can render it unchanged.
async fn get_layout(Path(id): Path<String>) -> Response {
    let Some(bytes) = layouts::find(layouts::user_directory().as_deref(), &id) else {
        debug!(%id, "layout no encontrado");
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Layout no encontrado" })),
        )
            .into_response();
    };
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        bytes,
    )
        .into_response()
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

/// Any other path is an embedded asset, or a `404`.
async fn static_asset(Path(path): Path<String>) -> Response {
    asset_response(path.trim_start_matches('/'))
}

/// Builds a `200` with the asset at `path`, or a bare `404`.
fn asset_response(path: &str) -> Response {
    let Some(asset) = assets::get(path) else {
        debug!(path, "estático no encontrado");
        return StatusCode::NOT_FOUND.into_response();
    };
    ([(header::CONTENT_TYPE, asset.content_type)], asset.bytes).into_response()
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

async fn update_settings(
    State(shared): State<Shared>,
    Path(player_id): Path<u8>,
    body: Result<Json<SettingsPatch>, JsonRejection>,
) -> Response {
    let Ok(Json(patch)) = body else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "Body inválido" })),
        )
            .into_response();
    };

    let mut state = lock(&shared);
    let layout_patch = patch.layout.clone();
    {
        let Some(session) = state.sessions.get_mut(player_id) else {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Cliente no encontrado" })),
            )
                .into_response();
        };
        if let Some(value) = patch.sound_enabled {
            session.set_sound_enabled(value);
        }
        if let Some(value) = patch.vibration_enabled {
            session.set_vibration_enabled(value);
        }
        if let Some(layout) = patch.layout {
            session.set_layout(layout);
        }
    }

    // Parity with the Bun server: a layout change also becomes the default for
    // clients that connect later. Per-device persistence is task T10.
    if let Some(layout) = layout_patch {
        state.default_layout = layout;
    }

    let summary = state.sessions.get(player_id).map(Session::summary);
    let delivered = state.sessions.send_settings(player_id);
    drop(state);

    if let Some(summary) = summary {
        info!(
            player_id,
            sound_enabled = summary.sound_enabled,
            vibration_enabled = summary.vibration_enabled,
            layout = %summary.layout,
            delivered,
            "ajustes actualizados"
        );
    }
    Json(json!({ "success": true })).into_response()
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

async fn handle_socket(socket: WebSocket, shared: Shared, remote_address: String) {
    let (mut sender, mut receiver) = socket.split();
    // Everything the server sends this client: settings pushed by the admin
    // panel and the rumble its own pad reports.
    let (outbound, mut messages) = mpsc::unbounded_channel::<ServerMessage>();

    let assigned = {
        let mut state = lock(&shared);
        let layout = state.default_layout.clone();
        state
            .sessions
            .assign(&layout, remote_address.clone(), outbound)
    };

    let Some(player_id) = assigned else {
        warn!(%remote_address, "no quedan identificadores de mando libres");
        let _ = sender.close().await;
        return;
    };

    let hello = {
        let state = lock(&shared);
        state.sessions.get(player_id).map(Session::hello)
    };
    if let Some(hello) = hello {
        let _ = sender.send(Message::Text(hello.to_json().into())).await;
    }
    info!(player_id, %remote_address, "cliente conectado");

    loop {
        tokio::select! {
            incoming = receiver.next() => match incoming {
                Some(Ok(Message::Text(text))) => handle_client_text(&shared, player_id, text.as_str()),
                Some(Ok(Message::Close(_)) | Err(_)) | None => break,
                Some(Ok(_)) => {}
            },
            outgoing = messages.recv() => {
                if let Some(message) = outgoing {
                    if sender.send(Message::Text(message.to_json().into())).await.is_err() {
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

    let mut state = lock(shared);
    let Some(session) = state.sessions.get_mut(player_id) else {
        return;
    };
    let events = session.apply(message);
    session.emit(&events);
}

/// Binds `addr` and serves until the process ends.
///
/// # Errors
///
/// Returns the bind or accept error from the underlying listener.
pub async fn serve(state: AppState, addr: SocketAddr) -> std::io::Result<()> {
    serve_with_discovery(state, addr, &discovery::Avahi::new()).await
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
    let listener = tokio::net::TcpListener::bind(addr).await?;
    let local = listener.local_addr()?;
    let (router, _shared, publication) = router_with_discovery(state, publisher).await;
    info!(%local, "servidor escuchando");
    axum::serve(
        listener,
        router.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(shutdown_signal())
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
