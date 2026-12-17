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
