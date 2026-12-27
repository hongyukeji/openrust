use openrust::view::ViewFinder as _;
use openrust::{
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Request, Response},
    support::facades::Route,
    testing::TestApp,
};
use openrust_pulse::{Pulse, PulseServiceProvider, storage::DatabaseStorage};
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};
fn config(
    root: &std::path::Path,
    _: &openrust::config::Environment,
) -> Result<BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    std::fs::write(root.join("pulse.sqlite"), []).unwrap();
    Ok(BTreeMap::from([
        (
            "app".into(),
            json!({"env":"local","url":"http://localhost","locale":"en","debug":true,"key":"01234567890123456789012345678901","cipher":"AES-256-CBC"}),
        ),
        (
            "cache".into(),
            json!({"default":"file","stores":{"file":{"driver":"file","path":root.join("cache/data"),"lock_path":root.join("cache/locks")}}}),
        ),
        ("session".into(), json!({"driver":"array"})),
        (
            "auth".into(),
            json!({"defaults":{"guard":"web"},"guards":{"web":{"driver":"pulse-test"}}}),
        ),
        (
            "database".into(),
            json!({"default":"test","connections":{"test":{"driver":"sqlite","database":root.join("pulse.sqlite"),"max_connections":1}}}),
        ),
        (
            "pulse".into(),
            json!({"enabled":true,"ingest":{"driver":"storage","buffer":5000,"trim":{"lottery":[0,1]}},"storage":{"driver":"database","database":{"chunk":2}},"recorders":{"SlowRequests":{"enabled":true,"threshold":0,"sample_rate":1},"SlowQueries":false,"CacheInteractions":false,"UserRequests":false,"Servers":{}}}),
        ),
    ]))
}
fn routes() -> Result<(), openrust::routing::RoutingError> {
    Route::get("/items/{id}", item)?;
    Route::get("/observe", observed)?;
    Route::get("/metric-example", metric_example)?;
    Route::get("/query-source", query_source)?;
    Ok(())
}

fn query_source(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use openrust::support::facades::Db;

        let line = line!() + 1;
        Db::select("select 42 as pulse_source_probe", &[]).await?;
        Response::json(
            http::StatusCode::OK,
            json!(format!("{}:{line}", file!().replace('\\', "/"))),
        )
    })
}
fn item(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::from("ok")) })
}

fn livewire_routes() -> Result<(), openrust::routing::RoutingError> {
    Route::group(openrust::routing::RouteGroup::new(), |router| {
        router
            .post("/update", decoded_request)
            .name("app.livewire.update");
        router.post("/unread", item).name("unread.livewire.update");
        router
            .post("/ordinary", decoded_request)
            .name("ordinary.update");
        Ok(())
    })
}

fn decoded_request(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        openrust::support::facades::Auth::user(request).await?;
        request.json_field(None).await?;
        Ok(Response::from("ok"))
    })
}

struct SlowTermination;

impl openrust::contracts::http::Middleware for SlowTermination {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: openrust::http::BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move { Ok(next.run(request).await) })
    }
}

impl openrust::contracts::http::TerminableMiddleware for SlowTermination {
    fn terminate<'a>(
        &'a self,
        _: &'a openrust::http::RequestParts,
        _: &'a openrust::http::ResponseParts,
    ) -> HttpFuture<'a, ()> {
        Box::pin(tokio::time::sleep(std::time::Duration::from_millis(25)))
    }
}

fn failed_after_defer(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if request.method() == http::Method::POST {
            request.json_field(None).await?;
        }
        openrust::support::facades::Auth::user(request).await?;
        let _ = openrust::support::defer(
            async {
                tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                let _ = openrust::support::defer(
                    async {
                        tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                        Ok::<_, std::io::Error>(())
                    },
                    None,
                    true,
                )
                .unwrap();
                Ok::<_, std::io::Error>(())
            },
            None,
            true,
        )
        .unwrap();
        Response::json(openrust::http::StatusCode::UNPROCESSABLE_ENTITY, json!({}))
    })
}

