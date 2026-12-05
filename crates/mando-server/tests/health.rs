//! `/health` contract: the endpoint the installer and `mando doctor` rely on.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use mando_server::{AppState, router};
use serde_json::Value;
use tower::ServiceExt;

async fn get(path: &str) -> (StatusCode, Vec<u8>) {
    let app = router(AppState::new("9.9.9", 7355));
    let response = app
        .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 64 * 1024)
        .await
        .unwrap()
        .to_vec();
    (status, body)
}

#[tokio::test]
async fn health_reports_ok_with_version_and_port() {
    let (status, body) = get("/health").await;
    assert_eq!(status, StatusCode::OK);

    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], "9.9.9");
    assert_eq!(json["port"], 7355);
    assert_eq!(json["protocol"], 1);
}

#[tokio::test]
async fn api_status_is_an_alias_of_health() {
    let (status, body) = get("/api/status").await;
    assert_eq!(status, StatusCode::OK);
    let json: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
}

#[tokio::test]
async fn unknown_route_is_not_found() {
    let (status, _) = get("/api/does-not-exist").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
