//! The read-only live channel the admin panel watches.
//!
//! These tests drive `/ws/admin` and `/ws` over real sockets, because the whole
//! point of the channel is what a panel actually receives while a phone moves.
//! Each test states, in its own comment, the environment that turns it red.

use axum::body::Body;
use axum::http::Request;
use futures_util::{SinkExt, StreamExt};
use mando_core::{PadAxis, PadButton};
use mando_input::{PadFactory, PadResult, VirtualPad};
use mando_server::{AppState, router_with_state};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

type Ws =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// How long one message is allowed to take before the test calls it absent.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Pinned directories, under the system temp directory.
///
/// Without them `router_with_state` would read the config of whoever runs the
/// suite, and a save here could reach `~/.config/mando`.
struct Scratch {
    path: PathBuf,
    config: PathBuf,
    layouts: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-admin-{}-{}",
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

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A pad backend that records what every session asks it to emit, so a test can
/// see the edges reach the pad and not only the panel.
#[derive(Debug, Default, Clone)]
struct RecordingFactory {
    events: Arc<Mutex<Vec<String>>>,
}

impl PadFactory for RecordingFactory {
    fn create(&self) -> PadResult<Box<dyn VirtualPad>> {
        Ok(Box::new(RecordingPad {
            events: Arc::clone(&self.events),
        }))
    }
}

struct RecordingPad {
    events: Arc<Mutex<Vec<String>>>,
}

impl VirtualPad for RecordingPad {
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

struct Server {
    port: u16,
    http: axum::Router,
    pads: Arc<Mutex<Vec<String>>>,
    _scratch: Scratch,
}

impl Server {
    /// Everything the pad backend of this server was asked to emit, in order.
    fn pad_events(&self) -> Vec<String> {
        self.pads.lock().unwrap().clone()
    }
}

async fn start() -> Server {
    let scratch = Scratch::new();
    let pads = Arc::new(Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let state = AppState::new("test", port)
        .with_config_directory(scratch.config.clone())
        .with_layouts_directory(scratch.layouts.clone())
        .with_pad_factory(Some(Arc::new(RecordingFactory {
            events: Arc::clone(&pads),
        })));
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
    Server {
        port,
        http,
        pads,
        _scratch: scratch,
    }
}

async fn connect_path(port: u16, path: &str) -> Ws {
    let (ws, _response) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}{path}"))
        .await
        .unwrap_or_else(|error| panic!("no se pudo abrir {path}: {error}"));
    ws
}

async fn connect_admin(port: u16) -> Ws {
    connect_path(port, "/ws/admin").await
}

/// Connects a phone and returns its socket and the player id of its `hello`.
async fn connect_phone(port: u16) -> (Ws, u64) {
    let mut ws = connect_path(port, "/ws").await;
    let hello = next_json(&mut ws).await;
    assert_eq!(hello["type"], "hello");
    (ws, hello["playerId"].as_u64().expect("playerId"))
}

async fn next_json(ws: &mut Ws) -> Value {
    read_json(ws, TIMEOUT).await
}

async fn read_json(ws: &mut Ws, how_long: Duration) -> Value {
    let message = tokio::time::timeout(how_long, ws.next())
        .await
        .expect("timeout esperando un mensaje del servidor")
        .expect("el servidor cerró el socket")
        .expect("error de WebSocket");
    match message {
        Message::Text(text) => serde_json::from_str(text.as_str()).unwrap(),
        other => panic!("se esperaba texto, llegó {other:?}"),
    }
}

/// Next message, or `None` when the socket stays quiet for `how_long`.
async fn next_json_or_quiet(ws: &mut Ws, how_long: Duration) -> Option<Value> {
    match tokio::time::timeout(how_long, ws.next()).await {
        Err(_) => None,
        Ok(None) => panic!("el servidor cerró el socket"),
        Ok(Some(Err(error))) => panic!("error de WebSocket: {error}"),
        Ok(Some(Ok(Message::Text(text)))) => Some(serde_json::from_str(text.as_str()).unwrap()),
        Ok(Some(Ok(other))) => panic!("se esperaba texto, llegó {other:?}"),
    }
}

/// Reads until a message satisfies `matches`, or panics after [`TIMEOUT`].
async fn next_matching(ws: &mut Ws, matches: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(
            !remaining.is_zero(),
            "no llegó el mensaje esperado dentro de {TIMEOUT:?}"
        );
        let message = read_json(ws, remaining).await;
        if matches(&message) {
            return message;
        }
    }
}

async fn get_json(server: &Server, path: &str) -> Value {
    let request = Request::builder().uri(path).body(Body::empty()).unwrap();
    let response = server.http.clone().oneshot(request).await.unwrap();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap();
    serde_json::from_slice(&body).unwrap()
}

/// Polls `/api/clients` until the roster has four clients, or fails after
/// [`TIMEOUT`].
///
/// The release happens on the server's own task, so the poll is what waits for it
/// instead of a guessed sleep that would either be slow or flaky.
async fn wait_for_four_clients(server: &Server) -> Value {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let clients = get_json(server, "/api/clients").await;
        if clients.as_array().is_some_and(|list| list.len() == 4) {
            return clients;
        }
        assert!(
            Instant::now() < deadline,
            "the roster never dropped to four clients: {clients}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The six axes, as the panel expects them.
fn neutral_axes() -> Value {
    json!({
        "leftX": 0.0,
        "leftY": 0.0,
        "rightX": 0.0,
        "rightY": 0.0,
        "leftTrigger": 0.0,
        "rightTrigger": 0.0,
    })
}

/// Red when `/ws/admin` is missing (the socket never opens), when the snapshot is
/// not the first message, or when it lists only some of the connected pads: the
/// panel draws one card from this message and has nothing else to fall back on.
#[tokio::test]
async fn the_snapshot_on_connect_lists_every_connected_pad() {
    let server = start().await;
    let (_first, first_id) = connect_phone(server.port).await;
    let (_second, second_id) = connect_phone(server.port).await;
    assert_eq!((first_id, second_id), (1, 2));

    // A phone that introduces itself is labelled with what it reported.
    let mut phone = connect_phone(server.port).await.0;
    phone
        .send(Message::Text(
            json!({
                "type": "device_info",
                "userAgent": "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)",
                "platform": "iPhone",
                "maxTouchPoints": 5,
                "isIOS": true
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();

    // Give the server a beat to record the introduction before the panel asks.
    tokio::time::sleep(Duration::from_millis(100)).await;

    let mut admin = connect_admin(server.port).await;
    let snapshot = next_json(&mut admin).await;

    assert_eq!(snapshot["type"], "pads");
    let pads = snapshot["pads"].as_array().expect("pads is a list");
    assert_eq!(pads.len(), 3, "every connected pad must be in the snapshot");

    assert_eq!(pads[0]["playerId"], 1);
    assert_eq!(pads[0]["label"], "Mando 1", "no device_info, no name yet");
    assert_eq!(pads[0]["buttons"], json!([]));
    assert_eq!(pads[0]["axes"], neutral_axes());
    assert_eq!(pads[0]["soundEnabled"], true);
    assert_eq!(pads[0]["vibrationEnabled"], true);
    assert_eq!(pads[0]["layout"], "default");

    assert_eq!(pads[2]["playerId"], 3);
    assert_eq!(
        pads[2]["label"], "iPhone",
        "the label comes from what the phone reported"
    );
}

/// Red when a press is only visible on the next poll, or when the update names
/// another pad or another button: the preview lights a key from this message.
#[tokio::test]
async fn a_button_press_produces_an_update_naming_that_code() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let snapshot = next_json(&mut admin).await;
    assert_eq!(snapshot["pads"], json!([]));

    let (mut phone, _id) = connect_phone(server.port).await;
    phone
        .send(Message::Text(
            json!({"type": "button_down", "button": "BA"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    let update = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!(["BA"])
    })
    .await;
    assert_eq!(update["playerId"], 1);
    assert_eq!(update["label"], "Mando 1");
    assert_eq!(update["axes"], neutral_axes());

    phone
        .send(Message::Text(
            json!({"type": "button_up", "button": "BA"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let released = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!([])
    })
    .await;
    assert_eq!(released["playerId"], 1);
}

/// Red when a pad that disconnects keeps its card on the panel, or when the
/// panel is told about a pad that never existed.
#[tokio::test]
async fn a_disconnected_pad_sends_gone() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let snapshot = next_json(&mut admin).await;
    assert_eq!(snapshot["pads"], json!([]));

    let (phone, _id) = connect_phone(server.port).await;
    drop(phone);

    let gone = next_matching(&mut admin, |message| message["type"] == "gone").await;
    assert_eq!(gone["playerId"], 1);
}

/// Red when `/api/clients` reports the stored player id as the number: with five
/// pads connected and the fourth gone the roster reads 1, 2, 3, 5 instead of
/// 1, 2, 3, 4. Red too if the surviving identifiers moved, because they are the
/// identity the stream and the settings calls use.
#[tokio::test]
async fn a_disconnect_renumbers_the_roster_without_moving_identifiers() {
    let server = start().await;
    let mut phones = Vec::new();
    for _ in 0..5 {
        phones.push(connect_phone(server.port).await);
    }

    // The fourth leaves, so the roster keeps ids 1, 2, 3 and 5.
    let (fourth, fourth_id) = phones.remove(3);
    assert_eq!(fourth_id, 4);
    drop(fourth);

    let clients = wait_for_four_clients(&server).await;
    let clients = clients.as_array().expect("clients is a list");
    assert_eq!(
        clients
            .iter()
            .map(|client| client["playerId"].as_u64().expect("playerId"))
            .collect::<Vec<_>>(),
        [1, 2, 3, 5],
        "the identifiers are stable: the fifth keeps its id"
    );
    assert_eq!(
        clients
            .iter()
            .map(|client| client["number"].as_u64().expect("number"))
            .collect::<Vec<_>>(),
        [1, 2, 3, 4],
        "the numbers a person reads are contiguous"
    );
}

/// Red when a `gone` closes the hole in the roster but not on the panel: the
/// cards already on screen keep numbers 3, 4 and 5 while the person should read
/// 2, 3 and 4. Green when the socket receives a `pad` for every pad whose number
/// moved, so the panel repaints without a reload.
#[tokio::test]
async fn a_disconnect_renumbers_the_open_panel_over_the_live_channel() {
    let server = start().await;
    let mut phones = Vec::new();
    for _ in 0..5 {
        phones.push(connect_phone(server.port).await);
    }

    let mut admin = connect_admin(server.port).await;
    let snapshot = next_json(&mut admin).await;
    assert_eq!(snapshot["type"], "pads");
    let numbers: Vec<u64> = snapshot["pads"]
        .as_array()
        .expect("pads is a list")
        .iter()
        .map(|pad| pad["number"].as_u64().expect("number"))
        .collect();
    assert_eq!(numbers, [1, 2, 3, 4, 5]);

    // The second leaves, so the pads behind it move up one: ids 3, 4 and 5 become
    // numbers 2, 3 and 4 and the panel has to be told.
    let (second, second_id) = phones.remove(1);
    assert_eq!(second_id, 2);
    drop(second);

    let gone = next_matching(&mut admin, |message| message["type"] == "gone").await;
    assert_eq!(gone["playerId"], 2);

    let moved: [(u64, u64); 3] = [(3, 2), (4, 3), (5, 4)];
    for (player_id, number) in moved {
        let pad = next_matching(&mut admin, |message| {
            message["type"] == "pad"
                && message["playerId"] == player_id
                && message["number"] == number
        })
        .await;
        assert_eq!(pad["playerId"], player_id, "the id must not move");
        assert_eq!(pad["number"], number, "the number is the new position");
    }
}

/// Red when every axis event becomes a message: the phone sends one per pointer
/// move, so a moving stick would drown the panel and the socket with hundreds of
/// messages per second. Red also when the coalescing drops the latest reading
/// instead of collapsing the burst into the newest state.
#[tokio::test]
async fn a_burst_of_axis_events_is_coalesced_to_far_fewer_messages() {
    const EVENTS: usize = 300;
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let _snapshot = next_json(&mut admin).await;
    let (mut phone, _id) = connect_phone(server.port).await;

    let started = Instant::now();
    for index in 0..EVENTS {
        let value = if index % 2 == 0 { 0.5 } else { -0.5 };
        phone
            .send(Message::Text(
                json!({"type": "axis", "axis": "leftX", "value": value})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
    }
    // The last reading is the one the panel must end up showing.
    phone
        .send(Message::Text(
            json!({"type": "axis", "axis": "leftX", "value": 0.75})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    // Every axis event of the burst is already in the channel; the coalescing
    // window is what turns them into one message per tick.
    tokio::time::sleep(Duration::from_millis(200)).await;

    let mut seen = 0_usize;
    let mut last_left_x = None;
    while let Some(message) = next_json_or_quiet(&mut admin, Duration::from_millis(100)).await {
        assert_eq!(message["type"], "pad", "solo se esperan actualizaciones");
        seen += 1;
        last_left_x = message["axes"]["leftX"].as_f64();
    }
    let elapsed_ms = started.elapsed().as_millis();

    // At most 30 messages per second, so a burst of `EVENTS` can never produce
    // more than the time it took allows.
    let allowed = usize::try_from(elapsed_ms * 30 / 1000).expect("fits in usize");
    let ceiling = allowed + 2;
    assert!(
        seen <= ceiling,
        "{EVENTS} events in {elapsed_ms} ms produced {seen} messages, more than the {ceiling} a 30 Hz channel allows"
    );
    assert!(
        seen * 5 < EVENTS,
        "{EVENTS} axis events must collapse into far fewer messages, saw {seen}"
    );
    assert_eq!(
        last_left_x,
        Some(0.75),
        "coalescing must keep the latest reading, not the oldest"
    );
    println!("{EVENTS} eventos de eje en {elapsed_ms} ms -> {seen} mensajes de panel");
}

/// Red when the admin socket applies what it receives: it is a panel, not a
/// phone, so a frame from it must never create a session, move a pad, or close
/// the socket. Red also when a frame closes the socket, which would silently
/// take the panel offline.
#[tokio::test]
async fn a_frame_from_the_admin_socket_changes_nothing() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let _snapshot = next_json(&mut admin).await;
    let (mut phone, _id) = connect_phone(server.port).await;

    for frame in [
        json!({"type": "button_down", "button": "BA"}),
        json!({"type": "axis", "axis": "leftX", "value": 1.0}),
        json!({"type": "device_info", "platform": "atacante"}),
        json!("not json"),
    ] {
        admin
            .send(Message::Text(frame.to_string().into()))
            .await
            .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(100)).await;

    let clients = get_json(&server, "/api/clients").await;
    let clients = clients.as_array().expect("a list");
    assert_eq!(clients.len(), 1, "the admin socket is not a client");
    assert_eq!(clients[0]["playerId"], 1);
    assert_eq!(clients[0]["buttonsCount"], 0, "nothing was pressed");
    assert_eq!(clients[0]["axesCount"], 0, "no axis moved");
    assert_eq!(clients[0]["layout"], "default");

    // The socket is still open and still reporting: a real press from the phone
    // reaches this same subscriber.
    phone
        .send(Message::Text(
            json!({"type": "button_down", "button": "BB"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    let update = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!(["BB"])
    })
    .await;
    assert_eq!(update["playerId"], 1);
}

/// Red when the two edges of the tap are folded into one flush: the panel would
/// see the button never pressed, which is exactly how a short tap is lost. Red
/// also when button edges wait for the axis window at all.
#[tokio::test]
async fn a_40_ms_tap_is_still_observed() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let _snapshot = next_json(&mut admin).await;
    let (mut phone, _id) = connect_phone(server.port).await;

    phone
        .send(Message::Text(
            json!({"type": "button_down", "button": "BX"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(40)).await;
    phone
        .send(Message::Text(
            json!({"type": "button_up", "button": "BX"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

    let pressed = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!(["BX"])
    })
    .await;
    assert_eq!(pressed["playerId"], 1);

    let released = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!([])
    })
    .await;
    assert_eq!(released["playerId"], 1);
}

/// Red environment: `Session::set_axis` keeping `dpadVert` as an unknown axis —
/// the panel then shows a phone pressing its D-pad with no button lit and the
/// pad receives nothing, which is the lie this channel exists to prevent. Red
/// also when the edges reach the panel but not the backend: the recorder stays
/// empty.
#[tokio::test]
async fn a_dpad_axis_from_a_phone_reaches_both_the_panel_and_the_pad() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let _snapshot = next_json(&mut admin).await;
    let (mut phone, _id) = connect_phone(server.port).await;

    let press = |value: f64| {
        json!({"type": "axis", "axis": "dpadVert", "value": value})
            .to_string()
            .into()
    };

    phone.send(Message::Text(press(1.0))).await.unwrap();
    let up = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!(["UP"])
    })
    .await;
    assert_eq!(up["playerId"], 1);

    phone.send(Message::Text(press(-1.0))).await.unwrap();
    let down = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!(["DOWN"])
    })
    .await;
    assert_eq!(down["playerId"], 1);

    phone.send(Message::Text(press(0.0))).await.unwrap();
    next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!([])
    })
    .await;

    // A tap shorter than the axis window is still two changes: a D-pad reading is a
    // button edge, so it is never coalesced with analog motion.
    phone.send(Message::Text(press(1.0))).await.unwrap();
    next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!(["UP"])
    })
    .await;
    tokio::time::sleep(Duration::from_millis(10)).await;
    phone.send(Message::Text(press(0.0))).await.unwrap();
    next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["buttons"] == json!([])
    })
    .await;

    // The same edges reached the pad this server is driving: up, then the release
    // of up together with the press of down, then both directions released, and
    // finally the two edges of the short tap.
    assert_eq!(
        server.pad_events(),
        [
            "Up:true",
            "Down:false",
            "Down:true",
            "Up:false",
            "Up:false",
            "Down:false",
            "Up:true",
            "Down:false",
            "Up:false",
            "Down:false"
        ]
    );
}

/// Red when the server stops carrying the pad references: the shipped layouts use
/// `mando-pad`, which sends `A`/`B`/`X`/`Y`, and the panel has to see exactly the
/// codes the phone sent for the preview to light them. Red if the session
/// normalised those codes to the `B?` family or dropped them, which would leave
/// the panel unable to tell the two families apart.
#[tokio::test]
async fn a_face_button_sent_as_a_pad_reference_reaches_the_panel_unchanged() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let _snapshot = next_json(&mut admin).await;
    let (mut phone, _id) = connect_phone(server.port).await;

    for code in ["A", "B", "X", "Y"] {
        let frame = |kind: &str| json!({"type": kind, "button": code}).to_string().into();
        phone
            .send(Message::Text(frame("button_down")))
            .await
            .unwrap();
        let pressed = next_matching(&mut admin, |message| {
            message["type"] == "pad" && message["buttons"] == json!([code])
        })
        .await;
        assert_eq!(pressed["playerId"], 1, "{code} names this pad");

        phone.send(Message::Text(frame("button_up"))).await.unwrap();
        next_matching(&mut admin, |message| {
            message["type"] == "pad" && message["buttons"] == json!([])
        })
        .await;
    }

    // The same four references reached the controller, which knows both families.
    assert_eq!(
        server.pad_events(),
        [
            "A:true", "A:false", "B:true", "B:false", "X:true", "X:false", "Y:true", "Y:false"
        ]
    );
}

/// Red when the server stops carrying the layout codes a `mando-button` sends.
///
/// A button placed in the layout builder carries the catalogue code of its cell
/// (`grid-engine.js` sets `name` to the code, `mando-button.js` sends it), so
/// `BA`/`BX` are what the phone emits — and `PadView::buttons` is the only thing
/// the admin preview lights the drawing from. A session that respelled or dropped
/// them left a face button that did nothing in the panel while the pad worked,
/// which is exactly the pair of symptoms this test separates: the code has to
/// arrive unchanged *and* reach the controller.
#[tokio::test]
async fn a_face_button_sent_as_a_layout_code_reaches_the_panel_and_the_pad() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let _snapshot = next_json(&mut admin).await;
    let (mut phone, _id) = connect_phone(server.port).await;

    let mut expected: Vec<String> = Vec::new();
    for (code, button) in [("BA", "A"), ("BX", "X")] {
        let frame = |kind: &str| json!({"type": kind, "button": code}).to_string().into();
        phone
            .send(Message::Text(frame("button_down")))
            .await
            .unwrap();
        let pressed = next_matching(&mut admin, |message| {
            message["type"] == "pad" && message["buttons"] == json!([code])
        })
        .await;
        assert_eq!(pressed["playerId"], 1, "{code} names this pad");
        expected.push(format!("{button}:true"));

        phone.send(Message::Text(frame("button_up"))).await.unwrap();
        next_matching(&mut admin, |message| {
            message["type"] == "pad" && message["buttons"] == json!([])
        })
        .await;
        expected.push(format!("{button}:false"));

        assert_eq!(
            server.pad_events(),
            expected,
            "{code} tiene que llegar al mando virtual como {button}"
        );
    }
}

/// The rename request the panel sends, in the shape `update_settings` accepts.
async fn rename(server: &Server, player_id: u8, body: &str) -> axum::http::StatusCode {
    let request = Request::builder()
        .method("POST")
        .uri(format!("/api/clients/{player_id}/settings"))
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))
        .unwrap();
    server.http.clone().oneshot(request).await.unwrap().status()
}

/// Red environment: publish nothing when a name changes, or leave `name` out of
/// `PadView`, and the open panel keeps drawing `iPhone` until it reconnects while a
/// panel opened afterwards shows the name — the two disagree about the same pad.
#[tokio::test]
async fn a_rename_reaches_the_open_panel_and_a_later_snapshot() {
    let server = start().await;
    let mut admin = connect_admin(server.port).await;
    let _snapshot = next_json(&mut admin).await;

    let (mut phone, _id) = connect_phone(server.port).await;
    phone
        .send(Message::Text(
            json!({
                "type": "device_info",
                "userAgent": "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X)",
                "platform": "iPhone",
                "maxTouchPoints": 5,
                "isIOS": true
            })
            .to_string()
            .into(),
        ))
        .await
        .unwrap();
    next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["label"] == "iPhone"
    })
    .await;

    assert_eq!(
        rename(&server, 1, r#"{"name":"Salón"}"#).await,
        axum::http::StatusCode::OK
    );

    // The open socket carries the new name without a reload.
    let renamed = next_matching(&mut admin, |message| {
        message["type"] == "pad" && message["name"] == "Salón"
    })
    .await;
    assert_eq!(renamed["playerId"], 1);
    assert_eq!(renamed["label"], "Salón");

    // And a panel that opens later sees it in the snapshot, not only in updates.
    let mut later = connect_admin(server.port).await;
    let snapshot = next_json(&mut later).await;
    assert_eq!(snapshot["type"], "pads");
    let pads = snapshot["pads"].as_array().expect("pads is a list");
    let pad = pads
        .iter()
        .find(|pad| pad["playerId"] == 1)
        .expect("the renamed pad is in the snapshot");
    assert_eq!(pad["label"], "Salón");
    assert_eq!(pad["name"], "Salón");
}
