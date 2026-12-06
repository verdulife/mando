//! `GET`, `POST` and `DELETE /api/layouts`, and the read route by id.
//!
//! `web/components/mando-gamepad.js` fetches `/api/layouts/{id}` while it renders,
//! `web/admin.html` lists `/api/layouts`, and `web/layout-builder.js` saves with
//! `POST /api/layouts`, so these routes are what make the copied frontend work
//! unchanged. Every write test pins the user directory with
//! [`AppState::with_layouts_directory`], so nothing lands in the real data
//! directory of whoever runs the suite.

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

async fn send(app: &axum::Router, method: &str, path: &str, body: Option<&str>) -> Reply {
    let mut request = Request::builder().method(method).uri(path);
    if body.is_some() {
        request = request.header("content-type", "application/json");
    }
    let request = request
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_owned())))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();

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

async fn get(path: &str) -> Reply {
    send(&router(AppState::new("test", 7355)), "GET", path, None).await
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

/// A router whose user layouts live in `directory`, so a write never lands in the
/// real data directory.
fn app_with_layouts(directory: &Path) -> axum::Router {
    router(AppState::new("test", 7355).with_layouts_directory(directory.to_path_buf()))
}

#[tokio::test]
async fn a_saved_layout_is_listed_served_and_deleted() {
    // Red before `POST`/`DELETE /api/layouts` existed: the routes answered
    // `405 METHOD_NOT_ALLOWED`. Nothing else is needed to see it, the request is
    // the frontend's own (`web/layout-builder.js`).
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);
    let body = r#"{"id":"mi-layout","name":"Mi Layout","areas":["60px 1fr","1fr"]}"#;

    let saved = send(&app, "POST", "/api/layouts", Some(body)).await;
    assert_eq!(saved.status, StatusCode::CREATED);
    assert_eq!(saved.json()["id"], "mi-layout");

    // On disk, in the user directory, exactly as the renderer parses it.
    assert!(scratch.path.join("mi-layout.json").is_file());

    let catalogue = send(&app, "GET", "/api/layouts", None).await.json();
    let entry = catalogue
        .as_array()
        .expect("an array of layouts")
        .iter()
        .find(|entry| entry["id"] == "mi-layout")
        .cloned()
        .expect("the saved layout in the catalogue");
    assert_eq!(entry["name"], "Mi Layout");

    let served = send(&app, "GET", "/api/layouts/mi-layout", None).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(
        served.json()["areas"],
        serde_json::json!(["60px 1fr", "1fr"])
    );

    let deleted = send(&app, "DELETE", "/api/layouts/mi-layout", None).await;
    assert_eq!(deleted.status, StatusCode::OK);
    assert!(!scratch.path.join("mi-layout.json").exists());

    assert_eq!(
        send(&app, "GET", "/api/layouts/mi-layout", None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    let catalogue = send(&app, "GET", "/api/layouts", None).await.json();
    assert!(
        !catalogue
            .as_array()
            .expect("an array of layouts")
            .iter()
            .any(|entry| entry["id"] == "mi-layout"),
        "a deleted layout leaves the catalogue"
    );
}

#[tokio::test]
async fn invalid_ids_missing_fields_and_unknown_layouts_are_rejected() {
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);

    for body in [
        // A traversal attempt must never become a path.
        r#"{"id":"../Cargo.toml","name":"x","areas":[]}"#,
        r#"{"id":"..%2fCargo.toml","name":"x","areas":[]}"#,
        r#"{"id":"Mayusculas","name":"x","areas":[]}"#,
        r#"{"id":"","name":"x","areas":[]}"#,
        // Required fields, one at a time.
        r#"{"name":"x","areas":[]}"#,
        r#"{"id":"ok","areas":[]}"#,
        r#"{"id":"ok","name":"x"}"#,
        // Not even JSON.
        "not json",
    ] {
        let reply = send(&app, "POST", "/api/layouts", Some(body)).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{body}");
        assert!(reply.json()["error"].is_string(), "{body}");
    }
    assert!(!scratch.path.join("../Cargo.toml.json").exists());

    // An unknown layout is a `404` on both the read and the delete route.
    assert_eq!(
        send(&app, "DELETE", "/api/layouts/does-not-exist", None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&app, "DELETE", "/api/layouts/does-not-exist", None)
            .await
            .json(),
        serde_json::json!({ "error": "Layout no encontrado" })
    );

    // Deleting with an id that could traverse is a `400`, and the file outside the
    // directory is still there.
    for path in [
        "/api/layouts/..%2f..%2fCargo.toml",
        "/api/layouts/..%2fCargo.toml",
    ] {
        let reply = send(&app, "DELETE", path, None).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{path}");
    }
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml");
    assert!(
        std::fs::read_to_string(&workspace)
            .expect("the workspace manifest")
            .contains("[workspace]"),
        "a traversal attempt must never delete a file outside the layouts directory"
    );
}

#[tokio::test]
async fn deleting_an_embedded_layout_is_a_404_and_leaves_it_served() {
    // Red while `DELETE` looks the layout up in the catalogue instead of the user
    // directory: the embedded layout would be answered `200` (or worse, removed).
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);

    let deleted = send(&app, "DELETE", "/api/layouts/default", None).await;
    assert_eq!(deleted.status, StatusCode::NOT_FOUND);

    let served = send(&app, "GET", "/api/layouts/default", None).await;
    assert_eq!(served.status, StatusCode::OK);
    assert_eq!(served.json()["id"], "default");
    assert!(served.json()["areas"].is_array());
}

#[tokio::test]
async fn a_user_layout_that_shadows_a_builtin_one_is_served_and_deletable() {
    let scratch = Scratch::new();
    let app = app_with_layouts(&scratch.path);

    assert_eq!(
        send(
            &app,
            "POST",
            "/api/layouts",
            Some(r#"{"id":"default","name":"Propio","areas":["1fr"]}"#),
        )
        .await
        .status,
        StatusCode::CREATED
    );

    let served = send(&app, "GET", "/api/layouts/default", None).await;
    assert_eq!(served.json()["name"], "Propio");
    // The catalogue still advertises the built-in name, as it did before T10.
    let catalogue = send(&app, "GET", "/api/layouts", None).await.json();
    let default = catalogue
        .as_array()
        .expect("an array of layouts")
        .iter()
        .find(|entry| entry["id"] == "default")
        .cloned()
        .expect("the default layout");
    assert_eq!(default["name"], "Xbox");

    // Deleting the shadow restores the built-in one: it was never the file that
    // was embedded.
    assert_eq!(
        send(&app, "DELETE", "/api/layouts/default", None)
            .await
            .status,
        StatusCode::OK
    );
    let restored = send(&app, "GET", "/api/layouts/default", None).await;
    assert_eq!(restored.json()["name"], "Xbox");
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
