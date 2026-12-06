//! Protocol parity over a real socket: this is the exit criterion for T4.
//!
//! The current webapp is a browser WebSocket client that speaks the messages
//! asserted here, so these tests describe what "the frontend works unchanged"
//! means.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use mando_server::{AppState, Shared, router_with_state};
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

const TIMEOUT: Duration = Duration::from_secs(5);

struct Server {
    port: u16,
    http: axum::Router,
    shared: Shared,
    /// Directories this test owns; they are removed when the server is dropped.
    directories: Directories,
}

/// Where this test's layouts and config live, under the system temp directory.
///
/// Pinning both is what keeps the suite off the data and config directories of
/// whoever runs it: a save here can never reach `~/.config/mando`.
struct Directories {
    path: PathBuf,
    config: PathBuf,
    layouts: PathBuf,
}

impl Directories {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-websocket-{}-{}",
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

    fn config_file(&self) -> PathBuf {
        self.config.join("config.toml")
    }
}

impl Drop for Directories {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

impl Server {
    fn config_file(&self) -> PathBuf {
        self.directories.config_file()
    }

    fn config_contents(&self) -> String {
        std::fs::read_to_string(self.config_file()).unwrap_or_default()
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

async fn post_settings(server: &Server, player_id: u8, body: &str) -> StatusCode {
    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/clients/{player_id}/settings"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();

    server.http.clone().oneshot(request).await.unwrap().status()
}

async fn get_json(server: &Server, path: &str) -> Value {
    let request = Request::builder().uri(path).body(Body::empty()).unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

#[tokio::test]
async fn hello_matches_the_protocol_the_webapp_expects() {
    let server = start().await;
    let mut ws = connect(server.port).await;

    let hello = next_json(&mut ws).await;

    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["playerId"], 1);
    assert_eq!(hello["soundEnabled"], true);
    assert_eq!(hello["vibrationEnabled"], true);
    assert_eq!(hello["layout"], "default");
    assert_eq!(hello["message"], "Conectado como Mando 1");
}

#[tokio::test]
async fn a_second_client_gets_the_next_id_and_both_are_listed() {
    let server = start().await;

    let mut first = connect(server.port).await;
    assert_eq!(next_json(&mut first).await["playerId"], 1);

    let mut second = connect(server.port).await;
    assert_eq!(next_json(&mut second).await["playerId"], 2);

    let clients = get_json(&server, "/api/clients").await;
    let clients = clients.as_array().unwrap();
    assert_eq!(clients.len(), 2);
    assert_eq!(clients[0]["playerId"], 1);
    assert_eq!(clients[1]["playerId"], 2);
    assert_eq!(clients[0]["soundEnabled"], true);
    assert_eq!(clients[0]["layout"], "default");
    assert_eq!(clients[0]["buttonsCount"], 0);
}

#[tokio::test]
async fn admin_settings_reach_the_connected_client() {
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;

    let status = post_settings(
        &server,
        1,
        r#"{"soundEnabled":false,"vibrationEnabled":false,"layout":"racing"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let settings = next_json(&mut ws).await;
    assert_eq!(settings["type"], "settings");
    assert_eq!(settings["soundEnabled"], false);
    assert_eq!(settings["vibrationEnabled"], false);
    assert_eq!(settings["layout"], "racing");
}

#[tokio::test]
async fn settings_for_an_unknown_client_is_not_found() {
    let server = start().await;
    assert_eq!(
        post_settings(&server, 7, r#"{"soundEnabled":true}"#).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn an_invalid_settings_body_is_rejected() {
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;

    assert_eq!(
        post_settings(&server, 1, "not json").await,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn unknown_messages_do_not_close_the_socket() {
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;

    ws.send(Message::Text(r#"{"type":"rumble","value":1}"#.into()))
        .await
        .unwrap();
    ws.send(Message::Text("not json".into())).await.unwrap();
    ws.send(Message::Text(r#"{"type":"axis"}"#.into()))
        .await
        .unwrap();

    // The socket must still answer: a settings push proves it is alive.
    let status = post_settings(&server, 1, r#"{"soundEnabled":false}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(next_json(&mut ws).await["type"], "settings");
}

#[tokio::test]
async fn a_closed_client_frees_its_player_id() {
    let server = start().await;

    let mut first = connect(server.port).await;
    assert_eq!(next_json(&mut first).await["playerId"], 1);
    drop(first);

    for _ in 0..100 {
        if server.shared.lock().unwrap().sessions.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(server.shared.lock().unwrap().sessions.is_empty());

    let mut again = connect(server.port).await;
    assert_eq!(next_json(&mut again).await["playerId"], 1);
}

/// The `device_info` frame `web/components/mando-gamepad.js` sends once the
/// socket is open.
fn device_info(user_agent: &str, platform: &str, max_touch_points: u32, layout: &str) -> Message {
    Message::Text(
        serde_json::json!({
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

/// Waits until the server has released every client, so a reconnect is the only
/// one that can take the identifier back.
async fn wait_until_empty(server: &Server) {
    for _ in 0..100 {
        if server.shared.lock().unwrap().sessions.is_empty() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the server did not release the closed client");
}

/// Waits until the server has recorded the `device_info` frame of one client.
///
/// The socket is a different task from the HTTP admin route: without this, the
/// change can arrive before the introduction and there would be no fingerprint to
/// remember the layout for.
async fn wait_for_device_info(server: &Server, player_id: u8) {
    for _ in 0..100 {
        let clients = get_json(server, "/api/clients").await;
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

/// The layout `/api/clients` reports for one client.
async fn client_layout(server: &Server, player_id: u8) -> String {
    let clients = get_json(server, "/api/clients").await;
    clients
        .as_array()
        .expect("an array of clients")
        .iter()
        .find(|client| client["playerId"] == player_id)
        .unwrap_or_else(|| panic!("client {player_id} in {clients}"))["layout"]
        .as_str()
        .expect("a string layout")
        .to_owned()
}

#[tokio::test]
async fn changing_one_clients_layout_does_not_change_the_default_for_a_new_client() {
    // This is the bug T10 closes. Red environment: put `state.default_layout =
    // layout` back in `update_settings` and the second client's `hello` says
    // `racing`, so one phone's choice rewrites what every other phone gets.
    let server = start().await;

    let mut first = connect(server.port).await;
    assert_eq!(next_json(&mut first).await["layout"], "default");
    first
        .send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"racing"}"#).await,
        StatusCode::OK
    );
    assert_eq!(next_json(&mut first).await["layout"], "racing");

    let mut second = connect(server.port).await;
    let hello = next_json(&mut second).await;
    assert_eq!(hello["playerId"], 2);
    assert_eq!(
        hello["layout"], "default",
        "a new client still gets the default layout"
    );

    // And the file agrees: the default layout is its own setting.
    let contents = server.config_contents();
    assert!(
        contents.contains(r#"default_layout = "default""#),
        "{contents}"
    );
    assert!(contents.contains(r#"= "racing""#), "{contents}");
}

#[tokio::test]
async fn a_device_that_comes_back_gets_the_layout_remembered_for_it() {
    // The observable point of the whole task: the layout survives a reconnect,
    // per device. Red environment: drop the remembered-layout lookup from
    // `handle_client_text` and the returning phone stays on the default until the
    // admin sets it again.
    let server = start().await;

    let mut first = connect(server.port).await;
    assert_eq!(next_json(&mut first).await["playerId"], 1);
    first
        .send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;
    assert_eq!(client_layout(&server, 1).await, "default");

    // The admin gives this phone a layout.
    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"racing"}"#).await,
        StatusCode::OK
    );
    assert_eq!(next_json(&mut first).await["layout"], "racing");

    // The phone drops, and comes back as player 1 again.
    drop(first);
    wait_until_empty(&server).await;

    let mut again = connect(server.port).await;
    let hello = next_json(&mut again).await;
    assert_eq!(hello["playerId"], 1);
    // The greeting cannot know the device yet, so it announces the default...
    assert_eq!(hello["layout"], "default");

    // ...and the introduction is what restores the remembered layout, even though
    // this browser claims a different one for itself.
    again
        .send(device_info(IPHONE, "iPhone", 5, "shooter"))
        .await
        .unwrap();
    let settings = next_json(&mut again).await;
    assert_eq!(settings["type"], "settings");
    assert_eq!(settings["layout"], "racing");
    assert_eq!(client_layout(&server, 1).await, "racing");

    // A different phone is not this phone: it keeps what it asked for.
    let mut other = connect(server.port).await;
    assert_eq!(next_json(&mut other).await["playerId"], 2);
    other
        .send(device_info(
            "Mozilla/5.0 (Linux; Android 14; Pixel 8) Chrome/120.0 Mobile",
            "Linux armv8l",
            5,
            "shooter",
        ))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(client_layout(&server, 2).await, "shooter");
}

#[tokio::test]
async fn the_config_file_keeps_the_fingerprint_and_never_the_user_agent() {
    // Red environment: store the reported user agent as the key (or inside the
    // value) and the assertions below find the browser strings in the file.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;

    ws.send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;
    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"racing"}"#).await,
        StatusCode::OK
    );

    let contents = server.config_contents();
    assert!(contents.contains(r#"= "racing""#), "{contents}");
    for sensitive in ["Mozilla", "Safari", "iPhone", "CPU iPhone OS"] {
        assert!(
            !contents.contains(sensitive),
            "the config file must not contain {sensitive:?}: {contents}"
        );
    }

    // The key is the short hex fingerprint, and it round-trips through the file.
    let key = contents
        .lines()
        .find_map(|line| line.strip_suffix(" = \"racing\""))
        .expect("the remembered device line")
        .trim();
    assert_eq!(key.len(), 16, "{key}");
    assert!(
        key.bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
        "{key}"
    );
    let reloaded = mando_server::config::ConfigStore::load(Some(server.directories.config.clone()));
    assert_eq!(reloaded.layout_for(key), Some("racing"));
}

#[tokio::test]
async fn the_default_layout_in_the_config_file_is_what_new_clients_get() {
    // The other half of the default-layout story: the file, not a per-client
    // request, decides what an unknown device receives. Red while `build_shared`
    // ignores `config.default_layout()` and always hands out the built-in name.
    let server = start_with(|directories| {
        std::fs::write(directories.config_file(), "default_layout = \"racing\"\n").unwrap();
    })
    .await;

    let mut ws = connect(server.port).await;
    assert_eq!(next_json(&mut ws).await["layout"], "racing");
}

#[tokio::test]
async fn a_corrupt_config_file_does_not_stop_the_server() {
    // Red while loading propagates the parse error: the server never binds.
    let server = start_with(|directories| {
        std::fs::write(directories.config_file(), "default_layout = [roto").unwrap();
    })
    .await;

    let mut ws = connect(server.port).await;
    let hello = next_json(&mut ws).await;
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["layout"], "default");
}
