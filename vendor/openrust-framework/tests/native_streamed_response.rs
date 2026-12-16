use std::{
    error::Error as _,
    io,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

use openrust::{
    foundation::configuration::{ReportDecision, Routing},
    http::{ClientGone, HttpError, Response, StatusCode, Streamed, sse::EventStream},
    stream,
    support::facades::{Route, Url},
    testing::TestApp,
};
use tracing::{
    Event, Metadata, Subscriber,
    span::{Attributes, Id, Record},
};
use tracing_core::span::Current;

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
            .with_route_files(Routing::default().api(|| {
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

#[tokio::test]
async fn both_channel_producers_inherit_the_response_span() {
    #[derive(Default)]
    struct StreamSubscriber {
        metadata: OnceLock<&'static Metadata<'static>>,
        depth: AtomicUsize,
    }

    impl Subscriber for StreamSubscriber {
        fn enabled(&self, metadata: &Metadata<'_>) -> bool {
            metadata.target() == "test_channel_scope"
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            self.metadata.get_or_init(|| attributes.metadata());
            Id::from_u64(1)
        }

        fn record(&self, _: &Id, _: &Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}

        fn enter(&self, _: &Id) {
            self.depth.fetch_add(1, Ordering::Relaxed);
        }

        fn exit(&self, _: &Id) {
            self.depth.fetch_sub(1, Ordering::Relaxed);
        }

        fn current_span(&self) -> Current {
            if self.depth.load(Ordering::Relaxed) > 0
                && let Some(metadata) = self.metadata.get()
            {
                Current::new(Id::from_u64(1), metadata)
            } else {
                Current::none()
            }
        }
    }

    fn span_name() -> &'static str {
        tracing::Span::current().metadata().unwrap().name()
    }

    let _subscriber = tracing::subscriber::set_default(StreamSubscriber::default());
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/span-bytes", || {
                tracing::info_span!(target: "test_channel_scope", "response").in_scope(|| {
                    Response::new(Streamed::channel(async |sender| {
                        tokio::task::yield_now().await;
                        sender.send(span_name()).await
                    }))
                })
            })?;
            Route::get("/span-events", || {
                tracing::info_span!(target: "test_channel_scope", "response").in_scope(|| {
                    Response::new(
                        EventStream::channel(async |sender| {
                            tokio::task::yield_now().await;
                            sender.send(span_name()).await
                        })
                        .without_end_event(),
                    )
                })
            })?;
            Ok(())
        }))
    })
    .unwrap();
    app.get("/api/span-bytes")
        .await
        .unwrap()
        .assert_content("response");
    app.get("/api/span-events")
        .await
        .unwrap()
        .assert_content("event: update\ndata: response\n\n");
}