#[tokio::test]
async fn request_recorders_include_termination_and_nested_deferred_work() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"] = json!({
                    "SlowRequests":{"threshold":[["#terminal$#",null],["#.*#",i64::MAX],["default",100]]},
                    "UserRequests":{"ignore":["#^/ignored$#"]}
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_middleware(|middleware, _| {
                middleware.append_terminable(Arc::new(SlowTermination));
            })
            .with_route_files(Routing::default().api(|| {
                Route::get("/terminal", failed_after_defer)?;
                Route::post("/updates", failed_after_defer)?.name("batch.livewire.update")?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/terminal?user=1")
        .await
        .unwrap()
        .assert_status(openrust::http::StatusCode::UNPROCESSABLE_ENTITY);
    for paths in [
        ["orders/terminal", "ignored"],
        ["ignored", "orders/terminal"],
    ] {
        let components = paths.map(|path| {
            json!({
                "snapshot": json!({"memo":{"path":path}}).to_string(),
                "updates": {}, "calls": []
            })
        });
        app.call(
            http::Request::builder()
                .method("POST")
                .uri("/api/updates?user=1")
                .header("content-type", "application/json")
                .body(openrust::http::Body::from(
                    json!({"components":components}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_status(openrust::http::StatusCode::UNPROCESSABLE_ENTITY);
    }
    let store = app.app().make::<DatabaseStorage>().await.unwrap();
    let connection = store.connection();
    let rows = connection
        .table("pulse_entries")
        .r#where("type", "=", "slow_request")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    for row in &rows {
        let Some(openrust::database::Value::Integer(duration)) = row.get("value") else {
            panic!("missing slow request duration")
        };
        assert!(*duration >= 115);
    }
    assert!(rows.iter().any(|row| row.get("key")
        == Some(&openrust::database::Value::Text(
            json!(["POST", "/orders/terminal", "via /api/updates"]).to_string()
        ))));
    for kind in ["user_request", "slow_user_request"] {
        assert_eq!(
            connection
                .table("pulse_entries")
                .r#where("type", "=", kind)
                .r#where("key", "=", "42")
                .count_column("*")
                .await
                .unwrap(),
            2
        );
    }
}

#[tokio::test]
async fn request_recorders_read_livewire_sampling_options_after_deferred_work() {
    use openrust::support::facades::Config;

    fn change_sampling(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let sample_rate = request.headers()["x-test-sample-rate"]
                .to_str()
                .unwrap()
                .parse::<u8>()
                .unwrap();
            decoded_request(request).await?;
            let _ = openrust::support::defer(
                async move {
                    Config::set(
                        "pulse.recorders.SlowRequests.sample_rate",
                        json!(sample_rate),
                    )?;
                    Config::set(
                        "pulse.recorders.UserRequests.sample_rate",
                        json!(sample_rate),
                    )
                },
                None,
                true,
            )
            .unwrap();
            Ok(Response::from("configured"))
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"] = json!({
                    "SlowRequests": {"threshold": 0, "sample_rate": 0},
                    "UserRequests": {"sample_rate": 0}
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().api(|| {
                Route::post("/sampling", change_sampling)?.name("sampling.livewire.update")?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    for (path, rate) in [("orders/recorded", "1"), ("orders/suppressed", "0")] {
        app.call(
            http::Request::builder()
                .method("POST")
                .uri("/api/sampling?user=1")
                .header("content-type", "application/json")
                .header("x-test-sample-rate", rate)
                .body(openrust::http::Body::from(
                    json!({
                        "components": [{"snapshot": json!({"memo": {"path": path}}).to_string()}]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok();
    }

    let store = app.app().make::<DatabaseStorage>().await.unwrap();
    let connection = store.connection();
    let rows = connection.table("pulse_entries").get_rows().await.unwrap();
    let has = |kind: &str, key: &str| {
        let kind = openrust::database::Value::Text(kind.to_owned());
        let key = openrust::database::Value::Text(key.to_owned());
        rows.iter()
            .any(|row| row.get("type") == Some(&kind) && row.get("key") == Some(&key))
    };
    assert_eq!(rows.len(), 3);
    assert!(has("user_request", "42"));
    assert!(has("slow_user_request", "42"));
    assert!(
        has(
            "slow_request",
            &json!(["POST", "/orders/recorded", "via /api/sampling"]).to_string()
        ),
        "{rows:?}"
    );
}

#[tokio::test]
async fn request_recorders_read_a_user_remembered_by_deferred_work() {
    fn update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            openrust::support::facades::Auth::user(request).await?;
            request.json_field(None).await?;
            if request.headers().contains_key("x-test-remember") {
                let pulse = openrust_pulse::facades::Pulse::manager().unwrap();
                let _ = openrust::support::defer(
                    async move {
                        pulse.remember_user(&Identity(57));
                        Ok::<_, std::convert::Infallible>(())
                    },
                    None,
                    true,
                )
                .unwrap();
            }
            Ok(Response::from("ok"))
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["ingest"]["buffer"] = json!(1);
                values.get_mut("pulse").unwrap()["recorders"] = json!({
                    "SlowRequests": {"threshold": 0},
                    "UserRequests": {}
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().api(|| {
                Route::post("/remember-update", update)?.name("remember.livewire.update")?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    for (path, query, remember) in [
        ("orders/remembered", "", true),
        ("orders/anonymous", "", false),
        ("orders/authenticated", "?user=1", true),
    ] {
        let mut request = http::Request::builder()
            .method("POST")
            .uri(format!("/api/remember-update{query}"))
            .header("content-type", "application/json");
        if remember {
            request = request.header("x-test-remember", "yes");
        }
        let snapshot = json!({"memo":{"path":path}}).to_string();
        let payload = json!({"components":[{"snapshot":snapshot}]}).to_string();
        app.call(request.body(openrust::http::Body::from(payload)).unwrap())
            .await
            .unwrap()
            .assert_ok();
    }

    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let rows = storage
        .connection()
        .table("pulse_entries")
        .get_rows()
        .await
        .unwrap();
    let actual = rows
        .iter()
        .map(|row| {
            (
                row.get("type").cloned().unwrap(),
                row.get("key").cloned().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    for (kind, key) in [
        ("user_request", "57".to_owned()),
        ("slow_user_request", "57".to_owned()),
        ("user_request", "42".to_owned()),
        ("slow_user_request", "42".to_owned()),
        (
            "slow_request",
            json!(["POST", "/orders/remembered", "via /api/remember-update"]).to_string(),
        ),
        (
            "slow_request",
            json!(["POST", "/orders/anonymous", "via /api/remember-update"]).to_string(),
        ),
        (
            "slow_request",
            json!(["POST", "/orders/authenticated", "via /api/remember-update"]).to_string(),
        ),
    ] {
        assert!(
            actual.contains(&(kind.into(), key.into())),
            "缺少 {kind}: {actual:?}"
        );
    }
    assert_eq!(actual.len(), 7);
}

#[tokio::test]
async fn request_recorders_attribute_named_livewire_updates_to_the_decoded_page() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"] = json!({
                    "SlowRequests":{"threshold":0,"ignore":["#^/ignored$#"]},
                    "UserRequests":{"ignore":["#^/ignored$#"]}
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().api(livewire_routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    for (route, snapshot, user) in [
        ("update", json!(r#"{"memo":{"path":"//orders"}}"#), 1),
        ("update", json!(r#"{"memo":{"path":"ignored"}}"#), 1),
        ("update", json!("malformed"), 1),
        ("update", json!({"memo":{"path":"wrong-type"}}), 1),
        ("update", json!(["wrong-type"]), 1),
        ("update", json!({}), 2),
        ("update", json!([]), 2),
        ("update", json!(r#"{"memo":{}}"#), 1),
        ("update", json!(r#"{"memo":{"path":12}}"#), 2),
        ("update", json!(r#"{"memo":{"path":1e20}}"#), 2),
        ("update", json!(r#"{"memo":{"path":true}}"#), 2),
        ("update", json!(r#"{"memo":{"path":false}}"#), 2),
        ("update", json!(r#"{"memo":{"path":null}}"#), 2),
        ("update", json!(r#"{"memo":{"path":[]}}"#), 1),
        ("update", json!(r#"{"memo":{"path":{}}}"#), 1),
        ("unread", json!(r#"{"memo":{"path":"never-read"}}"#), 1),
        ("ordinary", json!(r#"{"memo":{"path":"also-unused"}}"#), 1),
        ("update", json!(r#"{"memo":{"path":"zero"}}"#), 0),
    ] {
        app.call(
            http::Request::builder()
                .method("POST")
                .uri(format!("/api/{route}?user={user}"))
                .header(
                    "content-type",
                    if route == "unread" {
                        "application/octet-stream"
                    } else {
                        "application/json"
                    },
                )
                .body(openrust::http::Body::from(
                    json!({"components":[{"snapshot":snapshot}]}).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok();
    }
    let store = app.app().make::<DatabaseStorage>().await.unwrap();
    let connection = store.connection();
    let rows = connection
        .table("pulse_entries")
        .r#where("type", "=", "slow_request")
        .get_rows()
        .await
        .unwrap();
    let actual = rows
        .iter()
        .map(|row| {
            let Some(openrust::database::Value::Text(key)) = row.get("key") else {
                panic!("missing slow request key")
            };
            serde_json::from_str::<serde_json::Value>(key).unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(actual.len(), 12);
    for expected in [
        json!(["POST", "/orders", "via /api/update"]),
        json!(["POST", "/12", "via /api/update"]),
        json!(["POST", "/1.0E+20", "via /api/update"]),
        json!(["POST", "/1", "via /api/update"]),
        json!(["POST", "/", "via /api/update"]),
        json!(["POST", "/api/update", "provider::decoded_request"]),
        json!(["POST", "/api/unread", "provider::item"]),
        json!(["POST", "/api/ordinary", "provider::decoded_request"]),
        json!(["POST", "/zero", "via /api/update"]),
    ] {
        assert!(
            actual.contains(&expected),
            "missing {expected} in {actual:?}"
        );
    }
    let fallback = json!(["POST", "/api/update", "provider::decoded_request"]);
    assert_eq!(actual.iter().filter(|entry| *entry == &fallback).count(), 4);
    for kind in ["user_request", "slow_user_request"] {
        assert_eq!(
            connection
                .table("pulse_entries")
                .r#where("type", "=", kind)
                .r#where("key", "=", "42")
                .count_column("*")
                .await
                .unwrap(),
            3
        );
    }
    for (kind, count) in [("user_request", 1), ("slow_user_request", 0)] {
        assert_eq!(
            connection
                .table("pulse_entries")
                .r#where("type", "=", kind)
                .r#where("key", "=", "0")
                .count_column("*")
                .await
                .unwrap(),
            count
        );
    }
}
struct CombinedRecorders {
    recorders: openrust_pulse::recorders::Recorders,
    events: &'static [&'static str],
}

impl openrust_pulse::recorders::Recorder for CombinedRecorders {
    fn name(&self) -> &'static str {
        "CombinedRecorders"
    }

    fn listens(&self) -> &'static [&'static str] {
        self.events
    }

    fn record<'a>(
        &'a self,
        event: &'a dyn openrust::contracts::events::Event,
        pulse: &'a Pulse,
    ) -> openrust_pulse::PulseFuture<'a, ()> {
        Box::pin(self.recorders.record(event, pulse))
    }
}

struct CombinedRecorderProvider(Arc<CombinedRecorders>);

impl CombinedRecorderProvider {
    fn new(options: serde_json::Value, events: &'static [&'static str]) -> Self {
        let config = Arc::new(openrust::config::Repository::new(BTreeMap::from([(
            "pulse".into(),
            json!({"recorders":options}),
        )])));
        Self(Arc::new(CombinedRecorders {
            recorders: openrust_pulse::recorders::Recorders::new(config),
            events,
        }))
    }
}

impl openrust::support::ServiceProvider for CombinedRecorderProvider {
    fn boot<'a>(
        &'a mut self,
        app: &'a openrust::foundation::Application,
    ) -> HttpFuture<'a, openrust::support::ProviderResult> {
        Box::pin(async move {
            app.make::<Pulse>().await?.register(vec![self.0.clone()])?;
            Ok(())
        })
    }
}

#[tokio::test]
async fn combined_request_recorders_isolate_configuration_errors() {
    use openrust::foundation::http::events::RequestHandled;
    use std::sync::atomic::{AtomicUsize, Ordering};

    for (recorder, invalid, expected) in [
        (
            "SlowRequests",
            json!({"threshold":0,"ignore":["#[unterminated#"]}),
            &["user_request"][..],
        ),
        (
            "UserRequests",
            json!({"sample_rate":2}),
            &["slow_request", "slow_user_request"][..],
        ),
    ] {
        let mut options = json!({"SlowRequests":{"threshold":0},"UserRequests":{}});
        options[recorder] = invalid;
        let mut app = TestApp::create(move |builder| {
            builder
                .with_config(|root, env| {
                    let mut values = recorder_database_config(root, env)?;
                    values.get_mut("pulse").unwrap()["recorders"] = json!({});
                    Ok(values)
                })
                .with_providers(vec![
                    Box::new(PulseServiceProvider),
                    Box::new(AuthProvider),
                    Box::new(CombinedRecorderProvider::new(
                        options,
                        &[RequestHandled::NAME],
                    )),
                ])
                .with_route_files(Routing::default().api(livewire_routes))
        })
        .unwrap();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        let pulse = app.app().make::<Pulse>().await.unwrap();
        let errors = Arc::new(AtomicUsize::new(0));
        let observed = errors.clone();
        pulse.handle_exceptions_using(move |error| {
            assert!(matches!(
                error,
                openrust_pulse::Error::InvalidConfiguration(_)
            ));
            observed.fetch_add(1, Ordering::SeqCst);
        });
        app.call(
            http::Request::builder()
                .method("POST")
                .uri("/api/ordinary?user=1")
                .header("content-type", "application/json")
                .body(openrust::http::Body::from("{}"))
                .unwrap(),
        )
        .await
        .unwrap()
        .assert_ok();
        assert_eq!(errors.load(Ordering::SeqCst), 1, "{recorder}");
        let store = app.app().make::<DatabaseStorage>().await.unwrap();
        let connection = store.connection();
        for kind in ["user_request", "slow_request", "slow_user_request"] {
            let count = connection
                .table("pulse_entries")
                .r#where("type", "=", kind)
                .count_column("*")
                .await
                .unwrap();
            assert_eq!(
                count,
                u64::from(expected.contains(&kind)),
                "{recorder}: {kind}"
            );
        }
    }
}

#[tokio::test]
async fn combined_queue_recorders_isolate_configuration_errors() {
    use openrust::{
        queue::events::JobQueued,
        support::facades::{Artisan, Auth},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn enqueue(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            Auth::user(request).await?;
            Artisan::queue("pulse-probe:combined", &[])
                .dispatch()
                .await
                .unwrap();
            Ok(Response::from("queued"))
        })
    }

    for invalid_recorder in ["Queues", "UserJobs"] {
        let mut options = json!({"Queues":{},"UserJobs":{}});
        options[invalid_recorder] = json!({"sample_rate":2});
        let mut app = TestApp::create(move |builder| {
            builder
                .with_config(|root, env| {
                    let mut values = recorder_database_config(root, env)?;
                    values.get_mut("pulse").unwrap()["recorders"] = json!({});
                    values.insert(
                        "queue".into(),
                        json!({
                            "default":"database",
                            "connections":{"database":{"driver":"database","table":"jobs"}},
                            "failed":{"driver":"null"}
                        }),
                    );
                    Ok(values)
                })
                .with_providers(vec![
                    Box::new(PulseServiceProvider),
                    Box::new(AuthProvider),
                    Box::new(CombinedRecorderProvider::new(options, &[JobQueued::NAME])),
                ])
                .with_route_files(
                    Routing::default()
                        .api(|| {
                            Route::get("/combined-enqueue", enqueue)?;
                            Ok(())
                        })
                        .commands(|| {
                            Artisan::command("pulse-probe:combined", |_| {})?;
                            Ok(())
                        }),
                )
        })
        .unwrap();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        let store = app.app().make::<DatabaseStorage>().await.unwrap();
        let connection = store.connection();
        connection
            .get_schema_builder()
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
        let pulse = app.app().make::<Pulse>().await.unwrap();
        let errors = Arc::new(AtomicUsize::new(0));
        let observed = errors.clone();
        pulse.handle_exceptions_using(move |error| {
            assert!(matches!(
                error,
                openrust_pulse::Error::InvalidConfiguration(_)
            ));
            observed.fetch_add(1, Ordering::SeqCst);
        });

        app.get("/api/combined-enqueue?user=1")
            .await
            .unwrap()
            .assert_ok();
        assert_eq!(errors.load(Ordering::SeqCst), 1);
        assert_eq!(connection.table("jobs").count_column("*").await.unwrap(), 1);
        let counts = store
            .aggregate_total(&["queued".into()], "count", 3600)
            .await
            .unwrap();
        assert_eq!(
            counts.get("queued").copied().flatten(),
            (invalid_recorder != "Queues").then_some(1.0)
        );
        let user_jobs = connection
            .table("pulse_entries")
            .r#where("type", "=", "user_job")
            .r#where("key", "=", "42")
            .count_column("*")
            .await
            .unwrap();
        assert_eq!(user_jobs, u64::from(invalid_recorder != "UserJobs"));

        app.artisan(["queue:work", "database", "--once", "--memory=0"])
            .await
            .assert_successful();
        assert_eq!(connection.table("jobs").count_column("*").await.unwrap(), 0);
    }
}

#[tokio::test]
async fn request_recorders_apply_dashboard_path_filters_to_native_metrics() {
    use openrust::{
        contracts::foundation::Application as _, database::Value as DbValue, support::facades::Auth,
    };

    fn report(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            Auth::user(request).await?;
            Ok(Response::from("ok"))
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("app").unwrap()["env"] = json!("production");
                let pulse = values.get_mut("pulse").unwrap();
                pulse["path"] = json!("operations/pulse");
                pulse["recorders"] = json!({
                    "SlowRequests":{"threshold":0,"ignore":["#^/operations/pulse$#"]},
                    "UserRequests":{"ignore":["#^/operations/pulse$#"]}
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().web(|| {
                Route::get("/operations/pulse-report", report)?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.app()
        .make::<openrust::auth::access::GateRegistry>()
        .await
        .unwrap()
        .define_guest("viewPulse", |_, _| {
            Box::pin(async { Ok(openrust::auth::access::Response::allow()) })
        });
    for url in [
        "/operations/pulse/api/metrics?user=1",
        "/operations/pulse/api/metrics?user=1",
        "/operations/pulse-report?user=1",
    ] {
        app.get(url).await.unwrap().assert_ok();
    }
    let store = app.app().make::<DatabaseStorage>().await.unwrap();
    let connection = store.connection();
    for kind in ["slow_request", "user_request", "slow_user_request"] {
        let rows = connection
            .table("pulse_entries")
            .r#where("type", "=", kind)
            .get_rows()
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "unexpected {kind} entries: {rows:?}");
        let key = if kind == "slow_request" {
            json!(["GET", "/operations/pulse-report", "Closure"]).to_string()
        } else {
            "42".into()
        };
        assert_eq!(rows[0].get("key"), Some(&DbValue::Text(key)));
    }

    let config = app.app().config().unwrap();
    for name in ["SlowRequests", "UserRequests"] {
        config
            .set(&format!("pulse.recorders.{name}.ignore"), json!([]))
            .unwrap();
    }
    app.get("/operations/pulse/api/metrics?user=1")
        .await
        .unwrap()
        .assert_ok();
    let rows = connection
        .table("pulse_entries")
        .r#where("type", "=", "slow_request")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|row| {
        row.get("key")
            == Some(&DbValue::Text(
                json!([
                    "GET",
                    "/operations/pulse",
                    "via /operations/pulse/api/metrics"
                ])
                .to_string(),
            ))
    }));
    for kind in ["user_request", "slow_user_request"] {
        assert_eq!(
            connection
                .table("pulse_entries")
                .r#where("type", "=", kind)
                .r#where("key", "=", "42")
                .count_column("*")
                .await
                .unwrap(),
            2
        );
    }
}

struct AuthProvider;
impl openrust::support::ServiceProvider for AuthProvider {
    fn boot<'a>(
        &'a mut self,
        app: &'a openrust::foundation::Application,
    ) -> HttpFuture<'a, openrust::support::ProviderResult> {
        Box::pin(async move {
            app.make::<openrust::auth::AuthManager>()
                .await?
                .via_request("pulse-test", |request| {
                    let user = request
                        .uri()
                        .query()
                        .and_then(|query| {
                            if query.contains("user=1") {
                                Some(42)
                            } else if query.contains("user=0") {
                                Some(0)
                            } else {
                                None
                            }
                        })
                        .map(|id| {
                            Box::new(Identity(id))
                                as Box<dyn openrust::contracts::auth::Authenticatable>
                        });
                    Box::pin(async move { Ok(user) })
                });
            Ok(())
        })
    }
}
fn app() -> TestApp {
    TestApp::create(|b| {
        b.with_config(config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap()
}

fn recorder_database_config(
    root: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let mut values = config(root, env)?;
    let url = match std::env::var("PULSE_TEST_DRIVER").as_deref() {
        Ok("pgsql") => {
            assert_eq!(std::env::var("REQUIRE_POSTGRES").as_deref(), Ok("1"));
            Some(std::env::var("TEST_POSTGRES_URL").unwrap())
        }
        Ok("mysql") => {
            assert_eq!(std::env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
            Some(std::env::var("TEST_MYSQL_URL").unwrap())
        }
        Ok("mariadb") => {
            assert_eq!(std::env::var("REQUIRE_MARIADB").as_deref(), Ok("1"));
            Some(std::env::var("TEST_MARIADB_URL").unwrap())
        }
        Ok("sqlite") | Err(std::env::VarError::NotPresent) => None,
        driver => panic!("unexpected Pulse test driver {driver:?}"),
    };
    if let Some(url) = url {
        // PostgreSQL 索引名在 schema 内唯一，MySQL 索引名只需在表内唯一。
        let suffix = root
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("test-app-"))
            .expect("TestApp 临时目录应带有独立后缀")
            .to_ascii_lowercase();
        values.get_mut("database").unwrap()["connections"]["test"] = json!({
            "url":url,
            "prefix":format!("p_{suffix}_"),
            "prefix_indexes":std::env::var("PULSE_TEST_DRIVER").as_deref() == Ok("pgsql"),
        });
    }
    Ok(values)
}

struct PulseRecordingConfig(&'static str, serde_json::Value);

impl openrust::support::ServiceProvider for PulseRecordingConfig {
    fn config(
        &self,
        repository: &dyn openrust::contracts::config::Repository,
        _: &openrust::config::Environment,
    ) -> openrust::support::ProviderResult {
        repository.set(self.0, self.1.clone())?;
        Ok(())
    }
}

#[tokio::test]
async fn pulse_migrations_skip_disabled_unsupported_storage_only_in_testing() {
    use openrust::contracts::foundation::Application as _;

    const METRICS: &str = "2026_11_21_000000_create_pulse_tables";
    const QUEUE_BATCHES: &str = "2026_12_03_000000_create_pulse_ingest_batches_table";

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_database_config)
            .with_providers(vec![Box::new(PulseServiceProvider)])
    })
    .unwrap();
    app.boot().await.unwrap();
    let config = app.app().config().unwrap();
    config
        .set(
            "database.connections.telemetry",
            json!({"driver":"sqlsrv","database":"isolated","host":"127.0.0.1"}),
        )
        .unwrap();
    config
        .set("pulse.storage.database.connection", json!("telemetry"))
        .unwrap();
    config.set("app.env", json!("testing")).unwrap();

    for disabled in [json!(false), json!(0), json!("0"), json!(null), json!("")] {
        config.set("pulse.enabled", disabled.clone()).unwrap();
        let migrate = app.artisan(["migrate", "--force"]).await;
        assert_eq!(
            migrate.exit_code(),
            0,
            "{disabled}: {}",
            migrate.error_output()
        );
        migrate
            .expects_output(&format!("{METRICS} SKIPPED"))
            .expects_output(&format!("{QUEUE_BATCHES} SKIPPED"));
        app.artisan(["migrate:status"])
            .await
            .assert_successful()
            .expects_output(&format!("{METRICS} Skipped"))
            .expects_output(&format!("{QUEUE_BATCHES} Skipped"));
    }
    app.assert_database_count("migrations", 0).await.unwrap();

    for (environment, enabled) in [("testing", json!("1")), ("production", json!(false))] {
        config.set("app.env", json!(environment)).unwrap();
        config.set("pulse.enabled", enabled).unwrap();
        app.artisan(["migrate", "--force"])
            .await
            .assert_failed()
            .assert_error_output_contains(
                "Pulse supports only MySQL, MariaDB, PostgreSQL and SQLite",
            );
    }
    app.assert_database_count("migrations", 0).await.unwrap();

    config.set("app.env", json!("testing")).unwrap();
    config.set("pulse.enabled", json!(false)).unwrap();
    config
        .set("pulse.storage.database.connection", json!(null))
        .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful()
        .expects_output(&format!("{METRICS} DONE"))
        .expects_output(&format!("{QUEUE_BATCHES} DONE"));
    app.assert_database_count("migrations", 2).await.unwrap();
    app.assert_database_count("pulse_entries", 0).await.unwrap();
    app.assert_database_count("pulse_ingest_batches", 0)
        .await
        .unwrap();
}

fn recording_config_probe(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use openrust::support::facades::Facade as _;

        let pulse = openrust_pulse::facades::Pulse::get_facade_root().map_err(|source| {
            HttpError::Internal {
                source: Box::new(source),
            }
        })?;
        pulse
            .record("recording_probe", "manual", None, None)
            .await
            .count();
        Response::json(
            http::StatusCode::OK,
            json!({
                "recording":pulse.is_recording(),
                "request_recorder":pulse.recorders().iter().any(|r| r.name() == "SlowRequests"),
            }),
        )
    })
}

#[tokio::test]
async fn provider_applies_the_recording_switch_to_manual_and_automatic_recorders() {
    for (configured, enabled) in [
        (json!(false), false),
        (serde_json::Value::Null, false),
        (json!(0), false),
        (json!("0"), false),
        (json!(""), false),
        (json!(true), true),
        (json!("1"), true),
    ] {
        let mut app = TestApp::create(|builder| {
            builder
                .with_config(recorder_database_config)
                .with_providers(vec![
                    Box::new(PulseServiceProvider),
                    Box::new(PulseRecordingConfig("pulse.enabled", configured.clone())),
                    Box::new(AuthProvider),
                ])
                .with_route_files(Routing::default().api(|| {
                    Route::get("/recording-probe", recording_config_probe)?;
                    Ok(())
                }))
        })
        .unwrap();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        let response = app.get("/api/recording-probe").await.unwrap();
        response.assert_ok();
        assert_eq!(
            response.try_json::<serde_json::Value>().unwrap(),
            json!({"recording":enabled,"request_recorder":enabled}),
            "pulse.enabled={configured}",
        );
        let storage = app.app().make::<DatabaseStorage>().await.unwrap();
        let recorded = storage
            .aggregate_total(
                &["recording_probe".into(), "slow_request".into()],
                "count",
                3600,
            )
            .await
            .unwrap();
        for key in ["recording_probe", "slow_request"] {
            assert_eq!(
                recorded.get(key).copied().flatten(),
                enabled.then_some(1.0),
                "{key} pulse.enabled={configured}"
            );
        }
        storage
            .store(&[openrust_pulse::Entry::new(
                jiff::Timestamp::now().as_second(),
                "slow_request",
                json!(["GET", "/historical-request", ""]).to_string(),
                Some(12),
            )
            .max()
            .count()
            .into()])
            .await
            .unwrap();
        app.get("/pulse").await.unwrap().assert_ok();
        let dashboard = app
            .get("/pulse/api/metrics?cards=slow_requests")
            .await
            .unwrap();
        dashboard.assert_ok();
        assert!(
            dashboard.json()["slow_requests"]
                .to_string()
                .contains("/historical-request")
        );
    }
}

#[tokio::test]
async fn recorder_options_control_startup_registration_and_current_request_recording() {
    use openrust::contracts::foundation::Application as _;

    let key = "pulse.recorders.SlowRequests.enabled";
    for (configured, enabled) in [
        (json!(false), false),
        (json!(0), false),
        (json!("0"), false),
        (json!(""), false),
        (json!(null), true),
        (json!("1"), true),
    ] {
        let mut app = TestApp::create(|builder| {
            builder
                .with_config(recorder_database_config)
                .with_providers(vec![
                    Box::new(PulseServiceProvider),
                    Box::new(PulseRecordingConfig(key, configured.clone())),
                    Box::new(AuthProvider),
                ])
                .with_route_files(Routing::default().api(|| {
                    Route::get("/recorder-options", recording_config_probe)?;
                    Ok(())
                }))
        })
        .unwrap();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        let response = app.get("/api/recorder-options").await.unwrap();
        response.assert_ok();
        assert_eq!(
            response.try_json::<serde_json::Value>().unwrap(),
            json!({"recording": true,"request_recorder": enabled}),
            "{key}={configured}"
        );
        let storage = app.app().make::<DatabaseStorage>().await.unwrap();
        let kinds = ["slow_request".into()];
        let totals = || storage.aggregate_total(&kinds, "count", 3600);
        assert_eq!(
            totals()
                .await
                .unwrap()
                .get("slow_request")
                .copied()
                .flatten(),
            enabled.then_some(1.0),
            "{key}={configured}"
        );
        if enabled {
            app.app().config().unwrap().set(key, json!(0)).unwrap();
            app.get("/api/recorder-options").await.unwrap().assert_ok();
            assert_eq!(totals().await.unwrap()["slow_request"], Some(1.0));
        }
    }
}

#[tokio::test]
async fn numeric_text_sample_rates_control_request_recording_and_dashboard_values() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_database_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let configuration = app.app().config().unwrap();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let key = "pulse.recorders.SlowRequests.sample_rate";
    for (rate, expected) in [("0", None), ("1.0", Some(1.0)), ("0e0", Some(1.0))] {
        configuration.set(key, json!(rate)).unwrap();
        app.get("/api/items/probe").await.unwrap().assert_ok();
        let recorded = storage
            .aggregate_total(&["slow_request".into()], "count", 3600)
            .await
            .unwrap();
        assert_eq!(
            recorded.get("slow_request").copied().flatten(),
            expected,
            "sample_rate={rate:?}",
        );
    }
    for (rate, expected) in [(json!(" 2.5e-1 "), 0.25), (json!(0.5), 0.5)] {
        configuration.set(key, rate).unwrap();
        let dashboard = app
            .get("/pulse/api/metrics?cards=slow_requests")
            .await
            .unwrap();
        dashboard.assert_ok();
        assert_eq!(dashboard.json()["sample_rates"]["slow_requests"], expected);
    }
}

#[tokio::test]
async fn numeric_text_thresholds_apply_to_scalar_rules_and_defaults() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_database_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let configuration = app.app().config().unwrap();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    for (threshold, expected) in [
        (json!("0"), 1.0),
        (json!("1e6"), 1.0),
        (json!([["#^/api/items#", "0"], ["default", "1000000"]]), 2.0),
        (
            json!([
                ["#^/api/items#", null],
                ["#.*#", "1000000"],
                ["default", "0"]
            ]),
            3.0,
        ),
        (json!({"default":"1000000"}), 3.0),
    ] {
        configuration
            .set("pulse.recorders.SlowRequests.threshold", threshold.clone())
            .unwrap();
        app.get("/api/items/threshold").await.unwrap().assert_ok();
        let recorded = storage
            .aggregate_total(&["slow_request".into()], "count", 3600)
            .await
            .unwrap();
        assert_eq!(
            recorded.get("slow_request").copied().flatten(),
            Some(expected),
            "threshold={threshold}",
        );
    }
}

fn ingest_configuration_app() -> TestApp {
    TestApp::create(|builder| {
        builder
            .with_config(recorder_database_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(
                Routing::default().api(|router: &mut openrust::routing::Router| {
                    router.get("/trim-lottery", trim_lottery_http);
                    router.get("/buffer-limit", buffer_limit_http);
                    router.get("/storage-settings", storage_settings_http);
                    Ok(())
                }),
            )
    })
    .unwrap()
}

#[tokio::test]
async fn database_storage_reads_current_chunk_and_retention_in_one_request() {
    let mut app = ingest_configuration_app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/storage-settings")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({
            "before_change":2,"after_change":3,"after_rejected_write":6,
            "after_trim":3,"after_default_trim":6,
            "numeric_chunk_writes":[2,2,2,2,2,3],"after_numeric_chunks":24
        }));
}

fn storage_settings_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::support::facades::{Config, Facade as _};
    use openrust_pulse::{Item, Value};
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    Box::pin(async {
        let config = Config::get_facade_root()?;
        let storage = openrust::resolve::<DatabaseStorage>().await?;
        let writes = Arc::new(AtomicUsize::new(0));
        let observed = Arc::clone(&writes);
        storage.connection().listen(move |info| {
            if info.sql.starts_with("insert ") && info.sql.contains("pulse_values") {
                observed.fetch_add(1, Ordering::Relaxed);
            }
        });
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = i64::try_from(now.as_secs()).unwrap();
        let metrics = |prefix: &str, timestamp| {
            [1, 2, 3].map(|index| {
                Item::Value(Value::new(
                    timestamp,
                    "storage-settings",
                    format!("{prefix}-{index}"),
                    "recorded",
                ))
            })
        };

        storage
            .store(&metrics("older", now - 4 * 3600))
            .await
            .unwrap();
        let before_change = writes.swap(0, Ordering::Relaxed);
        config.set("pulse.storage.database.chunk", json!(1))?;
        storage.store(&metrics("fresh", now)).await.unwrap();
        let after_change = writes.load(Ordering::Relaxed);
        config.set("pulse.storage.database.chunk", json!(0))?;
        assert!(matches!(
            storage.store(&metrics("rejected", now)).await,
            Err(openrust_pulse::Error::InvalidConfiguration(_))
        ));
        let count = || async {
            storage
                .values("storage-settings", None)
                .await
                .unwrap()
                .len()
        };
        let after_rejected_write = count().await;

        config.set("pulse.storage.trim.keep", json!("1 hour"))?;
        storage.trim().await.unwrap();
        let after_trim = count().await;
        config.set("pulse.storage.database.chunk", json!(2))?;
        config.set("pulse.storage.trim.keep", json!(null))?;
        storage
            .store(&metrics("default-retention", now - 4 * 3600))
            .await
            .unwrap();
        storage.trim().await.unwrap();
        let after_default_trim = count().await;

        writes.store(0, Ordering::Relaxed);
        let mut numeric_chunk_writes = Vec::new();
        for (index, size) in [
            json!("2"),
            json!(" 2 "),
            json!("2.0"),
            json!("2e0"),
            json!(2.0),
            json!("1e0"),
        ]
        .into_iter()
        .enumerate()
        {
            config.set("pulse.storage.database.chunk", size)?;
            let prefix = format!("numeric-{index}");
            storage.store(&metrics(&prefix, now)).await.unwrap();
            numeric_chunk_writes.push(writes.swap(0, Ordering::Relaxed));
        }
        for size in ["0", "-1", "1.5", "18446744073709551616", "two"] {
            config.set("pulse.storage.database.chunk", json!(size))?;
            assert!(matches!(
                storage.store(&metrics("invalid-numeric", now)).await,
                Err(openrust_pulse::Error::InvalidConfiguration(_))
            ));
        }
        assert_eq!(writes.load(Ordering::Relaxed), 0);
        let after_numeric_chunks = count().await;
        Response::json(
            http::StatusCode::OK,
            json!({
                "before_change":before_change, "after_change":after_change,
                "after_rejected_write":after_rejected_write, "after_trim":after_trim,
                "after_default_trim":after_default_trim,
                "numeric_chunk_writes":numeric_chunk_writes,
                "after_numeric_chunks":after_numeric_chunks
            }),
        )
    })
}

#[tokio::test]
async fn ingest_reads_the_current_buffer_limit_in_the_same_http_request() {
    let mut app = ingest_configuration_app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/buffer-limit")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!([0, 2, 3, 3, 4, 4, 6, 7, 7, 9, 2]));
}

fn buffer_limit_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::support::facades::{Config, Facade as _};
    use openrust_pulse::facades::Pulse;
    use std::sync::atomic::{AtomicUsize, Ordering};

    Box::pin(async {
        let config = Config::get_facade_root()?;
        let count = || async { Pulse::values("buffer-probe", None).await.unwrap().len() };
        let set = |key| async move {
            Pulse::set("buffer-probe", key, "probe", None)
                .await
                .unwrap()
        };
        set("first").await;
        let initial = count().await;
        config.set("pulse.ingest.buffer", json!(1))?;
        set("second").await;
        let reduced = count().await;
        config.set("pulse.ingest.buffer", json!(0))?;
        set("third").await;
        let immediate = count().await;
        config.set("pulse.ingest.buffer", json!(null))?;
        set("fourth").await;
        let default = count().await;
        Pulse::ingest().await.unwrap();
        let finished = count().await;
        let errors = Arc::new(AtomicUsize::new(0));
        let observed = Arc::clone(&errors);
        Pulse::handle_exceptions_using(move |error| {
            assert!(matches!(
                error,
                openrust_pulse::Error::InvalidConfiguration(_)
            ));
            observed.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        config.set("pulse.ingest.buffer", json!("1e0"))?;
        set("fifth").await;
        let at_text_limit = count().await;
        set("sixth").await;
        let over_text_limit = count().await;
        config.set("pulse.ingest.buffer", json!("0"))?;
        set("seventh").await;
        let zero_text_limit = count().await;
        config.set("pulse.ingest.buffer", json!("-1"))?;
        set("eighth").await;
        config.set("pulse.ingest.buffer", json!("18446744073709551616"))?;
        set("ninth").await;
        let invalid_text_limit = count().await;
        Pulse::ingest().await.unwrap();
        config.set("pulse.ingest.buffer", json!(null))?;
        Response::json(
            http::StatusCode::OK,
            [
                initial,
                reduced,
                immediate,
                default,
                finished,
                at_text_limit,
                over_text_limit,
                zero_text_limit,
                invalid_text_limit,
                count().await,
                errors.load(Ordering::Relaxed),
            ],
        )
    })
}

#[tokio::test]
async fn ingest_reads_the_current_trim_lottery_in_the_same_http_request() {
    let mut app = ingest_configuration_app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/trim-lottery")
        .await
        .unwrap()
        .assert_ok()
        .assert_exact_json(json!({
            "after_enabled":0,"after_fallback":0,"fresh":2,"invalid_retained":1,"errors":1
        }));
}

fn trim_lottery_http(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    use openrust::support::facades::{Config, Facade as _};
    use openrust_pulse::facades::Pulse;
    use std::sync::atomic::{AtomicUsize, Ordering};

    Box::pin(async {
        let config = Config::get_facade_root()?;
        let stale_keys = ["stale".into(), "stale-again".into()];
        let read_stale = || Pulse::values("trim-probe", Some(&stale_keys));
        config.set("pulse.ingest.trim_lottery", json!([1, 1]))?;
        Pulse::set("trim-probe", "stale", "old", Some(1))
            .await
            .unwrap();
        assert_eq!(Pulse::ingest().await.unwrap(), 1);
        assert_eq!(read_stale().await.unwrap().len(), 1);

        config.set("pulse.ingest.trim.lottery", json!([1, 1]))?;
        Pulse::set("trim-probe", "fresh", "new", None)
            .await
            .unwrap();
        assert_eq!(Pulse::ingest().await.unwrap(), 1);
        let after_enabled = read_stale().await.unwrap().len();

        config.set("pulse.ingest.trim.lottery", json!([0, 1]))?;
        Pulse::set("trim-probe", "stale-again", "old", Some(1))
            .await
            .unwrap();
        assert_eq!(Pulse::ingest().await.unwrap(), 1);
        assert!(
            read_stale()
                .await
                .unwrap()
                .iter()
                .any(|row| row.get("key") == Some(&"stale-again".into()))
        );

        config.set("pulse.ingest.trim.lottery", json!(null))?;
        Pulse::set("trim-probe", "fresh-again", "new", None)
            .await
            .unwrap();
        assert_eq!(Pulse::ingest().await.unwrap(), 1);
        let after_fallback = read_stale().await.unwrap().len();
        let fresh = Pulse::values("trim-probe", Some(&["fresh".into(), "fresh-again".into()]))
            .await
            .unwrap()
            .len();

        let errors = Arc::new(AtomicUsize::new(0));
        let observed = errors.clone();
        Pulse::handle_exceptions_using(move |error| {
            assert!(matches!(
                error,
                openrust_pulse::Error::InvalidConfiguration(_)
            ));
            observed.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
        config.set("pulse.ingest.trim.lottery", json!([1, 0]))?;
        Pulse::set("trim-probe", "stale-invalid", "old", Some(1))
            .await
            .unwrap();
        assert_eq!(Pulse::ingest().await.unwrap(), 1);
        let invalid_retained = Pulse::values("trim-probe", Some(&["stale-invalid".into()]))
            .await
            .unwrap()
            .len();
        config.set("pulse.ingest.trim.lottery", json!([0, 1]))?;
        Response::json(
            http::StatusCode::OK,
            json!({
                "after_enabled":after_enabled, "after_fallback":after_fallback, "fresh":fresh,
                "invalid_retained":invalid_retained, "errors":errors.load(Ordering::Relaxed)
            }),
        )
    })
}

#[tokio::test]
async fn dashboard_and_partial_metrics_recheck_application_middleware() {
    use openrust::{
        contracts::http::Middleware,
        http::{Body, BorrowedNext, StatusCode},
    };

    struct PulseAccess(&'static str);

    impl Middleware for PulseAccess {
        fn handle<'a>(
            &'a self,
            request: &'a mut Request,
            next: BorrowedNext<'a>,
        ) -> HttpFuture<'a, Result<Response, HttpError>> {
            Box::pin(async move {
                if request
                    .headers()
                    .get("x-fixture-access")
                    .and_then(|value| value.to_str().ok())
                    != Some(self.0)
                {
                    return Err(HttpError::AuthorizationDenied("没有看板访问权限".into()));
                }
                Ok(next.run(request).await)
            })
        }
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["middleware"] = json!([
                    "web",
                    "openrust_pulse::http::middleware::Authorize",
                    "fixture.pulse-access:pulse-view"
                ]);
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_middleware(|middleware, _| {
                middleware.alias(
                    "fixture.pulse-access:pulse-view",
                    Arc::new(PulseAccess("pulse-view")),
                );
            })
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();

    let card = "/pulse/api/metrics?cards=cache";
    for (path, access, expected) in [
        ("/pulse", "denied", StatusCode::FORBIDDEN),
        ("/pulse", "pulse-view", StatusCode::OK),
        (card, "pulse-view", StatusCode::OK),
        (card, "denied", StatusCode::FORBIDDEN),
        (card, "pulse-view", StatusCode::OK),
    ] {
        let request = http::Request::builder()
            .method("GET")
            .uri(path)
            .header("x-fixture-access", access)
            .body(Body::empty())
            .unwrap();
        app.call(request).await.unwrap().assert_status(expected);
    }
}

#[tokio::test]
async fn dashboard_rechecks_a_browser_session_after_sign_out() {
    use openrust::{
        auth::access::{GateRegistry, Response as GateResponse},
        contracts::auth::StatefulGuard,
        database::{DatabaseManager, Value as DbValue},
        http::{Body, StatusCode},
        routing::RoutingError,
        support::facades::Auth,
    };

    fn sign_in(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            Auth::session_guard(request, None)?
                .login_using_id(&42_u64.into(), false)
                .await?;
            Ok(Response::empty(StatusCode::NO_CONTENT))
        })
    }

    fn sign_out(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            Auth::session_guard(request, None)?.logout().await?;
            Ok(Response::empty(StatusCode::NO_CONTENT))
        })
    }

    fn session_routes() -> Result<(), RoutingError> {
        Route::get("/fixture/sign-in", sign_in)?;
        Route::get("/fixture/sign-out", sign_out)?;
        Ok(())
    }

    fn request(path: &str, cookie: &str) -> http::Request<Body> {
        http::Request::builder()
            .method("GET")
            .uri(path)
            .header(http::header::COOKIE, cookie)
            .body(Body::empty())
            .unwrap()
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = usage_user_config(root, env)?;
                values.get_mut("app").unwrap()["env"] = json!("production");
                values.get_mut("auth").unwrap()["guards"]["web"]["driver"] = json!("session");
                values.get_mut("session").unwrap()["cookie"] = json!("pulse-session-fixture");
                let ignore = json!(["#^/pulse(?:/|$)#", "#^/fixture/sign-in$#"]);
                values.get_mut("pulse").unwrap()["recorders"] = json!({
                    "SlowRequests":{"threshold":0,"ignore":ignore},
                    "UserRequests":{"ignore":ignore}
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider)])
            .with_route_files(Routing::default().web(session_routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let application = app.app();
    application
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define_guest("viewPulse", |user, _| {
            Box::pin(async move {
                Ok(if user.is_some() {
                    GateResponse::allow()
                } else {
                    GateResponse::deny("没有看板访问权限")
                })
            })
        });
    let connection = application
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    connection
        .get_schema_builder()
        .create("pulse_test_users", |table| {
            table.id();
            table.string("name", 255);
            table.string("password", 255);
            table.string("remember_token", 100).nullable();
        })
        .await
        .unwrap();
    connection
        .table("pulse_test_users")
        .insert(&[BTreeMap::from([
            ("id".into(), DbValue::from(42_i64)),
            ("name".into(), DbValue::from("Pulse session user")),
            ("password".into(), DbValue::from("用于登录测试的固定指纹")),
        ])])
        .await
        .unwrap();

    let card = "/pulse/api/metrics?cards=cache";
    app.get("/pulse")
        .await
        .unwrap()
        .assert_status(StatusCode::FORBIDDEN);
    let signed_in = app.get("/fixture/sign-in").await.unwrap();
    signed_in.assert_status(StatusCode::NO_CONTENT);
    let cookie = signed_in
        .headers()
        .get_all(http::header::SET_COOKIE)
        .iter()
        .filter_map(|header| header.to_str().ok())
        .filter_map(|header| header.split(';').next())
        .find(|cookie| cookie.starts_with("pulse-session-fixture="))
        .unwrap();
    for path in ["/pulse", card] {
        app.call(request(path, cookie)).await.unwrap().assert_ok();
    }
    app.call(request("/fixture/sign-out", cookie))
        .await
        .unwrap()
        .assert_status(StatusCode::NO_CONTENT);
    for path in [card, "/pulse"] {
        app.call(request(path, cookie))
            .await
            .unwrap()
            .assert_status(StatusCode::FORBIDDEN);
    }
    app.call(request("/fixture/sign-out", cookie))
        .await
        .unwrap()
        .assert_status(StatusCode::NO_CONTENT);

    let store = app.app().make::<DatabaseStorage>().await.unwrap();
    let connection = store.connection();
    for kind in ["user_request", "slow_user_request"] {
        let keys = connection
            .table("pulse_entries")
            .r#where("type", "=", kind)
            .pluck_values("key")
            .await
            .unwrap();
        assert_eq!(keys, [DbValue::Text("42".into())], "{kind}");
    }
    let requests = connection
        .table("pulse_entries")
        .r#where("type", "=", "slow_request")
        .pluck_values("key")
        .await
        .unwrap();
    assert_eq!(requests.len(), 2);
    for key in requests {
        let DbValue::Text(key) = key else {
            panic!("慢请求条目缺少文本键")
        };
        let key: serde_json::Value = serde_json::from_str(&key).unwrap();
        assert_eq!(key[0], "GET");
        assert_eq!(key[1], "/fixture/sign-out");
    }
}

#[tokio::test]
async fn queued_artisan_recorders_filter_by_display_name() {
    use openrust::{
        contracts::queue::JobHandler,
        database::Value as DbValue,
        queue::{JobContext, Payload, QueueFuture, QueueResult},
        support::facades::{Artisan, Auth, Bus},
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ChainStep(AtomicUsize);
    impl JobHandler for ChainStep {
        fn handle<'a>(
            &'a self,
            _: &'a mut JobContext<'_>,
            _: &'a Payload,
        ) -> QueueFuture<'a, QueueResult<()>> {
            Box::pin(async move {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(())
            })
        }
    }

    fn transport() -> (&'static str, serde_json::Value) {
        if let Ok(url) = std::env::var("PULSE_TEST_SQS_URL") {
            return (
                "sqs",
                json!({"driver":"sqs","queue":url,"endpoint":std::env::var("PULSE_TEST_SQS_ENDPOINT").unwrap(),"region":"us-east-1","key":"test","secret":"test","block_for":0}),
            );
        }
        if let Ok(port) = std::env::var("PULSE_TEST_BEANSTALKD_PORT") {
            return (
                "beanstalkd",
                json!({"driver":"beanstalkd","host":"127.0.0.1","port":port.parse::<u16>().unwrap(),"block_for":0}),
            );
        }
        (
            "database",
            json!({"driver":"database","table":"jobs","retry_after":90}),
        )
    }

    fn enqueue(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            Auth::user(request).await?;
            for name in ["pulse-probe:ignored", "pulse-probe:kept"] {
                Artisan::queue(name, &[]).dispatch().await.unwrap();
            }
            Ok(Response::from("queued"))
        })
    }

    fn enqueue_chain(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            Bus::chain([0, 1].map(|index| Payload::new("pulse-chain-step", index).unwrap()))
                .on_connection(transport().0)
                .dispatch()
                .await
                .unwrap();
            Ok(Response::from("queued"))
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                let (driver, settings) = transport();
                values.insert(
                    "queue".into(),
                    json!({
                        "default":driver,
                        "connections":{(driver):settings},
                        "failed":{"driver":"null"}
                    }),
                );
                let ignore = json!(["/^pulse-probe:ignored$/"]);
                values.get_mut("pulse").unwrap()["recorders"] = json!({
                    "Queues":{"ignore":ignore},
                    "UserJobs":{"ignore":ignore},
                    "SlowJobs":{"ignore":ignore,"threshold":0}
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(
                Routing::default()
                    .api(|| {
                        Route::get("/queue-commands", enqueue)?;
                        Route::get("/queue-chain", enqueue_chain)?;
                        Ok(())
                    })
                    .commands(|| {
                        Artisan::command("pulse-probe:ignored", |_| {})?;
                        Artisan::command("pulse-probe:kept", |_| {})?;
                        Ok(())
                    }),
            )
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let connection = storage.connection();
    let (driver, _) = transport();
    if driver == "database" {
        connection
            .get_schema_builder()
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
    }

    app.get("/api/queue-commands?user=1")
        .await
        .unwrap()
        .assert_ok();
    let manager = app
        .app()
        .make::<openrust::queue::QueueManager>()
        .await
        .unwrap();
    let queue = manager.connection(Some(driver)).unwrap();
    assert_eq!(queue.size(None).await.unwrap(), 2);
    if driver == "database" {
        let queued = connection
            .table("jobs")
            .order_by_column("id", "asc")
            .get_rows()
            .await
            .unwrap();
        assert_eq!(queued.len(), 2);
        for (row, name) in queued
            .iter()
            .zip(["pulse-probe:ignored", "pulse-probe:kept"])
        {
            let Some(DbValue::Text(raw)) = row.get("payload") else {
                panic!("missing payload")
            };
            let payload: Payload = serde_json::from_str(raw).unwrap();
            assert_eq!(payload.name(), "artisan.queued_command");
            assert_eq!(payload.display_name(), name);
        }
    }

    app.artisan([
        "queue:work",
        driver,
        "--stop-when-empty",
        "--sleep=0",
        "--memory=0",
    ])
    .await
    .assert_successful();
    assert_eq!(queue.size(None).await.unwrap(), 0);
    let counts = storage
        .aggregate_total(
            &["queued", "processing", "processed", "failed"].map(str::to_owned),
            "count",
            3600,
        )
        .await
        .unwrap();
    for kind in ["queued", "processing", "processed"] {
        assert_eq!(counts.get(kind), Some(&Some(1.0)), "{kind}");
    }
    assert!(!counts.contains_key("failed"));
    for (kind, key) in [("user_job", "42"), ("slow_job", "pulse-probe:kept")] {
        let rows = connection
            .table("pulse_entries")
            .r#where("type", "=", kind)
            .get_rows()
            .await
            .unwrap();
        assert_eq!(rows.len(), 1, "{kind}");
        assert_eq!(rows[0].get("key"), Some(&DbValue::Text(key.into())));
    }

    if driver != "database" {
        let handler = Arc::new(ChainStep(AtomicUsize::new(0)));
        manager
            .register("pulse-chain-step", handler.clone())
            .unwrap();
        app.get("/api/queue-chain").await.unwrap().assert_ok();
        let before = storage
            .aggregate_total(&["queued".into()], "count", 3600)
            .await
            .unwrap();
        assert_eq!(before["queued"], Some(2.0));
        app.artisan([
            "queue:work",
            driver,
            "--stop-when-empty",
            "--sleep=0",
            "--memory=0",
        ])
        .await
        .assert_successful();
        assert_eq!(handler.0.load(Ordering::Relaxed), 2);
        assert_eq!(queue.size(None).await.unwrap(), 0);
        let counts = storage
            .aggregate_total(&["queued".into(), "processed".into()], "count", 3600)
            .await
            .unwrap();
        assert_eq!(counts["queued"], Some(3.0));
        assert_eq!(counts["processed"], Some(3.0));
    }
}

#[tokio::test]
async fn slow_queries_use_the_query_event_source_and_respect_the_location_switch() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"]["SlowQueries"] =
                    json!({"threshold":0,"location":true});
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider)])
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let response = app.get("/api/query-source").await.unwrap();
    response.assert_ok();
    let mut expected = response.try_json::<String>().unwrap();
    if let Some(prefix) = option_env!("PULSE_TEST_INTERNAL_SOURCE") {
        assert!(expected.starts_with(prefix), "{expected}");
        expected.clear();
    }
    let config = app.app().config().unwrap();
    for disabled in [json!(false), serde_json::Value::Null, json!(0), json!("0")] {
        config
            .set("pulse.recorders.SlowQueries.location", disabled)
            .unwrap();
        app.get("/api/query-source").await.unwrap().assert_ok();
    }

    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let rows = storage
        .connection()
        .table("pulse_entries")
        .r#where("type", "=", "slow_query")
        .get_rows()
        .await
        .unwrap();
    let locations: Vec<_> = rows
        .iter()
        .filter_map(|row| {
            let openrust::database::Value::Text(key) = row.get("key")? else {
                return None;
            };
            let key: serde_json::Value = serde_json::from_str(key).unwrap();
            (key[0] == "select 42 as pulse_source_probe").then(|| key[1].clone())
        })
        .collect();
    assert_eq!(locations.len(), 5);
    assert!(locations.contains(&json!(expected)));
    assert_eq!(locations.iter().filter(|value| value.is_null()).count(), 4);
}

#[tokio::test]
async fn slow_query_filter_matches_full_sql_before_limiting_the_stored_key() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"]["SlowQueries"] = json!({
                    "threshold": 0,
                    "location": false,
                    "max_query_length": 9,
                    "ignore": ["#pulse_source_probe$#"]
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider)])
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/query-source").await.unwrap().assert_ok();
    let config = app.app().config().unwrap();
    config
        .set("pulse.recorders.SlowQueries.ignore", json!([]))
        .unwrap();
    app.get("/api/query-source").await.unwrap().assert_ok();
    for limit in [json!(0), json!("9"), json!("9e0"), json!("0")] {
        config
            .set("pulse.recorders.SlowQueries.max_query_length", limit)
            .unwrap();
        app.get("/api/query-source").await.unwrap().assert_ok();
    }

    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    for (sql, expected) in [("select 42...", 3), ("select 42 as pulse_source_probe", 2)] {
        let rows = storage
            .connection()
            .table("pulse_entries")
            .r#where("type", "=", "slow_query")
            .r#where("key", "=", json!([sql, null]).to_string())
            .get_rows()
            .await
            .unwrap();
        assert_eq!(rows.len(), expected, "{sql}");
    }
}

#[tokio::test]
async fn provider_is_lazy_and_native_http_lifecycles_record_canonical_route_paths() {
    let mut app = app();
    app.boot().await.unwrap();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    assert!(
        !storage
            .connection()
            .get_schema_builder()
            .has_table("pulse_entries")
            .await
            .unwrap()
    );
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/items/12").await.unwrap().assert_ok();
    app.get("/api/items/99").await.unwrap().assert_ok();
    app.get("/api/missing")
        .await
        .unwrap()
        .assert_status(openrust::http::StatusCode::NOT_FOUND);
    app.get("/missing")
        .await
        .unwrap()
        .assert_status(openrust::http::StatusCode::NOT_FOUND);
    let rows = storage
        .connection()
        .table("pulse_entries")
        .r#where("type", "=", "slow_request")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    let mut fallback = 0;
    for row in rows {
        let Some(openrust::database::Value::Text(key)) = row.get("key") else {
            panic!()
        };
        let key: serde_json::Value = serde_json::from_str(key).unwrap();
        if key == json!(["GET", "/api/{fallbackPlaceholder?}", "Closure"]) {
            fallback += 1;
        } else {
            assert_eq!(key, json!(["GET", "/api/items/{id}", "provider::item"]));
        }
    }
    assert_eq!(fallback, 1);
    app.artisan(["vendor:publish", "--tag=pulse-config"])
        .await
        .assert_successful();
    let config = app.root().join("config/pulse.rs");
    std::fs::write(&config, "// custom").unwrap();
    app.artisan(["vendor:publish", "--tag=pulse-config"])
        .await
        .assert_successful();
    assert_eq!(std::fs::read_to_string(config).unwrap(), "// custom");
}
#[tokio::test]
async fn scoped_buffers_share_filters_but_never_measure_pulse_own_storage() {
    let mut app = app();
    app.boot().await.unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let application = app.app();
    let pulse = application.make::<Pulse>().await.unwrap();
    pulse.filter(|item| Ok(!matches!(item,openrust_pulse::Item::Entry(e) if e.key=="hidden")));
    pulse.record("custom", "hidden", None, None).await.count();
    pulse.record("custom", "shown", None, None).await.count();
    assert_eq!(pulse.ingest().await, 1);
    let storage = application.make::<DatabaseStorage>().await.unwrap();
    assert_eq!(
        storage
            .connection()
            .table("pulse_entries")
            .count_column("*")
            .await
            .unwrap(),
        1
    );
    let storage_dyn: Arc<dyn openrust_pulse::storage::Storage> = storage.clone();
    let local = Pulse::new(
        storage_dyn.clone(),
        Arc::new(openrust_pulse::ingests::StorageIngest(storage_dyn)),
    )
    .with_buffer(1)
    .with_trim_lottery(openrust::support::Lottery::odds(0, 1).unwrap());
    local.record("buffer", "one", Some(1), None).await.count();
    // Upstream flushes before the second record's returned builder is mutated.
    local.record("buffer", "two", Some(2), None).await.count();
    assert!(!local.wants_ingesting());
    local
        .ignore(async {
            local.record("ignored", "none", None, None).await.count();
        })
        .await;
    assert!(!local.wants_ingesting());
    assert!(local.is_recording());
    local
        .lazy(|pulse| {
            Box::pin(async move {
                pulse.record("lazy", "one", None, None).await.count();
                Ok(())
            })
        })
        .await;
    assert_eq!(local.ingest().await, 1);
}

fn dashboard_cache_config(
    root: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let mut values = recorder_database_config(root, env)?;
    values.get_mut("pulse").unwrap()["recorders"]["SlowRequests"] = false.into();
    if let Ok(url) = std::env::var("PULSE_TEST_CARD_REDIS_URL") {
        let prefix = root.file_name().unwrap().to_string_lossy();
        values.get_mut("database").unwrap()["redis"] = json!({
            "options":{"prefix":format!("{prefix}:")},
            "default":{"url":url},
        });
        values.get_mut("cache").unwrap()["stores"]["cards"] =
            json!({"driver":"redis","connection":"default"});
        values.get_mut("pulse").unwrap()["cache"] = json!("cards");
    }
    Ok(values)
}

#[tokio::test]
async fn dashboard_selected_cards_skip_unrequested_queries_and_keep_the_complete_response() {
    use openrust::{contracts::foundation::Application as _, http::StatusCode};

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(dashboard_cache_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let target = "/pulse/api/metrics";
    let all = app.get(target).await.unwrap();
    all.assert_ok();
    let all = all.json();
    for card in ["servers", "requests", "jobs", "cache", "queues"] {
        assert!(all.get(card).is_some(), "{card}");
        assert!(all["query_timing"].get(card).is_some(), "{card}");
    }
    for invalid in ["", "servers,unknown", "queues,"] {
        app.get(&format!("{target}?cards={invalid}"))
            .await
            .unwrap()
            .assert_status(StatusCode::BAD_REQUEST);
    }
    app.get(&format!("{target}?cards=requests&usage%5B%5D=jobs"))
        .await
        .unwrap()
        .assert_status(StatusCode::BAD_REQUEST);

    let config = app.app().config().unwrap();
    config
        .set(
            "pulse.dashboard.servers.ignore_after",
            json!("invalid-duration"),
        )
        .unwrap();
    for url in [target.to_owned(), format!("{target}?cards=servers")] {
        app.get(&url)
            .await
            .unwrap()
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    }
    for unused in ["usage%5B%5D=jobs", "slow-queries%5B%5D=count"] {
        app.get(&format!("{target}?cards=cache,queues&{unused}"))
            .await
            .unwrap()
            .assert_ok();
    }
    let subset = app
        .get(&format!("{target}?cards=cache,queues&usage=invalid"))
        .await
        .unwrap();
    subset.assert_ok();
    let subset = subset.json();
    for key in ["cache", "cache_totals", "queues", "queue_sample_rate"] {
        assert_eq!(subset.get(key), all.get(key), "{key}");
    }
    assert_eq!(subset["sample_rates"], json!({}));
    for key in [
        "servers",
        "server_graphs",
        "requests",
        "jobs",
        "slow_requests",
    ] {
        assert!(subset.get(key).is_none(), "{key}");
        assert!(subset["query_timing"].get(key).is_none(), "{key}");
    }
    for key in ["cache", "cache_totals", "queues"] {
        assert_eq!(subset["query_timing"][key], all["query_timing"][key]);
    }
}

#[tokio::test]
async fn dashboard_slow_cards_cache_queries_by_card_order_and_period() {
    use openrust::{
        contracts::cache::Repository as _,
        support::{Date, DateTimezone},
    };

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(dashboard_cache_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.travel_to(Date::from_utc(
        "2026-11-26T13:00:00.654321Z".parse().unwrap(),
        DateTimezone::UTC,
    ));
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let timestamp = jiff::Timestamp::now().as_second();
    let kinds = [
        ("slow_requests", "slow_request"),
        ("slow_queries", "slow_query"),
        ("slow_jobs", "slow_job"),
        ("slow_outgoing_requests", "slow_outgoing_request"),
        ("exceptions", "exception"),
    ];
    let entries = |name, value| {
        kinds.map(|(_, kind)| {
            openrust_pulse::Entry::new(timestamp, kind, name, Some(value))
                .count()
                .max()
                .into()
        })
    };
    storage.store(&entries("before", 100)).await.unwrap();
    let first = app.get("/pulse/api/metrics?period=1h").await.unwrap();
    first.assert_ok();
    let first = first.json();
    for (card, _) in kinds {
        let timing = &first["query_timing"][card];
        assert_eq!(timing["run_at"], "2026-11-26 13:00:00", "{card}");
        assert!(
            timing["time"].as_f64().is_some_and(|time| time >= 0.0),
            "{card}"
        );
    }
    if std::env::var_os("PULSE_TEST_CARD_REDIS_URL").is_some() {
        let manager = app
            .app()
            .make::<openrust::cache::CacheManager>()
            .await
            .unwrap();
        let cache = manager.store(Some("cards")).unwrap();
        assert!(
            cache
                .get("pulse:card:query:slow_requests:max:1h")
                .await
                .unwrap()
                .is_some()
        );
    }
    storage.store(&entries("after", 200)).await.unwrap();

    let order = "slow-requests=count&slow-queries=count&slow-jobs=count&slow-outgoing-requests=count&exceptions=latest";
    for (query, expected) in [
        ("period=1h".to_owned(), 1),
        (format!("period=1h&{order}"), 2),
        ("period=6h".to_owned(), 2),
    ] {
        let response = app
            .get(&format!("/pulse/api/metrics?{query}"))
            .await
            .unwrap();
        response.assert_ok();
        let response = response.json();
        for (card, _) in kinds {
            let rows = response[card].as_array().unwrap();
            assert_eq!(rows.len(), expected, "{query}, {card}");
            if expected == 1 {
                assert_eq!(response[card], first[card]);
                assert_eq!(response["query_timing"][card], first["query_timing"][card]);
            }
        }
    }

    tokio::time::sleep(std::time::Duration::from_millis(5200)).await;
    app.travel_to(Date::from_utc(
        "2026-11-26T13:00:06Z".parse().unwrap(),
        DateTimezone::UTC,
    ));
    let response = app.get("/pulse/api/metrics?period=1h").await.unwrap();
    response.assert_ok();
    let response = response.json();
    for (card, _) in kinds {
        assert_eq!(response[card].as_array().unwrap().len(), 2, "{card}");
        assert_eq!(
            response["query_timing"][card]["run_at"], "2026-11-26 13:00:06",
            "{card}"
        );
    }
}

#[tokio::test]
async fn dashboard_usage_cache_and_queue_cards_share_five_second_query_results() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(dashboard_cache_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let timestamp = jiff::Timestamp::now().as_second();
    let rows = |key| {
        ["user_request", "user_job", "cache_hit", "queued"].map(|kind| {
            openrust_pulse::Entry::new(timestamp, kind, key, None)
                .count()
                .into()
        })
    };
    let config = app.app().config().unwrap();
    config
        .set("pulse.recorders.Queues.sample_rate", json!(0.4))
        .unwrap();
    let target = "/pulse/api/metrics?period=1h";
    storage.store(&rows("1")).await.unwrap();
    let first = app.get(target).await.unwrap();
    first.assert_ok();
    let first = first.json();
    assert_eq!(first["queue_sample_rate"], 0.4);

    storage.store(&rows("2")).await.unwrap();
    config
        .set("pulse.recorders.Queues.sample_rate", json!(0.8))
        .unwrap();

    let replay = app.get("/pulse/api/metrics?period=1_hour").await.unwrap();
    replay.assert_ok();
    let replay = replay.json();
    assert_eq!(replay["queue_sample_rate"], 0.8);
    assert_eq!(
        replay["query_timing"]["queues"],
        first["query_timing"]["queues"]
    );

    let new_period = app.get("/pulse/api/metrics?period=6h").await.unwrap();
    new_period.assert_ok();
    let new_period = new_period.json();
    let cards = ["requests", "jobs", "cache", "cache_totals", "queues"];
    for card in cards {
        assert_eq!(replay[card], first[card], "{card}");
        assert_ne!(new_period[card], first[card], "{card}");
    }

    tokio::time::sleep(std::time::Duration::from_millis(5200)).await;
    let refreshed = app.get(target).await.unwrap();
    refreshed.assert_ok();
    let refreshed = refreshed.json();
    for card in cards {
        assert_ne!(refreshed[card], first[card], "{card}");
    }
    assert_eq!(refreshed["cache_totals"]["hits"], 2.0);
}

#[tokio::test]
async fn dashboard_sample_rates_follow_each_recorder_without_scaling_cached_rows() {
    use openrust::{contracts::foundation::Application as _, support::php_float_cast};

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(dashboard_cache_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let store = app.app().make::<DatabaseStorage>().await.unwrap();
    let config = app.app().config().unwrap();
    let timestamp = jiff::Timestamp::now().as_second();
    let configured = [
        ("requests", "user_request", "UserRequests", 0.4),
        ("slow_requests", "slow_request", "SlowRequests", 0.5),
        ("slow_queries", "slow_query", "SlowQueries", 0.25),
        ("slow_jobs", "slow_job", "SlowJobs", 0.1),
        (
            "slow_outgoing_requests",
            "slow_outgoing_request",
            "SlowOutgoingRequests",
            0.2,
        ),
        ("exceptions", "exception", "Exceptions", 0.8),
        ("jobs", "user_job", "UserJobs", 0.6),
    ];
    for (_, _, recorder, rate) in configured {
        config
            .set(
                &format!("pulse.recorders.{recorder}"),
                json!({"enabled":false,"sample_rate":rate}),
            )
            .unwrap();
    }
    for kind in configured
        .map(|(_, kind, _, _)| kind)
        .into_iter()
        .chain(["slow_user_request"])
    {
        let entries = [(); 3].map(|()| {
            openrust_pulse::Entry::new(timestamp, kind, "42", Some(timestamp))
                .count()
                .max()
                .into()
        });
        store.store(&entries).await.unwrap();
    }

    let target = "/pulse/api/metrics?period=1h";
    let first = app.get(target).await.unwrap();
    first.assert_ok();
    let first = first.json();
    for (card, _, _, rate) in configured {
        assert_eq!(first["sample_rates"][card], rate, "{card}");
        assert_eq!(php_float_cast(&first[card][0]["count"]), 3.0, "{card}");
    }
    for (usage, rate) in [("slow_requests", 0.5), ("jobs", 0.6)] {
        let selected = app.get(&format!("{target}&usage={usage}")).await.unwrap();
        selected.assert_ok();
        let selected = selected.json();
        assert_eq!(selected["sample_rates"]["requests"], rate);
        assert_eq!(php_float_cast(&selected["requests"][0]["count"]), 3.0);
    }
    config
        .set("pulse.recorders.UserRequests.sample_rate", json!(0))
        .unwrap();
    let warm = app.get(target).await.unwrap();
    warm.assert_ok();
    let warm = warm.json();
    assert_eq!(warm["sample_rates"]["requests"], 0.0);
    assert_eq!(warm["requests"], first["requests"]);
    assert_eq!(
        warm["query_timing"]["requests"],
        first["query_timing"]["requests"]
    );
}

#[tokio::test]
async fn dashboard_cards_follow_fixed_orderings_and_usage_limits() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"]["SlowRequests"] = false.into();
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let timestamp = jiff::Timestamp::now().as_second();
    let cards = [
        ("slow_requests", "slow_request", "slow-requests", "count"),
        ("slow_queries", "slow_query", "slow-queries", "count"),
        ("slow_jobs", "slow_job", "slow-jobs", "count"),
        (
            "slow_outgoing_requests",
            "slow_outgoing_request",
            "slow-outgoing-requests",
            "count",
        ),
        ("exceptions", "exception", "exceptions", "latest"),
    ];
    let mut items = Vec::new();
    for (_, kind, _, _) in cards {
        for (key, value) in [("frequent", 100), ("frequent", 200), ("peak", 500)] {
            items.push(
                openrust_pulse::Entry::new(timestamp, kind, key, Some(value))
                    .count()
                    .max()
                    .into(),
            );
        }
    }
    for (kind, range) in [
        ("user_request", 1..=12),
        ("user_job", 21..=32),
        ("slow_user_request", 41..=52),
    ] {
        for user in range {
            let count = user % 20;
            for _ in 0..count {
                items.push(
                    openrust_pulse::Entry::new(timestamp, kind, user.to_string(), None)
                        .count()
                        .into(),
                );
            }
        }
    }
    storage.store(&items).await.unwrap();
    let response = app.get("/pulse/api/metrics?period=1h").await.unwrap();
    response.assert_ok();
    let default = response.json();
    let override_query = cards
        .iter()
        .map(|(_, _, query, value)| format!("{query}={value}"))
        .collect::<Vec<_>>()
        .join("&");
    let response = app
        .get(&format!(
            "/pulse/api/metrics?period=1h&{override_query}&usage=slow_requests"
        ))
        .await
        .unwrap();
    response.assert_ok();
    let selection = response.json();
    for (name, _, _, _) in cards {
        let (default_key, selected_key) = if name == "exceptions" {
            ("frequent", "peak")
        } else {
            ("peak", "frequent")
        };
        assert_eq!(default[name][0]["key"], default_key, "{name}");
        assert_eq!(selection[name][0]["key"], selected_key, "{name}");
    }
    for (data, card, expected) in [
        (&default, "requests", 12),
        (&default, "jobs", 32),
        (&selection, "requests", 52),
    ] {
        let rows = data[card].as_array().unwrap();
        let keys = rows
            .iter()
            .map(|row| row["key"].as_str().unwrap().parse::<u32>().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(keys, ((expected - 9)..=expected).rev().collect::<Vec<_>>());
    }
    let response = app
        .get("/pulse/api/metrics?usage=jobs&slow-requests=unknown&exceptions=unknown")
        .await
        .unwrap();
    response.assert_ok();
    let jobs = response.json();
    assert_eq!(jobs["requests"], default["jobs"]);
    assert_eq!(jobs["slow_requests"], default["slow_requests"]);
    assert_eq!(jobs["exceptions"], default["exceptions"]);
    app.get("/pulse/api/metrics?usage=invalid")
        .await
        .unwrap()
        .assert_status(http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn dashboard_cache_totals_count_keys_beyond_the_table_limit() {
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"]["CacheInteractions"] = json!({
                    "enabled": false,
                    "sample_rate": 0.5,
                });
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let response = app.get("/pulse/api/metrics?period=1h").await.unwrap();
    response.assert_ok();
    let empty = response.json();
    assert_eq!(
        empty["cache_totals"],
        json!({"hits":0.0,"misses":0.0,"sample_rate":0.5})
    );
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let timestamp = jiff::Timestamp::now().as_second();
    let mut entries = (0..102)
        .map(|key| {
            openrust_pulse::Entry::new(timestamp, "cache_hit", format!("key-{key}"), None)
                .count()
                .into()
        })
        .collect::<Vec<_>>();
    entries.push(
        openrust_pulse::Entry::new(timestamp, "cache_miss", "key-0", None)
            .count()
            .into(),
    );
    storage.store(&entries).await.unwrap();
    let cached = app.get("/pulse/api/metrics?period=1h").await.unwrap();
    cached.assert_ok();
    let cached = cached.json();
    assert_eq!(cached["cache"], empty["cache"]);
    assert_eq!(cached["cache_totals"], empty["cache_totals"]);
    let response = app.get("/pulse/api/metrics?period=6h").await.unwrap();
    response.assert_ok();
    let metrics = response.json();
    assert_eq!(metrics["cache"].as_array().unwrap().len(), 101);
    assert_eq!(
        metrics["cache_totals"],
        json!({"hits":102.0,"misses":1.0,"sample_rate":0.5})
    );
}

#[tokio::test]
async fn native_dashboard_gate_published_view_and_metrics_reject_invalid_periods() {
    use openrust::contracts::foundation::Application as _;
    let mut app = app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let response = app.get("/pulse").await.unwrap();
    assert_eq!(
        response.status().as_u16(),
        200,
        "{}",
        String::from_utf8_lossy(response.body())
    );
    app.get("/pulse/api/metrics?period=1h")
        .await
        .unwrap()
        .assert_ok();
    let mut unexpected = Vec::new();
    for query in [
        "period=bad",
        "period%5B%5D=6h",
        "period%5Bname%5D=6h",
        "cards%5B%5D=requests",
        "cards=requests&usage%5B%5D=jobs",
        "cards=exceptions&exceptions%5B%5D=latest",
        "cards=slow_queries&slow-queries%5Border%5D=count",
    ] {
        let response = app
            .get(&format!("/pulse/api/metrics?{query}"))
            .await
            .unwrap();
        if response.status() != openrust::http::StatusCode::BAD_REQUEST {
            unexpected.push((query, response.status()));
        }
    }
    assert!(unexpected.is_empty(), "{unexpected:?}");
    app.app()
        .config()
        .unwrap()
        .set("app.env", json!("production"))
        .unwrap();
    app.get("/pulse")
        .await
        .unwrap()
        .assert_status(openrust::http::StatusCode::FORBIDDEN);
    app.get("/pulse/api/metrics?period=1h")
        .await
        .unwrap()
        .assert_status(openrust::http::StatusCode::FORBIDDEN);
    app.app()
        .make::<openrust::auth::access::GateRegistry>()
        .await
        .unwrap()
        .define_guest("viewPulse", |_, _| {
            Box::pin(async { Ok(openrust::auth::access::Response::allow()) })
        });
    app.get("/pulse").await.unwrap().assert_ok();
    let pulse = app.app().make::<Pulse>().await.unwrap();
    let stylesheet = app.root().join("custom.css");
    std::fs::write(&stylesheet, ".custom{color:red}").unwrap();
    pulse.with_css([
        openrust_pulse::Css::Path(stylesheet.clone()),
        openrust_pulse::Css::Path(stylesheet.clone()),
        openrust_pulse::Css::Html("<style>.html{color:blue}</style>".into()),
    ]);
    assert_eq!(pulse.css().unwrap().matches(".custom").count(), 1);
    let response = app.get("/pulse").await.unwrap();
    response.assert_ok();
    let html = String::from_utf8_lossy(response.body());
    assert!(html.contains(".custom{color:red}"));
    assert!(html.contains(".html{color:blue}"));
    std::fs::remove_file(stylesheet).unwrap();
    assert!(pulse.css().is_err());
    app.get("/pulse")
        .await
        .unwrap()
        .assert_status(openrust::http::StatusCode::INTERNAL_SERVER_ERROR);
    app.artisan(["vendor:publish", "--tag=pulse-dashboard"])
        .await
        .assert_successful();
    std::fs::write(
        app.root()
            .join("resources/views/vendor/pulse/dashboard.html"),
        "<h1>Custom dashboard</h1>",
    )
    .unwrap();
    app.app()
        .make::<openrust::view::Factory>()
        .await
        .unwrap()
        .get_finder()
        .flush();
    app.get("/pulse")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("<h1>Custom dashboard</h1>");
}
#[tokio::test]
async fn native_server_beats_throttle_and_commands_use_configured_cache() {
    use openrust::contracts::foundation::Application as _;
    use openrust_pulse::recorders::{Memory, Servers};
    let mut app = app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let application = app.app();
    let servers = application.make::<Servers>().await.unwrap();
    servers.detect_cpu_using(Some(Arc::new(|| 23)));
    servers.detect_memory_using(Some(Arc::new(|| Memory {
        total: 8192,
        used: 2048,
    })));
    let config = application.config().unwrap();
    let enabled = "pulse.recorders.Servers.enabled";
    config.set(enabled, json!("0")).unwrap();
    app.artisan(["pulse:check", "--once"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    assert!(storage.values("system", None).await.unwrap().is_empty());
    config.set(enabled, json!(null)).unwrap();
    // Application scope is installed by Artisan; its SharedBeat invokes the same sampler.
    app.artisan(["pulse:check", "--once"])
        .await
        .assert_successful();
    let values = storage.values("system", None).await.unwrap();
    assert_eq!(values.len(), 1);
    let Some(openrust::database::Value::Text(value)) = values[0].get("value") else {
        panic!()
    };
    let value: serde_json::Value = serde_json::from_str(value).unwrap();
    assert_eq!(value["cpu"], 23);
    assert_eq!(value["memory_used"], 2048);
    app.artisan(["pulse:work", "--stop-when-empty"])
        .await
        .assert_successful();
    app.artisan(["pulse:restart"]).await.assert_successful();
    app.artisan(["pulse:clear", "--type=cpu", "--force"])
        .await
        .assert_successful();
    assert_eq!(storage.values("system", None).await.unwrap().len(), 1);
    app.artisan(["pulse:purge", "--force"])
        .await
        .assert_successful();
    assert!(storage.values("system", None).await.unwrap().is_empty());
}

#[tokio::test]
async fn native_server_beats_sample_configured_volume_paths() {
    let root = tempfile::tempdir().unwrap();
    let first = root.path().join("data");
    let missing = root.path().join("missing");
    let second = root.path().join("application logs");
    std::fs::create_dir(&first).unwrap();
    std::fs::create_dir(&second).unwrap();
    let directories = std::env::join_paths([&first, &missing, &second]).unwrap();
    let mut app = TestApp::create(|builder| {
        builder
            .with_env("PULSE_SERVER_DIRECTORIES", directories)
            .with_config(|root, env| {
                let mut values = config(root, env)?;
                values.remove("pulse");
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.artisan(["pulse:check", "--once"])
        .await
        .assert_successful();

    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let values = storage.values("system", None).await.unwrap();
    assert_eq!(values.len(), 1);
    let Some(openrust::database::Value::Text(value)) = values[0].get("value") else {
        panic!("系统心跳应保存 JSON 字符串");
    };
    let value: serde_json::Value = serde_json::from_str(value).unwrap();
    let storage = value["storage"].as_array().unwrap();
    assert_eq!(storage.len(), 2, "磁盘采样结果为 {storage:?}");
    for (entry, directory) in storage.iter().zip([first, second]) {
        assert_eq!(entry["directory"], directory.to_str().unwrap());
        let total = entry["total"].as_u64().unwrap();
        let used = entry["used"].as_u64().unwrap();
        assert!(total > 0 && used <= total, "磁盘容量应有效，得到 {entry}");
    }
}

struct Identity(u64);
impl openrust::contracts::auth::Authenticatable for Identity {
    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }
    fn get_auth_identifier(&self) -> openrust::auth::AuthIdentifier {
        self.0.into()
    }
    fn get_auth_password_name(&self) -> &str {
        "password"
    }
    fn get_auth_password(&self) -> Option<&str> {
        None
    }
    fn get_remember_token(&self) -> Option<&str> {
        None
    }
    fn set_remember_token(&mut self, _: Option<String>) {}
    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}
fn observed(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        use openrust::support::facades::{Auth, Cache, Config, Db, Facade, Http, Log};
        Auth::user(request).await?;
        Db::select("select 1 as probe", &[]).await?;
        Cache::get("feature:123").await?;
        Cache::get("zero-width:a").await?;
        Cache::get("secret:skip").await?;
        Cache::get("中文").await?;
        Cache::put("feature:123", &openrust::cache::Value::from("cached"), None).await?;
        Cache::get("feature:123").await?;
        let log = Log::channel(None)?;
        log.log_exception(
            openrust::log::Level::Error,
            "exception attached to an application log",
            &std::fmt::Error,
            &Default::default(),
        )?;
        openrust::support::report(std::io::Error::other("reported exception")).await?;
        openrust::support::report(std::fmt::Error).await?;
        openrust_pulse::facades::Pulse::report("ExplicitPulseReport", Some("probe:1".into()))
            .await
            .unwrap();
        Log::error(
            "user context is not an actual exception",
            &[("exception".into(), json!({"class":"FakeException"}))]
                .into_iter()
                .collect(),
        )?;
        let config = Config::get_facade_root()?;
        let url = config
            .get("probe.url")
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap();
        Http::get(&url)
            .await
            .map_err(|source| HttpError::Internal {
                source: Box::new(source),
            })?;
        if request.uri().query().is_some_and(|q| q.contains("drop=1")) {
            config.set("pulse.recorders.CacheInteractions.sample_rate", json!(0))?;
        }
        Ok(Response::from("observed"))
    })
}
fn recorder_config(
    root: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let mut values = recorder_database_config(root, env)?;
    values.get_mut("pulse").unwrap()["recorders"] = json!({
        "SlowRequests": {"threshold": 0},
        "SlowQueries": {"threshold": 1000000000000_i64, "location": false},
        "SlowOutgoingRequests": {"threshold": 0},
        "CacheInteractions": {
            "ignore": [r"/secret:/A", r"/^\w+$/u"],
            "groups": [
                [r"/feature:\d+\z/A", "feature:*"],
                [r"/feature/", "second"],
                [r"/(?<=zero-width:)(?=a)|(?<=zero-width:)a/", "X"]
            ]
        },
        "Exceptions": {"location": false},
        "UserRequests": {}
    });
    Ok(values)
}

#[tokio::test]
async fn explicit_exception_reports_work_with_a_custom_handler_without_runtime_configuration() {
    use openrust::contracts::{
        container::Container as _,
        debug::{Exception, ExceptionHandler, SharedException},
        events::{Event as EventContract, Listener},
        foundation::Application as _,
    };
    use openrust::{
        events::{Delivery, EventContext, EventFuture, EventResult, ListenerResponse},
        support::facades::Event,
    };
    use openrust_pulse::events::NativeExceptionReported;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct ObserveNativeReport(Arc<std::io::Error>, Arc<AtomicUsize>);
    impl Listener for ObserveNativeReport {
        fn handle<'a>(
            &'a self,
            event: &'a dyn EventContract,
            _: &'a mut EventContext<'_>,
        ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
            Box::pin(async move {
                let event = event.downcast_ref::<NativeExceptionReported>().unwrap();
                let exception = Exception::Error(&event.exception);
                assert!(std::ptr::eq(
                    exception.downcast_ref::<std::io::Error>().unwrap(),
                    self.0.as_ref()
                ));
                self.1.fetch_add(1, Ordering::SeqCst);
                Ok(None)
            })
        }
    }

    struct CustomHandler;
    impl ExceptionHandler for CustomHandler {
        fn should_report<'a>(&'a self, _: &'a Exception<'_>) -> HttpFuture<'a, bool> {
            Box::pin(async { true })
        }
        fn report<'a>(
            &'a self,
            _: &'a Exception<'_>,
        ) -> HttpFuture<'a, openrust::log::LogResult<()>> {
            Box::pin(async { Ok(()) })
        }
        fn render(&self, _: &Request, _: &Exception<'_>) -> Response {
            Response::from("custom handler")
        }
        fn render_for_console(&self, _: &mut openrust::console::Output, _: &Exception<'_>) {}
    }

    fn report(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            openrust::support::report(std::io::Error::other("custom report")).await?;
            openrust_pulse::facades::Pulse::report("ExplicitPulseReport", Some("probe:1".into()))
                .await
                .unwrap();
            let original = Arc::new(std::io::Error::other("native pulse report"));
            let seen = Arc::new(AtomicUsize::new(0));
            Event::listen(
                NativeExceptionReported::NAME,
                Arc::new(ObserveNativeReport(original.clone(), seen.clone())),
                Delivery::Sync,
            )
            .unwrap();
            let error = SharedException::from_typed_arc(original);
            let manager = openrust_pulse::facades::Pulse::manager().unwrap();
            let returned = manager.report_exception(error.clone()).await;
            assert!(std::ptr::eq(returned, manager.as_ref()));
            openrust_pulse::facades::Pulse::report_exception(error.clone())
                .await
                .unwrap();
            assert_eq!(seen.load(Ordering::SeqCst), 2);
            manager.stop_recording();
            manager.report_exception(error).await;
            manager.start_recording();
            assert_eq!(seen.load(Ordering::SeqCst), 3);
            Ok(Response::from("ok"))
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_config)
            .with_providers(vec![Box::new(PulseServiceProvider)])
            .with_route_files(Routing::default().api(|| {
                Route::get("/report", report)?;
                Ok(())
            }))
    })
    .unwrap();
    app.app()
        .container()
        .instance::<dyn ExceptionHandler>(Arc::new(CustomHandler))
        .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    app.get("/api/report").await.unwrap().assert_ok();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let entries = storage
        .connection()
        .table("pulse_entries")
        .r#where("type", "=", "exception")
        .get_rows()
        .await
        .unwrap();
    let count = |class: &str| {
        let key = openrust::database::Value::Text(json!([class, null]).to_string());
        entries
            .iter()
            .filter(|row| row.get("key") == Some(&key))
            .count()
    };
    assert_eq!(entries.len(), 3);
    assert_eq!(count("ExplicitPulseReport"), 1);
    assert_eq!(count(std::any::type_name::<std::io::Error>()), 2);
}

#[tokio::test]
async fn exceptions_group_failed_blade_responses_by_original_view_and_error() {
    use openrust::{
        contracts::{
            debug::SharedException, foundation::Application as _, support::Responsable as _,
        },
        support::facades::View,
        view::{ViewData, ViewError, ViewException, ViewObject, ViewResult, ViewValue},
    };

    #[derive(Debug)]
    struct TemplateFailure;
    impl std::fmt::Display for TemplateFailure {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("模板调用失败")
        }
    }
    impl std::error::Error for TemplateFailure {}
    struct TemplateModel;
    impl ViewObject for TemplateModel {
        fn call(&self, _: &str, _: &[ViewValue]) -> ViewResult<ViewValue> {
            Err(ViewError::RenderFailed(Box::new(SharedException::new(
                TemplateFailure,
            ))))
        }
    }

    fn failing_view(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            let name = if request.uri().path().ends_with("/outer") {
                "outer"
            } else {
                "broken"
            };
            let data = ViewData::from_iter([(
                "model".into(),
                ViewValue::from_object(Arc::new(TemplateModel)),
            )]);
            View::make(name, data).unwrap().to_response(request).await
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"] =
                    json!({"Exceptions": {"location": true}});
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider)])
            .with_route_files(Routing::default().api(|| {
                Route::get("/broken", failing_view)?;
                Route::get("/outer", failing_view)?;
                Ok(())
            }))
    })
    .unwrap();
    let views = app.root().join("resources/views");
    std::fs::create_dir_all(&views).unwrap();
    std::fs::write(views.join("broken.blade.html"), "{{ $model->method() }}").unwrap();
    std::fs::write(views.join("outer.blade.html"), "@include('broken')").unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();

    app.get("/api/broken")
        .await
        .unwrap()
        .assert_status(http::StatusCode::INTERNAL_SERVER_ERROR);
    app.get("/api/outer")
        .await
        .unwrap()
        .assert_status(http::StatusCode::INTERNAL_SERVER_ERROR);
    app.app()
        .config()
        .unwrap()
        .set("pulse.recorders.Exceptions.location", json!(false))
        .unwrap();
    app.get("/api/broken")
        .await
        .unwrap()
        .assert_status(http::StatusCode::INTERNAL_SERVER_ERROR);

    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let rows = storage
        .connection()
        .table("pulse_entries")
        .r#where("type", "=", "exception")
        .get_rows()
        .await
        .unwrap();
    let keys: Vec<_> = rows.iter().map(|row| row.get("key").unwrap()).collect();
    let class = std::any::type_name::<TemplateFailure>();
    let path = Some("resources/views/broken.blade.html");
    assert_eq!(keys.len(), 3);
    for (class, location) in [
        (class, path),
        (class, None),
        (std::any::type_name::<ViewException>(), path),
    ] {
        assert!(
            keys.contains(&&openrust::database::Value::Text(
                json!([class, location]).to_string()
            )),
            "{keys:?}"
        );
    }
}

#[tokio::test]
async fn exceptions_keep_concrete_types_and_the_captured_origin_through_reporting() {
    use openrust::contracts::{debug::SharedException, foundation::Application as _};

    #[derive(Debug)]
    struct LocatedFailure;
    impl std::fmt::Display for LocatedFailure {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("业务处理失败")
        }
    }
    impl std::error::Error for LocatedFailure {}

    fn report(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async move {
            let line = line!() + 1;
            let error = SharedException::located(LocatedFailure);
            let propagated = error.clone().with_caller();
            assert!(error.callers().is_empty());
            assert_eq!(propagated.callers().len(), 1);
            if request.uri().path().ends_with("/propagated") {
                return Err(propagated.into());
            }
            if request.uri().path().ends_with("/transported-report") {
                openrust::support::report(HttpError::from(propagated)).await?;
                return Ok(Response::from("reported"));
            }
            if request.uri().path().ends_with("/pulse-report") {
                openrust_pulse::facades::Pulse::report_exception(propagated)
                    .await
                    .unwrap();
                return Ok(Response::from("reported"));
            }
            openrust::support::report(propagated).await?;
            openrust::support::report(LocatedFailure).await?;
            Response::json(
                http::StatusCode::OK,
                json!(format!("{}:{line}", file!().replace('\\', "/"))),
            )
        })
    }

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, env| {
                let mut values = recorder_database_config(root, env)?;
                values.get_mut("pulse").unwrap()["recorders"] =
                    json!({"Exceptions": {"location": true}});
                Ok(values)
            })
            .with_providers(vec![Box::new(PulseServiceProvider)])
            .with_route_files(Routing::default().api(|| {
                Route::get("/reported", report)?;
                Route::get("/propagated", report)?;
                Route::get("/transported-report", report)?;
                Route::get("/pulse-report", report)?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();

    let response = app.get("/api/reported").await.unwrap();
    response.assert_ok();
    let location: String = serde_json::from_slice(response.body()).unwrap();
    app.get("/api/propagated")
        .await
        .unwrap()
        .assert_server_error();
    app.get("/api/transported-report")
        .await
        .unwrap()
        .assert_ok();
    app.get("/api/pulse-report").await.unwrap().assert_ok();
    let config = app.app().config().unwrap();
    for disabled in [json!(false), serde_json::Value::Null, json!(0), json!("0")] {
        config
            .set("pulse.recorders.Exceptions.location", disabled)
            .unwrap();
        app.get("/api/propagated")
            .await
            .unwrap()
            .assert_server_error();
    }

    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let rows = storage
        .connection()
        .table("pulse_entries")
        .r#where("type", "=", "exception")
        .get_rows()
        .await
        .unwrap();
    let class = std::any::type_name::<LocatedFailure>();
    let count = |location: Option<&str>| {
        let key = openrust::database::Value::Text(json!([class, location]).to_string());
        rows.iter()
            .filter(|row| row.get("key") == Some(&key))
            .count()
    };
    assert_eq!(rows.len(), 9, "{rows:?}");
    assert_eq!(count(Some(&location)), 4, "{rows:?}");
    assert_eq!(count(None), 5, "{rows:?}");
}

#[tokio::test]
async fn native_recorders_capture_real_client_sql_cache_and_typed_errors_without_identity_leaks() {
    use openrust::contracts::foundation::Application as _;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let peer = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 2048];
            assert!(socket.read(&mut request).await.unwrap() > 0);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                .await
                .unwrap();
        }
    });
    let mut app = TestApp::create(|b| {
        b.with_config(recorder_config)
            .with_exceptions(|exceptions| {
                exceptions.level::<std::io::Error>(openrust::log::Level::Warning);
                exceptions.report::<std::fmt::Error>(|_| {
                    openrust::foundation::configuration::ReportDecision::Stop
                });
            })
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
            .with_route_files(Routing::default().api(routes))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let config = app.app().config().unwrap();
    config
        .set(
            "probe.url",
            json!(format!("http://user:secret@{address}/metrics")),
        )
        .unwrap();
    config
        .set(
            "logging",
            json!({"default":"null","channels":{"null":{"driver":"null","level":"error"}}}),
        )
        .unwrap();
    let logged_exceptions = Arc::new(std::sync::Mutex::new(Vec::new()));
    app.app()
        .make::<openrust::log::LogManager>()
        .await
        .unwrap()
        .listen({
            let logged_exceptions = logged_exceptions.clone();
            move |event| {
                if event.exception.is_some() {
                    logged_exceptions
                        .lock()
                        .unwrap()
                        .push(event.message.clone());
                }
                Ok(())
            }
        })
        .unwrap();
    config
        .set("pulse.recorders.SlowQueries.threshold", json!(0))
        .unwrap();
    app.get("/api/observe?user=1").await.unwrap().assert_ok();
    app.get("/api/observe?drop=1").await.unwrap().assert_ok();
    peer.await.unwrap();
    assert_eq!(
        logged_exceptions.lock().unwrap().as_slice(),
        ["exception attached to an application log"; 2],
    );
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let connection = storage.connection();
    let rows = connection
        .table("pulse_entries")
        .r#where("type", "=", "user_request")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        rows[0].get("key"),
        Some(&openrust::database::Value::Text("42".into()))
    );
    let exceptions = connection
        .table("pulse_entries")
        .r#where("type", "=", "exception")
        .get_rows()
        .await
        .unwrap();
    let mut exception_keys = BTreeMap::new();
    for row in &exceptions {
        let Some(openrust::database::Value::Text(key)) = row.get("key") else {
            panic!("异常记录缺少键");
        };
        *exception_keys.entry(key.clone()).or_insert(0) += 1;
    }
    assert_eq!(
        exception_keys,
        BTreeMap::from([
            (
                json!([std::any::type_name::<std::io::Error>(), null]).to_string(),
                2
            ),
            (json!(["ExplicitPulseReport", null]).to_string(), 2),
        ]),
    );
    assert_eq!(
        connection
            .table("pulse_entries")
            .r#where("type", "=", "slow_query")
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    let rows = connection
        .table("pulse_entries")
        .r#where("type", "=", "slow_outgoing_request")
        .get_rows()
        .await
        .unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        let Some(openrust::database::Value::Text(key)) = row.get("key") else {
            panic!()
        };
        assert!(!key.contains("user"));
        assert!(!key.contains("secret"));
    }
    let rows = connection
        .table("pulse_entries")
        .where_in("type", vec!["cache_hit".into(), "cache_miss".into()])
        .get_rows()
        .await
        .unwrap();
    let key_count = |key: &str| {
        rows.iter()
            .filter(|row| row.get("key") == Some(&openrust::database::Value::Text(key.into())))
            .count()
    };
    assert_eq!(rows.len(), 3);
    assert_eq!(key_count("feature:*"), 2);
    assert_eq!(key_count("zero-width:XX"), 1);
}

fn outgoing_attempts(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use openrust::support::facades::{Config, Facade, Http};
        let config = Config::get_facade_root()?;
        let base = config.get("probe.url").unwrap();
        let base = base.as_str().unwrap();
        let response = Http::pending_request()
            .unwrap()
            .retry(2, std::time::Duration::ZERO)
            .get(&format!("{base}/attempt"))
            .await
            .unwrap();
        assert!(response.successful());
        assert!(Http::get(&format!("{base}/disconnect")).await.is_err());
        let pulse = openrust_pulse::facades::Pulse::get_facade_root()?;
        openrust_pulse::recorders::SlowOutgoingRequests::new(config)
            .record_outgoing(&pulse, "GET", &format!("{base}/manual?keep=yes"), 25)
            .await
            .unwrap();
        Ok(Response::from("ok"))
    })
}

#[tokio::test]
async fn slow_outgoing_records_retry_attempts_failures_and_sanitized_direct_calls() {
    use openrust::contracts::foundation::Application as _;
    use openrust_pulse::recorders::SlowOutgoingRequests;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
    let original = "https://EXAMPLE.test/item?q=%40";
    assert_eq!(
        SlowOutgoingRequests::normalize_url(original).unwrap(),
        original
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let peer = tokio::spawn(async move {
        for status in [Some("500 Internal Server Error"), Some("200 OK"), None] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 2048];
            assert!(socket.read(&mut request).await.unwrap() > 0);
            if let Some(status) = status {
                socket
                    .write_all(
                        format!(
                            "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                        .as_bytes(),
                    )
                    .await
                    .unwrap();
            }
        }
    });
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_config)
            .with_providers(vec![Box::new(PulseServiceProvider)])
            .with_route_files(Routing::default().api(|| {
                Route::get("/outgoing", outgoing_attempts)?;
                Ok(())
            }))
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let config = app.app().config().unwrap();
    config
        .set(
            "probe.url",
            json!(format!("http://client:private@{address}")),
        )
        .unwrap();
    config
        .set(
            "pulse.recorders.SlowOutgoingRequests",
            json!({
                "threshold":0,
                "groups":[[r"#^http://127\.0\.0\.1:\d+/attempt$#", "retry-attempt"]]
            }),
        )
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), app.get("/api/outgoing"))
        .await
        .unwrap()
        .unwrap()
        .assert_ok();
    peer.await.unwrap();
    let store = app.app().make::<DatabaseStorage>().await.unwrap();
    let rows = store
        .connection()
        .table("pulse_entries")
        .r#where("type", "=", "slow_outgoing_request")
        .get_rows()
        .await
        .unwrap();
    let mut keys = rows
        .iter()
        .map(|row| {
            let Some(openrust::database::Value::Text(key)) = row.get("key") else {
                panic!("missing outgoing request key");
            };
            let [method, url] = serde_json::from_str::<[String; 2]>(key).unwrap();
            assert_eq!(method, "GET");
            if url.contains("/manual") {
                assert_eq!(
                    row.get("value"),
                    Some(&openrust::database::Value::Integer(25))
                );
            }
            url
        })
        .collect::<Vec<_>>();
    keys.sort();
    assert_eq!(
        keys,
        [
            format!("http://{address}/disconnect"),
            format!("http://{address}/manual?keep=yes"),
            "retry-attempt".into(),
            "retry-attempt".into(),
        ]
    );
}

#[tokio::test]
async fn explicitly_registered_recorders_attach_to_http_and_exception_services() {
    use openrust::{
        container::ServiceKey,
        contracts::{
            container::Container as _, debug::ExceptionHandler, foundation::Application as _,
        },
        foundation::Application,
        http::client::Factory,
        support::{
            ProviderResult, ServiceProvider,
            facades::{Config, Http},
        },
    };
    use openrust_pulse::recorders::{Exceptions, SlowOutgoingRequests};
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    struct RegisterRecorders(Option<Arc<Factory>>);
    impl ServiceProvider for RegisterRecorders {
        fn boot<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                if let Some(factory) = &self.0 {
                    app.container().instance(factory.clone())?;
                } else {
                    assert!(!app.container().resolved(ServiceKey::typed::<Factory>())?);
                }
                let handler = app.make::<dyn ExceptionHandler>().await?;
                let config = Arc::new(openrust::config::Repository::new(BTreeMap::from([(
                    "pulse".into(),
                    json!({"recorders": {
                        "SlowOutgoingRequests":{"threshold":0},
                        "Exceptions":{"location":false}
                    }}),
                )])));
                app.make::<Pulse>().await?.register(vec![
                    Arc::new(SlowOutgoingRequests::new(config.clone())),
                    Arc::new(Exceptions::new(config)),
                ])?;
                if let Some(factory) = &self.0 {
                    assert!(Arc::ptr_eq(factory, &app.make::<Factory>().await?));
                } else {
                    assert!(!app.container().resolved(ServiceKey::typed::<Factory>())?);
                }
                assert!(Arc::ptr_eq(
                    &handler,
                    &app.make::<dyn ExceptionHandler>().await?
                ));
                Ok(())
            })
        }
    }

    fn produce(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async {
            let url = Config::string("fixture.url").unwrap();
            assert!(Http::get(&url).await.unwrap().successful());
            openrust::support::report(std::fmt::Error).await?;
            Ok(Response::from("recorded"))
        })
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        for _ in 0..3 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 1024];
            assert!(socket.read(&mut request).await.unwrap() > 0);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
        }
    });
    let mut shared_factory: Option<Arc<Factory>> = None;
    let mut shared_owner = None;
    for (registered, warm) in [(false, false), (true, false), (true, true)] {
        let factory = if warm {
            Some(shared_factory.take().unwrap())
        } else {
            None
        };
        let mut app = TestApp::create(move |builder| {
            let mut providers: Vec<Box<dyn ServiceProvider>> = vec![Box::new(PulseServiceProvider)];
            if registered {
                providers.push(Box::new(RegisterRecorders(factory)));
            }
            builder
                .with_config(|root, env| {
                    let mut config = recorder_database_config(root, env)?;
                    config.get_mut("pulse").unwrap()["recorders"] = json!({
                        "SlowOutgoingRequests":false,"Exceptions":false
                    });
                    Ok(config)
                })
                .with_providers(providers)
                .with_route_files(Routing::default().api(|| {
                    Route::get("/independent-recorders", produce)?;
                    Ok(())
                }))
        })
        .unwrap();
        app.artisan(["migrate", "--force"])
            .await
            .assert_successful();
        app.app()
            .config()
            .unwrap()
            .set("fixture.url", json!(format!("http://{address}/explicit")))
            .unwrap();
        app.get("/api/independent-recorders")
            .await
            .unwrap()
            .assert_ok();
        let storage = app.app().make::<DatabaseStorage>().await.unwrap();
        let mut actual = Vec::new();
        for key in [
            (
                "slow_outgoing_request",
                json!(["GET", format!("http://{address}/explicit")]),
            ),
            (
                "exception",
                json!([std::any::type_name::<std::fmt::Error>(), null]),
            ),
        ] {
            let count = storage
                .connection()
                .table("pulse_entries")
                .r#where("type", "=", key.0)
                .r#where("key", "=", key.1.to_string())
                .count_column("*")
                .await
                .unwrap();
            actual.push(count);
        }
        assert_eq!(
            actual,
            [u64::from(registered); 2],
            "出站和异常条目数量，{warm:?}"
        );
        if registered && !warm {
            shared_factory = Some(app.app().make::<Factory>().await.unwrap());
            shared_owner = Some(app);
        }
    }
    server.await.unwrap();
    drop(shared_owner);
}

#[tokio::test]
async fn cancelled_ingest_preserves_unstarted_lazy_callbacks_in_order() {
    let mut app = app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let pulse = app.app().make::<Pulse>().await.unwrap();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (started, ready) = tokio::sync::oneshot::channel();
    pulse
        .lazy(move |_| {
            Box::pin(async move {
                started.send(()).unwrap();
                std::future::pending().await
            })
        })
        .await;
    let enqueue = |key: &'static str| {
        let seen = seen.clone();
        pulse.lazy(move |pulse| {
            Box::pin(async move {
                seen.lock().unwrap().push(key);
                pulse.record("custom", key, None, None).await.count();
                Ok(())
            })
        })
    };
    enqueue("first").await;
    enqueue("second").await;
    let mut ingest = pulse.ingest();
    tokio::select! {
        result = ready => result.unwrap(),
        _ = &mut ingest => panic!("延迟回调应等待取消"),
    }
    enqueue("third").await;
    drop(ingest);
    assert_eq!(pulse.ingest().await, 3);
    assert_eq!(*seen.lock().unwrap(), ["first", "second", "third"]);
    assert!(!pulse.wants_ingesting());

    pulse.lazy(|_| Box::pin(std::future::pending())).await;
    enqueue("discarded").await;
    let mut ingest = pulse.ingest();
    assert!(
        std::future::poll_fn(|cx| std::task::Poll::Ready(ingest.as_mut().poll(cx)))
            .await
            .is_pending()
    );
    pulse.flush();
    drop(ingest);
    assert!(!pulse.wants_ingesting());
}

#[tokio::test]
async fn cancelled_nested_ignore_restores_recording_and_rescues_failed_lazy_callbacks() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut app = app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let pulse = app.app().make::<Pulse>().await.unwrap();
    let errors = Arc::new(AtomicUsize::new(0));
    let count = errors.clone();
    pulse.handle_exceptions_using(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let cancelled = tokio::time::timeout(
        std::time::Duration::from_millis(1),
        pulse.ignore(pulse.ignore(std::future::pending::<()>())),
    )
    .await;
    assert!(cancelled.is_err());
    assert!(pulse.is_recording());
    pulse
        .lazy(|_| Box::pin(async { Err(openrust_pulse::Error::StateUnavailable) }))
        .await;
    pulse
        .lazy(|_| Box::pin(async { panic!("回调报错应终止当前批次") }))
        .await;
    pulse.record("custom", "survived", None, None).await.count();
    assert_eq!(pulse.ingest().await, 1);
    assert_eq!(errors.load(Ordering::SeqCst), 1);
    assert!(!pulse.wants_ingesting());
    assert!(pulse.is_recording());
}

struct CustomRecorder;
impl openrust_pulse::recorders::Recorder for CustomRecorder {
    fn name(&self) -> &'static str {
        "CustomRecorder"
    }
    fn listens(&self) -> &'static [&'static str] {
        &["PulseCustomProbe"]
    }
    fn record<'a>(
        &'a self,
        _: &'a dyn openrust::contracts::events::Event,
        pulse: &'a Pulse,
    ) -> openrust_pulse::PulseFuture<'a, ()> {
        Box::pin(async move {
            pulse
                .record("custom_probe", "observed", None, None)
                .await
                .count();
            Ok(())
        })
    }
}
struct CustomProvider;
impl openrust::support::ServiceProvider for CustomProvider {
    fn boot<'a>(
        &'a mut self,
        app: &'a openrust::foundation::Application,
    ) -> HttpFuture<'a, openrust::support::ProviderResult> {
        Box::pin(async move {
            let pulse = app.make::<Pulse>().await?;
            pulse.register(vec![Arc::new(CustomRecorder)])?;
            assert!(
                pulse
                    .recorders()
                    .iter()
                    .any(|r| r.name() == "CustomRecorder")
            );
            assert!(!pulse.recorders().iter().any(|r| r.name() == "SlowQueries"));
            Ok(())
        })
    }
}
fn probe(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        openrust::support::facades::Event::dispatch(openrust::events::NamedEvent::new(
            "PulseCustomProbe",
            (),
        ))
        .await?;
        Ok(Response::from("recorded"))
    })
}

