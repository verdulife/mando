//! The two resets the settings dialog offers: forget the devices, or go back to the
//! values a fresh install has.
//!
//! They are two acts and not one, so they are two routes and two config writes: the
//! smaller one forgets what the panel remembers about each device, the larger one also
//! restores the four global defaults. Both are irreversible from the panel, both leave
//! a layout the user created alone, and neither touches a pad that is already on
//! screen. Each test states, in its own comment, the environment that turns it red.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use mando_server::{AppState, router};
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

/// A configuration with two remembered devices and settings a fresh install would not
/// have.
const SETTLED: &str = r#"version = 2
default_layout = "racing"
language = "en"
sound_enabled = false
vibration_enabled = false

[devices]
"3f2a91c0d4e5b607" = "shooter"

[devices."8a1c55d0e29b7f34"]
layout = "fighter-dpad"
name = "Salón"
"#;

/// A layout the user made, which no reset may touch.
const USER_LAYOUT: &str =
    r#"{"id":"mio","name":"El mío","areas":[["--"],["--"],["--"],["--"],["--"],["--"]]}"#;

/// The config and layout directories of one test, under the system temp directory.
struct Directories {
    path: PathBuf,
    config: PathBuf,
    layouts: PathBuf,
}

impl Directories {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-reset-{}-{}",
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

    fn write(&self, contents: &str) {
        std::fs::write(self.file(), contents).expect("the config file");
    }

    fn contents(&self) -> String {
        std::fs::read_to_string(self.file()).unwrap_or_default()
    }

    fn user_layout(&self) -> String {
        std::fs::read_to_string(self.layouts.join("mio.json")).unwrap_or_default()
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
    directories: Directories,
}

async fn start_with(config: Option<&str>) -> Server {
    let directories = Directories::new();
    if let Some(config) = config {
        directories.write(config);
    }
    std::fs::write(directories.layouts.join("mio.json"), USER_LAYOUT).expect("the user layout");

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = AppState::new("test", port)
        .with_config_directory(directories.config.clone())
        .with_layouts_directory(directories.layouts.clone());
    let http = router(state);
    let app = http.clone();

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
        directories,
    }
}

async fn start() -> Server {
    start_with(Some(SETTLED)).await
}

/// One request against the router, with the status and the parsed body.
async fn request(server: &Server, method: &str, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    send(server, request).await
}

/// One request with a JSON body, with the status and the parsed answer.
async fn post_json(server: &Server, uri: &str, body: &Value) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    send(server, request).await
}

