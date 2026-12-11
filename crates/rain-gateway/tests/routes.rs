//! Route tests run against an in-memory database; no network, no files.

use axum::{
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use rain_gateway::{AppState, router};
use tower::ServiceExt;

async fn app() -> axum::Router {
    let db = rain_store::connect_in_memory().await.expect("in-memory db");
    router(AppState::new(db))
}

async fn get(path: &str) -> (StatusCode, Option<String>, String) {
    let response = app()
        .await
        .oneshot(Request::get(path).body(Body::empty()).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (
        status,
        content_type,
        String::from_utf8_lossy(&bytes).into_owned(),
    )
}

#[tokio::test]
async fn home_page_renders() {
    let (status, content_type, body) = get("/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(content_type.unwrap_or_default().starts_with("text/html"));
    assert!(body.contains("r<span class=\"ai\">AI</span>n"));
    assert!(body.contains("Recursive"));
    assert!(body.contains("/static/app.css"));
}

#[tokio::test]
async fn health_reports_ok_with_a_database() {
    let (status, _, body) = get("/healthz").await;
    assert_eq!(status, StatusCode::OK);
    let json: serde_json::Value = serde_json::from_str(&body).expect("json body");
    assert_eq!(json["status"], "ok");
    assert_eq!(json["database"], "ok");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
}

#[tokio::test]
async fn health_reports_degraded_when_the_database_is_gone() {
    let db = rain_store::connect_in_memory().await.expect("in-memory db");
    db.close().await;
    let response = router(AppState::new(db))
        .oneshot(
            Request::get("/healthz")
                .body(Body::empty())
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn stylesheet_is_served() {
    let (status, content_type, body) = get("/static/app.css").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(content_type.as_deref(), Some("text/css; charset=utf-8"));
    assert!(body.contains(":root"));
}

#[tokio::test]
async fn script_is_served() {
    let (status, content_type, body) = get("/static/app.js").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        content_type.as_deref(),
        Some("text/javascript; charset=utf-8")
    );
    assert!(body.contains("prefers-reduced-motion"));
}

#[tokio::test]
async fn home_page_works_without_javascript() {
    let (_, _, body) = get("/").await;
    // The demo's finished run is in the HTML itself; JS only animates it.
    assert!(body.contains("data-demo"));
    assert!(body.contains("Approve"));
    assert!(body.contains("Private by default"));
}

#[tokio::test]
async fn web_pages_carry_no_author_name() {
    // The author is credited in the README and on GitHub only.
    for path in ["/", "/no-such-page"] {
        let (_, _, body) = get(path).await;
        assert!(
            !body.to_lowercase().contains("nani"),
            "{path} names the author"
        );
    }
}

#[tokio::test]
async fn unknown_paths_get_the_not_found_page() {
    let (status, _, body) = get("/no-such-page").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body.contains("Page not found"));
}
