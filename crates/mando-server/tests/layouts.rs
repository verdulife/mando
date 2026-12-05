//! `GET /api/layouts` and `GET /api/layouts/{id}`, read-only.
//!
//! `web/components/mando-gamepad.js` fetches `/api/layouts/{id}` while it renders
//! and `web/admin.html` lists `/api/layouts`, so these routes are what make the
//! copied frontend work unchanged. The user directory is the only part that can
//! be asserted here: process-wide environment variables are not touched, so the
//! tests poke the pure directory parameter instead.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use mando_server::{AppState, router};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use tower::ServiceExt;

const MAX_BODY: usize = 256 * 1024;

struct Reply {
    status: StatusCode,
    content_type: String,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).expect("a JSON body")
    }
}

async fn get(path: &str) -> Reply {
    let app = router(AppState::new("test", 7355));
    let response = app
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();

    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let body = axum::body::to_bytes(response.into_body(), MAX_BODY)
        .await
        .unwrap()
        .to_vec();

    Reply {
        status,
        content_type,
        body,
    }
}

#[tokio::test]
async fn layouts_are_listed_with_id_and_name_sorted_by_id() {
    let reply = get("/api/layouts").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type.starts_with("application/json"));
    let layouts = reply.json();
    let entries = layouts.as_array().expect("an array of layouts");
    assert!(
        entries.len() >= 9,
        "the nine built-in layouts must be listed"
    );

    let ids: Vec<&str> = entries
        .iter()
        .map(|entry| entry["id"].as_str().expect("a string id"))
        .collect();
    let mut sorted = ids.clone();
    sorted.sort_unstable();
    assert_eq!(ids, sorted, "the catalogue is ordered by id");

    let default = entries
        .iter()
        .find(|entry| entry["id"] == "default")
        .expect("the default layout");
    assert_eq!(default["name"], "Xbox");
    for entry in entries {
        assert!(entry["id"].is_string(), "{entry}");
        assert!(entry["name"].is_string(), "{entry}");
    }
}

#[tokio::test]
async fn a_layout_is_returned_verbatim() {
    let reply = get("/api/layouts/default").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type.starts_with("application/json"));
    let on_disk =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/layouts/default.json"))
            .expect("the layout file in the tree");
    assert_eq!(reply.body, on_disk, "the raw layout file is served");

    let layout = reply.json();
    assert_eq!(layout["id"], "default");
    assert!(layout["areas"].is_array(), "the renderer needs `areas`");
}

#[tokio::test]
async fn an_unknown_layout_is_a_404_with_a_spanish_error() {
    let reply = get("/api/layouts/does-not-exist").await;

    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert_eq!(
        reply.json(),
        serde_json::json!({ "error": "Layout no encontrado" })
    );
}

#[tokio::test]
async fn layout_ids_can_never_traverse_out_of_the_directory() {
    for path in [
        "/api/layouts/..%2f..%2fCargo.toml",
        "/api/layouts/..%2fCargo.toml",
        "/api/layouts/../Cargo.toml",
        "/api/layouts/%2e%2e%2f%2e%2e%2fCargo.toml",
    ] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path} must 404");
        assert!(
            !reply.text().contains("[workspace]"),
            "{path} must not read outside the layouts directory"
        );
    }
}

#[tokio::test]
async fn writing_and_deleting_layouts_are_not_implemented_yet() {
    // Task T10 owns persistence; the read-only routes must not accept writes.
    let app = router(AppState::new("test", 7355));
    for method in ["POST", "DELETE", "PUT"] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri("/api/layouts")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(
            response.status(),
            StatusCode::METHOD_NOT_ALLOWED,
            "{method} /api/layouts"
        );
    }
}

/// A user layout directory under the system temp directory that cleans itself up.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "mando-layouts-http-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("scratch directory");
        Self { path }
    }

    fn write(&self, name: &str, contents: &str) {
        std::fs::write(self.path.join(name), contents).expect("layout file");
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn the_pure_catalogue_merges_the_user_directory_with_the_embedded_one() {
    // The route handlers read the real user directory, which a test must not
    // create; the merging itself is asserted against a scratch directory, so the
    // red state is the code itself: red while the catalogue takes the content id
    // as the key, which the two last assertions below catch.
    let scratch = Scratch::new();
    scratch.write(
        "custom.json",
        r#"{"id":"custom","name":"Propio","areas":[]}"#,
    );
    // The content id says `default`, the file name does not: the catalogue keys
    // on the file name, because that is what `find` looks up.
    scratch.write(
        "mismatch.json",
        r#"{"id":"default","name":"Secuestrado","areas":[]}"#,
    );
    scratch.write("broken.json", "{ not json");

    let builtin = mando_server::layouts::builtin();
    let merged = mando_server::layouts::list(Some(&scratch.path));

    assert_eq!(merged.len(), builtin.len() + 2);
    assert_eq!(
        merged
            .iter()
            .find(|layout| layout.id == "default")
            .map(|layout| layout.name.as_str()),
        Some("Xbox"),
        "the built-in layout wins over a user file that reuses its id"
    );
    assert!(
        merged
            .iter()
            .any(|layout| layout.id == "custom" && layout.name == "Propio")
    );
    assert!(
        merged
            .iter()
            .any(|layout| layout.id == "mismatch" && layout.name == "Secuestrado"),
        "the file name is the catalogue key, so the content id is not advertised"
    );

    assert_eq!(
        mando_server::layouts::find(Some(&scratch.path), "custom"),
        Some(br#"{"id":"custom","name":"Propio","areas":[]}"#.to_vec())
    );
    assert_eq!(
        mando_server::layouts::find(Some(&scratch.path), "../Cargo.toml"),
        None,
        "an id that could traverse is rejected before touching the disk"
    );
}

#[tokio::test]
async fn a_corrupt_user_override_serves_the_builtin_layout() {
    // The page fetches `/api/layouts/default` while rendering and parses the body
    // as JSON; a corrupt override answered verbatim would break the frontend.
    // The reference body is what the server serves with no override at all, so
    // the test asserts the exact bytes a fallback must produce. Red while `find`
    // serves the user file unvalidated: the comparison would return the corrupt
    // bytes instead.
    let served = get("/api/layouts/default").await;
    assert_eq!(served.status, StatusCode::OK);
    let builtin: Value = served.json();
    assert_eq!(builtin["id"], "default");
    assert!(builtin["areas"].is_array(), "the renderer needs `areas`");

    let scratch = Scratch::new();
    scratch.write("default.json", "{ esto no es un layout");

    assert_eq!(
        mando_server::layouts::find(Some(&scratch.path), "default"),
        Some(served.body.clone()),
        "a corrupt override must fall back to the body the server serves without one"
    );
}
