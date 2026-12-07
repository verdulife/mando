//! `/api/status` contract: the payload `web/admin.html` reads.
//!
//! The admin panel builds the primary URL from `localIp` and `port`, and shows
//! the pad backend and the number of active controllers. Every field it reads is
//! asserted here, because a missing one silently renders `undefined` in the QR
//! code.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_core::ServerMessage;
use mando_input::{PadFactory, PadResult, RecordingPad, VirtualPad};
use mando_server::{AppState, Shared, router, router_with_state};
use serde_json::Value;
use std::sync::Arc;
use tokio::sync::mpsc;
use tower::ServiceExt;

const MAX_BODY: usize = 64 * 1024;

/// A pad factory that always succeeds.
///
/// These tests assert the `/api/status` contract, which must not depend on
/// whether the machine running them can create a real `/dev/uinput` device.
#[derive(Debug, Default)]
struct TestFactory;

impl PadFactory for TestFactory {
    fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
        Ok(Box::new(RecordingPad::default()))
    }
}

/// State for a server that has a working pad backend.
fn app_with_pads() -> AppState {
    AppState::new("9.9.9", 7355).with_pad_factory(Some(Arc::new(TestFactory)))
}

async fn get_with(app: axum::Router, path: &str) -> (StatusCode, Value) {
    let response = app
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), MAX_BODY)
        .await
        .unwrap();
    let json = serde_json::from_slice(&body).unwrap_or(Value::Null);
    (status, json)
}

async fn get(path: &str) -> (StatusCode, Value) {
    get_with(router(AppState::new("9.9.9", 7355)), path).await
}

/// Assigns `count` sessions to the shared state, as the WebSocket handler does.
fn connect_sessions(shared: &Shared, count: u8) {
    let mut state = shared.lock().unwrap();
    for _ in 0..count {
        let (outbound, _inbound) = mpsc::unbounded_channel::<ServerMessage>();
        state
            .sessions
            .assign(
                &mando_server::config::Defaults::with_layout("default"),
                "192.168.1.7:5000".to_owned(),
                outbound,
            )
            .expect("a free player id");
    }
}

#[tokio::test]
async fn status_carries_every_field_the_panel_reads() {
    let (status, json) = get("/api/status").await;

    assert_eq!(status, StatusCode::OK);
    for field in [
        "status",
        "time",
        "localIp",
        "port",
        "mdns",
        "gamepadClient",
        "activeControllers",
        "version",
        "protocol",
    ] {
        assert!(json.get(field).is_some(), "/api/status must carry {field}");
    }

    assert_eq!(json["status"], "ok");
    assert_eq!(json["port"], 7355);
    assert_eq!(json["version"], "9.9.9");
    assert_eq!(json["protocol"], 1);
    // `router` is the IP-and-QR-only path: it never publishes, so the panel gets
    // no name to offer. `/api/status` reports the name only when a publisher
    // succeeded, which `tests/discovery.rs` drives through the same handler.
    assert!(json["mdns"].is_null(), "no publisher, no mDNS name");
    assert_eq!(
        json["gamepadClient"], false,
        "a server built without a pad factory has no pads"
    );
    assert_eq!(json["activeControllers"], 0);
}

#[tokio::test]
async fn status_reports_the_configured_local_ip() {
    let app = router(AppState::new("9.9.9", 7355).with_local_ip("192.168.1.42"));
    let (status, json) = get_with(app, "/api/status").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["localIp"], "192.168.1.42");
}

#[tokio::test]
async fn status_time_is_an_iso_utc_stamp_with_milliseconds() {
    let (_, json) = get("/api/status").await;
    let time = json["time"].as_str().expect("a string time");

    assert_eq!(time.len(), 24, "{time}");
    assert!(time.ends_with('Z'), "{time}");
    assert_eq!(&time[4..5], "-");
    assert_eq!(&time[7..8], "-");
    assert_eq!(&time[10..11], "T");
    assert_eq!(&time[13..14], ":");
    assert_eq!(&time[16..17], ":");
    assert_eq!(&time[19..20], ".");
    let digits: usize = time.chars().filter(char::is_ascii_digit).count();
    assert_eq!(digits, 17, "{time}");
}

#[tokio::test]
async fn active_controllers_is_the_session_count_once_pads_exist() {
    let (router, shared) = router_with_state(app_with_pads());
    connect_sessions(&shared, 2);

    let (status, json) = get_with(router, "/api/status").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["gamepadClient"], true);
    assert_eq!(json["activeControllers"], 2);
}

#[tokio::test]
async fn closed_pads_stop_counting_as_active_controllers() {
    let (router, shared) = router_with_state(app_with_pads());
    connect_sessions(&shared, 1);
    shared.lock().unwrap().sessions.release(1);

    let (_, json) = get_with(router, "/api/status").await;

    assert_eq!(json["activeControllers"], 0);
}

#[tokio::test]
async fn health_keeps_its_own_payload() {
    // `/api/status` grew fields; `/health` is the contract the installer and
    // `mando doctor` read and must stay as it was.
    let (status, json) = get("/health").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], "9.9.9");
    assert_eq!(json["port"], 7355);
    assert_eq!(json["protocol"], 1);
}
