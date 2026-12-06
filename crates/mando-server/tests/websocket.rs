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

/// `POST /api/layouts`, in the shape `web/layout-builder.js` posts.
async fn post_layout(server: &Server, body: &str) -> StatusCode {
    let request = Request::builder()
        .method("POST")
        .uri("/api/layouts")
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    server.http.clone().oneshot(request).await.unwrap().status()
}

async fn delete_layout(server: &Server, id: &str) -> StatusCode {
    let request = Request::builder()
        .method("DELETE")
        .uri(format!("/api/layouts/{id}"))
        .body(Body::empty())
        .unwrap();
    server.http.clone().oneshot(request).await.unwrap().status()
}

/// The `error` string of a JSON reply, without asserting the status.
async fn post_settings_body(server: &Server, player_id: u8, body: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/clients/{player_id}/settings"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn an_unknown_layout_is_rejected_and_leaves_the_config_alone() {
    // Red environment: drop the catalogue check from `update_settings` and this
    // answers `200`, applies `soundEnabled: false` and writes `no-existe` into
    // `config.toml`, which then reaches the phone on every reconnect as a layout
    // the frontend renders as a blank pad.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;
    ws.send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    // A first legitimate choice gives the file something to lose.
    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"racing"}"#).await,
        StatusCode::OK
    );
    let before = std::fs::read(server.config_file()).expect("the config file");

    let (status, body) =
        post_settings_body(&server, 1, r#"{"soundEnabled":false,"layout":"no-existe"}"#).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "El layout no-existe no existe");
    assert_eq!(
        std::fs::read(server.config_file()).expect("the config file"),
        before,
        "a rejected layout must not touch the file"
    );
    // Nothing else from the patch was applied either.
    assert_eq!(client_layout(&server, 1).await, "racing");
    let clients = get_json(&server, "/api/clients").await;
    assert_eq!(clients[0]["soundEnabled"], true);
}

#[tokio::test]
async fn an_unknown_default_layout_falls_back_to_the_builtin_one() {
    // Red environment: remove `validate_default_layout` from `build_shared` and the
    // greeting hands out `no-existe`, which the frontend renders as a blank pad.
    // The warning it logs is asserted in `tests/warnings.rs`, which owns capture.
    let server = start_with(|directories| {
        std::fs::write(
            directories.config_file(),
            "default_layout = \"no-existe\"\n",
        )
        .unwrap();
    })
    .await;

    let mut ws = connect(server.port).await;
    assert_eq!(next_json(&mut ws).await["layout"], "default");
}

