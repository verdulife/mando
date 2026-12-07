//! The pad factory decides whether this server has virtual pads.
//!
//! `mando serve` installs the real backend; these tests drive the same wiring
//! with a factory they control, so they pass on a machine without `/dev/uinput`
//! and still prove what `/api/status` reports in each case.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_core::{ClientMessage, PadAxis, PadButton, ServerMessage};
use mando_input::{PadError, PadFactory, PadResult, VirtualPad};
use mando_server::{AppState, Shared, router_with_state};
use serde_json::Value;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use tower::ServiceExt;

const MAX_BODY: usize = 64 * 1024;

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

/// Registers `count` sessions, as the WebSocket handler does.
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

/// A pad factory that works: it counts what it creates, what is alive and what
/// each pad was asked to emit.
#[derive(Debug, Default, Clone)]
struct WorkingFactory {
    created: Arc<AtomicUsize>,
    live: Arc<AtomicUsize>,
    events: Arc<Mutex<Vec<String>>>,
}

impl PadFactory for WorkingFactory {
    fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
        self.created.fetch_add(1, Ordering::SeqCst);
        self.live.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(WorkingPad {
            live: Arc::clone(&self.live),
            events: Arc::clone(&self.events),
        }))
    }
}

struct WorkingPad {
    live: Arc<AtomicUsize>,
    events: Arc<Mutex<Vec<String>>>,
}

impl VirtualPad for WorkingPad {
    fn set_button(&mut self, button: PadButton, pressed: bool) -> PadResult<()> {
        self.events
            .lock()
            .unwrap()
            .push(format!("{button:?}:{pressed}"));
        Ok(())
    }

    fn set_axis(&mut self, axis: PadAxis, value: f32) -> PadResult<()> {
        self.events
            .lock()
            .unwrap()
            .push(format!("{axis:?}:{value}"));
        Ok(())
    }

    fn reset(&mut self) -> PadResult<()> {
        Ok(())
    }
}

impl Drop for WorkingPad {
    fn drop(&mut self) {
        self.live.fetch_sub(1, Ordering::SeqCst);
    }
}

/// A factory with no device behind it, like a machine without `/dev/uinput`.
#[derive(Debug, Default, Clone)]
struct MissingFactory {
    attempts: Arc<AtomicUsize>,
}

impl PadFactory for MissingFactory {
    fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
        self.attempts.fetch_add(1, Ordering::SeqCst);
        Err(PadError::Unavailable(
            "no se pudo abrir /dev/uinput".to_owned(),
        ))
    }
}

fn app(factory: Arc<dyn PadFactory>) -> AppState {
    AppState::new("9.9.9", 7399).with_pad_factory(Some(factory))
}

/// Red when `pad_backend_available` stops following the factory, when the
/// startup probe leaks a device, or when sessions stop using the factory's pad.
#[tokio::test]
async fn a_factory_that_creates_pads_turns_the_backend_on() {
    let factory = WorkingFactory::default();
    let (router, shared) = router_with_state(app(Arc::new(factory.clone())));

    // The probe ran once and its pad is already destroyed: no client can reach
    // it, and nothing lingers before the first connection.
    assert_eq!(factory.created.load(Ordering::SeqCst), 1);
    assert_eq!(factory.live.load(Ordering::SeqCst), 0);

    connect_sessions(&shared, 1);
    assert_eq!(factory.created.load(Ordering::SeqCst), 2);
    assert_eq!(factory.live.load(Ordering::SeqCst), 1);

    {
        let mut state = shared.lock().unwrap();
        let session = state.sessions.get_mut(1).expect("the client is connected");
        let events = session.apply(ClientMessage::ButtonDown {
            button: Some("BA".to_owned()),
        });
        session.emit(&events);
    }
    assert_eq!(
        factory.events.lock().unwrap().as_slice(),
        ["A:true"],
        "the session must write to the pad its factory created"
    );

    let (status, json) = get_with(router, "/api/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["gamepadClient"], true);
    assert_eq!(json["activeControllers"], 1);

    // Dropping the session drops the pad with it: one client, one device.
    shared.lock().unwrap().sessions.release(1);
    assert_eq!(factory.live.load(Ordering::SeqCst), 0);
}

/// Red when a machine without a pad backend refuses clients, retries the dead
/// backend per client (one warning, not one per connection), or reports pads it
/// does not have.
#[tokio::test]
async fn a_factory_that_cannot_create_pads_leaves_the_backend_off() {
    let factory = MissingFactory::default();
    let (router, shared) = router_with_state(app(Arc::new(factory.clone())));

    assert_eq!(
        factory.attempts.load(Ordering::SeqCst),
        1,
        "the backend is probed exactly once at startup"
    );

    connect_sessions(&shared, 2);
    assert_eq!(
        factory.attempts.load(Ordering::SeqCst),
        1,
        "a dead backend must not be retried for every client"
    );

    let (clients_status, clients) = get_with(router.clone(), "/api/clients").await;
    assert_eq!(clients_status, StatusCode::OK);
    assert_eq!(
        clients.as_array().map(Vec::len),
        Some(2),
        "clients still connect without a pad"
    );

    let (status, json) = get_with(router, "/api/status").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json["gamepadClient"], false);
    assert_eq!(json["activeControllers"], 0);
}
