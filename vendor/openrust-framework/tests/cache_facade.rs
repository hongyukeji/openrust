#[cfg(feature = "redis")]
use openrust::support::facades::Redis;
use openrust::{
    cache::{ArrayStore, CacheError, CacheMacro, CacheResult, Ttl, Value},
    contracts::{
        cache::{Repository as _, Store},
        container::Container as _,
        events::{Event, Listener},
        foundation::Application as _,
        http::Kernel as _,
    },
    events::{Delivery, Dispatcher, EventContext, EventFuture, EventResult, ListenerResponse},
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{Body, HttpError, Request, StatusCode},
    support::facades::{App, Cache, RateLimiter, Route},
    time::{ExactDuration, Timestamp, ToSpan},
};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime},
};

async fn manager() -> CacheResult<Json> {
    assert_eq!(Cache::get_default_driver()?, "first");
    let first = Cache::store(None)?;
    Cache::set_default_driver("second")?;
    assert_eq!(Cache::get_default_driver()?, "second");
    assert_eq!(Cache::get_name()?.as_deref(), Some("second"));
    Cache::forever("selected", &"second".into()).await?;
    assert_eq!(first.get("selected").await?, None);
    assert!(matches!(
        Cache::resolve("missing"),
        Err(CacheError::UnknownStore { .. })
    ));
    assert!(Cache::set_default_driver("").is_err());
    assert_eq!(Cache::get_default_driver()?, "second");
    let same = Cache::driver(None)?;
    assert!(Arc::ptr_eq(&same, &Cache::store(Some("second"))?));
    Cache::forget_drivers(&["first", "second"])?;
    assert!(!Arc::ptr_eq(&same, &Cache::store(Some("second"))?));
    assert_eq!(same.get("selected").await?, Some("second".into()));
    assert_eq!(Cache::get("selected").await?, None);
    let fresh = Cache::resolve("second")?;
    fresh.forever("fresh", &"fresh".into()).await?;
    assert_eq!(Cache::get("fresh").await?, None);
    let manual = Cache::repository(
        Arc::new(ArrayStore::new()),
        &json!({"store":"custom","events":false}),
    )?;
    assert_eq!(manual.get_name(), Some("custom"));
    assert!(manual.get_event_dispatcher().is_none());
    Cache::purge(None)?;
    Cache::set_default_driver("first")?;
    Ok(json!({"manager":"ok"}))
}

async fn setters() -> CacheResult<Json> {
    let shared = Cache::store(None)?;
    let cloned = shared.as_ref().clone();
    let original = Cache::get_store()?;
    Cache::forever("old", &"old".into()).await?;
    let configured = Cache::set_default_cache_time(Some(0))?;
    assert!(Arc::ptr_eq(&shared, &configured));
    assert_eq!(shared.get_default_cache_time(), Some(0));
    assert_eq!(cloned.get_default_cache_time(), Some(3600));
    Cache::put_with_default("old", &"new".into()).await?;
    assert!(Cache::missing("old").await?);
    Cache::set_default_cache_time(None)?;
    Cache::put_with_default("old", &"retained".into()).await?;
    let next: Arc<dyn Store> = Arc::new(ArrayStore::new());
    let changed = Cache::set_store(next.clone())?;
    assert!(Arc::ptr_eq(&changed, &shared));
    assert!(Arc::ptr_eq(&Cache::get_store()?, &next));
    assert_eq!(Cache::get("old").await?, None);
    assert_eq!(original.get("old").await?, Some("retained".into()));
    assert_eq!(cloned.get("old").await?, Some("retained".into()));
    Cache::forever("new", &"next".into()).await?;
    assert_eq!(shared.get("new").await?, Some("next".into()));
    let mut lock =
        Cache::lock_with_owner("owner", Some(Duration::from_secs(5)), Some("facade-owner"))?;
    assert_eq!(lock.owner(), "facade-owner");
    assert!(lock.get().await?);
    assert!(
        Cache::restore_lock("owner", "facade-owner")?
            .release()
            .await?
    );
    Ok(json!({"setters":"ok"}))
}

async fn typed() -> CacheResult<Json> {
    Cache::forever("numeric", &" +12 ".into()).await?;
    Cache::forever("false", &json!(false).into()).await?;
    Cache::forever("zero", &0_i64.into()).await?;
    Cache::forever("null", &json!(null).into()).await?;
    assert_eq!(Cache::string("numeric").await?, " +12 ");
    assert_eq!(Cache::integer("numeric").await?, 12);
    assert!(!Cache::boolean("false").await?);
    assert_eq!(Cache::float_or("missing-float", 1.25).await?, 1.25);
    assert_eq!(Cache::integer_or("missing", 7).await?, 7);
    assert_eq!(Cache::string_or("null", "fallback").await?, "fallback");
    assert_eq!(Cache::array_or("array", json!([1])).await?, json!([1]));
    assert!(matches!(
        Cache::string_or("zero", "fallback").await,
        Err(CacheError::InvalidType { .. })
    ));
    assert!(matches!(
        Cache::integer("missing").await,
        Err(CacheError::InvalidType { .. })
    ));
    assert_eq!(
        Cache::integer_or_else("numeric", || async {
            panic!("hit must not evaluate default")
        })
        .await?,
        12
    );
    assert_eq!(
        Cache::get_or("null", "fallback".into()).await?,
        "fallback".into()
    );
    assert_eq!(
        Cache::get_or("false", "fallback".into()).await?,
        json!(false).into()
    );
    assert_eq!(Cache::float_or("numeric", f64::NAN).await?, 12.0);
    assert!(matches!(
        Cache::float_or("bad-default", f64::NAN).await,
        Err(CacheError::InvalidType { .. })
    ));
    let values = Cache::get_multiple(&["numeric", "null", "absent"]).await?;
    assert_eq!(values["null"], None);
    let values = Cache::get_multiple_or(&["numeric", "null", "absent"], "fallback".into()).await?;
    assert_eq!(values["absent"], "fallback".into());
    Ok(json!({"typed":"ok"}))
}