fn recording_control_probe(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use openrust::support::facades::Event;
        use openrust_pulse::facades::Pulse as PulseFacade;

        let pulse = PulseFacade::manager()?;
        pulse.ignore(async { pulse.stop_recording() }).await;
        assert!(pulse.is_recording());
        pulse.stop_recording();
        let result = pulse
            .ignore(async {
                assert!(!pulse.is_recording());
                Event::dispatch(openrust::events::NamedEvent::new("PulseCustomProbe", ())).await?;
                pulse.start_recording();
                pulse.ignore(async { pulse.stop_recording() }).await;
                assert!(pulse.is_recording());
                Event::dispatch(openrust::events::NamedEvent::new("PulseCustomProbe", ())).await
            })
            .await;
        result?;
        assert!(!pulse.is_recording());
        let cancelled = tokio::time::timeout(
            std::time::Duration::from_millis(1),
            pulse.ignore(async {
                pulse.start_recording();
                assert!(pulse.is_recording());
                std::future::pending::<()>().await;
            }),
        )
        .await;
        assert!(cancelled.is_err());
        assert!(!pulse.is_recording());
        Ok(Response::from("recording state restored"))
    })
}

#[tokio::test]
async fn compiled_custom_recorders_register_native_event_listeners_in_each_application() {
    let mut fixture = TestApp::create(|b| {
        b.with_config(recorder_database_config)
            .with_providers(vec![
                Box::new(PulseServiceProvider),
                Box::new(CustomProvider),
            ])
            .with_route_files(Routing::default().api(|| {
                Route::get("/probe", probe)?;
                Route::get("/recording-control", recording_control_probe)?;
                Ok(())
            }))
    })
    .unwrap();
    fixture
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    fixture.get("/api/probe").await.unwrap().assert_ok();
    fixture
        .get("/api/recording-control")
        .await
        .unwrap()
        .assert_ok();
    let storage = fixture.app().make::<DatabaseStorage>().await.unwrap();
    assert_eq!(
        storage
            .connection()
            .table("pulse_entries")
            .r#where("type", "=", "custom_probe")
            .count_column("*")
            .await
            .unwrap(),
        2
    );
    let mut other = app();
    other
        .artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert!(
        !other
            .app()
            .make::<Pulse>()
            .await
            .unwrap()
            .recorders()
            .iter()
            .any(|r| r.name() == "CustomRecorder")
    );
}

