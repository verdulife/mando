//! The Spanish warnings the persistence layer owes the user.
//!
//! This file holds **one** test on purpose. `tracing` caches each callsite's
//! interest in a process-wide table, and a scoped (`set_default`) subscriber
//! races with callsites that other tests register in parallel: the cached
//! interest can be recomputed without the scoped subscriber and the event is then
//! dropped before it reaches the capture buffer. Keeping the whole capture in a
//! single test, in a binary with no other test to run beside it, makes the
//! assertions deterministic. The behaviour those warnings describe is asserted
//! separately, without capture, in `src/config.rs`, `tests/layouts.rs` and
//! `tests/websocket.rs`.
//!
//! Each phase is a helper called by that one test: the assertions stay readable
//! and the capture stays on one thread. Red environments are named per phase.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use mando_server::config::{ConfigStore, Remembered};
use mando_server::{AppState, router, router_with_state};
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;
use tracing_subscriber::fmt::MakeWriter;

/// A directory that removes itself, so a failing assertion leaves no trace.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-warnings-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("scratch directory");
        Self { path }
    }

    fn write(&self, name: &str, contents: &str) {
        std::fs::write(self.path.join(name), contents).expect("file");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Collects the log lines the code under test emits.
#[derive(Debug, Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }

    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }

    /// Asserts that exactly one warning was logged and that it says `expected`.
    fn assert_one_warning(&self, expected: &str) {
        let logs = self.text();
        assert_eq!(logs.matches("WARN").count(), 1, "one warning only: {logs}");
        assert!(logs.contains(expected), "{logs}");
    }
}

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Captured {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn a_broken_config_file_and_a_shadowing_layout_are_reported_in_spanish() {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::fmt()
        .with_writer(captured.clone())
        .with_max_level(tracing::Level::WARN)
        .finish();
    let guard = tracing::subscriber::set_default(subscriber);

    broken_config_files_warn_once(&captured);
    a_shadowing_layout_warns_once(&captured).await;
    an_unknown_default_layout_warns_once(&captured);
    a_stale_remembered_layout_is_dropped(&captured);
    a_bad_device_claim_is_refused(&captured).await;

    drop(guard);
}

/// Phases 1 to 3: a corrupt, a missing and an empty file each warn once and fall
/// back to the defaults.
///
/// Red environment: let the parse error propagate and the server never starts; warn
/// per field instead of per file and the counts are two; make a corrupt file that
/// carries a `version` key a fatal "unknown shape" instead of a broken file and the
/// machine refuses to start because one line of TOML is wrong.
fn broken_config_files_warn_once(captured: &Captured) {
    captured.clear();
    let corrupt = Scratch::new();
    corrupt.write("config.toml", "default_layout = [esto no es toml");
    let store = ConfigStore::load(Some(corrupt.path.clone()));
    assert_eq!(store.default_layout(), "default");
    captured.assert_one_warning("configuración ilegible");

    captured.clear();
    let corrupt_versioned = Scratch::new();
    corrupt_versioned.write(
        "config.toml",
        "version = 2\ndefault_layout = [esto no es toml\n",
    );
    let store = ConfigStore::load(Some(corrupt_versioned.path.clone()));
    assert_eq!(store.default_layout(), "default");
    captured.assert_one_warning("configuración ilegible");

    captured.clear();
    let missing = Scratch::new();
    let store = ConfigStore::load(Some(missing.path.clone()));
    assert_eq!(store.default_layout(), "default");
    captured.assert_one_warning("no hay configuración guardada");

    captured.clear();
    let empty = Scratch::new();
    empty.write("config.toml", "\n\n");
    let store = ConfigStore::load(Some(empty.path.clone()));
    assert_eq!(store.default_layout(), "default");
    captured.assert_one_warning("configuración vacía");
}

/// Phase 4: saving a layout whose id is a built-in one is allowed and says so once.
///
/// Red environment: keep the handler silent about the shadow and the count is zero.
async fn a_shadowing_layout_warns_once(captured: &Captured) {
    captured.clear();
    // Both directories are pinned so the state is built from a config file that
    // parses: an unreadable one would add its own warning to this capture.
    let config = Scratch::new();
    config.write("config.toml", "default_layout = \"default\"\n");
    let layouts = Scratch::new();
    let app = router(
        AppState::new("test", 7355)
            .with_local_ip("192.168.1.10")
            .with_layouts_directory(layouts.path.clone())
            .with_config_directory(config.path.clone()),
    );
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/layouts")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"id":"default","name":"Propio","areas":["1fr"]}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    assert!(
        Path::new(&layouts.path).join("default.json").is_file(),
        "the shadowing layout is saved, not refused"
    );
    captured.assert_one_warning("tapa el integrado");
}

