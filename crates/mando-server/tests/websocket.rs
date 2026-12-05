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
}

async fn start() -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (app, shared) = router_with_state(AppState::new("test", port));
    let http = app.clone();

    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    Server { port, http, shared }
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
