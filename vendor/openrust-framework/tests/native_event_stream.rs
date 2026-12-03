use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use openrust::{
    foundation::configuration::{ReportDecision, Routing},
    http::{
        Html, Json,
        sse::{Event, EventStream},
    },
    stream,
    support::facades::Route,
    testing::TestApp,
};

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
            .with_routing(Routing::default().api(|| {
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
