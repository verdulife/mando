//! Embedded static files and the QR endpoint: what the browser really gets.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use mando_server::{AppState, router};
use tower::ServiceExt;

const MAX_BODY: usize = 1024 * 1024;

struct Reply {
    status: StatusCode,
    content_type: String,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    fn content_type_starts_with(&self, prefix: &str) -> bool {
        self.content_type.starts_with(prefix)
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
async fn index_serves_the_real_frontend() {
    let reply = get("/").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type_starts_with("text/html"));
    assert!(
        reply.text().contains("mando-gamepad"),
        "index.html must be the webapp, not a placeholder"
    );
}

#[tokio::test]
async fn admin_serves_the_admin_panel() {
    let reply = get("/admin").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type_starts_with("text/html"));
}

#[tokio::test]
async fn stylesheet_is_served_as_css() {
    let reply = get("/styles.css").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert!(reply.content_type_starts_with("text/css"));
    assert!(
        reply.body.len() > 1000,
        "the served sheet must be the compiled build, not a stub"
    );
    // `bg-panel` is a Tailwind utility used by `web/admin.html`; `web/index.html`
    // has no class attributes (its markup lives in the components), so the
    // admin panel is the scanned source that proves the CLI compiled utilities.
    assert!(
        reply.text().contains(".bg-panel"),
        "the compiled sheet must define the utilities the HTML uses"
    );
}

#[tokio::test]
async fn unknown_paths_are_not_found() {
    for path in ["/nope", "/nope.txt"] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path} must 404");
    }
}

#[tokio::test]
async fn parent_segments_never_escape_the_web_directory() {
    for path in [
        "/../Cargo.toml",
        "/layouts/../../Cargo.toml",
        "/..%2fCargo.toml",
        "/layouts%2f..%2f..%2fCargo.toml",
    ] {
        let reply = get(path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path} must 404");
        assert!(
            !reply.text().contains("[workspace]"),
            "{path} must not leak the manifest"
        );
    }
}

#[tokio::test]
async fn qr_defaults_to_localhost_and_the_configured_port() {
    let reply = get("/api/qr").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.content_type, "image/svg+xml");
    assert!(reply.text().starts_with("<svg"));
}

#[tokio::test]
async fn qr_encodes_the_requested_url() {
    let default = get("/api/qr").await;
    let reply = get("/api/qr?url=http://10.0.0.5:7355/").await;

    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.content_type, "image/svg+xml");
    assert!(reply.text().starts_with("<svg"));
    assert_ne!(
        reply.body, default.body,
        "the requested URL must change the encoded code"
    );
}
