use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    foundation::configuration::{ReportDecision, Routing},
    http::{JsonStream, StatusCode},
    stream,
    support::facades::Route,
    testing::TestApp,
};
use serde::{Serialize, Serializer};
use serde_json::json;

#[derive(Debug)]
struct SourceFailure;

impl std::fmt::Display for SourceFailure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("JSON rows interrupted")
    }
}
impl std::error::Error for SourceFailure {}

struct FailsToSerialize;

impl Serialize for FailsToSerialize {
    fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
        Err(serde::ser::Error::custom("JSON item could not be encoded"))
    }
}

#[tokio::test]
async fn json_stream_serializes_a_root_or_named_array_and_reports_truncation() {
    let reports = Arc::new(AtomicUsize::new(0));
    let observed = reports.clone();
    let serialization_reports = Arc::new(AtomicUsize::new(0));
    let observed_serialization = serialization_reports.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_exceptions(move |exceptions| {
                exceptions.report::<SourceFailure>(move |_| {
                    observed.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Stop
                });
                exceptions.report::<serde_json::Error>(move |error| {
                    assert_eq!(error.to_string(), "JSON item could not be encoded");
                    observed_serialization.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Stop
                });
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/array", || JsonStream::new(stream::iter([1, 2])))?;
                Route::get("/object", || {
                    JsonStream::new(stream::iter(["Ada", "Lin"]))
                        .key("users")
                        .with_headers([("cache-control", "no-store")])
                })?;
                Route::get("/native-utf8", || {
                    JsonStream::new(stream::iter(["<日/本>"])).key("名/前")
                })?;
                Route::get("/empty", || {
                    JsonStream::new(stream::empty::<u64>()).key("data")
                })?;
                Route::get("/failed", || {
                    JsonStream::try_new(stream::iter([Ok(1), Err(SourceFailure), Ok(2)]))
                })?;
                Route::get("/bad-item", || {
                    JsonStream::new(stream::iter([FailsToSerialize]))
                })?;
                Route::get("/bad-header", || {
                    JsonStream::new(stream::iter([1])).with_header("bad name", "ignored")
                })?;
                Ok(())
            }))
    })
    .unwrap();

    app.get("/api/array")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("content-type", "application/json")
        .assert_streamed()
        .assert_json_exact(json!([1, 2]));
    app.get("/api/object")
        .await
        .unwrap()
        .assert_ok()
        .assert_streamed()
        .assert_header("cache-control", "no-store")
        .assert_json_exact(json!({"users":["Ada","Lin"]}));
    app.get("/api/native-utf8")
        .await
        .unwrap()
        .assert_ok()
        .assert_content(r#"{"名/前":["<日/本>"]}"#);
    app.get("/api/empty")
        .await
        .unwrap()
        .assert_ok()
        .assert_json_exact(json!({"data":[]}));
    app.with_body_failure_capture(true)
        .get("/api/failed")
        .await
        .unwrap()
        .assert_ok()
        .assert_streamed()
        .assert_content("[1")
        .assert_body_failed();
    assert_eq!(reports.load(Ordering::Relaxed), 1);
    app.get("/api/bad-item")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("[")
        .assert_body_failed();
    assert_eq!(serialization_reports.load(Ordering::Relaxed), 1);
    app.get("/api/bad-header")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}
