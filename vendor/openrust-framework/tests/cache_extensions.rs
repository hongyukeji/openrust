use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    cache::{self, MemoryStore},
    foundation::configuration::Routing,
    routing::Router,
    testing::TestApp,
};
use serde_json::json;
use std::time::Duration;

async fn named_store() -> (TestApp, cache::TypedRepository) {
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([(
                "cache".into(),
                json!({"default":"local","stores":{"local":{"driver":"array"}}}),
            )]
            .into())
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let store = app
        .app()
        .scope(async { cache::store("local").unwrap() })
        .await;
    (app, store)
}

#[tokio::test]
async fn named_memo_tracks_the_calling_scope_and_ordinary_writes() -> openrust::Result<()> {
    let (app, store) = named_store().await;
    let memo = store.memo();
    let ttl = Duration::from_secs(60);
    store.put("key", 1, ttl).await?;
    let ready = tokio::sync::Notify::new();
    let updated = tokio::sync::Notify::new();
    let reader = app.app().scope(async {
        assert_eq!(memo.get::<i64>("key").await?, Some(1));
        ready.notify_one();
        updated.notified().await;
        assert_eq!(store.get::<i64>("key").await?, Some(2));
        assert_eq!(memo.get::<i64>("key").await?, Some(1));
        store.put("key", 3, ttl).await?;
        assert_eq!(memo.get::<i64>("key").await?, Some(3));
        Ok::<_, openrust::Error>(())
    });
    let writer = app.app().scope(async {
        ready.notified().await;
        store.put("key", 2, ttl).await?;
        assert_eq!(memo.get::<i64>("key").await?, Some(2));
        updated.notify_one();
        Ok::<_, openrust::Error>(())
    });
    tokio::try_join!(reader, writer)?;
    store.put("key", 4, ttl).await?;
    app.app()
        .scope(async {
            assert_eq!(memo.get::<i64>("key").await?, Some(4));
            store.forget("key").await?;
            assert_eq!(memo.get::<i64>("key").await?, None);
            Ok::<_, openrust::Error>(())
        })
        .await?;
    assert_eq!(memo.get::<i64>("key").await?, None);
    store.put("key", 5, ttl).await?;
    assert_eq!(memo.get::<i64>("key").await?, Some(5));
    Ok(())
}

#[tokio::test]
async fn cloned_locks_share_ownership_but_cannot_release_a_successor() -> openrust::Result<()> {
    let (mut app, store) = named_store().await;
    app.freeze_second().await.unwrap();
    let ttl = Duration::from_secs(5);
    let lock = store.lock("lease", ttl);
    let clone = lock.clone();
    let other = store.lock("lease", ttl);
    app.app()
        .scope(async {
            assert!(lock.acquire().await?);
            assert!(clone.is_owned().await?);
            assert!(!clone.acquire().await?);
            assert!(clone.refresh_for(Duration::from_secs(10)).await?);
            Ok::<_, openrust::Error>(())
        })
        .await?;
    app.travel(6).seconds().await.unwrap();
    app.app()
        .scope(async {
            assert!(!other.acquire().await?);
            assert!(clone.release().await?);
            assert!(other.acquire().await?);
            assert!(!lock.refresh().await?);
            assert!(!lock.release().await?);
            assert!(other.is_owned().await?);
            assert!(other.release().await?);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn failed_driver_builds_preserve_http_errors_and_allow_retry() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let builds = attempts.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"probe","stores":{"probe":{"driver":"probe"}}}),
                )]
                .into())
            })
            .with_services(move |services| {
                services.cache().extend("probe", move |_, _| {
                    let attempt = builds.fetch_add(1, Ordering::SeqCst);
                    async move {
                        match attempt {
                            0 => Err(openrust::abort(503).with_header("retry-after", "30")),
                            1 => Err(openrust::fail("private-backend-detail")),
                            _ => Ok(MemoryStore::default()),
                        }
                    }
                });
            })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.get("/visits", async || {
                    cache::get::<i64>("visits")
                        .await
                        .map(|visits| visits.unwrap_or(0).to_string())
                });
                Ok(())
            }))
    })
    .unwrap();
    app.get("/api/visits")
        .await
        .unwrap()
        .assert_status(503)
        .assert_header("retry-after", "30");
    let response = app.get("/api/visits").await.unwrap();
    response
        .assert_status(500)
        .assert_header_missing("retry-after");
    assert!(!response.text().contains("private-backend-detail"));
    for _ in 0..2 {
        app.get("/api/visits")
            .await
            .unwrap()
            .assert_ok()
            .assert_content("0");
    }
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
}
