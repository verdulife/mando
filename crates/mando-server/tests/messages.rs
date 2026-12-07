//! The server's own words follow the language the panel stored.
//!
//! The panel and the phone are translated by `web/i18n.js`; the sentences the
//! *server* produces — the `error` of a refused route, the `notice` a card shows, the
//! greeting a pad receives — cannot come from there, because the browser must never
//! be the place a server string is decided. They come from
//! `mando-server::messages`, one column per locale, and they are written in the
//! language stored in `config.toml`: the same setting the panel writes and the phone
//! reads. No request claims a language of its own, so a message can never arrive in
//! one nobody asked for.
//!
//! Each test states, in its own comment, the environment that turns it red.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::StreamExt;
use mando_server::{AppState, messages::Locale, router_with_state};
use serde_json::Value;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// How long one message is allowed to take before the test calls it absent.
const TIMEOUT: Duration = Duration::from_secs(5);

/// The config and layout directories of one test, under the system temp directory.
///
/// Pinning both keeps the suite off the data directory of whoever runs it.
struct Directories {
    path: PathBuf,
    config: PathBuf,
    layouts: PathBuf,
}

impl Directories {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-messages-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let config = path.join("config");
        let layouts = path.join("layouts");
        std::fs::create_dir_all(&config).expect("config directory");
        std::fs::create_dir_all(&layouts).expect("layouts directory");
        Self {
            path,
            config,
            layouts,
        }
    }
}

impl Drop for Directories {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct Server {
    port: u16,
    http: axum::Router,
}

/// Starts a server whose config file carries `language`, or no file at all.
async fn start(language: Option<&str>) -> Server {
    let directories = Directories::new();
    if let Some(language) = language {
        std::fs::write(
            directories.config.join("config.toml"),
            format!(
                "version = 2\ndefault_layout = \"default\"\nlanguage = \"{language}\"\nsound_enabled = true\nvibration_enabled = true\n"
            ),
        )
        .expect("write the config file");
    }

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = AppState::new("test", port)
        .with_config_directory(directories.config.clone())
        .with_layouts_directory(directories.layouts.clone());
    let (app, _shared) = router_with_state(state);
    let http = app.clone();

    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    Server { port, http }
}

async fn get(server: &Server, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn post(server: &Server, uri: &str, body: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn connect(port: u16) -> Ws {
    let (ws, _response) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    ws
}

async fn next_json(ws: &mut Ws) -> Value {
    let message = tokio::time::timeout(TIMEOUT, ws.next())
        .await
        .expect("timeout esperando un mensaje del servidor")
        .expect("el servidor cerró el socket")
        .expect("error de WebSocket");

    match message {
        Message::Text(text) => serde_json::from_str(text.as_str()).unwrap(),
        other => panic!("se esperaba texto, llegó {other:?}"),
    }
}

#[tokio::test]
async fn a_route_error_answers_in_the_stored_language() {
    // Red environment: put the sentence back in a constant written once, and an
    // English panel gets «Layout no encontrado» — the half-finished job this task
    // closes.
    let server = start(Some("en")).await;

    let (status, body) = get(&server, "/api/layouts/no-existe").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "Layout not found");

    // A refused write answers with the same table: the route names the language it
    // would not store, and says so in the language the server is using.
    let (status, body) = post(&server, "/api/settings", r#"{"language":"fr"}"#).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "The language fr is not available");

    // The sentence a refusal carries its own value, not a fixed one.
    let (status, body) = post(&server, "/api/settings", r#"{"defaultLayout":"nada"}"#).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "The layout nada does not exist");
}

#[tokio::test]
async fn an_absent_or_unknown_language_falls_back_to_spanish() {
    // Red environment: answer in English when the stored value is unknown, or
    // answer with nothing at all, and a machine that never chose a language shows a
    // panel without sentences.
    let absent = start(None).await;
    let (status, body) = get(&absent, "/api/layouts/no-existe").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "Layout no encontrado");

    // A file edited by hand: the value is normalised when it is loaded, and the
    // table would fall back on its own if it were not.
    let unknown = start(Some("fr")).await;
    let (status, body) = get(&unknown, "/api/layouts/no-existe").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], "Layout no encontrado");

    // And the fallback is a rule of the table itself, not of one route.
    assert_eq!(Locale::from_setting("fr"), Locale::Spanish);
    assert_eq!(Locale::from_setting(""), Locale::Spanish);
    assert_eq!(Locale::from_setting("en"), Locale::English);
}

#[tokio::test]
async fn the_greeting_a_pad_receives_uses_the_stored_language() {
    // Red environment: format the greeting where the session is built, and an
    // English panel greets its pad in Spanish while every word around it is English.
    let english = start(Some("en")).await;
    let mut ws = connect(english.port).await;
    let hello = next_json(&mut ws).await;
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["playerId"], 1);
    assert_eq!(hello["message"], "Connected as Mando 1");

    let spanish = start(None).await;
    let mut ws = connect(spanish.port).await;
    assert_eq!(
        next_json(&mut ws).await["message"],
        "Conectado como Mando 1"
    );
}

#[tokio::test]
async fn a_notice_the_card_shows_uses_the_stored_language() {
    // Red environment: keep the two notices of the settings route in Spanish and the
    // card shows a Spanish sentence under an English layout, which is the other half
    // of the same half-finished job.
    let server = start(Some("en")).await;
    let mut ws = connect(server.port).await;
    let hello = next_json(&mut ws).await;
    let player_id = hello["playerId"].as_u64().expect("playerId");

    // A name arrives before the device identified itself: the server applies it and
    // warns that it lives only in this session.
    let (status, body) = post(
        &server,
        &format!("/api/clients/{player_id}/settings"),
        r#"{"name":"Sala"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body["notice"],
        "The name applies to this session only: the device has not identified itself yet"
    );

    // An empty field is not a refusal: it is how the panel clears the name, and the
    // answer carries no notice at all.
    let (status, body) = post(
        &server,
        &format!("/api/clients/{player_id}/settings"),
        r#"{"name":""}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.get("notice").is_none(), "{body}");
}
