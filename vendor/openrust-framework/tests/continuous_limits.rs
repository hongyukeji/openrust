use openrust::cache::{MemoryStore, Store};
use openrust::{
    foundation::configuration::Routing,
    http::middleware::Throttle,
    rate_limit::{self, Limit},
    routing::Router,
    support::Date,
    testing::TestApp,
    time::ToSpan,
};
use serde_json::json;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

async fn fixture() -> TestApp {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"array","stores":{"array":{"driver":"array"}}}),
                )]
                .into())
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                let shared = Throttle::per_minute(2).bucket("shared").global();
                router
                    .get("/combined", || "ok")
                    .middleware(shared.clone().and(Limit::per_hour(1)));
                router.get("/short", || "ok").middleware(shared);
                router
                    .get("/nested", || "ok")
                    .middleware(Throttle::per_minute(10).global())
                    .middleware(Throttle::per_hour(2).global());
                Ok(())
            }))
    })
    .unwrap();
    app.travel_to(Date::from_utc(
        "2024-02-01T00:00:00Z".parse().unwrap(),
        jiff::tz::TimeZone::UTC,
    ));
    app.boot().await.unwrap();
    app
}

#[tokio::test]
async fn nested_limits_keep_the_tightest_headers() {
    let mut app = fixture().await;
    for remaining in ["1", "0"] {
        app.get("/nested")
            .await
            .unwrap()
            .assert_ok()
            .assert_header("x-ratelimit-limit", "2")
            .assert_header("x-ratelimit-remaining", remaining);
    }
    app.get("/nested")
        .await
        .unwrap()
        .assert_status(429)
        .assert_header("retry-after", "1800")
        .assert_header("x-ratelimit-limit", "2")
        .assert_header("x-ratelimit-remaining", "0");
}

#[derive(Default)]
struct FaultStore {
    inner: MemoryStore,
    swaps: AtomicUsize,
}

impl Store for FaultStore {
    async fn get(&self, key: &str) -> openrust::Result<Option<String>> {
        self.inner.get(key).await
    }
    async fn put(&self, key: &str, value: String, ttl: Duration) -> openrust::Result<()> {
        self.inner.put(key, value, ttl).await
    }
    async fn add(&self, key: &str, value: String, ttl: Duration) -> openrust::Result<bool> {
        self.inner.add(key, value, ttl).await
    }
    async fn increment(&self, key: &str, by: i64) -> openrust::Result<Option<i64>> {
        self.inner.increment(key, by).await
    }
    async fn forget(&self, key: &str) -> openrust::Result<bool> {
        self.inner.forget(key).await
    }
    async fn flush(&self) -> openrust::Result<()> {
        self.inner.flush().await
    }
    async fn compare_and_swap(
        &self,
        key: &str,
        current: Option<&str>,
        new: String,
        ttl: Duration,
    ) -> openrust::Result<bool> {
        match self.swaps.fetch_add(1, Ordering::SeqCst) {
            1 => Err(openrust::fail("第二个周期写入失败")),
            4..=103 => Ok(false),
            _ => self.inner.compare_and_swap(key, current, new, ttl).await,
        }
    }
}

#[tokio::test]
async fn write_failure_refunds_credits_and_conflicts_have_a_retry_bound() {
    let store = Arc::new(FaultStore::default());
    let driver = store.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"test","stores":{"test":{"driver":"fault"}}}),
                )]
                .into())
            })
            .with_services(move |services| {
                services
                    .cache()
                    .extend("fault", move |_, _| std::future::ready(Ok(driver.clone())));
            })
            .with_route_files(Routing::default().routes(|router: &mut Router| {
                let short = Throttle::per_minute(1).global().bucket("fault");
                router
                    .get("/both", || "ok")
                    .middleware(short.clone().and(Limit::per_hour(1)));
                router.get("/short", || "ok").middleware(short);
                Ok(())
            }))
    })
    .unwrap();
    app.get("/both").await.unwrap().assert_status(500);
    assert_eq!(store.swaps.load(Ordering::SeqCst), 3);
    app.get("/short").await.unwrap().assert_ok();
    app.app()
        .scope(async {
            let limit = Limit::per_minute(1);
            let error = rate_limit::attempt("contest", limit).await.unwrap_err();
            assert_eq!(
                error.to_string(),
                openrust::cache::CacheError::LimiterTimeout.to_string()
            );
            assert_eq!(store.swaps.load(Ordering::SeqCst), 104);
            assert!(rate_limit::attempt("contest", limit).await.unwrap().is_ok());
        })
        .await;
}

#[tokio::test]
async fn long_periods_reject_after_the_last_credit() {
    let app = fixture().await;
    app.app()
        .scope(async {
            assert_eq!(Limit::per(1, 1.month()).millis(), 29 * 86_400_000);
            let limit = Limit::per(2, 550.years());
            for left in [1, 0] {
                assert_eq!(
                    rate_limit::attempt("long", limit)
                        .await
                        .unwrap()
                        .unwrap()
                        .remaining(),
                    left
                );
            }
            let rejected = rate_limit::attempt("long", limit)
                .await
                .unwrap()
                .unwrap_err();
            assert_eq!(
                rejected.retry_after().as_millis(),
                u128::from(limit.millis()) / 2
            );
        })
        .await;
}

#[tokio::test]
async fn rejection_refunds_the_short_period_and_reports_the_long_period() {
    let mut app = fixture().await;
    app.get("/combined")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("x-ratelimit-limit", "1")
        .assert_header("x-ratelimit-remaining", "0");
    app.get("/combined")
        .await
        .unwrap()
        .assert_status(429)
        .assert_header("retry-after", "3600")
        .assert_header("x-ratelimit-reset", "1706749200");
    app.get("/short")
        .await
        .unwrap()
        .assert_ok()
        .assert_header("x-ratelimit-remaining", "0");
    app.get("/short")
        .await
        .unwrap()
        .assert_status(429)
        .assert_header("retry-after", "30");
    app.travel(30).seconds().await.unwrap();
    app.get("/short").await.unwrap().assert_ok();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_requests_share_exactly_one_burst() {
    let app = std::sync::Arc::new(fixture().await);
    let start = std::sync::Arc::new(tokio::sync::Barrier::new(32));
    let mut tasks = tokio::task::JoinSet::new();
    for _ in 0..32 {
        let app = app.clone();
        let start = start.clone();
        tasks.spawn(async move {
            start.wait().await;
            app.app()
                .scope(async {
                    rate_limit::attempt("burst", Limit::per_minute(8))
                        .await
                        .unwrap()
                        .ok()
                        .map(|quota| quota.remaining())
                })
                .await
        });
    }
    let mut remaining = Vec::new();
    while let Some(result) = tasks.join_next().await {
        remaining.extend(result.unwrap());
    }
    remaining.sort_unstable();
    assert_eq!(remaining, (0..8).collect::<Vec<_>>());
}