#[tokio::test]
async fn a_remembered_layout_that_no_longer_exists_falls_back_to_the_default() {
    // The admin deletes the layout a device is using. Red environment: apply the
    // remembered layout without asking the catalogue and the returning phone ends up
    // on `mi-layout`, which `/api/layouts/mi-layout` answers with a `404`; the
    // renderer removes the pad and throws. Red as well without dropping the entry:
    // the file keeps `mi-layout` and warns on every connection.
    let server = start().await;
    assert_eq!(
        post_layout(
            &server,
            r#"{"id":"mi-layout","name":"Mi Layout","areas":["1fr"]}"#
        )
        .await,
        StatusCode::CREATED
    );

    let mut first = connect(server.port).await;
    let _ = next_json(&mut first).await;
    first
        .send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;
    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"mi-layout"}"#).await,
        StatusCode::OK
    );
    assert_eq!(next_json(&mut first).await["layout"], "mi-layout");
    assert!(
        server.config_contents().contains("mi-layout"),
        "the choice is remembered while the layout exists"
    );

    // The admin deletes it.
    assert_eq!(delete_layout(&server, "mi-layout").await, StatusCode::OK);
    drop(first);
    wait_until_empty(&server).await;

    // The phone comes back still asking for the layout it rendered last time.
    let mut again = connect(server.port).await;
    assert_eq!(next_json(&mut again).await["playerId"], 1);
    send_and_settle(
        &mut again,
        &server,
        1,
        device_info(IPHONE, "iPhone", 5, "mi-layout"),
    )
    .await;
    assert_eq!(
        client_layout(&server, 1).await,
        "default",
        "a layout the catalogue cannot serve is never applied"
    );

    // The stale entry is gone from the file, so the next save does not carry it.
    assert!(
        !server.config_contents().contains("mi-layout"),
        "the stale entry must be dropped: {}",
        server.config_contents()
    );
    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"racing"}"#).await,
        StatusCode::OK
    );
    let contents = server.config_contents();
    assert!(contents.contains(r#"= "racing""#), "{contents}");
    assert!(!contents.contains("mi-layout"), "{contents}");
}

#[tokio::test]
async fn a_user_layout_round_trips_from_the_editor_to_the_pad() {
    // The verifier's probe: the catalogue check must not reject a legitimate id.
    // Red environment: reject anything that is not embedded (ask only `builtin()`)
    // and the layout the editor just saved is refused with a `400`.
    let server = start().await;
    assert_eq!(
        post_layout(
            &server,
            r#"{"id":"mi-layout","name":"Mi Layout","areas":["1fr"]}"#
        )
        .await,
        StatusCode::CREATED
    );

    let mut first = connect(server.port).await;
    let _ = next_json(&mut first).await;
    first
        .send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"mi-layout"}"#).await,
        StatusCode::OK
    );
    assert_eq!(next_json(&mut first).await["layout"], "mi-layout");

    // And it survives the reconnect, which is the whole point of remembering it.
    drop(first);
    wait_until_empty(&server).await;
    let mut again = connect(server.port).await;
    let _ = next_json(&mut again).await;
    again
        .send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    assert_eq!(next_json(&mut again).await["layout"], "mi-layout");
    assert_eq!(client_layout(&server, 1).await, "mi-layout");
}

/// Sends a frame and waits until the server has handled it.
///
/// `device_info` leaves no trace of its own — its three fields are the fingerprint,
/// so repeating it changes nothing observable — so the caller's frame is followed by
/// a button press and the wait is on that instead: the socket loop handles frames of
/// one client in order.
async fn send_and_settle(ws: &mut Ws, server: &Server, player_id: u8, frame: Message) {
    ws.send(frame).await.unwrap();
    ws.send(Message::Text(
        r#"{"type":"button_down","button":"BA"}"#.into(),
    ))
    .await
    .unwrap();

    for _ in 0..100 {
        let clients = get_json(server, "/api/clients").await;
        let pressed = clients
            .as_array()
            .and_then(|clients| {
                clients
                    .iter()
                    .find(|client| client["playerId"] == player_id)
            })
            .is_some_and(|client| client["buttonsCount"] == 1);
        if pressed {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the server never handled the frame of client {player_id}");
}

#[tokio::test]
async fn a_device_info_claim_the_catalogue_cannot_serve_keeps_the_current_layout() {
    // Red environment: apply `device_info.layout` as-is, without asking the
    // catalogue, and `/api/clients` reports `no-existe`; the page then removes the
    // layout it is drawing and fetches a `404`. The warning this logs is asserted in
    // `tests/warnings.rs`, which owns log capture.
    let server = start().await;
    let mut ws = connect(server.port).await;
    assert_eq!(next_json(&mut ws).await["layout"], "default");

    send_and_settle(
        &mut ws,
        &server,
        1,
        device_info(IPHONE, "iPhone", 5, "no-existe"),
    )
    .await;

    assert_eq!(
        client_layout(&server, 1).await,
        "default",
        "a layout the catalogue cannot serve is never applied"
    );
    // Nothing is pushed either: an error or a settings frame here would make the page
    // fetch the layout the server just refused.
    assert!(
        tokio::time::timeout(Duration::from_millis(200), ws.next())
            .await
            .is_err(),
        "an unservable claim must not push settings"
    );
    assert!(
        !server.config_file().exists(),
        "a rejected claim must not write the config"
    );
    // The stream is still alive and the rest of it works.
    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"racing"}"#).await,
        StatusCode::OK
    );
    assert_eq!(next_json(&mut ws).await["layout"], "racing");
}

