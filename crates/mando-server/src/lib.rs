//! HTTP and WebSocket surface of Mando.
//!
//! The router is built separately from the listener so tests can drive it with
//! an in-memory request instead of binding a port.

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

/// Port Mando listens on when nothing else is configured.
pub const DEFAULT_PORT: u16 = 7355;

/// Shared server state.
#[derive(Debug, Clone, Copy)]
pub struct AppState {
    /// Binary version, reported by `/health`.
    pub version: &'static str,
    /// Port the server believes it serves on.
    pub port: u16,
}

impl AppState {
    /// Builds the state for a given version and port.
    #[must_use]
    pub const fn new(version: &'static str, port: u16) -> Self {
        Self { version, port }
    }
}

/// Body of `/health` and `/api/status`.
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

/// Builds the application router.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/api/status", get(health))
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> Json<Health> {
    Json(Health {
        status: "ok",
        version: state.version,
        port: state.port,
        protocol: mando_core::PROTOCOL_VERSION,
    })
}

/// Binds `addr` and serves until the process ends.
///
/// # Errors
///
/// Returns the bind or accept error from the underlying listener.
pub async fn serve(state: AppState, addr: std::net::SocketAddr) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, "servidor escuchando");
    axum::serve(listener, router(state)).await
}
