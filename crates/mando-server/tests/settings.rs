//! The global defaults and the language of the panel: one settings route.
//!
//! These tests drive `/api/settings` over a real router beside a real WebSocket
//! client, because the promise is not "the file changed" but "the next device gets
//! what the modal shows, and the one already connected does not". Each test states,
//! in its own comment, the environment that turns it red.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use mando_server::{AppState, Shared, router_with_state};
use serde_json::{Value, json};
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
/// Pinning both keeps the suite off the data directory of whoever runs it: a write
/// here can never reach `~/.config/mando`.
struct Directories {
    path: PathBuf,
    config: PathBuf,
    layouts: PathBuf,
}

impl Directories {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-settings-{}-{}",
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

    fn file(&self) -> PathBuf {
        self.config.join("config.toml")
    }

    fn contents(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap_or_default()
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
    shared: Shared,
    directories: Directories,
}

impl Server {
    fn config_contents(&self) -> String {
        self.directories.contents()
    }
}

async fn start() -> Server {
    start_with(|_| {}).await
}

async fn start_with(setup: impl FnOnce(&Directories)) -> Server {
    let directories = Directories::new();
    setup(&directories);

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = AppState::new("test", port)
        .with_config_directory(directories.config.clone())
        .with_layouts_directory(directories.layouts.clone());
    let (app, shared) = router_with_state(state);
    let http = app.clone();

    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    Server {
        port,
        http,
        shared,
        directories,
    }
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

/// What `/api/settings` answers: the status and the parsed body.
async fn post_settings(server: &Server, body: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri("/api/settings")
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn get_settings(server: &Server) -> Value {
    let request = Request::builder()
        .uri("/api/settings")
        .body(Body::empty())
        .unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

async fn get_clients(server: &Server) -> Value {
    let request = Request::builder()
        .uri("/api/clients")
        .body(Body::empty())
        .unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// The `device_info` frame the touch frontend sends once the socket is open.
fn device_info(user_agent: &str, platform: &str, max_touch_points: u32, layout: &str) -> Message {
    Message::Text(
        json!({
            "type": "device_info",
            "userAgent": user_agent,
            "platform": platform,
            "maxTouchPoints": max_touch_points,
            "isIOS": true,
            "layout": layout,
        })
        .to_string()
        .into(),
    )
}

const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) Safari/604.1";
const PIXEL: &str = "Mozilla/5.0 (Linux; Android 14; Pixel 8) Chrome/120.0 Mobile";

/// Waits until the server has recorded the `device_info` frame of one client.
///
/// The socket is a different task from the HTTP routes: without this, a settings
/// write can land before the introduction and there would be no fingerprint to key
/// the remembered layout on.
async fn wait_for_device_info(server: &Server, player_id: u8) {
    for _ in 0..100 {
        let clients = get_clients(server).await;
        let reported = clients
            .as_array()
            .expect("an array of clients")
            .iter()
            .find(|client| client["playerId"] == player_id)
            .is_some_and(|client| !client["deviceInfo"].is_null());
        if reported {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("client {player_id} never reported its device info");
}

async fn wait_until_empty(server: &Server) {
    for _ in 0..100 {
        if server.shared.lock().unwrap().sessions.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the server did not release the closed client");
}

#[tokio::test]
async fn the_global_defaults_round_trip_through_one_settings_route() {
    // Red environment: serve the four values from two routes, or forget to write the
    // language, and the modal that reads and writes one shape gets a `404` or an
    // answer with a field missing — the panel would paint a hole.
    let server = start().await;

    let initial = get_settings(&server).await;
    assert_eq!(initial["language"], "es-ES");
    assert_eq!(initial["soundEnabled"], true);
    assert_eq!(initial["vibrationEnabled"], true);
    assert_eq!(initial["defaultLayout"], "default");

    let (status, body) = post_settings(
        &server,
        r#"{"language":"en","soundEnabled":false,"vibrationEnabled":false,"defaultLayout":"racing"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    // The answer carries the whole state, so the panel never has to merge a read.
    assert_eq!(body["language"], "en");
    assert_eq!(body["soundEnabled"], false);
    assert_eq!(body["vibrationEnabled"], false);
    assert_eq!(body["defaultLayout"], "racing");
    assert_eq!(get_settings(&server).await, body);

    let contents = server.config_contents();
    for line in [
        r#"language = "en""#,
        "sound_enabled = false",
        "vibration_enabled = false",
        r#"default_layout = "racing""#,
    ] {
        assert!(contents.contains(line), "{line} is missing from {contents}");
    }
}

#[tokio::test]
async fn a_new_device_receives_the_global_defaults() {
    // Red environment: keep `Session::with_pad` at its hardcoded `true, true` or hand
    // it the built-in layout instead of the configured one, and a brand-new phone
    // arrives with the shipping defaults instead of what the panel shows.
    let server = start().await;
    assert_eq!(
        post_settings(
            &server,
            r#"{"soundEnabled":false,"vibrationEnabled":false,"defaultLayout":"racing"}"#,
        )
        .await
        .0,
        StatusCode::OK
    );

    let mut ws = connect(server.port).await;
    let hello = next_json(&mut ws).await;

    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["soundEnabled"], false);
    assert_eq!(hello["vibrationEnabled"], false);
    assert_eq!(hello["layout"], "racing");
}

#[tokio::test]
async fn a_device_with_a_remembered_layout_keeps_it_over_the_global_default() {
    // Red environment: apply the global default after the introduction instead of
    // only at assignment, and the phone that chose `shooter` yesterday is sent back
    // to the default the moment the panel changes it.
    let server = start().await;

    let mut first = connect(server.port).await;
    assert_eq!(next_json(&mut first).await["playerId"], 1);
    first
        .send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    // The device remembers `shooter` for itself.
    let request = Request::builder()
        .method("POST")
        .uri("/api/clients/1/settings")
        .header("content-type", "application/json")
        .body(Body::from(r#"{"layout":"shooter"}"#))
        .unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(next_json(&mut first).await["layout"], "shooter");

    // The panel moves the global default somewhere else.
    assert_eq!(
        post_settings(&server, r#"{"defaultLayout":"racing"}"#)
            .await
            .0,
        StatusCode::OK
    );

    drop(first);
    wait_until_empty(&server).await;

    let mut again = connect(server.port).await;
    let hello = next_json(&mut again).await;
    assert_eq!(hello["layout"], "racing", "the greeting has no device yet");
    again
        .send(device_info(IPHONE, "iPhone", 5, "racing"))
        .await
        .unwrap();
    let restored = next_json(&mut again).await;
    assert_eq!(restored["type"], "settings");
    assert_eq!(
        restored["layout"], "shooter",
        "what this device chose outranks the global default"
    );
}

#[tokio::test]
async fn changing_a_default_does_not_alter_a_connected_device() {
    // Red environment: push the new values into the live sessions when the route
    // writes them, and the pad someone is playing with changes under their hands.
    let server = start().await;

    let mut playing = connect(server.port).await;
    let hello = next_json(&mut playing).await;
    assert_eq!(hello["layout"], "default");
    assert_eq!(hello["soundEnabled"], true);

    assert_eq!(
        post_settings(
            &server,
            r#"{"soundEnabled":false,"vibrationEnabled":false,"defaultLayout":"racing"}"#,
        )
        .await
        .0,
        StatusCode::OK
    );

    // Nothing is pushed to the socket that is already open.
    let silence = tokio::time::timeout(Duration::from_millis(200), playing.next()).await;
    assert!(
        silence.is_err(),
        "a settings frame must not reach a pad that is already connected: {silence:?}"
    );
    let clients = get_clients(&server).await;
    let client = &clients.as_array().expect("an array of clients")[0];
    assert_eq!(client["soundEnabled"], true);
    assert_eq!(client["vibrationEnabled"], true);
    assert_eq!(client["layout"], "default");

    // And the next device is the one that sees them.
    let mut next = connect(server.port).await;
    let hello = next_json(&mut next).await;
    assert_eq!(hello["soundEnabled"], false);
    assert_eq!(hello["vibrationEnabled"], false);
    assert_eq!(hello["layout"], "racing");
}

#[tokio::test]
async fn a_default_layout_the_catalogue_cannot_serve_is_a_400_and_the_file_keeps_its_bytes() {
    // Red environment: drop the catalogue check from the route and this answers
    // `200`, so every new phone is sent to a layout whose fetch is a `404` and draws
    // a blank pad — the exact rule the per-device route already enforces.
    let server = start_with(|_| {}).await;
    assert_eq!(
        post_settings(&server, r#"{"defaultLayout":"racing"}"#)
            .await
            .0,
        StatusCode::OK
    );
    let previous = server.config_contents();
    assert!(previous.contains("racing"), "{previous}");

    let (status, body) = post_settings(&server, r#"{"defaultLayout":"no-existe"}"#).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body["error"], "El layout no-existe no existe",
        "the panel shows the server's sentence verbatim, in Spanish"
    );
    assert_eq!(
        server.config_contents(),
        previous,
        "a refused write never reaches the file"
    );
    assert_eq!(get_settings(&server).await["defaultLayout"], "racing");
}

#[tokio::test]
async fn a_language_outside_the_dictionary_is_a_400() {
    // Red environment: accept any string and the panel calls the dictionary for a
    // column that does not exist — every sentence on screen becomes a bare key.
    let server = start().await;
    let before = server.config_contents();

    let (status, body) = post_settings(&server, r#"{"language":"fr"}"#).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "El idioma fr no está disponible");
    assert_eq!(server.config_contents(), before);
    assert_eq!(get_settings(&server).await["language"], "es-ES");
}

#[tokio::test]
async fn the_chosen_language_is_served_to_the_panel_and_survives_a_restart() {
    // Red environment: keep the language in memory only, and the panel is Spanish
    // again the next time the server starts, which is the whole point of storing it.
    let server = start().await;

    assert_eq!(
        post_settings(&server, r#"{"language":"en"}"#).await.0,
        StatusCode::OK
    );
    assert_eq!(get_settings(&server).await["language"], "en");
    assert!(server.config_contents().contains(r#"language = "en""#));

    // A second server on the same directory is what a restart looks like.
    drop(server);

    let restarted = start_with(|directories| {
        std::fs::create_dir_all(&directories.config).expect("config directory");
        std::fs::write(directories.file(), "language = \"en\"\n").expect("the config file");
    })
    .await;
    assert_eq!(get_settings(&restarted).await["language"], "en");
}

#[tokio::test]
async fn a_file_written_before_these_keys_existed_still_serves_the_defaults() {
    // Red environment: make the new keys required and an existing install either
    // fails to load or opens the panel with a language it cannot speak.
    let server = start_with(|directories| {
        std::fs::write(
            directories.file(),
            "default_layout = \"racing\"\n\n[devices]\nabc = \"shooter\"\n",
        )
        .expect("the config file");
    })
    .await;

    let settings = get_settings(&server).await;
    assert_eq!(settings["language"], "es-ES");
    assert_eq!(settings["soundEnabled"], true);
    assert_eq!(settings["vibrationEnabled"], true);
    assert_eq!(settings["defaultLayout"], "racing");

    // The file of an older install is migrated once, on load, and what it held is
    // kept beside it. Red environment: rewrite it in place with no backup and the
    // first start after an upgrade is the only chance to read the previous values;
    // rewrite it on every start and the backup stops being the original.
    assert_eq!(
        server.config_contents(),
        format!(
            "version = {}\ndefault_layout = \"racing\"\nlanguage = \"es-ES\"\n\
             sound_enabled = true\nvibration_enabled = true\n\n[devices]\nabc = \"shooter\"\n",
            mando_server::config::CURRENT_VERSION
        )
    );
}

#[tokio::test]
async fn a_device_still_gets_the_global_defaults_when_the_catalogue_holds_the_layout() {
    // The reminder that the defaults are a real connection-level value and not a
    // string in the modal: two devices, one after the other, with the panel changing
    // the default in between, receive what the panel said at the moment they joined.
    let server = start().await;
    let mut first = connect(server.port).await;
    assert_eq!(next_json(&mut first).await["layout"], "default");

    assert_eq!(
        post_settings(&server, r#"{"defaultLayout":"shooter"}"#)
            .await
            .0,
        StatusCode::OK
    );
    let mut second = connect(server.port).await;
    assert_eq!(next_json(&mut second).await["layout"], "shooter");
    // The first one is untouched, which is what "never retroactively" means.
    let clients = get_clients(&server).await;
    let clients = clients.as_array().expect("an array of clients");
    assert_eq!(clients[0]["layout"], "default");
    assert_eq!(clients[1]["layout"], "shooter");

    // And a third device of another kind is not the second one.
    let mut third = connect(server.port).await;
    third
        .send(device_info(PIXEL, "Linux armv8l", 5, "shooter"))
        .await
        .unwrap();
    wait_for_device_info(&server, 3).await;
    assert_eq!(get_clients(&server).await.as_array().unwrap().len(), 3);
}