async fn macros() -> CacheResult<Json> {
    let other = Cache::store(Some("second"))?;
    Cache::r#macro("name", |repository, _| {
        Box::pin(async move {
            repository.r#macro("nested", |_, _| Box::pin(async { Ok("nested".into()) }));
            Ok(repository.get_name().unwrap().into())
        })
    })?;
    Cache::mixin(
        [(
            "name",
            CacheMacro::new(|_, _| Box::pin(async { Ok("replaced".into()) })),
        )],
        false,
    )?;
    assert_eq!(Cache::macro_call("name", vec![]).await?, "first".into());
    assert_eq!(other.macro_call("name", vec![]).await?, "second".into());
    assert_eq!(
        Cache::resolve("second")?
            .macro_call("nested", vec![])
            .await?,
        "nested".into()
    );
    assert!(matches!(
        Cache::macro_call("absent", vec![]).await,
        Err(CacheError::UnknownMacro { .. })
    ));
    Cache::mixin(
        [(
            "name",
            CacheMacro::new(|_, _| Box::pin(async { Ok("replaced".into()) })),
        )],
        true,
    )?;
    assert_eq!(Cache::macro_call("name", vec![]).await?, "replaced".into());
    Cache::flush_macros()?;
    assert!(!other.has_macro("name"));
    Cache::r#macro("isolated", |_, _| {
        Box::pin(async { Ok("only this app".into()) })
    })?;
    Ok(json!({"macros":"ok"}))
}

async fn backend() -> CacheResult<Json> {
    let prefix = Cache::get_prefix()?;
    let driver = std::env::var("CACHE_FACADE_DRIVER").unwrap_or_else(|_| "file".into());
    if matches!(driver.as_str(), "database" | "redis") {
        assert!(prefix.starts_with("facade:"));
    } else {
        assert!(prefix.is_empty());
    }
    assert!(
        Cache::put(
            "payload",
            &Value::Bytes(vec![0, 255, 42]),
            Some(Ttl::Seconds(30))
        )
        .await?
    );
    assert_eq!(
        Cache::get("payload").await?,
        Some(Value::Bytes(vec![0, 255, 42]))
    );
    Cache::put(
        "past",
        &"past".into(),
        Some(Ttl::Until(SystemTime::UNIX_EPOCH)),
    )
    .await?;
    assert_eq!(Cache::get("past").await?, None);
    let value = Value::from("native ttl");
    assert!(Cache::add("native_add", &value, Duration::from_secs(30)).await?);
    assert!(!Cache::add("native_add", &value, 30.seconds()).await?);
    assert!(Cache::put_many(&[("native_many".into(), value.clone())], 30.seconds()).await?);
    assert_eq!(Cache::get("native_many").await?, Some(value.clone()));
    assert_eq!(
        Cache::remember("native_remember", 30.seconds(), async { Ok(value.clone()) }).await?,
        value
    );
    assert_eq!(
        Cache::flexible("native_flexible", [10.seconds(), 30.seconds()], || async {
            Ok(Value::from("fresh"))
        })
        .await?,
        Value::from("fresh")
    );
    assert!(Cache::touch("native_add", ExactDuration::from(30.seconds())).await?);
    assert!(Cache::touch("native_many", 0.seconds()).await?);
    assert!(Cache::missing("native_many").await?);
    assert!(!Cache::add("native_negative", &value, (-1).seconds()).await?);
    assert!(matches!(
        Cache::lock("zero_lease", 0.seconds()),
        Err(CacheError::InvalidValue)
    ));
    assert!(matches!(
        Cache::lock("negative_lease", (-1).seconds()),
        Err(CacheError::InvalidValue)
    ));
    let mut owner = Cache::lock("native_lock", 2.seconds())?;
    owner.block_for(0.seconds()).await?;
    let mut restored = Cache::restore_lock("native_lock", owner.owner())?;
    assert!(restored.is_owned_by_current_process().await?);
    assert!(matches!(
        restored.refresh_for(0.seconds()).await,
        Err(CacheError::InvalidValue)
    ));
    assert!(restored.refresh_for(10.seconds()).await?);
    let mut contender =
        Cache::lock("native_lock", 10.seconds())?.between_attempts(10.milliseconds())?;
    assert!(matches!(
        contender.block_for(30.milliseconds()).await,
        Err(CacheError::LockTimeout)
    ));
    assert!(!contender.refresh_for(10.seconds()).await?);
    assert!(matches!(
        Cache::lock("native_lock", 10.seconds())?
            .block_with(0.seconds(), || async { Ok(()) })
            .await,
        Err(CacheError::LockTimeout)
    ));
    assert!(Cache::put("relative", &value, 2.seconds()).await?);
    assert_eq!(Cache::get("relative").await?, Some(value.clone()));
    // 数据库后端向上取整到整数秒，最多增加不足一秒的有效期。
    tokio::time::sleep(Duration::from_millis(3100)).await;
    assert!(Cache::missing("relative").await?);
    assert_eq!(Cache::get("native_add").await?, Some(value));
    assert!(restored.is_owned_by_current_process().await?);
    assert!(owner.release().await?);
    assert_eq!(
        contender
            .block_with(1.second(), || async { Ok(42) })
            .await?,
        42
    );
    assert!(
        !Cache::lock("native_lock", 10.seconds())?
            .is_locked()
            .await?
    );
    let repository = Cache::store(None)?;
    Cache::set_default_cache_time(Some(17))?;
    let memo = Cache::memo(None)?;
    assert_eq!(memo.get_default_cache_time(), Some(3600));
    assert_eq!(memo.get_name(), None);
    Cache::forever("memo", &"one".into()).await?;
    assert_eq!(memo.get("memo").await?, Some("one".into()));
    Cache::forever("memo", &"two".into()).await?;
    assert_eq!(memo.get("memo").await?, Some("one".into()));
    repository.set_store(Arc::new(ArrayStore::new()));
    assert_eq!(memo.get_store().get_prefix(), "");
    assert!(memo.get_store().lock_provider().is_some());
    memo.put("different", &"new backend".into(), None).await?;
    assert_eq!(Cache::get("different").await?, Some("new backend".into()));
    Ok(json!({"backend":"ok"}))
}

