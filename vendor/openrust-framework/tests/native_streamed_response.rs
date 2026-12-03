use std::{
    error::Error as _,
    io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use openrust::{
    foundation::configuration::{ReportDecision, Routing},
    http::{ClientGone, HttpError, Response, StatusCode, Streamed},
    stream,
    support::facades::{Route, Url},
    testing::TestApp,
};

#[tokio::test]
async fn streamed_response_uses_the_request_context_and_reports_single_producer_failure() {
    let reports = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&reports);
    let mut app = TestApp::create(|builder| {
        builder
            .with_exceptions(move |exceptions| {
                exceptions.report::<io::Error>(move |error| {
                    assert!(matches!(
                        error.to_string().as_str(),
                        "producer interrupted" | "流式响应生产者异常：test producer panic"
                    ));
                    observed.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Stop
                });
            })
            .with_routing(Routing::default().api(|| {
                Route::get("/chunks", || Streamed::new(stream::iter(["a", "b"])))?;
                Route::get("/producer", || {
                    Streamed::channel(async |sender| {
                        let current = Url::current().map_err(|source| HttpError::Internal {
                            source: Box::new(source),
                        })?;
                        sender.send(current).await?;
                        sender.send(" complete").await?;
                        Ok(())
                    })
                    .content_type("text/markdown")
                    .with_headers([("cache-control", "no-store")])
                })?;
                Route::get("/failed", || {
                    Streamed::channel(async |sender| {
                        sender.send("partial").await?;
                        Err(io::Error::other("producer interrupted").into())
                    })
                })?;
                Route::get("/panic", || {
                    Streamed::channel(async |sender| {
                        sender.send("panic prefix").await?;
                        panic!("test producer panic");
                    })
                })?;
                Route::get("/closed", || async {
                    let error = HttpError::from(ClientGone);
                    assert!(error.source().unwrap().is::<ClientGone>());
                    Err::<Response, HttpError>(error)
                })?;
                Ok(())
            }))
    })
    .unwrap();

    app.get("/api/chunks")
        .await
        .unwrap()
        .assert_ok()
        .assert_streamed()
        .assert_content("ab")
        .assert_header("content-type", "text/plain; charset=utf-8")
        .assert_header("x-accel-buffering", "no");

    app.get("/api/producer")
        .await
        .unwrap()
        .assert_ok()
        .assert_streamed()
        .assert_see_html("/api/producer complete")
        .assert_header("content-type", "text/markdown")
        .assert_header("cache-control", "no-store");

    app.with_body_failure_capture(true)
        .get("/api/failed")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("partial")
        .assert_body_failed();
    assert_eq!(reports.load(Ordering::Relaxed), 1);
    app.get("/api/panic")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("panic prefix")
        .assert_body_failed();
    assert_eq!(reports.load(Ordering::Relaxed), 2);
    app.get("/api/closed")
        .await
        .unwrap()
        .assert_status(StatusCode::from_u16(499).unwrap());
    assert_eq!(reports.load(Ordering::Relaxed), 2);
}
