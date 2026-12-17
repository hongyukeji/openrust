use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use axum::{
    body::Bytes,
    http::{StatusCode, Uri},
    routing::post,
};
use openrust::{
    database::DatabaseManager, queue::QueueManager, support::facades::Broadcast, testing::TestApp,
};
use openrust_reverb::protocols::pusher::signatures::{body_checksum, verify_request};
use serde_json::{Value, json};

#[derive(Default)]
struct Receiver {
    batches: Vec<Value>,
    reject: Option<(usize, StatusCode)>,
    timestamp: String,
}

async fn fixture() -> (TestApp, Arc<Mutex<Receiver>>, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let mut app = TestApp::create(|builder| builder.with_env("PUBLISH_PORT",port.to_string()).with_config(|_, env| {
        let port = env.get_utf8("PUBLISH_PORT")?.unwrap().parse::<u16>().unwrap();
        Ok([
            ("app".into(), json!({"locale":"en","key":"a".repeat(32)})),
            ("database".into(),json!({"default":"db","connections":{"db":{"driver":"sqlite","database":":memory:"}}})),
            ("queue".into(),json!({"default":"db","connections":{"db":{"driver":"database","queue":"default","table":"jobs","retry_after":30}}})),
            ("cache".into(),json!({"default":"array","stores":{"array":{"driver":"array"}}})),
            ("broadcasting".into(),json!({"default":"local","connections":{"local":{"driver":"reverb","key":"test-key","secret":"test-secret","app_id":"fixture","options":{"host":"127.0.0.1","scheme":"http","port":port}}}})),
        ].into())
    }).with_providers(vec![Box::new(openrust_reverb::ReverbServiceProvider)])).unwrap();
    app.boot().await.unwrap();
    app.travel(2).days().await.unwrap();
    let now = app.freeze_second().await.unwrap();
    let receiver = Arc::new(Mutex::new(Receiver {
        timestamp: now.as_date_time().timestamp().as_second().to_string(),
        ..Receiver::default()
    }));
    let log = receiver.clone();
    let router = axum::Router::new().route(
        "/apps/fixture/events",
        post(move |uri: Uri, body: Bytes| {
            let log = log.clone();
            async move {
                let query: BTreeMap<String, String> =
                    url::form_urlencoded::parse(uri.query().unwrap().as_bytes())
                        .into_owned()
                        .collect();
                assert_eq!(query["auth_key"], "test-key");
                assert_eq!(query["body_md5"], body_checksum(&body));
                assert!(verify_request(
                    b"test-secret",
                    "POST",
                    uri.path(),
                    &query,
                    &body
                ));
                let mut log = log.lock().unwrap();
                assert_eq!(query["auth_timestamp"], log.timestamp);
                log.batches.push(serde_json::from_slice(&body).unwrap());
                let status = log
                    .reject
                    .filter(|(index, _)| *index == log.batches.len())
                    .map_or(StatusCode::OK, |(_, status)| status);
                (status, [("location", "/apps/fixture/events")])
            }
        }),
    );
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (app, receiver, server)
}

fn channels(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("room.{index}")).collect()
}

#[tokio::test]
async fn publishes_signed_batches_and_stops_at_redirects() {
    let (app, receiver, server) = fixture().await;
    app.app()
        .scope(async {
            for count in [100, 101] {
                Broadcast::on(channels(count))
                    .r#as("updated")
                    .with([("id".into(), json!(42))].into_iter().collect())
                    .send_now()
                    .await
                    .unwrap();
                let batches = std::mem::take(&mut receiver.lock().unwrap().batches);
                assert_eq!(batches.len(), count.div_ceil(100));
                for (batch, expected) in batches.iter().zip(channels(count).chunks(100)) {
                    assert_eq!(batch["channels"], json!(expected));
                    assert_eq!(batch["name"], "updated");
                    assert_eq!(batch["data"], r#"{"id":42}"#);
                    assert!(batch.get("socket_id").is_none());
                }
            }
            receiver.lock().unwrap().reject = Some((2, StatusCode::TEMPORARY_REDIRECT));
            assert!(Broadcast::on(channels(201)).send_now().await.is_err());
            assert_eq!(receiver.lock().unwrap().batches.len(), 2);
        })
        .await;
    server.abort();
}

#[tokio::test]
async fn worker_retries_the_entire_message_only_for_transient_failures() {
    let (mut app, receiver, server) = fixture().await;
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.get_schema_builder()
        .create("jobs", |table| {
            table.id();
            table.string("queue", 255).index();
            table.long_text("payload");
            table.unsigned_integer("attempts");
            table.unsigned_big_integer("reserved_at").nullable();
            table.unsigned_big_integer("available_at");
            table.unsigned_big_integer("created_at");
        })
        .await
        .unwrap();
    let queue = app
        .app()
        .make::<QueueManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    for status in [
        StatusCode::SERVICE_UNAVAILABLE,
        StatusCode::TOO_MANY_REQUESTS,
        StatusCode::FORBIDDEN,
    ] {
        receiver.lock().unwrap().reject = Some((2, status));
        app.app()
            .scope(async {
                Broadcast::on(channels(201)).send().await.unwrap();
            })
            .await;
        assert_eq!(queue.size(None).await.unwrap(), 1);
        let work = ["queue:work", "--once", "--tries=2", "--backoff=0"];
        app.artisan(work).await.assert_successful();
        assert_eq!(receiver.lock().unwrap().batches.len(), 2);
        if status != StatusCode::FORBIDDEN {
            assert_eq!(queue.size(None).await.unwrap(), 1);
            app.artisan(work).await.assert_successful();
            let log = receiver.lock().unwrap();
            assert_eq!(log.batches.len(), 5);
            assert_eq!(log.batches[..2], log.batches[2..4]);
            assert_eq!(log.batches[4]["channels"], json!(["room.200"]));
        }
        assert_eq!(queue.size(None).await.unwrap(), 0);
        receiver.lock().unwrap().batches.clear();
    }
    server.abort();
}