struct Count(Arc<AtomicUsize>);
impl Listener for Count {
    fn handle<'a>(
        &'a self,
        _: &'a dyn Event,
        _: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(None) })
    }
}
fn events() -> (Arc<Dispatcher>, Arc<AtomicUsize>) {
    let dispatcher = Arc::new(Dispatcher::new());
    let count = Arc::new(AtomicUsize::new(0));
    dispatcher
        .register(|registry| {
            registry.listen(
                openrust::cache::events::CacheHit::NAME,
                Arc::new(Count(count.clone())),
                Delivery::Sync,
            )
        })
        .unwrap();
    (dispatcher, count)
}
async fn dispatchers() -> CacheResult<Json> {
    let repo = Cache::store(None)?;
    let (first, first_count) = events();
    let (second, second_count) = events();
    Cache::set_event_dispatcher(first.clone())?;
    Cache::forever("events", &"stored".into()).await?;
    Cache::get("events").await?;
    assert_eq!(first_count.load(Ordering::SeqCst), 1);
    let owner = App::get_container()?;
    owner.instance::<dyn openrust::contracts::events::Dispatcher>(second.clone())?;
    Cache::get("events").await?;
    assert_eq!(first_count.load(Ordering::SeqCst), 2);
    assert_eq!(second_count.load(Ordering::SeqCst), 0);
    Cache::refresh_event_dispatcher()?;
    assert!(Arc::ptr_eq(
        &repo.get_event_dispatcher().unwrap(),
        &(second.clone() as Arc<dyn openrust::contracts::events::Dispatcher>)
    ));
    Cache::get("events").await?;
    assert_eq!(second_count.load(Ordering::SeqCst), 1);
    Ok(json!({"dispatchers":"ok"}))
}

struct NextApplication(Arc<Application>);

async fn application_change() -> CacheResult<Json> {
    let next = App::make::<NextApplication>().await?;
    let previous = Cache::store(None)?;
    Cache::forever("previous", &"from A".into()).await?;
    Cache::r#macro("domain", |_, _| Box::pin(async { Ok("A".into()) }))?;
    let target = next.0.clone();
    Cache::extend("switch-during-build", move |manager, config| {
        Cache::set_application(&target)?;
        // 构造开始后应用被切换，本次构造仍使用起始应用的配置和宏。
        manager.repository(Arc::new(ArrayStore::new()), config)
    })?;
    let built =
        Cache::build(json!({"driver":"switch-during-build","store":"inflight","events":false}))?;
    assert_eq!(built.macro_call("domain", vec![]).await?, "A".into());
    assert_eq!(Cache::get_default_driver()?, "second");
    assert!(Arc::ptr_eq(&previous, &Cache::store(Some("first"))?));
    assert_eq!(previous.get("previous").await?, Some("from A".into()));
    let fresh = Cache::resolve("first")?;
    assert_eq!(fresh.get("previous").await?, None);
    assert!(!fresh.has_macro("domain"));
    assert_eq!(Cache::get_name()?.as_deref(), Some("second"));
    Ok(json!({"application":"ok"}))
}

