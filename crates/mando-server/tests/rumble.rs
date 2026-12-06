//! Force feedback over a real socket.
//!
//! The chain under test is: the kernel asks a pad to rumble, the pad reports the
//! strength through the sink its session wired, and that client's phone receives
//! `{"type":"rumble","value":<0.0..=1.0>}`. The fake pad below plays the part of
//! the kernel, so this runs on any machine.
//!
//! Each test states, in its own comment, the environment that turns it red.

use futures_util::StreamExt;
use mando_core::{PadAxis, PadButton};
use mando_input::{PadFactory, PadResult, RumbleSink, VirtualPad};
use mando_server::{AppState, Shared, router_with_state};
use serde_json::Value;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

const TIMEOUT: Duration = Duration::from_secs(5);

struct Server {
    port: u16,
    shared: Shared,
}

/// A pad a test can make rumble, exactly as the kernel would.
#[derive(Debug, Default, Clone)]
struct RumblePad {
    sink: Arc<Mutex<Option<RumbleSink>>>,
}

impl RumblePad {
    /// Plays the part of the kernel: reports one force-feedback strength.
    fn report(&self, value: f32) {
        self.sink
            .lock()
            .unwrap()
            .as_ref()
            .expect("the session must wire a rumble sink to every client")
            .report(value);
    }
}

impl VirtualPad for RumblePad {
    fn set_button(&mut self, _button: PadButton, _pressed: bool) -> PadResult<()> {
        Ok(())
    }

    fn set_axis(&mut self, _axis: PadAxis, _value: f32) -> PadResult<()> {
        Ok(())
    }

    fn reset(&mut self) -> PadResult<()> {
        Ok(())
    }

    fn attach_rumble(&mut self, sink: RumbleSink) {
        *self.sink.lock().unwrap() = Some(sink);
    }
}

/// A factory that keeps one handle per pad, so a test can make it rumble.
#[derive(Debug, Default, Clone)]
struct RumbleFactory {
    pads: Arc<Mutex<Vec<RumblePad>>>,
}

impl PadFactory for RumbleFactory {
    fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
        let pad = RumblePad::default();
        self.pads.lock().unwrap().push(pad.clone());
        Ok(Box::new(pad))
    }
}

async fn start(factory: &RumbleFactory) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = AppState::new("test", port).with_pad_factory(Some(Arc::new(factory.clone())));
    let (app, shared) = router_with_state(state);

    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    Server { port, shared }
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

/// Waits until the factory has created at least `count` pads.
///
/// The server probes the backend once at startup, so its probe pad is index 0
/// and the first client's pad is index 1.
async fn wait_for_pad(factory: &RumbleFactory, index: usize) -> RumblePad {
    for _ in 0..500 {
        if let Some(pad) = factory.pads.lock().unwrap().get(index) {
            return pad.clone();
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the pad at index {index} never appeared");
}

async fn wait_until_released(server: &Server, player_id: u8) {
    for _ in 0..500 {
        if server
            .shared
            .lock()
            .unwrap()
            .sessions
            .get(player_id)
            .is_none()
        {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("client {player_id} was never released");
}

/// Red environment: stop wiring the sink in `SessionManager::assign` (the pad
/// then panics with `the session must wire a rumble sink`) or write the message
/// with another tag or field name, and this client never receives it.
#[tokio::test]
async fn a_fake_pads_rumble_reaches_the_connected_client() {
    let factory = RumbleFactory::default();
    let server = start(&factory).await;
    let mut ws = connect(server.port).await;
    assert_eq!(next_json(&mut ws).await["playerId"], 1);

    let pad = wait_for_pad(&factory, 1).await;
    pad.report(0.5);

    let rumble = next_json(&mut ws).await;
    assert_eq!(rumble["type"], "rumble");
    assert_eq!(rumble["value"], 0.5);
    assert_eq!(
        rumble.as_object().map(serde_json::Map::len),
        Some(2),
        "the payload is exactly the documented shape"
    );
}

/// Red environment: move the clamp out of `ServerMessage::rumble` and a backend
/// that misreads the kernel's `0..=0xFFFF` range puts `9.0` on the wire, where
/// the browser hands it to `navigator.vibrate` unchanged.
#[tokio::test]
async fn an_out_of_domain_rumble_is_clamped_on_the_wire() {
    let factory = RumbleFactory::default();
    let server = start(&factory).await;
    let mut ws = connect(server.port).await;
    assert_eq!(next_json(&mut ws).await["playerId"], 1);

    let pad = wait_for_pad(&factory, 1).await;
    pad.report(9.0);
    assert_eq!(next_json(&mut ws).await["value"], 1.0);

    pad.report(-2.0);
    assert_eq!(next_json(&mut ws).await["value"], 0.0);
}

/// Red environment: share one socket channel between clients, or keep a released
/// client's channel alive after `handle_socket` returns, and this request lands
/// on a socket that should no longer hear it.
#[tokio::test]
async fn a_pad_rumble_after_disconnect_reaches_no_socket() {
    let factory = RumbleFactory::default();
    let server = start(&factory).await;

    let mut first = connect(server.port).await;
    assert_eq!(next_json(&mut first).await["playerId"], 1);
    let mut second = connect(server.port).await;
    assert_eq!(next_json(&mut second).await["playerId"], 2);

    let first_pad = wait_for_pad(&factory, 1).await;
    let second_pad = wait_for_pad(&factory, 2).await;

    drop(first);
    wait_until_released(&server, 1).await;
    assert!(server.shared.lock().unwrap().sessions.get(1).is_none());

    // The handle outlives its session on purpose: a backend thread can report
    // once more after the client is gone, and that request must go nowhere.
    first_pad.report(0.9);

    // The surviving client still hears its own pad, and hears only it: a leaked
    // 0.9 would be the first message on this socket.
    second_pad.report(0.1);
    assert_eq!(next_json(&mut second).await["value"], 0.1);
}
