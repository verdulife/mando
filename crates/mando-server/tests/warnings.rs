//! The Spanish warnings the persistence layer owes the user.
//!
//! This file holds **one** test on purpose. `tracing` caches each callsite's
//! interest in a process-wide table, and a scoped (`set_default`) subscriber
//! races with callsites that other tests register in parallel: the cached
//! interest can be recomputed without the scoped subscriber and the event is then
//! dropped before it reaches the capture buffer. Keeping the whole capture in a
//! single test, in a binary with no other test to run beside it, makes the
//! assertions deterministic. The behaviour those warnings describe is asserted
//! separately, without capture, in `src/config.rs` and `tests/layouts.rs`.
//!
//! Red environments are named per assertion below.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_server::config::ConfigStore;
use mando_server::{AppState, router};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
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

    // 1. A corrupt file: defaults, and exactly one warning.
    // Red while a parse error propagates: the server never starts. Red with one
    // warning per field instead of per file: the count is two.
    let corrupt = Scratch::new();
    corrupt.write("config.toml", "default_layout = [esto no es toml");
    let store = ConfigStore::load(Some(corrupt.path.clone()));
    assert_eq!(store.default_layout(), "default");
    let logs = captured.text();
    assert_eq!(logs.matches("WARN").count(), 1, "{logs}");
    assert!(logs.contains("configuración ilegible"), "{logs}");

    // 2. A missing file is not fatal either, and warns once.
    captured.clear();
    let missing = Scratch::new();
    let store = ConfigStore::load(Some(missing.path.clone()));
    assert_eq!(store.default_layout(), "default");
    let logs = captured.text();
    assert_eq!(logs.matches("WARN").count(), 1, "{logs}");
    assert!(logs.contains("no hay configuración guardada"), "{logs}");

    // 3. An empty file is the same story with its own message.
    captured.clear();
    let empty = Scratch::new();
    empty.write("config.toml", "\n\n");
    let store = ConfigStore::load(Some(empty.path.clone()));
    assert_eq!(store.default_layout(), "default");
    let logs = captured.text();
    assert_eq!(logs.matches("WARN").count(), 1, "{logs}");
    assert!(logs.contains("configuración vacía"), "{logs}");

    // 4. Saving a layout whose id is a built-in one is allowed and says so once.
    // Red while the handler stays silent about the shadow: the count is zero.
    //
    // Both directories are pinned so the state is built from a config file that
    // parses: an unreadable one would add its own warning to this capture.
    captured.clear();
    let valid = Scratch::new();
    valid.write("config.toml", "default_layout = \"default\"\n");
    let app = router(
        AppState::new("test", 7355)
            .with_layouts_directory(empty.path.clone())
            .with_config_directory(valid.path.clone()),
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
        Path::new(&empty.path).join("default.json").is_file(),
        "the shadowing layout is saved, not refused"
    );
    let logs = captured.text();
    assert_eq!(logs.matches("WARN").count(), 1, "{logs}");
    assert!(logs.contains("tapa el integrado"), "{logs}");

    drop(guard);
}