fn http_error(error: CacheError) -> HttpError {
    HttpError::Internal {
        source: Box::new(error),
    }
}
fn routes() -> Result<(), openrust::routing::RoutingError> {
    #[cfg(feature = "redis")]
    Route::get("/redis-native-time", || async {
        let connection = Redis::connection(None)?;
        openrust::redis::set_ex("native-expiry", b"ready", 250.milliseconds()).await?;
        assert_eq!(Redis::ttl("native-expiry").await?, 1);
        assert_eq!(
            connection.get("native-expiry").await?,
            Some(b"ready".to_vec())
        );
        assert!(connection.expire("native-expiry", 2.seconds()).await?);
        use openrust::redis::client::IntegerReplyOrNoOp;
        assert_eq!(
            openrust::redis::ttl("native-expiry").await?,
            IntegerReplyOrNoOp::IntegerReply(2)
        );
        Redis::set("native-permanent", b"ready").await?;
        assert_eq!(connection.ttl("native-permanent").await?, -1);
        assert_eq!(
            openrust::redis::ttl("native-permanent").await?,
            IntegerReplyOrNoOp::ExistsButNotRelevant
        );
        assert!(openrust::redis::expire("native-permanent", 0.seconds()).await?);
        assert_eq!(Redis::ttl("native-permanent").await?, -2);
        assert_eq!(
            openrust::redis::ttl("native-permanent").await?,
            IntegerReplyOrNoOp::NotExists
        );
        assert!(!Redis::expire("native-permanent", 1.minute()).await?);
        assert!(
            connection
                .set_ex("native-invalid", b"ready", (-1).seconds())
                .await
                .is_err()
        );
        tokio::time::sleep(Duration::from_millis(2100)).await;
        assert_eq!(Redis::ttl("native-expiry").await?, -2);
        Ok::<_, HttpError>(json!(true))
    })?;
    Route::get("/clock-flexible", || async {
        let value = Cache::flexible("clock-flexible", [5.seconds(), 10.seconds()], || async {
            Ok(Value::from(openrust::time::now().timestamp().as_second()))
        })
        .await
        .map_err(http_error)?;
        Ok::<_, HttpError>(json!(value.as_i64()))
    })?;
    Route::get("/clock-write", || async {
        let value = Value::from("ready");
        Cache::put("clock-value", &value, 10.seconds())
            .await
            .map_err(http_error)?;
        let until = SystemTime::from("2026-10-12T12:00:10Z".parse::<Timestamp>().unwrap());
        Cache::put("clock-absolute", &value, Ttl::Until(until))
            .await
            .map_err(http_error)?;
        Cache::put("clock-touch", &value, 10.seconds())
            .await
            .map_err(http_error)?;
        Cache::forever("clock-forever", &value)
            .await
            .map_err(http_error)?;
        let mut lock = Cache::lock_with_owner("clock-lock", 10.seconds(), Some("clock-owner"))
            .map_err(http_error)?;
        assert!(lock.get().await.map_err(http_error)?);
        RateLimiter::hit("clock-quota", 10)
            .await
            .map_err(http_error)?;
        Ok::<_, HttpError>(json!(true))
    })?;
    Route::get("/clock-touch", || async {
        assert!(
            Cache::touch("clock-touch", 10.seconds())
                .await
                .map_err(http_error)?
        );
        assert!(
            Cache::restore_lock("clock-lock", "clock-owner")
                .map_err(http_error)?
                .refresh_for(10.seconds())
                .await
                .map_err(http_error)?
        );
        Ok::<_, HttpError>(json!(true))
    })?;
    Route::get("/clock-state", || async {
        let mut lock = Cache::restore_lock("clock-lock", "clock-owner").map_err(http_error)?;
        Ok::<_, HttpError>(json!({
            "value": Cache::has("clock-value").await.map_err(http_error)?,
            "absolute": Cache::has("clock-absolute").await.map_err(http_error)?,
            "touch": Cache::has("clock-touch").await.map_err(http_error)?,
            "forever": Cache::has("clock-forever").await.map_err(http_error)?,
            "locked": lock.is_owned_by_current_process().await.map_err(http_error)?,
            "quota": RateLimiter::available_in("clock-quota").await.map_err(http_error)?,
        }))
    })?;
    Route::get("/application", || async {
        application_change().await.map_err(http_error)
    })?;
    Route::get("/manager", || async { manager().await.map_err(http_error) })?;
    Route::get("/setters", || async { setters().await.map_err(http_error) })?;
    Route::get("/typed", || async { typed().await.map_err(http_error) })?;
    Route::get("/macros", || async { macros().await.map_err(http_error) })?;
    Route::get("/backend", || async { backend().await.map_err(http_error) })?;
    Route::get("/dispatchers", || async {
        dispatchers().await.map_err(http_error)
    })?;
    Route::get("/macro-isolated", || async {
        Ok::<_, HttpError>(json!(Cache::has_macro("isolated").map_err(http_error)?))
    })?;
    Route::get("/limiter-hit", || async {
        Ok::<_, HttpError>(json!(
            RateLimiter::hit("shared:é", 2).await.map_err(http_error)?
        ))
    })?;
    Route::get("/limiter-reset", || async {
        Ok::<_, HttpError>(json!(
            RateLimiter::reset_attempts("shared:é")
                .await
                .map_err(http_error)?
        ))
    })?;
    Route::get("/limiter-state", || async {
        Ok::<_, HttpError>(json!({
            "left": RateLimiter::retries_left("shared:é", 3).await.map_err(http_error)?,
            "wait": RateLimiter::available_in("shared:é").await.map_err(http_error)?,
        }))
    })?;
    Ok(())
}

async fn kernel(label: &str) -> (tempfile::TempDir, Kernel) {
    let root = tempfile::tempdir().unwrap();
    let tag = root
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>();
    let driver = std::env::var("CACHE_FACADE_DRIVER").unwrap_or_else(|_| "file".into());
    std::fs::File::create(root.path().join("fixture.sqlite")).unwrap();
    let mut connection = json!({"driver":"sqlite","database":root.path().join("fixture.sqlite")});
    if let Ok(url) = std::env::var("CACHE_FACADE_DATABASE_URL") {
        connection = json!({"url":url,"use_upsert_alias":true});
    }
    let first = json!({"driver":driver,"prefix":format!("facade:{tag}:"),"path":"storage/framework/cache/data","lock_path":"storage/framework/cache/locks","table":format!("facade_cache_{tag}"),"lock_table":format!("facade_locks_{tag}")});
    let mut database = json!({"default":"fixture","connections":{"fixture":connection}});
    if driver == "redis" {
        let url = std::env::var("CACHE_FACADE_REDIS_URL").expect("Redis验收必须提供专属连接");
        database["redis"] = json!({"default":{"url":url}});
    }
    let config = BTreeMap::from([
        (
            "app".to_owned(),
            json!({"name":label,"env":"testing","locale":"en","fallback_locale":"en","supported_locales":[]}),
        ),
        (
            "cache".to_owned(),
            json!({"default":"first","stores":{"first":first,"second":{"driver":"array"}}}),
        ),
        ("database".to_owned(), database),
        (
            "queue".to_owned(),
            json!({"default":"sync","connections":{"sync":{"driver":"sync"},"redis":{"driver":"redis","block_for":1}}}),
        ),
    ]);
    std::fs::write(
        root.path().join("fixture.json"),
        serde_json::to_vec(&config).unwrap(),
    )
    .unwrap();
    let app = Application::configure_at(root.path().to_path_buf())
        .with_config(|root, _| {
            Ok(serde_json::from_slice::<BTreeMap<String, Json>>(
                &std::fs::read(root.join("fixture.json")).unwrap(),
            )
            .unwrap())
        })
        .with_route_files(Routing::default().api(routes))
        .with_exceptions(|exceptions| {
            exceptions.report::<HttpError>(|error| {
                eprintln!("HTTP cache fixture: {error:?}");
                openrust::foundation::configuration::ReportDecision::Stop
            });
        })
        .create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    if driver == "database" {
        let app = kernel.get_application();
        let database = app
            .make::<openrust::database::DatabaseManager>()
            .await
            .unwrap()
            .connection(None)
            .unwrap();
        let mut schema = database.get_schema_builder();
        schema
            .create(&format!("facade_cache_{tag}"), |table| {
                table.string("key", None).primary();
                table.medium_text("value");
                table.big_integer("expiration");
            })
            .await
            .unwrap();
        schema
            .create(&format!("facade_locks_{tag}"), |table| {
                table.string("key", None).primary();
                table.string("owner", None);
                table.big_integer("expiration");
            })
            .await
            .unwrap();
    }
    (root, kernel)
}

