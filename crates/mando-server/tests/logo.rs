//! The project mark: one file, served tight, referenced by the panel.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_server::{AppState, router};
use tower::ServiceExt;

async fn fetch(path: &str) -> (StatusCode, String, Vec<u8>) {
    let app = router(AppState::new("test", 7355));
    let request = Request::builder().uri(path).body(Body::empty()).unwrap();
    let response = app.oneshot(request).await.unwrap();
    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let body = axum::body::to_bytes(response.into_body(), 512 * 1024)
        .await
        .unwrap()
        .to_vec();
    (status, content_type, body)
}

#[tokio::test]
async fn the_logo_is_served_as_svg_with_no_room_around_the_ink() {
    // Red if the artwork is replaced by something exported from an editor again:
    // the viewBox is the measured bounding box of the ink, so any padding shows up
    // here as a different number.
    let (status, content_type, body) = fetch("/logo.svg").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type, "image/svg+xml");

    let svg = String::from_utf8(body).unwrap();
    assert!(
        svg.trim_start().starts_with("<svg"),
        "not an svg: {svg:.80}"
    );
    assert!(
        svg.contains(r#"viewBox="3947 728 6505 7938""#),
        "the viewBox must be the ink box, or the mark carries empty margins"
    );
    assert!(
        !svg.contains("transform=\"matrix"),
        "editor transform left in the file: it shifts the mark inside its box"
    );
    assert!(
        svg.contains(r#"aria-label="Mando""#),
        "the mark needs a name when it stands alone"
    );
}

#[tokio::test]
async fn the_panel_shows_the_mark_and_uses_it_as_its_icon() {
    // Red if the header loses the logo or the tab stops being identified by it.
    let (status, _, body) = fetch("/admin").await;
    assert_eq!(status, StatusCode::OK);
    let page = String::from_utf8(body).unwrap();

    assert!(
        page.contains(r#"<img src="/logo.svg""#),
        "the header must show the mark"
    );
    assert!(
        page.contains(r#"rel="icon""#) && page.contains(r#"href="/logo.svg""#),
        "the tab icon should be the same mark"
    );
}