/// Phase 5: a `default_layout` that no file answers is never applied.
///
/// Red environment: remove `validate_default_layout` from `build_shared` and the
/// shared state keeps `no-existe`, which every new client is handed at startup.
fn an_unknown_default_layout_warns_once(captured: &Captured) {
    captured.clear();
    let directory = Scratch::new();
    directory.write("config.toml", "default_layout = \"no-existe\"\n");
    let (_, shared) = router_with_state(
        AppState::new("test", 7355)
            .with_local_ip("192.168.1.10")
            .with_layouts_directory(directory.path.clone())
            .with_config_directory(directory.path.clone()),
    );
    assert_eq!(shared.lock().unwrap().defaults.layout, "default");
    captured.assert_one_warning("el layout por defecto no existe");
}

/// Phase 6: a remembered layout whose file was deleted is dropped, not applied.
///
/// Red environment: return the entry without asking the catalogue and it is applied
/// on every reconnect (blank pad) and kept in the file (it warns again and again).
fn a_stale_remembered_layout_is_dropped(captured: &Captured) {
    captured.clear();
    let directory = Scratch::new();
    directory.write(
        "config.toml",
        "default_layout = \"default\"\n\n[devices]\nabc123 = \"borrado\"\n",
    );
    let mut store = ConfigStore::load(Some(directory.path.clone()));

    assert_eq!(
        store.remembered_layout("abc123", |_| false),
        Remembered::Gone
    );
    captured.assert_one_warning("ya no existe");
    let contents = std::fs::read_to_string(directory.path.join("config.toml")).unwrap();
    assert!(!contents.contains("borrado"), "{contents}");
    // The entry is gone, so the next connection has nothing to warn about.
    assert_eq!(
        store.remembered_layout("abc123", |_| false),
        Remembered::Nothing
    );
    assert_eq!(
        captured.text().matches("WARN").count(),
        1,
        "{}",
        captured.text()
    );
}

/// Phase 7: the fourth crossing, the layout the page claims in `device_info`.
///
/// A claim the catalogue cannot serve is not applied, warns once and pushes
/// nothing. Red environment: apply the claim as-is and the session reports
/// `no-existe`, which is the layout the page then fails to draw.
async fn a_bad_device_claim_is_refused(captured: &Captured) {
    captured.clear();
    let config = Scratch::new();
    config.write("config.toml", "default_layout = \"default\"\n");
    let layouts = Scratch::new();
    let (app, shared) = router_with_state(
        AppState::new("test", 7355)
            .with_local_ip("192.168.1.10")
            .with_layouts_directory(layouts.path.clone())
            .with_config_directory(config.path.clone()),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });

    let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}/ws"))
        .await
        .unwrap();
    match ws.next().await.expect("a greeting").expect("a frame") {
        Message::Text(text) => assert!(text.contains("\"type\":\"hello\""), "{text}"),
        other => panic!("expected text, got {other:?}"),
    }

    ws.send(Message::Text(
        serde_json::json!({
            "type": "device_info",
            "userAgent": "Mozilla/5.0 (iPhone)",
            "platform": "iPhone",
            "maxTouchPoints": 5,
            "isIOS": true,
            "layout": "no-existe",
        })
        .to_string()
        .into(),
    ))
    .await
    .unwrap();
    // A button press behind the claim proves the frame was handled: one client's
    // frames are handled in order.
    ws.send(Message::Text(
        r#"{"type":"button_down","button":"BA"}"#.into(),
    ))
    .await
    .unwrap();

    let mut layout = String::new();
    for _ in 0..100 {
        if let Some(session) = shared.lock().unwrap().sessions.get(1) {
            layout = session.layout().to_owned();
            if session.summary(1).buttons_count == 1 {
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    assert_eq!(layout, "default", "the claim must not be applied");
    captured.assert_one_warning("el layout que reclama el cliente no existe");
    assert!(captured.text().contains("no-existe"), "{}", captured.text());
    assert!(
        tokio::time::timeout(Duration::from_millis(200), ws.next())
            .await
            .is_err(),
        "an unservable claim must not push settings"
    );
}