async fn call(kernel: &Kernel, path: &str) -> Json {
    let mut request = Request::from(
        http::Request::builder()
            .uri(format!("/api/{path}"))
            .header("host", "example.test")
            .body(Body::empty())
            .unwrap(),
    );
    let response = kernel.handle(&mut request).await;
    let status = response.status();
    let body = axum::body::to_bytes(response.into_parts().1, 65536)
        .await
        .unwrap();
    assert_eq!(status, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    serde_json::from_slice(&body).unwrap()
}

#[test]
fn cache_spans_describe_store_operations_without_keys_or_values() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "cache_span_subscriber_fixture"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
}

#[tokio::test]
#[ignore = "由独立进程安装全局追踪订阅器"]
async fn cache_span_subscriber_fixture() {
    use std::{fmt::Debug, sync::Mutex};
    use tracing::{
        Event, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Default)]
    struct Fields(BTreeMap<&'static str, String>, usize);

    impl Visit for Fields {
        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.insert(field.name(), value.to_owned());
        }

        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0.insert(field.name(), format!("{value:?}"));
        }
    }

    #[derive(Clone, Default)]
    struct Collector(Arc<Mutex<Vec<Fields>>>, Arc<Mutex<Vec<Fields>>>);

    impl Subscriber for Collector {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            let mut fields = Fields::default();
            attributes.record(&mut fields);
            fields.1 = 1;
            let mut spans = self.0.lock().unwrap();
            spans.push(fields);
            Id::from_u64(spans.len() as u64)
        }

        fn record(&self, span: &Id, values: &Record<'_>) {
            values.record(&mut self.0.lock().unwrap()[span.into_u64() as usize - 1]);
        }

        fn clone_span(&self, span: &Id) -> Id {
            self.0.lock().unwrap()[span.into_u64() as usize - 1].1 += 1;
            span.clone()
        }

        fn try_close(&self, span: Id) -> bool {
            let mut spans = self.0.lock().unwrap();
            let references = &mut spans[span.into_u64() as usize - 1].1;
            *references -= 1;
            *references == 0
        }

        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, event: &Event<'_>) {
            if event.metadata().target() == "redis" {
                let mut fields = Fields::default();
                event.record(&mut fields);
                if fields.0.contains_key("duration_ms") && fields.0.contains_key("command") {
                    self.1.lock().unwrap().push(fields);
                }
            }
        }
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    let (_root, kernel) = kernel("cache-spans").await;
    let spans = Collector::default();
    tracing::subscriber::set_global_default(spans.clone()).unwrap();
    kernel
        .get_application()
        .scope(async {
            let cache = Cache::store(None).unwrap();
            let memo = Cache::memo(None).unwrap();
            let key = "private-key";
            assert_eq!(cache.get(key).await.unwrap(), None);
            assert!(cache.add(key, &"private-value".into(), None).await.unwrap());
            assert_eq!(memo.get(key).await.unwrap(), Some("private-value".into()));
            assert_eq!(memo.get(key).await.unwrap(), Some("private-value".into()));
            assert!(cache.increment(key, 1).await.is_err());
            assert!(cache.forget(key).await.unwrap());
            let number = "private-number";
            assert!(memo.add(number, &1.into(), None).await.unwrap());
            assert_eq!(memo.increment(number, 2).await.unwrap(), 3);
            assert_eq!(memo.pull(number).await.unwrap(), Some(3.into()));
            assert!(
                cache
                    .put_many(&[(key.into(), Value::from(1))], Some(Ttl::Seconds(60)))
                    .await
                    .unwrap()
            );
            assert_eq!(
                cache.many(&[key, number]).await.unwrap(),
                vec![Some(1.into()), None]
            );
            assert!(cache.flush().await.unwrap());
        })
        .await;

    #[cfg(feature = "redis")]
    if std::env::var("CACHE_FACADE_DRIVER").as_deref() == Ok("redis") {
        let start = spans.0.lock().unwrap().len();
        let log_start = spans.1.lock().unwrap().len();
        kernel
            .get_application()
            .scope(async {
                let connection = Redis::connection(None).unwrap();
                connection
                    .command("set", &[b"private-redis-key", b"private-redis-value"])
                    .await
                    .unwrap();
                assert!(
                    connection
                        .command("incr", &[b"private-redis-key"])
                        .await
                        .is_err()
                );
                let mut batch = ::redis::pipe();
                batch
                    .cmd("GET")
                    .arg("private-redis-key")
                    .ignore()
                    .cmd("DEL")
                    .arg("private-redis-key")
                    .ignore();
                connection.pipeline(&batch).await.unwrap();
                let mut failed = ::redis::pipe();
                failed.cmd("GET").ignore();
                assert!(connection.pipeline(&failed).await.is_err());
                // 首次模拟拒写，第二次返回尝试次数，核对重试只产生一组观测记录。
                let script = b"local n = redis.call('INCR', KEYS[1]); if n == 1 then return redis.error_reply('READONLY private-node') end; return n";
                assert_eq!(
                    connection.command("EVAL", &[script, b"1", b"private-retry-key"]).await.unwrap(),
                    ::redis::Value::Int(2)
                );
                assert!(connection.command("EVAL", &[b"return redis.error_reply('private-code private-message')", b"0"]).await.is_err());
            })
            .await;
        let logs = spans.1.lock().unwrap();
        let records = &logs[log_start..];
        let expected = [
            ("SET", "1", None),
            ("INCR", "1", Some("ERR")),
            ("PIPELINE", "2", None),
            ("PIPELINE", "1", Some("ERR")),
            ("EVAL", "1", None),
            ("EVAL", "1", Some("_OTHER")),
        ];
        assert_eq!(records.len(), expected.len());
        for (record, (name, count, code)) in records.iter().zip(expected) {
            let fields = &record.0;
            assert_eq!(fields["connection"], "default");
            assert_eq!(fields["command"], name);
            assert_eq!(fields["commands"], count);
            assert_eq!(fields.get("error").map(String::as_str), code);
            assert!(fields.values().all(|value| !value.contains("private-")));
        }
        drop(logs);
        let spans = spans.0.lock().unwrap();
        let actual: Vec<_> = spans[start..]
            .iter()
            .map(|span| &span.0)
            .filter(|fields| {
                fields
                    .get("sentry.op")
                    .is_some_and(|operation| operation == "db.redis")
            })
            .collect();
        assert_eq!(actual.len(), expected.len());
        for (fields, (operation, _, code)) in actual.into_iter().zip(expected) {
            assert_eq!(fields["sentry.name"], operation);
            assert_eq!(fields["db.operation.name"], operation);
            assert_eq!(fields["db.system.name"], "redis");
            assert_eq!(
                fields.get("otel.status_code").map(String::as_str),
                code.map(|_| "ERROR")
            );
            assert_eq!(
                fields.get("db.response.status_code").map(String::as_str),
                code
            );
            assert_eq!(fields.get("error.type").map(String::as_str), code);
            assert!(fields.values().all(|value| !value.contains("private-")));
        }
    }

    #[cfg(feature = "redis")]
    if std::env::var("CACHE_FACADE_DRIVER").as_deref() == Ok("redis") {
        use openrust::{contracts::redis::Connection as _, queue::QueueFacade};

        kernel
            .get_application()
            .scope(async {
                let queue = QueueFacade::connection(Some("redis")).unwrap();
                for (name, cancelled) in [
                    ("private-span-queue", false),
                    ("private-span-cancelled", true),
                ] {
                    let mut wait = queue.pop_within(Some(name), Duration::from_secs(1));
                    let active = async {
                        loop {
                            let index = spans.0.lock().unwrap().iter().position(|record| {
                                record.1 > 0
                                    && record.0.get("sentry.name").map(String::as_str)
                                        == Some("BLPOP")
                            });
                            if let Some(index) = index {
                                break index;
                            }
                            tokio::time::sleep(Duration::from_millis(5)).await;
                        }
                    };
                    let active = tokio::select! {
                        index = active => index,
                        _ = &mut wait => panic!("队列消费者应进入 Redis 阻塞命令"),
                    };
                    if cancelled {
                        drop(wait);
                    } else {
                        assert!(wait.await.unwrap().is_none());
                    }
                    let records = spans.0.lock().unwrap();
                    assert_eq!(records[active].1, 0);
                    assert!(!records[active].0.contains_key("otel.status_code"));
                }

                let connection = Redis::connection(None).unwrap();
                let bad_queue = "private-span-wrong-type";
                connection
                    .set(&format!("queues:{bad_queue}:notify"), b"wrong type")
                    .await
                    .unwrap();
                assert!(
                    queue
                        .pop_within(Some(bad_queue), Duration::from_secs(1))
                        .await
                        .is_err()
                );
                let start = spans.0.lock().unwrap().len();
                let channel = "private-span-channel";
                let mut exact = connection.subscribe(&[channel]).await.unwrap();
                let mut pattern = connection.psubscribe(&["private-span-*"]).await.unwrap();
                connection
                    .command("PUBLISH", &[channel.as_bytes(), b"private-span-message"])
                    .await
                    .unwrap();
                for subscription in [&mut exact, &mut pattern] {
                    let message = tokio::time::timeout(Duration::from_secs(2), subscription.next())
                        .await
                        .unwrap()
                        .unwrap();
                    assert_eq!(
                        message.get_payload::<String>().unwrap(),
                        "private-span-message"
                    );
                }
                drop((exact, pattern));
                let records = spans.0.lock().unwrap();
                let failed = records
                    .iter()
                    .rev()
                    .find(|record| record.0.get("sentry.name").map(String::as_str) == Some("BLPOP"))
                    .unwrap();
                assert_eq!(failed.1, 0);
                assert_eq!(failed.0["otel.status_code"], "ERROR");
                assert!(failed.0.values().all(|value| !value.contains("private-")));
                let commands: Vec<_> = records[start..]
                    .iter()
                    .filter(|record| {
                        record.0.get("sentry.op").map(String::as_str) == Some("db.redis")
                    })
                    .map(|record| record.0["sentry.name"].as_str())
                    .collect();
                assert_eq!(commands, ["PUBLISH"]);
            })
            .await;
    }

    #[cfg(feature = "redis")]
    if let Ok(nodes) = std::env::var("CACHE_FACADE_REDIS_CLUSTER_NODES") {
        let start = spans.0.lock().unwrap().len();
        trace_cluster_redirects(&nodes).await;
        let records = spans.0.lock().unwrap();
        let commands: Vec<_> = records[start..]
            .iter()
            .filter(|record| record.0.get("sentry.op").map(String::as_str) == Some("db.redis"))
            .map(|record| {
                assert_eq!(record.1, 0);
                assert!(!record.0.contains_key("otel.status_code"));
                assert!(record.0.values().all(|value| !value.contains("private-")));
                record.0["sentry.name"].as_str()
            })
            .collect();
        assert_eq!(commands, ["GET", "SET", "GET"]);
    }

    let spans = spans.0.lock().unwrap();
    let cache_spans: Vec<_> = spans
        .iter()
        .map(|span| &span.0)
        .filter(|fields| {
            fields
                .get("cache.store")
                .is_some_and(|name| name == "first")
        })
        .collect();
    let expected = [
        ("cache.get", Some("false"), None),
        ("cache.put", None, None),
        ("cache.get", Some("true"), None),
        ("cache.increment", None, Some("ERROR")),
        ("cache.remove", None, None),
        ("cache.put", None, None),
        ("cache.increment", None, None),
        ("cache.remove", None, None),
        ("cache.put", None, None),
        ("cache.get", None, None),
        ("cache.flush", None, None),
    ];
    assert_eq!(cache_spans.len(), expected.len());
    for (fields, (operation, hit, error)) in cache_spans.into_iter().zip(expected) {
        assert_eq!(fields["sentry.name"], operation);
        assert_eq!(fields["sentry.op"], operation);
        assert_eq!(fields.get("cache.hit").map(String::as_str), hit);
        assert_eq!(fields.get("otel.status_code").map(String::as_str), error);
        assert!(fields.values().all(|value| !value.contains("private-")));
    }
}