async fn send(server: &Server, request: Request<Body>) -> (StatusCode, Value) {
    let response = server.http.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn get_settings(server: &Server) -> Value {
    let (status, body) = request(server, "GET", "/api/settings").await;
    assert_eq!(status, StatusCode::OK);
    body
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

/// The `device_info` frame the touch frontend sends once the socket is open.
fn device_info(layout: &str) -> Message {
    Message::Text(
        json!({
            "type": "device_info",
            "userAgent": "Mozilla/5.0 (Linux; Android 14; Pixel 8) Chrome/120.0 Mobile",
            "platform": "Linux",
            "maxTouchPoints": 5,
            "isIOS": false,
            "layout": layout,
        })
        .to_string()
        .into(),
    )
}

async fn wait_until_connected(server: &Server, player_id: u8) {
    for _ in 0..100 {
        let (_, clients) = request(server, "GET", "/api/clients").await;
        let reported = clients
            .as_array()
            .expect("an array of clients")
            .iter()
            .any(|client| client["playerId"] == player_id && !client["deviceInfo"].is_null());
        if reported {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("client {player_id} never reported its device info");
}

#[tokio::test]
async fn forgetting_the_devices_names_the_loss_and_leaves_every_other_setting_alone() {
    // Red environment: a button that resets everything, or one that forgets the
    // devices in memory and not in the file — the next restart would bring every name
    // back, and the "smaller" reset would have destroyed the language of the panel.
    let server = start().await;
    assert_eq!(
        get_settings(&server).await["rememberedDevices"],
        2,
        "the dialog counts what it is about to destroy"
    );

    let (status, body) = request(&server, "POST", "/api/devices/forget").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["success"], true);
    assert_eq!(
        body["forgottenDevices"], 2,
        "the answer says what happened: {body}"
    );

    // The rest of the configuration is untouched, in the answer and in the file.
    assert_eq!(body["language"], "en");
    assert_eq!(body["soundEnabled"], false);
    assert_eq!(body["vibrationEnabled"], false);
    assert_eq!(body["defaultLayout"], "racing");
    assert_eq!(body["rememberedDevices"], 0);

    let contents = server.directories.contents();
    assert!(!contents.contains("Salón"), "{contents}");
    assert!(!contents.contains("devices."), "{contents}");
    assert!(contents.contains(r#"language = "en""#), "{contents}");
    assert!(contents.contains("sound_enabled = false"), "{contents}");
    assert!(
        contents.contains(r#"default_layout = "racing""#),
        "{contents}"
    );

    // A layout the user created is not a setting: it is a file, and it stays.
    assert_eq!(server.directories.user_layout(), USER_LAYOUT);
}

#[tokio::test]
async fn the_factory_reset_restores_the_defaults_and_forgets_the_devices() {
    // Red environment: a reset that restores the four values but keeps the names, or
    // the other way round; either way the panel says "valores de fábrica" and a fresh
    // install would disagree.
    let server = start().await;

    let (status, body) = request(&server, "POST", "/api/settings/reset").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["success"], true);
    assert_eq!(body["forgottenDevices"], 2);
    assert_eq!(body["language"], "es-ES");
    assert_eq!(body["soundEnabled"], true);
    assert_eq!(body["vibrationEnabled"], true);
    assert_eq!(body["defaultLayout"], "default");
    assert_eq!(body["rememberedDevices"], 0);
    // What the route answers is what a read answers, field for field: one state, not
    // two versions of it. The answer adds what the act destroyed, and nothing else.
    let mut answered = body.clone();
    let answered = answered.as_object_mut().expect("an object");
    assert_eq!(answered.remove("success"), Some(json!(true)));
    assert_eq!(answered.remove("forgottenDevices"), Some(json!(2)));
    assert_eq!(Value::Object(answered.clone()), get_settings(&server).await);

    let contents = server.directories.contents();
    assert!(contents.contains(r#"language = "es-ES""#), "{contents}");
    assert!(contents.contains("sound_enabled = true"), "{contents}");
    assert!(contents.contains("vibration_enabled = true"), "{contents}");
    assert!(
        contents.contains(r#"default_layout = "default""#),
        "{contents}"
    );
    assert!(!contents.contains("Salón"), "{contents}");
    assert_eq!(server.directories.user_layout(), USER_LAYOUT);
}

#[tokio::test]
async fn the_next_device_receives_the_factory_values_after_the_reset() {
    // Red environment: a reset that restores the file but not the memory the next
    // connection is handed. The panel would say "valores de fábrica" and the next phone
    // would arrive with sound off and the old layout, which is the one thing a user
    // cannot check from the panel.
    let server = start().await;
    let (status, body) = request(&server, "POST", "/api/settings/reset").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let mut phone = connect(server.port).await;
    let hello = next_json(&mut phone).await;
    assert_eq!(hello["type"], "hello", "{hello}");
    assert_eq!(hello["layout"], "default", "{hello}");
    assert_eq!(hello["soundEnabled"], true, "{hello}");
    assert_eq!(hello["vibrationEnabled"], true, "{hello}");
}

#[tokio::test]
async fn a_pad_on_screen_keeps_its_own_values_across_a_reset() {
    // Red environment: a reset that pushes the factory values into the connected pads.
    // The promise is that a reset changes what the *next* connection receives: a pad
    // in someone's hands must not start sounding different because a panel pressed a
    // button, and its own state is not what the reset destroys.
    let server = start().await;
    let mut phone = connect(server.port).await;
    let _hello = next_json(&mut phone).await;

    phone.send(device_info("default")).await.unwrap();
    wait_until_connected(&server, 1).await;

    // The pad turns its own sound off, which the config now remembers.
    let (status, body) = post_json(
        &server,
        "/api/clients/1/settings",
        &json!({ "soundEnabled": false }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let pushed = tokio::time::timeout(TIMEOUT, next_json(&mut phone))
        .await
        .expect("the pad must hear its own change");
    assert_eq!(pushed["type"], "settings");
    assert_eq!(pushed["soundEnabled"], false, "{pushed}");

    let (status, body) = request(&server, "POST", "/api/settings/reset").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let (_, clients) = request(&server, "GET", "/api/clients").await;
    let pad = &clients.as_array().expect("an array of clients")[0];
    assert_eq!(
        pad["playerId"], 1,
        "a reset must not disconnect the pad it does not touch"
    );
    assert_eq!(
        pad["soundEnabled"], false,
        "the pad keeps the value it chose: the reset is about the next connection: {pad}"
    );
    assert_eq!(
        pad["layout"],
        json!("default"),
        "the pad holds what its browser claimed, not the factory default: {pad}"
    );
    // The phone received no settings message because of the reset.
    assert!(
        tokio::time::timeout(Duration::from_millis(200), next_json(&mut phone))
            .await
            .is_err(),
        "the reset must not push anything to a connected pad"
    );
}

#[tokio::test]
async fn a_config_written_by_a_newer_mando_cannot_be_reset() {
    // Red environment: a reset that rewrites a file this build does not understand.
    // The keys it cannot read would be dropped by the write, which is the one way to
    // lose settings nobody asked about; the refusal must leave the file byte-identical
    // and the server running on what it read.
    let future = "version = 99\ndefault_layout = \"racing\"\nlanguage = \"en\"\n\n[devices]\n\"abc\" = \"shooter\"\n[experimental]\nonde = 1\n";
    let server = start_with(Some(future)).await;

    for uri in ["/api/devices/forget", "/api/settings/reset"] {
        let (status, body) = request(&server, "POST", uri).await;
        assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{uri}: {body}");
        assert_eq!(
            body["error"], "The change could not be saved: nothing was forgotten",
            "the panel shows the sentence as it arrives, in the language the file stores: {body}"
        );
        assert_eq!(
            server.directories.contents(),
            future,
            "a refused reset leaves the file byte-identical"
        );
    }

    // Nothing was forgotten in memory either.
    let settings = get_settings(&server).await;
    assert_eq!(settings["rememberedDevices"], 1);
    assert_eq!(settings["language"], "en");
    assert_eq!(server.directories.user_layout(), USER_LAYOUT);
}

#[tokio::test]
async fn the_resets_are_posts_and_a_get_changes_nothing() {
    // Red environment: a reset reachable by a link or a prefetch — a browser fetching
    // a URL must never be able to destroy the memory of every device.
    let server = start().await;
    let before = server.directories.contents();
    for uri in ["/api/devices/forget", "/api/settings/reset"] {
        let (status, _) = request(&server, "GET", uri).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED, "{uri}");
    }
    assert_eq!(server.directories.contents(), before);
    assert_eq!(get_settings(&server).await["rememberedDevices"], 2);
}

#[tokio::test]
async fn a_reset_with_nothing_to_do_answers_zero_and_writes_nothing() {
    // Red environment: a reset that always writes, which would touch the file (and its
    // mtime) on every click and could fail on a machine where there is nothing to
    // reset — the panel would report a failure that never happened.
    let fresh = "version = 2\ndefault_layout = \"default\"\nlanguage = \"es-ES\"\nsound_enabled = true\nvibration_enabled = true\n";
    let server = start_with(Some(fresh)).await;

    let (status, body) = request(&server, "POST", "/api/devices/forget").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["forgottenDevices"], 0);
    assert_eq!(server.directories.contents(), fresh);

    let (status, body) = request(&server, "POST", "/api/settings/reset").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["forgottenDevices"], 0);
    assert_eq!(server.directories.contents(), fresh);
    assert_eq!(server.directories.user_layout(), USER_LAYOUT);
}
