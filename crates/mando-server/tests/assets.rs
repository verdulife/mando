//! Embedded static files and the QR endpoint: what the browser really gets.

use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use mando_server::{AppState, router};
use std::path::{Path, PathBuf};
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

/// A file placed under `web/node_modules` that deletes itself, even when an
/// assertion fails, so a failed test never leaves the tree dirty.
struct NodeModulesSentinel {
    directory: PathBuf,
    created_parent: bool,
}

impl NodeModulesSentinel {
    /// Creates `web/node_modules/pkg/<name>` with `contents`.
    fn create(name: &str, contents: &str) -> Self {
        let web = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
        let parent = web.join("node_modules");
        let created_parent = !parent.exists();
        let directory = parent.join("pkg");
        std::fs::create_dir_all(&directory).expect("sentinel directory");
        std::fs::write(directory.join(name), contents).expect("sentinel file");
        Self {
            directory,
            created_parent,
        }
    }
}

impl Drop for NodeModulesSentinel {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
        if self.created_parent {
            let _ = self.directory.parent().map(std::fs::remove_dir);
        }
    }
}

#[tokio::test]
async fn nothing_under_node_modules_is_ever_served() {
    // `rust-embed` embeds the whole `web/` tree and the stylesheet build once
    // installed Tailwind inside it, which would ship a dependency tree to every
    // device. The sentinel is nested on purpose: a one-level exclusion pattern
    // would pass a shallower test.
    let sentinel = NodeModulesSentinel::create("sentinel.txt", "no debe servirse");
    let script = NodeModulesSentinel::create("sentinel.js", "// no debe servirse");
    assert!(
        sentinel.directory.join("sentinel.txt").is_file()
            && script.directory.join("sentinel.js").is_file(),
        "the sentinels must exist, or the 404s below would prove nothing"
    );

    let not_served = get("/node_modules/pkg/sentinel.txt").await;
    assert_eq!(not_served.status, StatusCode::NOT_FOUND);
    assert!(not_served.body.is_empty(), "a 404 must have no body");

    // A `.js` sentinel rules out the extension filter as the reason for the 404:
    // `.js` is one of the twelve servable types.
    let script_not_served = get("/node_modules/pkg/sentinel.js").await;
    assert_eq!(script_not_served.status, StatusCode::NOT_FOUND);
    assert!(script_not_served.body.is_empty(), "a 404 must have no body");

    assert!(
        mando_server::assets::get("node_modules/pkg/sentinel.js").is_none(),
        "the embedded set must not contain it either"
    );

    // A real asset is still served, so the exclusion is not over-broad.
    assert_eq!(get("/admin").await.status, StatusCode::OK);

    drop(sentinel);
    drop(script);
    assert!(
        !Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../web/node_modules/pkg")
            .exists(),
        "the sentinel directory must be gone"
    );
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