#[cfg(feature = "redis")]
async fn trace_cluster_redirects(nodes: &str) {
    let [first, second, third]: [&str; 3] =
        nodes.split(',').collect::<Vec<_>>().try_into().unwrap();
    let clients = [first, second, third].map(|url| ::redis::Client::open(url).unwrap());
    let mut first = clients[0].get_multiplexed_async_connection().await.unwrap();
    let mut source = clients[1].get_multiplexed_async_connection().await.unwrap();
    let mut target = clients[2].get_multiplexed_async_connection().await.unwrap();
    let manager = openrust::redis::RedisManager::from_repository(Arc::new(
        openrust::config::Repository::new(
            [(
                "database".into(),
                json!({"redis":{"clusters":{"spans":[{"url":nodes.split(',').next().unwrap()}]}}}),
            )]
            .into(),
        ),
    ));
    let cluster = manager.raw_connection(Some("spans")).unwrap();
    let key = "private-cluster:{one}";
    assert_eq!(cluster.get(key).await.unwrap(), None);
    let key = cluster.key(key);
    let slot = 9084;
    let source_id: String = ::redis::cmd("CLUSTER")
        .arg("MYID")
        .query_async(&mut source)
        .await
        .unwrap();
    let target_id: String = ::redis::cmd("CLUSTER")
        .arg("MYID")
        .query_async(&mut target)
        .await
        .unwrap();
    let _: () = ::redis::cmd("CLUSTER")
        .arg("SETSLOT")
        .arg(slot)
        .arg("IMPORTING")
        .arg(source_id)
        .query_async(&mut target)
        .await
        .unwrap();
    let _: () = ::redis::cmd("CLUSTER")
        .arg("SETSLOT")
        .arg(slot)
        .arg("MIGRATING")
        .arg(&target_id)
        .query_async(&mut source)
        .await
        .unwrap();
    let ask = ::redis::cmd("GET")
        .arg(&key)
        .query_async::<Option<String>>(&mut source)
        .await
        .unwrap_err();
    assert_eq!(ask.code(), Some("ASK"));
    cluster
        .command("SET", &[key.as_bytes(), b"private-cluster-value"])
        .await
        .unwrap();
    for node in [&mut target, &mut source, &mut first] {
        let _: () = ::redis::cmd("CLUSTER")
            .arg("SETSLOT")
            .arg(slot)
            .arg("NODE")
            .arg(&target_id)
            .query_async(node)
            .await
            .unwrap();
    }
    let moved = ::redis::cmd("GET")
        .arg(&key)
        .query_async::<Option<String>>(&mut source)
        .await
        .unwrap_err();
    assert_eq!(moved.code(), Some("MOVED"));
    let value = cluster.command("GET", &[key.as_bytes()]).await.unwrap();
    assert_eq!(
        ::redis::from_redis_value::<String>(value).unwrap(),
        "private-cluster-value"
    );
}

