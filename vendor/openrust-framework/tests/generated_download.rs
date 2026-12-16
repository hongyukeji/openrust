use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    foundation::configuration::{ReportDecision, Routing},
    http::{Download, StatusCode},
    stream,
    support::facades::{Config, Route},
    testing::TestApp,
};

#[derive(Debug)]
struct FixtureInterruption;

impl std::fmt::Display for FixtureInterruption {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("fixture rows interrupted")
    }
}

impl std::error::Error for FixtureInterruption {}

#[tokio::test]
async fn download_constructors_deliver_bytes_headers_and_a_single_stream_error() {
    let reports = Arc::new(AtomicUsize::new(0));
    let observed = reports.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    serde_json::json!({"env":"testing","locale":"en","name":"download fixture"}),
                )]
                .into())
            })
            .with_exceptions(move |exceptions| {
                exceptions.report::<FixtureInterruption>(move |error| {
                    assert_eq!(error.to_string(), "fixture rows interrupted");
                    assert_eq!(
                        Config::get("app.name").unwrap(),
                        Some(serde_json::json!("download fixture")),
                    );
                    observed.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Stop
                });
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/download", || async {
                    Download::new("Résumé.csv", "id\n42\n").with_header("cache-control", "no-store")
                })?;
                Route::get("/stream", || async {
                    Download::stream("numbers.bin", stream::iter(["one", "two"]))
                        .content_type("text/csv")
                })?;
                Route::get("/failed", || async {
                    Download::try_stream(
                        "partial.csv",
                        stream::iter([Ok("before\n"), Err(FixtureInterruption), Ok("after\n")]),
                    )
                })?;
                Route::get("/bad-header", || async {
                    Download::new("ok.csv", "unsent").content_type("bad\r\nheader")
                })?;
                Ok(())
            }))
    })
    .unwrap();

    app.get("/api/download")
        .await
        .unwrap()
        .assert_ok()
        .assert_download("Résumé.csv")
        .assert_header(
            "content-disposition",
            r#"attachment; filename="Resume.csv"; filename*=UTF-8''R%C3%A9sum%C3%A9.csv"#,
        )
        .assert_header("content-type", "text/csv")
        .assert_header("cache-control", "no-store")
        .assert_content("id\n42\n");

    app.get("/api/stream")
        .await
        .unwrap()
        .assert_ok()
        .assert_streamed()
        .assert_download("numbers.bin")
        .assert_header(
            "content-disposition",
            r#"attachment; filename="numbers.bin""#,
        )
        .assert_header("content-type", "text/csv")
        .assert_content("onetwo");

    app.with_body_failure_capture(true)
        .get("/api/failed")
        .await
        .unwrap()
        .assert_ok()
        .assert_streamed()
        .assert_content("before\n")
        .assert_body_failed();
    assert_eq!(reports.load(Ordering::Relaxed), 1);
    app.get("/api/bad-header")
        .await
        .unwrap()
        .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn stream_module_reexports_the_native_traits_helpers_and_macros() {
    use openrust::stream::{BoxStream, Stream, StreamExt as _, TryStreamExt as _};

    fn sequence(source: impl Stream<Item = u8> + Send + 'static) -> BoxStream<'static, u8> {
        source.boxed()
    }

    let values = sequence(
        stream::empty()
            .chain(stream::once(async { 1 }))
            .chain(stream::stream! { yield 2; }),
    )
    .collect::<Vec<_>>()
    .await;
    assert_eq!(values, [1, 2]);

    let values: Result<Vec<u8>, FixtureInterruption> = stream::try_stream! {
        yield 3;
    }
    .try_collect()
    .await;
    assert_eq!(values.unwrap(), [3]);
}
