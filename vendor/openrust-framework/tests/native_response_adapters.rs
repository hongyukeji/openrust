use std::{borrow::Cow, convert::Infallible};

use axum::response::sse::Event;
use bytes::BytesMut;
use openrust::{
    foundation::configuration::Routing,
    http::{Html, Json, Response},
    support::facades::Route,
    testing::TestApp,
};
use serde_json::json;

#[tokio::test]
async fn routed_text_and_byte_values_use_their_native_media_types() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/text", || "<b>literal</b>")?;
            Route::get("/string", || String::from("<b>literal</b>"))?;
            Route::get("/box-text", || "<b>literal</b>".to_owned().into_boxed_str())?;
            Route::get("/cow-text", || Cow::Borrowed("<b>literal</b>"))?;
            Route::get("/markup", || Html::raw("<b>literal</b>"))?;
            Route::get("/vector", || vec![0_u8, 255])?;
            Route::get("/array", || [0_u8, 255])?;
            Route::get("/slice", || &b"\x00\xff"[..])?;
            Route::get("/array-ref", || b"\x00\xff")?;
            Route::get("/box-bytes", || vec![0_u8, 255].into_boxed_slice())?;
            Route::get("/cow-bytes", || Cow::Borrowed(&b"\x00\xff"[..]))?;
            Route::get("/bytes-mut", || BytesMut::from(&b"\x00\xff"[..]))?;
            Route::get("/json", || Json(vec![0_u8, 255]))?;
            Route::get("/headers", || [("x-result", "ready")])?;
            Route::get("/invalid-header", || [("invalid name", "discard")])?;
            Ok(())
        }))
    })
    .unwrap();

    for route in ["text", "string", "box-text", "cow-text"] {
        app.get(&format!("/api/{route}"))
            .await
            .unwrap()
            .assert_header("content-type", "text/plain; charset=utf-8")
            .assert_content("<b>literal</b>");
    }
    app.get("/api/markup")
        .await
        .unwrap()
        .assert_header("content-type", "text/html; charset=utf-8")
        .assert_content("<b>literal</b>");
    for route in [
        "vector",
        "array",
        "slice",
        "array-ref",
        "box-bytes",
        "cow-bytes",
        "bytes-mut",
    ] {
        app.get(&format!("/api/{route}"))
            .await
            .unwrap()
            .assert_header("content-type", "application/octet-stream")
            .assert_content([0, 255]);
    }
    app.get("/api/json")
        .await
        .unwrap()
        .assert_json_exact(json!([0, 255]));
    app.get("/api/headers")
        .await
        .unwrap()
        .assert_header("x-result", "ready")
        .assert_content("");
    app.get("/api/invalid-header")
        .await
        .unwrap()
        .assert_status(500);
    assert_eq!(
        Response::new("cached").get_content().unwrap().as_ref(),
        b"cached"
    );
}

#[tokio::test]
async fn axum_wrappers_preserve_their_own_response_protocols() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/axum/json", || axum::Json(json!({"ready":true})))?;
            Route::get("/axum/form", || axum::Form([("name", "A B")]))?;
            Route::get("/axum/html", || axum::response::Html("<i>ready</i>"))?;
            Route::get("/axum/redirect", || {
                axum::response::Redirect::to("/api/axum/json")
            })?;
            Route::get("/axum/events", || {
                axum::response::Sse::new(futures_util::stream::iter([Ok::<_, Infallible>(
                    Event::default().data("ready"),
                )]))
            })?;
            Ok(())
        }))
    })
    .unwrap();

    app.get("/api/axum/json")
        .await
        .unwrap()
        .assert_json_exact(json!({"ready":true}));
    app.get("/api/axum/form")
        .await
        .unwrap()
        .assert_header("content-type", "application/x-www-form-urlencoded")
        .assert_content("name=A+B");
    app.get("/api/axum/html")
        .await
        .unwrap()
        .assert_header("content-type", "text/html; charset=utf-8")
        .assert_content("<i>ready</i>");
    app.get("/api/axum/redirect")
        .await
        .unwrap()
        .assert_status(303)
        .assert_header("location", "/api/axum/json");
    app.get("/api/axum/events")
        .await
        .unwrap()
        .assert_header("content-type", "text/event-stream")
        .assert_content("data: ready\n\n");
}