#[tokio::test]
async fn a_device_info_claim_the_catalogue_can_serve_is_applied() {
    // The normal path: the page restores its own choice and nothing is remembered
    // for this device yet. Red environment: revert every claim that differs from the
    // current layout (an over-broad fix) and the session stays on `default`, so the
    // page and the server disagree about what is being drawn.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;

    send_and_settle(
        &mut ws,
        &server,
        1,
        device_info(IPHONE, "iPhone", 5, "shooter"),
    )
    .await;

    assert_eq!(client_layout(&server, 1).await, "shooter");
    // The page rendered this layout itself, so there is nothing to re-render.
    assert!(
        tokio::time::timeout(Duration::from_millis(200), ws.next())
            .await
            .is_err(),
        "a claim the page already rendered must not be pushed back"
    );
}

#[tokio::test]
async fn a_stale_claim_does_not_drop_the_remembered_layout() {
    // Red environment: forget or overwrite the remembered entry when a claim is
    // rejected (a tempting "the page is out of date, reset its choice") and this
    // device loses the admin's choice, in memory and in the file, because its own
    // page was one layout behind.
    let server = start().await;
    let mut first = connect(server.port).await;
    let _ = next_json(&mut first).await;
    send_and_settle(
        &mut first,
        &server,
        1,
        device_info(IPHONE, "iPhone", 5, "default"),
    )
    .await;
    assert_eq!(
        post_settings(&server, 1, r#"{"layout":"racing"}"#).await,
        StatusCode::OK
    );
    assert_eq!(next_json(&mut first).await["layout"], "racing");
    let before = std::fs::read(server.config_file()).expect("the config file");

    // The phone comes back with a page that is one layout behind and claims a layout
    // the admin has since deleted.
    drop(first);
    wait_until_empty(&server).await;
    let mut again = connect(server.port).await;
    assert_eq!(next_json(&mut again).await["layout"], "default");
    send_and_settle(
        &mut again,
        &server,
        1,
        device_info(IPHONE, "iPhone", 5, "no-existe"),
    )
    .await;

    // The remembered layout wins: the admin's choice, not the page's stale claim and
    // not the default.
    assert_eq!(client_layout(&server, 1).await, "racing");
    let settings = next_json(&mut again).await;
    assert_eq!(settings["type"], "settings");
    assert_eq!(settings["layout"], "racing");
    assert_eq!(
        std::fs::read(server.config_file()).expect("the config file"),
        before,
        "a bad claim must not rewrite the config"
    );
}

/// The custom name `/api/clients` reports for one client.
async fn client_name(server: &Server, player_id: u8) -> Option<String> {
    let clients = get_json(server, "/api/clients").await;
    clients
        .as_array()
        .expect("an array of clients")
        .iter()
        .find(|client| client["playerId"] == player_id)
        .unwrap_or_else(|| panic!("client {player_id} in {clients}"))["name"]
        .as_str()
        .map(ToOwned::to_owned)
}

#[tokio::test]
async fn a_renamed_device_keeps_its_name_when_it_comes_back() {
    // The observable point of this task: a name belongs to the device, not to the
    // connection. Red environment: keep the name on the session only, or key the
    // file entry on the player id, and the phone that reconnects as player 1 comes
    // back as `iPhone` — the panel loses the name its owner gave it on every
    // reload.
    let server = start().await;

    let mut first = connect(server.port).await;
    let _ = next_json(&mut first).await;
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

    // The admin renames this phone. The whitespace is the browser's, not the name.
    let (status, body) = post_settings_body(&server, 1, r#"{"name":"  Salón  "}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["nameRemembered"], true);
    assert_eq!(client_name(&server, 1).await.as_deref(), Some("Salón"));

    // The name went beside the layout, never over it.
    let contents = server.config_contents();
    assert!(contents.contains(r#"name = "Salón""#), "{contents}");
    assert!(contents.contains(r#"layout = "racing""#), "{contents}");

    // The phone drops and comes back as player 1.
    drop(first);
    wait_until_empty(&server).await;
    let mut again = connect(server.port).await;
    assert_eq!(next_json(&mut again).await["playerId"], 1);
    assert_eq!(client_name(&server, 1).await, None, "nothing is known yet");

    again
        .send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    assert_eq!(
        client_name(&server, 1).await.as_deref(),
        Some("Salón"),
        "the same device_info must bring the name back"
    );
    assert_eq!(
        client_layout(&server, 1).await,
        "racing",
        "and the layout it chose is still the one it gets"
    );

    // An empty name is how the panel clears it: the device falls back to the
    // automatic label and keeps its layout.
    let (status, body) = post_settings_body(&server, 1, r#"{"name":""}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["nameRemembered"], true);
    assert_eq!(client_name(&server, 1).await, None);
    let contents = server.config_contents();
    assert!(!contents.contains("Salón"), "{contents}");
    assert!(contents.contains(r#"= "racing""#), "{contents}");
}

#[tokio::test]
async fn an_invalid_name_is_refused_and_stores_nothing() {
    // Red environment: truncate the string instead of refusing it and the owner is
    // shown a name the server never saved; accept a control character and it
    // reaches the panel and the config file.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;
    ws.send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    let too_long = "x".repeat(25);
    let (status, body) =
        post_settings_body(&server, 1, &format!(r#"{{"name":"{too_long}"}}"#)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body["error"],
        "El nombre no puede tener más de 24 caracteres"
    );
    assert_eq!(client_name(&server, 1).await, None);
    assert!(
        !server.config_file().exists(),
        "a refused name must not write the config"
    );

    let (status, body) = post_settings_body(&server, 1, r#"{"name":"Sa\u0007lón"}"#).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"], "El nombre contiene caracteres no válidos");
    assert_eq!(client_name(&server, 1).await, None);

    // The rejected patches applied nothing else either, and the good one still works.
    let (status, body) = post_settings_body(&server, 1, r#"{"name":"Salón"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["nameRemembered"], true);
    assert_eq!(client_name(&server, 1).await.as_deref(), Some("Salón"));
}

#[tokio::test]
async fn a_name_without_a_fingerprint_lives_only_in_this_session() {
    // Red environment: store it under an empty key, or answer a bare `success`, and
    // the owner is told a name was kept that the next connection will not have.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;

    // The browser has not introduced itself, so there is nothing to key the name on.
    let (status, body) = post_settings_body(&server, 1, r#"{"name":"Salón"}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["nameRemembered"], false);
    assert_eq!(
        body["notice"],
        "El nombre se aplica solo a esta sesión: el dispositivo aún no se ha identificado"
    );
    assert_eq!(
        client_name(&server, 1).await.as_deref(),
        Some("Salón"),
        "the session is renamed even though the file cannot keep it"
    );
    assert!(
        !server.config_file().exists(),
        "a name with no fingerprint must not write the config"
    );
}

/// Makes one directory read-only, so the next config write fails.
///
/// The owner of the directory is the user running the suite, so `0555` is what
/// turns a save into `EACCES`; root would ignore it, which is why the test also
/// asserts the rejected case instead of only the happy one.
fn make_read_only(directory: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o555))
        .expect("a read-only directory");
}

/// Gives the directory its write bit back, so its own cleanup can remove it.
fn make_writable(directory: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(directory, std::fs::Permissions::from_mode(0o755))
        .expect("a writable directory");
}

#[tokio::test]
async fn a_name_that_cannot_be_saved_is_not_reported_as_remembered() {
    // Red environment: log the `io::Error` of `remember_name` and answer
    // `nameRemembered: true` anyway, and a rename reports a persistence that never
    // happened: the file is untouched and the name is gone after a restart.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;
    ws.send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    let directory = server.directories.config.clone();
    make_read_only(&directory);
    let (status, body) = post_settings_body(&server, 1, r#"{"name":"Salón"}"#).await;
    make_writable(&directory);

    assert_eq!(status, StatusCode::OK, "the request itself worked: {body}");
    assert_eq!(body["success"], true);
    assert_eq!(
        body["nameRemembered"], false,
        "the file was never written: {body}"
    );
    assert_eq!(
        body["notice"], "No se pudo guardar el nombre: no sobrevivirá a un reinicio",
        "the caller has to know the name will not survive"
    );
    assert!(
        !server.config_file().exists(),
        "a failed save must not create the file"
    );

    // A restart reads the same directory and finds no name for this device.
    let fingerprint = mando_server::session::fingerprint(IPHONE, "iPhone", Some(5));
    let reloaded = mando_server::config::ConfigStore::load(Some(server.directories.config.clone()));
    assert_eq!(reloaded.name_for(&fingerprint), None);

    // The live session is renamed anyway: the panel shows it now, the file does not.
    assert_eq!(client_name(&server, 1).await.as_deref(), Some("Salón"));
}

#[tokio::test]
async fn a_layout_that_cannot_be_saved_is_not_reported_as_remembered() {
    // Red environment: the same swallowed error on the layout path, and the panel is
    // told the choice will come back after a restart it will never survive. The
    // successful answer keeps its old shape: `{"success": true}` with no extra field.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;
    ws.send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    let directory = server.directories.config.clone();
    make_read_only(&directory);
    let (status, body) = post_settings_body(&server, 1, r#"{"layout":"racing"}"#).await;
    make_writable(&directory);

    assert_eq!(status, StatusCode::OK, "the request itself worked: {body}");
    assert_eq!(body["success"], true);
    assert_eq!(body["layoutRemembered"], false, "{body}");
    assert_eq!(
        body["layoutNotice"], "No se pudo guardar el layout: no sobrevivirá a un reinicio",
        "the caller has to know the layout will not survive"
    );
    assert!(
        !server.config_file().exists(),
        "a failed save must not create the file"
    );
    // The layout still applies to the live session.
    assert_eq!(client_layout(&server, 1).await, "racing");
}

#[tokio::test]
async fn a_name_with_no_visible_characters_is_refused() {
    // Red environment: reject only control characters and a name of zero-width
    // spaces is accepted, the card draws nothing, and the config file claims this
    // device has a name its owner cannot see.
    let server = start().await;
    let mut ws = connect(server.port).await;
    let _ = next_json(&mut ws).await;
    ws.send(device_info(IPHONE, "iPhone", 5, "default"))
        .await
        .unwrap();
    wait_for_device_info(&server, 1).await;

    for invisible in [
        r#"{"name":"\u200b"}"#,
        r#"{"name":"\u200b\u200d"}"#,
        r#"{"name":"   "}"#,
        r#"{"name":"\ufeff"}"#,
    ] {
        let (status, body) = post_settings_body(&server, 1, invisible).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invisible}: {body}");
        assert_eq!(
            body["error"], "El nombre no puede quedar vacío",
            "{invisible}"
        );
        assert_eq!(client_name(&server, 1).await, None, "{invisible}");
    }
    assert!(
        !server.config_file().exists(),
        "an invisible name must not write the config"
    );

    // Visible names, of any script, still pass and are remembered.
    for visible in ["Salón", "🎮🎮"] {
        let (status, body) =
            post_settings_body(&server, 1, &format!(r#"{{"name":"{visible}"}}"#)).await;
        assert_eq!(status, StatusCode::OK, "{visible}: {body}");
        assert_eq!(body["nameRemembered"], true, "{visible}");
        assert_eq!(client_name(&server, 1).await.as_deref(), Some(visible));
    }
}