#[tokio::test]
async fn rate_limiter_resets_once_across_concurrent_requests_and_retains_window() {
    let (_root, kernel) = kernel("limiter").await;
    assert_eq!(call(&kernel, "limiter-hit").await, 1);
    let (first, second) = tokio::join!(
        call(&kernel, "limiter-reset"),
        call(&kernel, "limiter-reset")
    );
    assert!(matches!(
        (first.as_bool(), second.as_bool()),
        (Some(true), Some(false)) | (Some(false), Some(true))
    ));
    let state = call(&kernel, "limiter-state").await;
    assert_eq!(state["left"], 3);
    assert!(state["wait"].as_u64().unwrap() > 0);
    assert_eq!(call(&kernel, "limiter-hit").await, 1);
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        call(&kernel, "limiter-state").await,
        json!({"left":3,"wait":0})
    );
    assert_eq!(call(&kernel, "limiter-reset").await, false);
}

#[tokio::test]
async fn facade_manager_selection_and_detached_repositories_are_real() {
    let (_root, k) = kernel("manager").await;
    assert_eq!(call(&k, "manager").await, json!({"manager":"ok"}));
}
#[tokio::test]
async fn facade_setters_update_existing_arcs_and_clones_keep_their_settings() {
    let (_root, k) = kernel("setters").await;
    assert_eq!(call(&k, "setters").await, json!({"setters":"ok"}));
}
#[tokio::test]
async fn facade_typed_reads_preserve_cache_conversions_and_null_fallbacks() {
    let (_root, k) = kernel("typed").await;
    assert_eq!(call(&k, "typed").await, json!({"typed":"ok"}));
}
#[tokio::test]
async fn facade_macros_bind_the_selected_repository_and_are_isolated() {
    let (_root, k) = kernel("macros").await;
    call(&k, "macros").await;
    assert_eq!(call(&k, "macro-isolated").await, json!(true));
    let (_other_root, other) = kernel("other").await;
    assert_eq!(call(&other, "macro-isolated").await, json!(false));
}
#[tokio::test]
async fn facade_reads_writes_locks_and_memo_follow_backend_changes() {
    let (_root, k) = kernel("backend").await;
    assert_eq!(call(&k, "backend").await, json!({"backend":"ok"}));
}