struct ReadOnlyUsers;
impl openrust_pulse::ResolvesUsers for ReadOnlyUsers {
    fn load<'a>(&'a self, _: &'a [String]) -> openrust_pulse::PulseFuture<'a, ()> {
        Box::pin(async { Ok(()) })
    }
    fn find(&self, key: &str) -> openrust_pulse::User {
        openrust_pulse::User {
            name: key.into(),
            extra: None,
            avatar: None,
        }
    }
}

fn usage_user_config(
    root: &std::path::Path,
    env: &openrust::config::Environment,
) -> Result<BTreeMap<String, serde_json::Value>, openrust::config::ConfigError> {
    let mut values = recorder_database_config(root, env)?;
    let auth = values.get_mut("auth").unwrap();
    auth["guards"]["web"]["provider"] = json!("pulse-users");
    auth["providers"] = json!({"pulse-users":{"driver":"database","table":"pulse_test_users"}});
    Ok(values)
}

#[tokio::test]
async fn usage_resolves_fixed_user_details_and_gravatar_fallbacks_from_the_native_provider() {
    use openrust::database::{DatabaseManager, Value as DbValue};

    let mut app = TestApp::create(|b| {
        b.with_config(usage_user_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let application = app.app();
    let connection = application
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    connection
        .get_schema_builder()
        .create("pulse_test_users", |table| {
            table.string("id", 100).primary();
            table.string("name", 100);
            table.string("email", 150).nullable();
            table.string("avatar", 150).nullable();
        })
        .await
        .unwrap();
    let unicode_email = "\t \u{a0}ÉXAMPLE@EXAMPLE.TEST \t";
    let avatar_url = "https://profile.example.test/face.png";
    let users = [
        ("missing-email", "No mail", None, None),
        ("empty-email", "Empty", Some(""), None),
        ("zero-email", "Zero", Some("0"), None),
        ("unicode-email", "Unicode", Some(unicode_email), None),
        ("explicit-avatar", "Explicit", None, Some(avatar_url)),
        (
            "empty-avatar",
            "Blank",
            Some("person@example.test"),
            Some(""),
        ),
    ];
    for (id, name, email, avatar) in users {
        connection
            .table("pulse_test_users")
            .insert(&[BTreeMap::from([
                ("id".into(), id.into()),
                ("name".into(), name.into()),
                ("email".into(), email.map_or(DbValue::Null, DbValue::from)),
                ("avatar".into(), avatar.map_or(DbValue::Null, DbValue::from)),
            ])])
            .await
            .unwrap();
    }
    let pulse = application.make::<Pulse>().await.unwrap();
    for id in users
        .map(|(id, _, _, _)| id)
        .into_iter()
        .chain(["missing-user"])
    {
        pulse.record("user_request", id, None, None).await.count();
    }
    assert_eq!(pulse.ingest().await, 7);
    let response = app.get("/pulse/api/metrics?cards=requests").await.unwrap();
    response.assert_ok();
    let data: serde_json::Value = response.try_json().unwrap();
    let rows = data["requests"].as_array().unwrap();
    assert_eq!(rows.len(), 7);
    let default_avatar = "https://gravatar.com/avatar?d=mp";
    let unicode_avatar = "https://gravatar.com/avatar/5c1454e4b1681442b48245b957115af11f322bec92872d1aadd60e108603c313?d=mp";
    for (key, name, extra, avatar) in [
        ("missing-email", "No mail", "", default_avatar),
        ("empty-email", "Empty", "", default_avatar),
        ("zero-email", "Zero", "0", default_avatar),
        ("unicode-email", "Unicode", unicode_email, unicode_avatar),
        ("explicit-avatar", "Explicit", "", avatar_url),
        ("empty-avatar", "Blank", "person@example.test", ""),
        ("missing-user", "ID: missing-user", "", default_avatar),
    ] {
        let row = rows.iter().find(|row| row["key"] == key).unwrap();
        assert_eq!(
            row["user"],
            json!({"name":name,"extra":extra,"avatar":avatar}),
            "{key}"
        );
    }
}

#[tokio::test]
async fn usage_loads_eloquent_users_in_one_query() {
    use openrust::{
        auth::{AuthIdentifier, AuthManager, AuthResult},
        contracts::auth::Authenticatable,
        database::{
            DatabaseManager, Value as DbValue,
            eloquent::{Model, ModelMetadata, ModelState},
        },
    };

    struct UsageUser(ModelState);
    impl Model for UsageUser {
        type Key = i64;
        type Create = openrust::database::eloquent::CreateBuilder<Self>;

        fn metadata() -> &'static ModelMetadata {
            static META: ModelMetadata =
                ModelMetadata::new("pulse_eloquent_users").timestamps(None, None);
            &META
        }
        fn from_state(state: ModelState) -> Self {
            Self(state)
        }
        fn state(&self) -> &ModelState {
            &self.0
        }
        fn state_mut(&mut self) -> &mut ModelState {
            &mut self.0
        }
    }
    impl Authenticatable for UsageUser {
        fn get_auth_identifier_name(&self) -> &str {
            "id"
        }
        fn get_auth_identifier(&self) -> AuthIdentifier {
            self.get_key().unwrap().try_into().unwrap()
        }
        fn get_auth_password_name(&self) -> &str {
            "password"
        }
        fn get_auth_password(&self) -> Option<&str> {
            None
        }
        fn get_remember_token(&self) -> Option<&str> {
            None
        }
        fn set_remember_token(&mut self, _: Option<String>) {}
        fn get_remember_token_name(&self) -> &str {
            "remember_token"
        }
        fn get_auth_attribute(&self, attribute: &str) -> AuthResult<Option<DbValue>> {
            Ok(self.get_attribute(attribute).cloned())
        }
    }

    let mut app = TestApp::create(|b| {
        b.with_config(|root, env| {
            let mut values = usage_user_config(root, env)?;
            values.get_mut("auth").unwrap()["providers"]["pulse-users"] =
                json!({"driver":"eloquent","model":"PulseUsageUser"});
            Ok(values)
        })
        .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let application = app.app();
    application
        .make::<AuthManager>()
        .await
        .unwrap()
        .register_model::<UsageUser>("PulseUsageUser");
    let connection = application
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    connection
        .get_schema_builder()
        .create("pulse_eloquent_users", |table| {
            table.big_integer("id").primary();
            table.string("name", 100);
        })
        .await
        .unwrap();
    connection
        .table("pulse_eloquent_users")
        .insert(&[
            BTreeMap::from([("id".into(), 1.into()), ("name".into(), "First".into())]),
            BTreeMap::from([("id".into(), 2.into()), ("name".into(), "Second".into())]),
        ])
        .await
        .unwrap();
    let pulse = application.make::<Pulse>().await.unwrap();
    for id in ["1", "01", "2", "404"] {
        pulse.record("user_request", id, None, None).await.count();
    }
    assert_eq!(pulse.ingest().await, 4);
    connection.enable_query_log();
    let response = app.get("/pulse/api/metrics?cards=requests").await.unwrap();
    response.assert_ok();
    let queries: Vec<_> = connection
        .get_query_log()
        .into_iter()
        .filter(|query| query.query.contains("pulse_eloquent_users"))
        .collect();
    assert_eq!(queries.len(), 1, "expected one Eloquent user query");
    assert!(queries[0].query.contains(" in "));
    let data: serde_json::Value = response.try_json().unwrap();
    let rows = data["requests"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    for (key, expected) in [
        ("1", "First"),
        ("01", "First"),
        ("2", "Second"),
        ("404", "ID: 404"),
    ] {
        let row = rows.iter().find(|row| row["key"] == key).unwrap();
        assert_eq!(row["user"]["name"], expected, "{key}");
    }
}

#[tokio::test]
async fn public_rescue_and_user_resolver_errors_and_documented_metrics_are_observable() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut app = app();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let pulse = app.app().make::<Pulse>().await.unwrap();
    let errors = Arc::new(AtomicUsize::new(0));
    let observed = errors.clone();
    pulse.handle_exceptions_using(move |_| {
        observed.fetch_add(1, Ordering::SeqCst);
    });
    assert_eq!(pulse.rescue(async { Ok(42) }).await, Some(42));
    assert_eq!(
        pulse
            .rescue(async { Err::<(), _>(openrust_pulse::Error::StateUnavailable) })
            .await,
        None
    );
    assert_eq!(errors.load(Ordering::SeqCst), 1);
    pulse
        .user(|_| openrust_pulse::User {
            name: "custom".into(),
            extra: None,
            avatar: None,
        })
        .unwrap();
    let storage = pulse.storage.clone();
    let custom = Pulse::new(
        storage.clone(),
        Arc::new(openrust_pulse::ingests::StorageIngest(storage)),
    )
    .with_user_resolver(Arc::new(ReadOnlyUsers));
    assert!(
        custom
            .user(|_| unreachable!())
            .err()
            .unwrap()
            .to_string()
            .contains("does not support")
    );
    assert_eq!(
        custom
            .resolve_users(&["42".into()])
            .await
            .unwrap()
            .find("42")
            .name,
        "42"
    );
    app.get("/api/metric-example").await.unwrap().assert_ok();
}
fn metric_example(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        use openrust_pulse::facades::Pulse;
        let run = async {
            Pulse::record("orders", "completed", Some(120), None)
                .await?
                .count()
                .sum()
                .max()
                .avg();
            Pulse::set("deployment", "version", "v1", None).await?;
            Pulse::ingest().await?;
            let totals = Pulse::aggregate_total(&["orders".into()], "sum", 3600).await?;
            assert_eq!(totals["orders"], Some(120.0));
            Ok::<_, openrust_pulse::Error>(())
        };
        run.await.map_err(|source| HttpError::Internal {
            source: Box::new(source),
        })?;
        Ok(Response::from("metrics example accepted"))
    })
}

#[tokio::test]
async fn dashboard_server_cache_holds_matching_heartbeats_and_graphs_until_refresh() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(dashboard_cache_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let now = jiff::Timestamp::now().as_second();
    let items = |timestamp, key, hostname, cpu| {
        [
            openrust_pulse::Value::new(
                timestamp,
                "system",
                key,
                json!({"name":hostname,"cpu":cpu,"memory_used":512,"memory_total":1024,"storage":[]})
                    .to_string(),
            )
            .into(),
            openrust_pulse::Entry::new(timestamp, "cpu", key, Some(cpu))
                .avg()
                .only_buckets()
                .into(),
        ]
    };
    let target = "/pulse/api/metrics?period=1h";
    storage
        .store(&items(now - 26, "node-a", "Alpha", 10))
        .await
        .unwrap();
    let first = app.get(target).await.unwrap();
    first.assert_ok();
    let first = first.json();
    assert_eq!(first["servers"][0]["recently_reported"], true);
    storage
        .store(&items(now, "node-z", "Zulu", 70))
        .await
        .unwrap();

    let cached = app.get(target).await.unwrap();
    cached.assert_ok();
    let cached = cached.json();
    assert_eq!(cached["servers"], first["servers"]);
    assert_eq!(cached["server_graphs"], first["server_graphs"]);
    let separate = app.get("/pulse/api/metrics?period=6h").await.unwrap();
    separate.assert_ok();
    let separate = separate.json();
    assert_eq!(separate["servers"].as_array().unwrap().len(), 2);
    assert!(separate["server_graphs"]["node-z"]["cpu"].is_object());

    tokio::time::sleep(std::time::Duration::from_millis(5200)).await;
    let fresh = app.get(target).await.unwrap();
    fresh.assert_ok();
    let fresh = fresh.json();
    assert_eq!(fresh["servers"][0]["recently_reported"], false);
    assert_eq!(fresh["servers"][1]["key"], "node-z");
    assert!(fresh["server_graphs"]["node-z"]["cpu"].is_object());
    app.app()
        .config()
        .unwrap()
        .set("pulse.dashboard.servers.sort_direction", json!("desc"))
        .unwrap();
    let sorted = app.get(target).await.unwrap();
    sorted.assert_ok();
    assert_eq!(sorted.json()["servers"][0]["key"], "node-z");
}

#[tokio::test]
async fn dashboard_server_history_returns_average_series_and_heartbeat_state() {
    use openrust::contracts::foundation::Application as _;
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_database_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let now = jiff::Timestamp::now().as_second();
    let items = [
        openrust_pulse::Value::new(
            now,
            "system",
            "node-z",
            r#"{"name":"Zulu","cpu":33,"memory_used":512,"memory_total":1024,"storage":[]}"#,
        )
        .into(),
        openrust_pulse::Value::new(
            now - 31,
            "system",
            "node-a",
            r#"{"name":"Alpha","cpu":15,"memory_used":256,"memory_total":1024,"storage":[]}"#,
        )
        .into(),
        openrust_pulse::Entry::new(now, "cpu", "node-z", Some(13))
            .avg()
            .only_buckets()
            .into(),
        openrust_pulse::Entry::new(now, "cpu", "node-z", Some(33))
            .avg()
            .only_buckets()
            .into(),
        openrust_pulse::Entry::new(now, "memory", "node-z", Some(256))
            .avg()
            .only_buckets()
            .into(),
        openrust_pulse::Entry::new(now, "memory", "node-z", Some(512))
            .avg()
            .only_buckets()
            .into(),
    ];
    storage.store(&items).await.unwrap();
    let response = app.get("/pulse/api/metrics?period=1h").await.unwrap();
    response.assert_ok();
    let data = response.json();
    for (metric, expected) in [("cpu", 23.0), ("memory", 384.0)] {
        let readings = data["server_graphs"]["node-z"][metric]
            .as_object()
            .unwrap_or_else(|| panic!("缺少 node-z {metric} 历史，服务状态为 {}", data["servers"]));
        assert_eq!(readings.len(), 60);
        assert_eq!(
            readings
                .values()
                .filter_map(|v| v.as_f64())
                .collect::<Vec<_>>(),
            [expected]
        );
    }
    let rows = data["servers"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["key"], "node-a");
    assert_eq!(rows[0]["recently_reported"], false);
    assert_eq!(rows[1]["key"], "node-z");
    assert_eq!(rows[1]["timestamp"], now);
    assert_eq!(rows[1]["recently_reported"], true);
    assert!(data["server_graphs"]["node-a"].is_null());

    let config = app.app().config().unwrap();
    config
        .set("pulse.dashboard.servers.sort_by", json!("cpu_current"))
        .unwrap();
    config
        .set("pulse.dashboard.servers.sort_direction", json!("desc"))
        .unwrap();
    let response = app.get("/pulse/api/metrics").await.unwrap();
    response.assert_ok();
    assert_eq!(response.json()["servers"][0]["key"], "node-z");

    for (limit, expected) in [
        (json!(15), 1),
        (json!("15"), 1),
        (json!("15 seconds"), 1),
        (json!("1 minute, 5 seconds"), 2),
        (json!("1 minute and 5 seconds"), 2),
        (json!("1 month"), 2),
        (json!("2 hours ago"), 0),
    ] {
        config
            .set("pulse.dashboard.servers.ignore_after", limit)
            .unwrap();
        let response = app.get("/pulse/api/metrics").await.unwrap();
        response.assert_ok();
        let data = response.json();
        assert_eq!(data["servers"].as_array().unwrap().len(), expected);
        if expected == 0 {
            assert!(data["server_graphs"].as_object().unwrap().is_empty());
        } else {
            assert_eq!(data["servers"][0]["key"], "node-z");
        }
    }
}

#[tokio::test]
async fn dashboard_servers_sort_numeric_names_collections_and_nested_fields() {
    use openrust::contracts::foundation::Application as _;
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_database_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let timestamp = jiff::Timestamp::now().as_second();
    let mut entries = Vec::new();
    for (key, name, cpu, used, total) in [
        ("node-10", "10", 25, 30, 80),
        ("node-2", "2", 50, 100, 200),
        ("node-alpha", "Alpha", 80, 40, 90),
    ] {
        let snapshot = json!({
            "name": name, "cpu": cpu, "memory_used": 32, "memory_total": 64,
            "storage": [{"directory": "/", "total": total, "used": used}],
        });
        entries.push(
            openrust_pulse::Value::new(timestamp, "system", key, snapshot.to_string()).into(),
        );
        entries.push(
            openrust_pulse::Entry::new(timestamp, "cpu", key, Some(cpu))
                .avg()
                .only_buckets()
                .into(),
        );
    }
    storage.store(&entries).await.unwrap();
    let original: Vec<_> = storage
        .values("system", None)
        .await
        .unwrap()
        .iter()
        .map(|row| match row.get("key").unwrap() {
            openrust::database::Value::Text(key) => key.clone(),
            openrust::database::Value::Bytes(key) => String::from_utf8(key.clone()).unwrap(),
            key => panic!("无法读取服务器键 {key:?}"),
        })
        .collect();
    let config = app.app().config().unwrap();
    let by_name = ["node-2", "node-10", "node-alpha"];
    let by_cpu = ["node-10", "node-2", "node-alpha"];
    let by_disk = ["node-10", "node-alpha", "node-2"];
    for (field, asc) in [
        ("name", by_name.as_slice()),
        ("cpu", by_cpu.as_slice()),
        ("storage", by_disk.as_slice()),
        ("storage.0.used", by_disk.as_slice()),
    ] {
        config
            .set("pulse.dashboard.servers.sort_by", json!(field))
            .unwrap();
        for direction in ["asc", "desc"] {
            config
                .set("pulse.dashboard.servers.sort_direction", json!(direction))
                .unwrap();
            let mut expected = asc.to_vec();
            if direction == "desc" {
                expected.reverse();
            }
            let response = app.get("/pulse/api/metrics?period=1h").await.unwrap();
            response.assert_ok();
            let data = response.json();
            let keys: Vec<_> = data["servers"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["key"].as_str().unwrap())
                .collect();
            assert_eq!(keys, expected, "{field} {direction}");
        }
    }
    config
        .set("pulse.dashboard.servers.sort_by", json!("unknown"))
        .unwrap();
    let response = app.get("/pulse/api/metrics?period=1h").await.unwrap();
    response.assert_ok();
    let data = response.json();
    let keys: Vec<_> = data["servers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, original);
}

#[tokio::test]
async fn dashboard_servers_follow_upstream_order_for_cyclic_name_comparisons() {
    use openrust::contracts::foundation::Application as _;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(recorder_database_config)
            .with_providers(vec![Box::new(PulseServiceProvider), Box::new(AuthProvider)])
    })
    .unwrap();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let storage = app.app().make::<DatabaseStorage>().await.unwrap();
    let timestamp = jiff::Timestamp::now().as_second();
    let values = ["10", "2", "1x"].map(|name| {
        let snapshot = json!({
            "name": name, "cpu": 25, "memory_used": 32, "memory_total": 64, "storage": [],
        });
        openrust_pulse::Value::new(timestamp, "system", name, snapshot.to_string()).into()
    });
    storage.store(&values).await.unwrap();

    let config = app.app().config().unwrap();
    let mut actual = Vec::new();
    for (field, direction) in [("unknown", "asc"), ("name", "asc"), ("name", "desc")] {
        config
            .set("pulse.dashboard.servers.sort_by", json!(field))
            .unwrap();
        config
            .set("pulse.dashboard.servers.sort_direction", json!(direction))
            .unwrap();
        let response = app.get("/pulse/api/metrics?period=1h").await.unwrap();
        response.assert_ok();
        let result = response.json();
        let keys = result["servers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["key"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>();
        actual.push(keys);
    }
    let original: Vec<_> = actual[0].iter().map(String::as_str).collect();
    let reverse: Vec<_> = original.iter().rev().copied().collect();
    // 固定 PHP 在这三组输入上保留升序，在另外三组上反转升序。
    if matches!(
        original.as_slice(),
        ["10", "1x", "2"] | ["2", "10", "1x"] | ["1x", "2", "10"]
    ) {
        assert_eq!(actual[1], original, "asc");
        assert_eq!(actual[2], reverse, "desc");
    } else {
        assert_eq!(actual[1], reverse, "asc");
        assert_eq!(actual[2], original, "desc");
    }
}
