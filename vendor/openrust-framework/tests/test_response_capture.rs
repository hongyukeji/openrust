use openrust::{
    foundation::configuration::Routing,
    http::{Body, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::Route,
    testing::{ResponseCaptureOptions, TestApp},
};
use std::{
    convert::Infallible,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

fn sized(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let size: usize = request.route("size").unwrap().parse().unwrap();
        Ok(Response::new((
            StatusCode::OK,
            Body::from(vec![b'x'; size]),
        )))
    })
}
static DROPPED: AtomicBool = AtomicBool::new(false);
struct DropProbe;
impl Drop for DropProbe {
    fn drop(&mut self) {
        DROPPED.store(true, Ordering::SeqCst);
    }
}
fn pending(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let guard = DropProbe;
        let body = Body::from_stream(futures_util::stream::once(async move {
            let _guard = guard;
            std::future::pending::<()>().await;
            Ok::<_, Infallible>(axum::body::Bytes::new())
        }));
        Ok(Response::new((StatusCode::OK, body)))
    })
}
fn delayed(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Ok(Response::new((
            StatusCode::OK,
            Body::from_stream(futures_util::stream::once(async {
                tokio::time::sleep(Duration::from_millis(5200)).await;
                Ok::<_, Infallible>(axum::body::Bytes::from_static(b"done"))
            })),
        )))
    })
}
fn app() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    serde_json::json!({"locale": "en", "fallback_locale": "en"}),
                )]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/size/{size}", sized)?;
                Route::get("/pending", pending)?;
                Route::get("/broken", broken_stream)?;
                Route::get("/delayed", delayed)?;
                Ok(())
            }))
    })
    .unwrap()
}

#[tokio::test]
async fn capture_limit_is_configurable_at_runtime_and_isolated_per_app() {
    let mut first = app();
    let mut second = app();
    first.get("/size/1048576").await.unwrap().assert_ok();
    assert!(first.get("/size/1048577").await.is_err());
    first.with_response_capture(ResponseCaptureOptions {
        max_bytes: 2 * 1024 * 1024,
        ..Default::default()
    });
    let response = first.get("/size/1048577").await.unwrap();
    assert_eq!(response.body().len(), 1048577);
    assert!(second.get("/size/1048577").await.is_err());
    first.with_response_capture(ResponseCaptureOptions {
        max_bytes: 0,
        ..Default::default()
    });
    first.get("/size/0").await.unwrap().assert_content("");
    assert!(first.get("/size/1").await.is_err());
}

#[tokio::test]
async fn capture_timeout_cancels_infinite_stream_and_does_not_poison_later_requests() {
    DROPPED.store(false, Ordering::SeqCst);
    let mut app = app();
    app.with_response_capture(ResponseCaptureOptions {
        timeout: Duration::from_millis(20),
        ..Default::default()
    });
    assert!(app.get("/pending").await.is_err());
    assert!(DROPPED.load(Ordering::SeqCst));
    app.get("/size/1").await.unwrap().assert_content("x");
}

#[tokio::test]
async fn long_finite_stream_can_exceed_default_timeout_when_explicitly_configured() {
    let mut app = app();
    assert!(app.get("/delayed").await.is_err());
    app.with_response_capture(ResponseCaptureOptions {
        timeout: Duration::from_secs(7),
        ..Default::default()
    });
    app.get("/delayed").await.unwrap().assert_content("done");
}

fn broken_stream() -> Response {
    Response::stream(
        StatusCode::OK,
        futures_util::stream::iter([
            Ok("id,name\n"),
            Err(std::io::Error::other("导出流读取失败")),
            Ok("unused"),
        ]),
    )
}

#[tokio::test]
async fn body_failure_preserves_partial_content_and_requires_an_assertion() {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    let mut app = app();
    assert!(app.get("/broken").await.is_err());
    app.with_body_failure_capture(true);

    let response = app.get("/broken").await.unwrap();
    response
        .assert_ok()
        .assert_body_failed()
        .assert_content("id,name\n");
    drop(response);

    let response = app.get("/broken").await.unwrap();
    let failure = catch_unwind(AssertUnwindSafe(|| drop(response))).unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains("assert_body_failed") && message.contains("导出流读取失败"));

    let complete = app.get("/size/2").await.unwrap();
    assert!(catch_unwind(AssertUnwindSafe(|| complete.assert_body_failed())).is_err());

    let response = app.get("/broken").await.unwrap();
    let earlier_failure = catch_unwind(AssertUnwindSafe(move || {
        let _response = response;
        panic!("original test failure");
    }))
    .unwrap_err();
    assert_eq!(
        earlier_failure.downcast_ref::<&str>(),
        Some(&"original test failure")
    );

    app.with_body_failure_capture(false);
    assert!(app.get("/broken").await.is_err());
}

#[tokio::test]
async fn opted_in_capture_still_enforces_size_timeout_and_app_isolation() {
    let mut app = app();
    let mut other = self::app();
    app.with_body_failure_capture(true)
        .with_response_capture(ResponseCaptureOptions {
            max_bytes: 8,
            timeout: Duration::from_millis(40),
        });
    app.get("/broken")
        .await
        .unwrap()
        .assert_body_failed()
        .assert_content("id,name\n");
    assert!(app.get("/size/9").await.is_err());
    assert!(app.get("/pending").await.is_err());
    assert!(other.get("/broken").await.is_err());
    app.get("/size/8").await.unwrap().assert_content("xxxxxxxx");
}
