use std::convert::Infallible;

use axum::response::{IntoResponseParts, ResponseParts};
use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    http::{Body, File, IntoResponse, Json, Response, StatusCode},
    support::facades::Route,
    testing::TestApp,
};
use serde_json::json;

struct ClearExtensions;
impl IntoResponseParts for ClearExtensions {
    type Error = Infallible;

    fn into_response_parts(self, mut parts: ResponseParts) -> Result<ResponseParts, Self::Error> {
        parts.extensions_mut().clear();
        parts
            .headers_mut()
            .insert("x-cleared", http::HeaderValue::from_static("yes"));
        Ok(parts)
    }
}

#[tokio::test]
async fn response_tuples_reuse_native_parts_and_original_response_state() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/queued", || {
                (StatusCode::ACCEPTED, [("x-result", "queued")], Json([1, 2]))
            })?;
            Route::get("/repeated", || {
                let mut parts = http::HeaderMap::new();
                parts.append("x-choice", http::HeaderValue::from_static("first"));
                parts.append("x-choice", http::HeaderValue::from_static("second"));
                (parts, "choices")
            })?;
            Route::get("/view", || {
                let template = http::Response::builder()
                    .status(203)
                    .header("x-template", "yes")
                    .body(())
                    .unwrap();
                (template, openrust::view::view("preview", ()))
            })?;
            Route::get("/file", || {
                (
                    StatusCode::ACCEPTED,
                    [("x-result", "file")],
                    File::new("sample.txt"),
                )
            })?;
            Route::get("/invalid", || {
                (StatusCode::ACCEPTED, [("bad name", "discard")], "original")
            })?;
            Ok(())
        }))
    })
    .unwrap();
    let root = app.app().base_path();
    let views = root.join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(views.join("preview.blade.html"), "<b>Ready</b>").unwrap();
    std::fs::write(root.join("sample.txt"), b"0123456789").unwrap();

    app.get("/api/queued")
        .await
        .unwrap()
        .assert_status(202)
        .assert_header("x-result", "queued")
        .assert_json_exact(json!([1, 2]));
    let repeated = app.get("/api/repeated").await.unwrap();
    let values: Vec<_> = repeated.headers().get_all("x-choice").iter().collect();
    assert_eq!(values.len(), 2);
    assert_eq!(values[0], "first");
    assert_eq!(values[1], "second");
    app.get("/api/view")
        .await
        .unwrap()
        .assert_status(203)
        .assert_header("x-template", "yes")
        .assert_content("<b>Ready</b>");
    app.call(
        http::Request::get("/api/file")
            .header("range", "bytes=2-4")
            .body(Body::empty())
            .unwrap(),
    )
    .await
    .unwrap()
    .assert_status(206)
    .assert_header("x-result", "file")
    .assert_content("234");
    let invalid = app.get("/api/invalid").await.unwrap();
    invalid.assert_status(500);
    assert!(!invalid.text().contains("original"));
}

#[test]
fn native_parts_can_clear_extensions_without_losing_buffered_content() {
    let original = Response::new("retained");
    let response = (ClearExtensions, (original,)).into_response();
    assert_eq!(response.headers()["x-cleared"], "yes");
    assert_eq!(response.get_content().unwrap().as_ref(), b"retained");
    let max_arity = Response::new((
        StatusCode::ACCEPTED,
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        (),
        "max",
    ));
    assert_eq!(max_arity.status(), StatusCode::ACCEPTED);
    assert_eq!(max_arity.get_content().unwrap().as_ref(), b"max");
}