#[tokio::test]
async fn application_clock_controls_cache_expiry_across_http_requests() {
    let (_root, kernel) = kernel("clock").await;
    let app = kernel
        .get_application()
        .make::<Application>()
        .await
        .unwrap();
    app.travel_to("2026-10-12T12:00:00Z".parse::<Timestamp>().unwrap());
    assert_eq!(call(&kernel, "clock-write").await, true);
    let first_revision = call(&kernel, "clock-flexible").await;
    app.travel(4.seconds());
    assert_eq!(call(&kernel, "clock-flexible").await, first_revision);
    app.travel(5.seconds());
    assert_eq!(
        call(&kernel, "clock-state").await,
        json!({"value":true,"absolute":true,"touch":true,"forever":true,"locked":true,"quota":1})
    );
    assert_eq!(call(&kernel, "clock-touch").await, true);
    app.travel(1.second());
    assert_eq!(
        call(&kernel, "clock-flexible").await.as_i64(),
        first_revision.as_i64().map(|time| time + 10)
    );
    assert_eq!(
        call(&kernel, "clock-state").await,
        json!({"value":false,"absolute":false,"touch":true,"forever":true,"locked":true,"quota":0})
    );
    app.travel(9.seconds());
    assert_eq!(
        call(&kernel, "clock-state").await,
        json!({"value":false,"absolute":false,"touch":false,"forever":true,"locked":false,"quota":0})
    );
    app.travel_back();
}

#[tokio::test]
#[ignore = "需要独立的 Redis 服务"]
#[cfg(feature = "redis")]
async fn redis_cache_expiry_uses_server_clock_across_application_time_travel() {
    assert_eq!(std::env::var("CACHE_FACADE_DRIVER").as_deref(), Ok("redis"));
    let (_root, kernel) = kernel("redis-clock").await;
    let app = kernel.get_application();
    app.travel_to("2026-10-12T12:00:00Z".parse::<Timestamp>().unwrap());
    assert_eq!(call(&kernel, "clock-write").await, true);
    app.travel(20.seconds());
    assert_eq!(
        call(&kernel, "clock-state").await,
        json!({"value":true,"absolute":true,"touch":true,"forever":true,"locked":true,"quota":0})
    );
    // 物理租期由 Redis 计时，应用位移不会缩短服务器租期。
    tokio::time::sleep(Duration::from_millis(10_200)).await;
    assert_eq!(
        call(&kernel, "clock-state").await,
        json!({"value":false,"absolute":false,"touch":false,"forever":true,"locked":false,"quota":0})
    );
    app.travel_back();
}

#[tokio::test]
#[ignore = "需要独立的 Redis 服务"]
#[cfg(feature = "redis")]
async fn redis_native_time_commands_expire_keys_across_http_entrypoints() {
    assert_eq!(std::env::var("CACHE_FACADE_DRIVER").as_deref(), Ok("redis"));
    let (_root, kernel) = kernel("redis-native-time").await;
    assert_eq!(call(&kernel, "redis-native-time").await, true);
}
#[tokio::test]
async fn facade_dispatcher_refresh_preserves_old_selection_until_requested() {
    let (_root, k) = kernel("events").await;
    assert_eq!(call(&k, "dispatchers").await, json!({"dispatchers":"ok"}));
}

#[tokio::test]
async fn facade_application_replacement_preserves_cached_stores_and_pins_inflight_builds() {
    let (_first_root, first) = kernel("A").await;
    let (_second_root, second) = kernel("B").await;
    second
        .get_application()
        .config()
        .unwrap()
        .set("cache.default", json!("second"))
        .unwrap();
    let target = second
        .get_application()
        .make::<Application>()
        .await
        .unwrap();
    first
        .get_application()
        .container()
        .instance(Arc::new(NextApplication(target)))
        .unwrap();
    assert_eq!(
        call(&first, "application").await,
        json!({"application":"ok"})
    );
    assert_eq!(call(&second, "macro-isolated").await, json!(false));
}
