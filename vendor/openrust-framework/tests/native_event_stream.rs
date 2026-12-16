use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use openrust::{
    contracts::foundation::Application as _,
    foundation::configuration::{ReportDecision, Routing},
    http::{
        Html, Json,
        sse::{Event, EventStream},
    },
    stream,
    support::facades::Route,
    testing::TestApp,
    time::{Timestamp, ToSpan},
    view::{ViewError, view},
};

#[tokio::test]
async fn event_stream_uses_native_keep_alive_and_application_calendar() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().api(|| {
            Route::get("/keep-alive", || {
                EventStream::channel(async |sender| {
                    tokio::time::sleep(std::time::Duration::from_millis(180)).await;
                    sender.send("ready").await
                })
                .keep_alive(25.milliseconds())
            })?;
            Route::get("/calendar-interval", || {
                let response = EventStream::new(stream::iter(["ready"])).keep_alive(1.month());
                let interval = format!("{response:?}");
                response.with_header("x-interval", interval)
            })?;
            Ok(())
        }))
    })
    .unwrap();
    app.app()
        .travel_to("2026-02-01T00:00:00Z".parse::<Timestamp>().unwrap());

    let response = app.get("/api/keep-alive").await.unwrap();
    response.assert_ok().assert_see_html("data: ready\n\n");
    let body = std::str::from_utf8(response.body()).unwrap();
    assert!(body.starts_with(':'));

    app.get("/api/calendar-interval")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("x-interval", "EventStream { keep_alive: 2419200s, .. }");
}

#[tokio::test]
async fn event_stream_delivers_named_frames_and_skips_invalid_events() {
    let failures = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&failures);
    let mut app = TestApp::create(|builder| {
        builder
            .with_exceptions(move |exceptions| {
                exceptions.report::<io::Error>(move |_| {
                    observed.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Stop
                });
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/notices", || {
                    EventStream::new(stream::iter([
                        Event::new("data", Json(["<中文>"])).id("17"),
                        Event::new("in\nvalid", "discarded"),
                        Event::message(Html::raw("<em>raw</em>")),
                        Event::message("empty").id("bad\rid"),
                        Event::new("line", "a\r\nb"),
                    ]))
                    .end_with(Event::new("done", "complete"))
                    .with_header("x-example", "events")
                })?;
                Route::get("/default", || EventStream::new(stream::iter(["ready"])))?;
                Route::get("/silent", || {
                    EventStream::new(stream::iter(["ready"])).without_end_event()
                })?;
                Route::get("/channel", || {
                    EventStream::channel(async |sender| {
                        sender.send(Event::new("ready", "go")).await?;
                        Err(io::Error::other("SSE producer interrupted").into())
                    })
                })?;
                Ok(())
            }))
    })
    .unwrap();

    app.get("/api/notices")
        .await
        .unwrap()
        .assert_ok()
        .assert_streamed()
        .assert_header("content-type", "text/event-stream")
        .assert_header("x-accel-buffering", "no")
        .assert_header("x-example", "events")
        .assert_see_html_in_order(&[
            "event: data\ndata: [\"<中文>\"]\nid: 17\n\n",
            "data: <em>raw</em>\n\n",
            "event: line\ndata: a\ndata: b\n\n",
            "event: done\ndata: complete\n\n",
        ])
        .assert_dont_see_html("discarded");
    assert_eq!(failures.load(Ordering::Relaxed), 2);

    app.get("/api/default")
        .await
        .unwrap()
        .assert_ok()
        .assert_see_html("event: update\ndata: </stream>\n\n");
    app.get("/api/silent")
        .await
        .unwrap()
        .assert_ok()
        .assert_dont_see_html("</stream>");
    app.get("/api/channel")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("event: ready\ndata: go\n\n");
    assert_eq!(failures.load(Ordering::Relaxed), 3);
}

#[tokio::test]
async fn event_stream_renders_view_data_lazily_and_skips_missing_views() {
    let reports = Arc::new(AtomicUsize::new(0));
    let observed = Arc::clone(&reports);
    let mut app = TestApp::create(|builder| {
        builder
            .with_exceptions(move |exceptions| {
                exceptions.report::<ViewError>(move |_| {
                    observed.fetch_add(1, Ordering::Relaxed);
                    ReportDecision::Stop
                });
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/event-views", || {
                    let content = view("event", ()).with("title", "A & B").fragment("value");
                    let missing = view("missing", ());
                    EventStream::new(stream::iter([
                        Event::new("refresh", content),
                        Event::new("missing", missing),
                        Event::message("still connected"),
                    ]))
                })?;
                Ok(())
            }))
    })
    .unwrap();
    let directory = app.app().base_path().join("resources/views");
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join("event.blade.html"),
        "<p>outside</p>@fragment('value')<em>{{ $title }}</em>@endfragment After",
    )
    .unwrap();

    app.get("/api/event-views")
        .await
        .unwrap()
        .assert_ok()
        .assert_content(
            "event: refresh\ndata: <em>A &amp; B</em>\n\ndata: still connected\n\nevent: update\ndata: </stream>\n\n",
        );
    assert_eq!(reports.load(Ordering::Relaxed), 1);
}
