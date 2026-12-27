use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    cache::{self, MemoryStore},
    contracts::foundation::Application as _,
    foundation::configuration::Routing,
    routing::Router,
    testing::TestApp,
};
use serde_json::json;
use std::time::Duration;

#[tokio::test]
async fn discard_does_not_retain_values_or_exclude_lock_contenders() -> openrust::Result<()> {
    let (app, _) = named_store().await;
    app.app()
        .scope(async {
            let discard = cache::store("discard")?;
            let ttl = Duration::from_secs(60);
            discard.put("key", 1, ttl).await?;
            assert_eq!(discard.get::<i64>("key").await?, None);
            assert!(!discard.add("key", 1, ttl).await?);
            assert_eq!(discard.increment("key", 1).await?, None);
            assert_eq!(discard.increment_or_add("key", 3, ttl).await?, 3);
            assert!(!discard.forget("key").await?);
            for value in [7, 8] {
                let result = discard.remember("key", ttl, || async { Ok(value) }).await?;
                assert_eq!(result, value);
            }
            let lock = discard.lock("reports", ttl);
            assert!(lock.acquire().await?);
            assert!(discard.lock("reports", ttl).acquire().await?);
            assert!(!lock.is_locked().await?);
            assert!(lock.release().await?);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn lazy_lock_uses_the_retry_interval_set_before_resolution() -> openrust::Result<()> {
    use openrust::contracts::cache::LockProvider as _;
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"custom","stores":{"custom":{"driver":"lazy"}}}),
                )]
                .into())
            })
            .with_services(|services| {
                services
                    .cache()
                    .extend("lazy", |_, _| async { Ok(MemoryStore::default()) });
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let store = cache::manager()?.store(None)?;
            let mut first = store.lock("key", None, None)?;
            let mut second = store
                .lock("key", None, None)?
                .between_blocked_attempts_sleep_for(1)?;
            assert!(first.get().await?);
            let mut pending = second.block(Duration::from_millis(200));
            assert!(futures_util::poll!(&mut pending).is_pending());
            assert!(first.release().await?);
            pending.await?;
            assert!(second.release().await?);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn cache_driver_registered_during_booted_serves_the_default_store() {
    use openrust::cache::CacheManager;

    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"custom","stores":{"custom":{"driver":"late"}}}),
                )]
                .into())
            })
            .booted(|container| async move {
                let cache = container.resolve::<CacheManager>().await?;
                cache.extend("late", |manager, _| {
                    manager.build(json!({"driver":"memory"}))
                })?;
                Ok(())
            })
            .with_route_files(Routing::default().api(|router: &mut Router| {
                router.get("/cached", async || -> openrust::Result<String> {
                    let value = cache::get::<String>("booted").await?;
                    cache::put("booted", "ready", Duration::from_secs(60)).await?;
                    Ok(value.unwrap_or_default())
                });
                Ok(())
            }))
    })
    .unwrap();
    app.get("/api/cached").await.unwrap().assert_ok();
    app.get("/api/cached")
        .await
        .unwrap()
        .assert_ok()
        .assert_content("ready");
}

#[tokio::test]
async fn cache_startup_rejects_a_missing_final_default_store() {
    use openrust::{cache::CacheManager, foundation::BootstrapError};

    let mut app = TestApp::create(|builder| {
        builder.booted(|container| async move {
            container
                .resolve::<CacheManager>()
                .await?
                .set_default_driver("missing")?;
            Ok(())
        })
    })
    .unwrap();
    let error = app
        .boot()
        .await
        .expect_err("未定义的默认缓存存储应阻止启动");
    assert!(matches!(error, BootstrapError::Cache(ref message) if message.contains("missing")));
}

#[tokio::test]
async fn cache_startup_rejects_a_non_object_final_configuration() {
    use openrust::foundation::BootstrapError;

    let application = |value| {
        TestApp::create(move |builder| {
            builder.booted_sync(move |app| {
                app.config()?.set("cache", value)?;
                Ok(())
            })
        })
        .unwrap()
    };
    for value in [json!(false), json!([]), json!("memory"), json!(null)] {
        let mut app = application(value);
        let error = app.boot().await.expect_err("非对象的缓存配置应阻止启动");
        assert!(
            matches!(error, BootstrapError::Cache(ref message) if message.contains("cache") && message.contains("对象")),
            "{error}"
        );
    }

    let worker = application(json!(false))
        .artisan(["queue:work", "--once", "--sleep=0"])
        .await;
    worker.assert_exit_code(1);
    assert!(
        worker.stderr.contains("cache") && worker.stderr.contains("对象"),
        "{worker:?}"
    );
}

#[tokio::test]
async fn a_booted_callback_can_repair_the_cache_configuration() {
    let mut app = TestApp::create(|builder| {
        builder
            .booting(|app| {
                app.config()?.set("cache", json!(false))?;
                Ok(())
            })
            .booted_sync(|app| {
                app.config()?.set("cache", json!({"default":"memory"}))?;
                Ok(())
            })
    })
    .unwrap();
    app.artisan(["config:show", "cache"])
        .await
        .assert_successful()
        .expects_output("  default  memory");
}

#[test]
fn custom_counter_arithmetic_rejects_invalid_and_overflowing_values() {
    use cache::{CacheError, add_to_integer};
    assert_eq!(add_to_integer("count", "-2", 3).unwrap(), 1);
    for (value, by) in [(i64::MAX, 1), (i64::MIN, -1)] {
        assert!(matches!(
            add_to_integer("count", &value.to_string(), by),
            Err(CacheError::InvalidValue)
        ));
    }
    assert!(
        matches!(add_to_integer("count", "1.5", 1), Err(CacheError::InvalidType { key, .. }) if key == "count")
    );
}

#[tokio::test]
async fn first_tagged_operation_initializes_value_drivers_for_artisan_and_memo()
-> openrust::Result<()> {
    use openrust::{
        cache::{ArrayStore, Value},
        contracts::cache::{Repository as _, Store as _},
    };
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"console","stores":{
                        "console":{"driver":"legacy"},"request":{"driver":"legacy"}
                    }}),
                )]
                .into())
            })
            .with_services(|services| {
                services.cache().extend_value("legacy", |_, _| async {
                    let store = Arc::new(ArrayStore::new());
                    for tag in ["clear", "keep"] {
                        let tagged = store.clone().tags(&[tag])?;
                        tagged.forever("key", &Value::from(tag)).await?;
                    }
                    Ok(Arc::try_unwrap(store).unwrap_or_else(|_| panic!("标签句柄未释放")))
                });
            })
    })
    .unwrap();
    app.artisan(["cache:clear", "console", "--tags=clear"])
        .await
        .assert_successful();
    app.app()
        .scope(async {
            let manager = cache::manager()?;
            let console = manager.store(Some("console"))?;
            assert_eq!(console.tags(&["clear"])?.get("key").await?, None);
            assert_eq!(
                console.tags(&["keep"])?.get("key").await?,
                Some(Value::from("keep"))
            );
            let memo = manager.memo(Some("request"))?;
            let tagged = memo.tags_async(&["clear"]).await?;
            assert_eq!(tagged.get("key").await?, Some(Value::from("clear")));
            assert!(tagged.flush().await?);
            assert_eq!(tagged.get("key").await?, None);
            assert_eq!(
                memo.tags(&["keep"])?.get("key").await?,
                Some(Value::from("keep"))
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn shared_string_driver_isolates_batches_swaps_and_restored_locks() -> openrust::Result<()> {
    use openrust::cache::{ErasedStore, Value};
    let backend = MemoryStore::default();
    let raw: &dyn ErasedStore = &backend;
    let shared = backend.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"first","prefix":"one:","stores":{
                        "first":{"driver":"custom"},"second":{"driver":"custom","prefix":"two:"}
                    }}),
                )]
                .into())
            })
            .with_services(move |services| {
                services.cache().extend("custom", move |_, _| {
                    let store = shared.clone();
                    async move { Ok(store) }
                });
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let manager = cache::manager()?;
            let first = manager.store("first")?;
            let second = manager.store("second")?;
            let ttl = Duration::from_secs(30);
            first.put_many([("a", 1), ("b", 2)], ttl).await?;
            second.put_many([("a", 3), ("b", 4)], ttl).await?;
            let source = manager.store(Some("first"))?.get_store();
            let expected = Value::from(1);
            let updated = Value::from(5);
            assert!(
                source
                    .compare_and_swap("a", Some(&expected), &updated, ttl)
                    .await?
            );
            assert!(
                !source
                    .compare_and_swap("a", Some(&expected), &expected, ttl)
                    .await?
            );
            assert_eq!(raw.get("one:a").await?.as_deref(), Some("5"));
            assert_eq!(raw.get("two:a").await?.as_deref(), Some("3"));
            assert_eq!(first.many::<i64>(["b", "a"]).await?, [Some(2), Some(5)]);
            assert_eq!(second.many::<i64>(["b", "a"]).await?, [Some(4), Some(3)]);
            let left = first.lock("a", ttl);
            let right = second.lock("a", ttl);
            assert!(left.acquire().await?);
            assert!(right.acquire().await?);
            assert_eq!(
                raw.lock_owner("one:a").await?.as_deref(),
                Some(left.owner())
            );
            assert_eq!(
                raw.lock_owner("two:a").await?.as_deref(),
                Some(right.owner())
            );
            assert!(!second.restore_lock("a", left.owner()).release().await?);
            assert!(first.restore_lock("a", left.owner()).release().await?);
            assert!(right.release().await?);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn memory_sweeps_expired_entries_and_preserves_live_leases_across_flush()
-> openrust::Result<()> {
    use openrust::cache::Store;
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    let start = app.freeze_second().await.unwrap();
    let store = MemoryStore::default();
    let other = store.clone();
    let short = Duration::from_secs(2);
    let long = Duration::from_secs(60);
    app.app()
        .scope(async {
            store.put("old", "1".into(), short).await?;
            assert!(store.acquire_lock("old", "first", short).await?);
            assert!(store.acquire_lock("live", "first", long).await?);
            assert_eq!(other.increment_or_add("visits", 5, short).await?, 5);
            Ok::<_, openrust::Error>(())
        })
        .await?;
    app.travel(1).seconds().await.unwrap();
    assert_eq!(
        app.app()
            .scope(store.increment_or_add("visits", 3, long))
            .await?,
        8
    );
    app.travel(1).seconds().await.unwrap();
    app.app()
        .scope(async {
            assert_eq!(other.increment("visits", 1).await?, None);
            for n in 0..64 {
                other.put("live", n.to_string(), long).await?;
            }
            Ok::<_, openrust::Error>(())
        })
        .await?;
    // 回拨后仍无法读取旧记录，确认扫描已将其移除。
    app.travel_to(start);
    app.app()
        .scope(async {
            assert_eq!(store.get("old").await?, None);
            assert_eq!(store.lock_owner("old").await?, None);
            assert_eq!(store.get("live").await?.as_deref(), Some("63"));
            other.flush().await?;
            assert_eq!(store.get("live").await?, None);
            assert!(!other.acquire_lock("live", "second", long).await?);
            assert!(store.release_lock("live", "first").await?);
            Ok(())
        })
        .await
}

#[test]
fn named_cache_connections_and_custom_settings_survive_json_round_trip() {
    use openrust::config::{
        Environment,
        cache::{Cache, DatabaseStore, RedisStore, StoreConfig},
    };
    let env = Environment::from_iter([
        ("APP_NAME", "Example Shop"),
        ("CACHE_STORE", "chain"),
        ("CACHE_PREFIX", "shop:"),
        ("REDIS_CACHE_CONNECTION", "objects"),
        ("REDIS_CACHE_LOCK_CONNECTION", "leases"),
        ("DB_CACHE_CONNECTION", "shared"),
        ("DB_CACHE_LOCK_CONNECTION", "primary"),
        ("DB_CACHE_TABLE", "items"),
        ("DB_CACHE_LOCK_TABLE", "owners"),
    ]);
    let mut config = Cache::from_env(&env);
    config
        .add_store("chain", StoreConfig::failover(["external", "database"]))
        .add_store(
            "external",
            StoreConfig::custom("probe")
                .json_settings(json!({"nested":{"ttl":25}}))
                .unwrap(),
        );
    let restored: Cache = serde_json::from_slice(&serde_json::to_vec(&config).unwrap()).unwrap();
    assert_eq!(restored, config);
    assert_eq!(restored.default, "chain");
    assert_eq!(restored.prefix, "shop:");
    assert_eq!(
        restored.stores["redis"],
        RedisStore::new()
            .connection("objects")
            .lock_connection("leases")
            .into()
    );
    assert_eq!(
        restored.stores["database"],
        DatabaseStore::new()
            .connection("shared")
            .lock_connection("primary")
            .table("items")
            .lock_table("owners")
            .into()
    );
    config.add_store(
        "external",
        StoreConfig::custom("probe").settings(AtomicUsize::new(0)),
    );
    assert!(serde_json::to_vec(&config).is_err());
}

#[tokio::test]
async fn factories_receive_original_settings_and_named_builtin_config() -> openrust::Result<()> {
    use openrust::config::cache::{RedisStore, StoreConfig};
    let calls = Arc::new(AtomicUsize::new(0));
    let runtime = StoreConfig::custom("probe").settings(calls.clone());
    assert!(serde_json::to_value(&runtime).is_err());
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"local","stores":{
                        "local":{"driver":"memory"},
                        "remote":{"driver":"redis","connection":"data","lock_connection":"leases"},
                        "file_settings":{"driver":"probe","settings":{"port":1234},"region":"west"},
                        "chain":{"driver":"failover","stores":["runtime","local"]}
                    }}),
                )]
                .into())
            })
            .with_services(move |services| {
                let drivers = services.cache();
                drivers.add_store("runtime", runtime);
                drivers.extend("memory", |_, definition| async move {
                    assert_eq!(definition.config(), &StoreConfig::Memory);
                    Ok(MemoryStore::default())
                });
                drivers.extend("redis", |_, definition| async move {
                    assert_eq!(definition.name(), "remote");
                    assert_eq!(
                        definition.config(),
                        &StoreConfig::Redis(
                            RedisStore::new()
                                .connection("data")
                                .lock_connection("leases")
                        )
                    );
                    Ok(MemoryStore::default())
                });
                drivers.extend("probe", |_, definition| async move {
                    assert!(definition.settings::<String>().is_err());
                    match definition.name() {
                        "runtime" => {
                            assert!(definition.json_settings::<serde_json::Value>().is_err());
                            definition
                                .settings::<Arc<AtomicUsize>>()?
                                .fetch_add(1, Ordering::SeqCst);
                        }
                        "file_settings" => {
                            assert!(definition.json_settings::<u64>().is_err());
                            assert_eq!(
                                definition.json_settings::<serde_json::Value>()?,
                                &json!({"port":1234})
                            );
                            assert_eq!(
                                serde_json::to_value(definition.config())?,
                                json!({"driver":"probe","settings":{"port":1234},"region":"west"})
                            );
                        }
                        name => panic!("未知缓存存储 {name}"),
                    }
                    Ok(MemoryStore::default())
                });
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            for name in ["local", "remote", "file_settings", "chain"] {
                let store = cache::store(name)?;
                store.put("key", name, Duration::from_secs(60)).await?;
                assert_eq!(store.get::<String>("key").await?.as_deref(), Some(name));
            }
            assert_eq!(
                cache::store("runtime")?
                    .get::<String>("key")
                    .await?
                    .as_deref(),
                Some("chain")
            );
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            Ok(())
        })
        .await
}

#[tokio::test]
async fn only_one_waiter_probes_the_primary_after_cooldown() -> openrust::Result<()> {
    use openrust::{cache::events::CacheFailedOver, events::Dispatcher};
    let attempts = Arc::new(AtomicUsize::new(0));
    let gate = Arc::new(tokio::sync::Notify::new());
    let builds = attempts.clone();
    let pending = gate.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"chain","stores":{
                        "chain":{"driver":"failover","stores":["primary","backup"]},
                        "primary":{"driver":"probe"},"backup":{"driver":"array"}
                    }}),
                )]
                .into())
            })
            .with_services(move |services| {
                services.cache().extend("probe", move |_, _| {
                    let attempt = builds.fetch_add(1, Ordering::SeqCst);
                    let pending = pending.clone();
                    async move {
                        if attempt < 2 {
                            return Err(openrust::fail("暂时离线"));
                        }
                        pending.notified().await;
                        Ok(MemoryStore::default())
                    }
                });
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.freeze_second().await.unwrap();
    let dispatcher = app.app().make::<Dispatcher>().await.unwrap();
    let events = dispatcher.fake(&[CacheFailedOver::NAME]);
    let chain = app
        .app()
        .scope(async { cache::store("chain").unwrap() })
        .await;
    app.app()
        .scope(chain.put("key", 42, Duration::from_secs(60)))
        .await?;
    app.travel(9).seconds().await.unwrap();
    assert_eq!(app.app().scope(chain.get::<i64>("key")).await?, Some(42));
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
    app.travel(1).seconds().await.unwrap();
    assert_eq!(app.app().scope(chain.get::<i64>("key")).await?, Some(42));
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert_eq!(events.dispatched(CacheFailedOver::NAME).len(), 1);
    app.travel(10).seconds().await.unwrap();
    let probe = app.app().scope(chain.get::<i64>("key"));
    tokio::pin!(probe);
    assert!(futures_util::poll!(&mut probe).is_pending());
    let other = app.app().scope(chain.get::<i64>("key"));
    assert_eq!(
        tokio::time::timeout(Duration::from_secs(2), other)
            .await
            .unwrap()?,
        Some(42)
    );
    gate.notify_one();
    assert_eq!(probe.await?, None);
    assert_eq!(attempts.load(Ordering::SeqCst), 3);
    assert_eq!(app.app().scope(chain.get::<i64>("key")).await?, None);
    Ok(())
}

#[tokio::test]
async fn replacing_a_member_preserves_live_chains_and_lock_ownership() -> openrust::Result<()> {
    let mut app = TestApp::create(|builder| {
        builder.with_config(|_, _| {
            Ok([(
                "cache".into(),
                json!({"default":"chain","stores":{
                    "chain":{"driver":"failover","stores":["primary","backup"]},
                    "primary":{"driver":"array"},"backup":{"driver":"array"}
                }}),
            )]
            .into())
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let ttl = Duration::from_secs(60);
            let manager = cache::manager()?;
            let old = cache::store("chain")?;
            old.put("key", 1, ttl).await?;
            let old_lock = old.lock("lease", ttl);
            assert!(old_lock.acquire().await?);
            manager.add_store("primary", MemoryStore::default());
            let replacement = cache::store("primary")?;
            replacement.put("key", 2, ttl).await?;
            let new_lock = replacement.lock("lease", ttl);
            assert!(new_lock.acquire().await?);
            assert_eq!(cache::store("chain")?.get::<i64>("key").await?, Some(1));
            manager.forget_driver(Some("chain"))?;
            let rebuilt = cache::store("chain")?;
            assert_eq!(rebuilt.get::<i64>("key").await?, Some(2));
            old.put("key", 3, ttl).await?;
            assert_eq!(old.get::<i64>("key").await?, Some(3));
            assert_eq!(replacement.get::<i64>("key").await?, Some(2));
            assert!(
                !rebuilt
                    .restore_lock("lease", old_lock.owner())
                    .release()
                    .await?
            );
            assert!(
                old.restore_lock("lease", old_lock.owner())
                    .release()
                    .await?
            );
            assert!(new_lock.is_owned().await?);
            assert!(
                rebuilt
                    .restore_lock("lease", new_lock.owner())
                    .release()
                    .await?
            );
            Ok(())
        })
        .await
}

#[tokio::test]
async fn malformed_values_stay_on_the_primary_until_rebuilt() -> openrust::Result<()> {
    use cache::Store;
    let primary = MemoryStore::default();
    let driver = primary.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({
                        "default":"chain", "prefix":"probe:", "stores":{
                            "chain":{"driver":"failover","stores":["primary","backup"]},
                            "primary":{"driver":"raw"},"backup":{"driver":"array"}
                        }
                    }),
                )]
                .into())
            })
            .with_services(move |services| {
                services
                    .cache()
                    .extend("raw", move |_, _| std::future::ready(Ok(driver.clone())));
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    let ttl = Duration::from_secs(60);
    primary.put("probe:broken", "[".into(), ttl).await?;
    app.app()
        .scope(async {
            let backup = cache::store("backup")?;
            backup.put("broken", 99, ttl).await?;
            let chain = cache::store("chain")?;
            chain.put("good", 1, ttl).await?;
            assert!(chain.get::<i64>("broken").await.is_err());
            assert!(chain.many::<i64>(["good", "broken"]).await.is_err());
            assert!(chain.pull::<i64>("broken").await.is_err());
            assert_eq!(primary.get("probe:broken").await?.as_deref(), Some("["));
            assert_eq!(
                chain.remember("broken", ttl, || async { Ok(42) }).await?,
                42
            );
            assert_eq!(primary.get("probe:broken").await?.as_deref(), Some("42"));
            assert_eq!(
                chain.many::<i64>(["good", "broken"]).await?,
                [Some(1), Some(42)]
            );
            assert_eq!(chain.pull::<i64>("broken").await?, Some(42));
            assert_eq!(chain.get::<i64>("broken").await?, None);
            assert_eq!(backup.get::<i64>("broken").await?, Some(99));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn timed_out_operations_leave_one_driver_for_the_other_waiters() -> openrust::Result<()> {
    use tokio::{sync::Notify, time::timeout};
    let ttl = Duration::from_secs(30);
    for operation in ["read", "write", "lock"] {
        let attempts = Arc::new(AtomicUsize::new(0));
        let gate = Arc::new(Notify::new());
        let builds = attempts.clone();
        let pending = gate.clone();
        let mut app = TestApp::create(|builder| {
            builder
                .with_config(|_, _| {
                    Ok([(
                        "cache".into(),
                        json!({"default":"slow","stores":{"slow":{"driver":"slow"}}}),
                    )]
                    .into())
                })
                .with_services(move |services| {
                    services.cache().extend("slow", move |_, _| {
                        builds.fetch_add(1, Ordering::SeqCst);
                        let pending = pending.clone();
                        async move {
                            pending.notified().await;
                            Ok(MemoryStore::default())
                        }
                    });
                })
        })
        .unwrap();
        app.boot().await.unwrap();
        let store = app
            .app()
            .scope(async { cache::store("slow").unwrap() })
            .await;
        let lock = store.lock("lease", ttl);
        let abandoned = async {
            match operation {
                "read" => {
                    store.get::<i64>("key").await?;
                }
                "write" => store.put("key", 1, ttl).await?,
                _ => {
                    lock.acquire().await?;
                }
            }
            Ok::<_, openrust::Error>(())
        };
        assert!(timeout(Duration::from_millis(20), abandoned).await.is_err());
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
        let waiters = async {
            let (before, acquired, ()) = tokio::try_join!(
                store.get::<i64>("key"),
                lock.acquire(),
                store.put("other", 2, ttl)
            )?;
            assert_eq!(before, None);
            assert!(acquired);
            assert_eq!(store.get::<i64>("other").await?, Some(2));
            assert!(lock.release().await?);
            Ok::<_, openrust::Error>(())
        };
        tokio::pin!(waiters);
        assert!(futures_util::poll!(&mut waiters).is_pending());
        let replacement = app
            .app()
            .scope(async {
                let manager = cache::manager()?;
                manager.add_store("slow", MemoryStore::default());
                manager.add_store("extra", MemoryStore::default());
                assert_eq!(manager.store_names(), ["extra", "slow"]);
                let replacement = manager.default_store()?;
                replacement.put("other", 9, ttl).await?;
                Ok::<_, openrust::Error>(replacement)
            })
            .await?;
        gate.notify_one();
        timeout(Duration::from_secs(5), waiters)
            .await
            .expect("工厂应唤醒所有等待者")?;
        assert_eq!(attempts.load(Ordering::SeqCst), 1);
        assert_eq!(replacement.get::<i64>("other").await?, Some(9));
        let current = app.app().scope(async { cache::store("slow") }).await?;
        assert_eq!(current.get::<i64>("other").await?, Some(9));
    }
    Ok(())
}

#[tokio::test]
async fn driver_cycles_fail_promptly_and_do_not_keep_the_application_alive() {
    let owner = Arc::new(std::sync::OnceLock::new());
    let captured = owner.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|_, _| {
                Ok([(
                    "cache".into(),
                    json!({"default":"a","stores":{"a":{"driver":"cycle"},"b":{"driver":"cycle"}}}),
                )]
                .into())
            })
            .with_services(move |services| {
                services
                    .cache()
                    .extend("cycle", move |container, definition| {
                        captured.get_or_init(|| Arc::downgrade(&container));
                        async move {
                            let next = if definition.name() == "a" { "b" } else { "a" };
                            cache::store(next)?.get::<i64>("key").await?;
                            Ok(MemoryStore::default())
                        }
                    });
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    let store = app.app().scope(async { cache::store("a").unwrap() }).await;
    let error = tokio::time::timeout(Duration::from_secs(5), store.get::<i64>("key"))
        .await
        .expect("递归工厂不应无限等待")
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        cache::CacheError::StoreResolutionCycle.to_string()
    );
    drop(app);
    assert!(owner.get().unwrap().upgrade().is_none());
}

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
async fn typed_and_legacy_selectors_share_memory_but_distinguish_empty_names()
-> openrust::Result<()> {
    use openrust::contracts::cache::Repository as _;
    let (app, _) = named_store().await;
    app.app()
        .scope(async {
            let manager = cache::manager()?;
            manager.add_store("shared", MemoryStore::default());
            manager.set_default_driver("shared")?;
            assert!(matches!(
                manager.store(""),
                Err(cache::CacheError::UnknownStore { name }) if name.is_empty()
            ));
            let old = manager.store(Some(""))?;
            assert!(Arc::ptr_eq(&old, &manager.store(None)?));
            let name = String::from("shared");
            let typed = manager.store(&name)?;
            typed.put("visits", 5, Duration::from_secs(60)).await?;
            assert_eq!(old.increment("visits", 1).await?, 6);
            assert_eq!(
                manager.store("shared")?.get::<i64>("visits").await?,
                Some(6)
            );
            manager.add_store("shared", MemoryStore::default());
            assert_eq!(manager.default_store()?.get::<i64>("visits").await?, None);
            assert_eq!(typed.memo().get::<i64>("visits").await?, Some(6));
            Ok(())
        })
        .await
}

#[tokio::test]
async fn ordinary_batch_counter_and_flush_invalidate_memo_hits_and_misses() -> openrust::Result<()>
{
    let (app, store) = named_store().await;
    app.app()
        .scope(async {
            let memo = cache::memo()?;
            let ttl = Duration::from_secs(60);
            store.put("a", 1, ttl).await?;
            let batch = || memo.many::<i64>(["a", "b", "a"]);
            assert_eq!(batch().await?, [Some(1), None, Some(1)]);
            store.put_many([("a", 2), ("b", 3)], ttl).await?;
            assert_eq!(batch().await?, [Some(2), Some(3), Some(2)]);
            assert_eq!(store.increment("a", 5).await?, Some(7));
            assert_eq!(store.decrement("b", 1).await?, Some(2));
            assert_eq!(batch().await?, [Some(7), Some(2), Some(7)]);
            store.flush().await?;
            assert_eq!(batch().await?, [None, None, None]);
            assert_eq!(store.increment_or_add("a", 4, ttl).await?, 4);
            assert!(store.add("b", 9, ttl).await?);
            assert_eq!(batch().await?, [Some(4), Some(9), Some(4)]);
            Ok(())
        })
        .await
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
async fn renewing_lock_cancels_on_takeover_and_preserves_successor() -> openrust::Result<()> {
    let (app, store) = named_store().await;
    let ttl = Duration::from_millis(240);
    let owner = store.lock("renew", ttl);
    let other = store.lock("renew", Duration::from_secs(5));
    app.app()
        .scope(async {
            let result = owner
                .get_renewing(|| async {
                    tokio::time::sleep(ttl * 2).await;
                    assert!(!other.acquire().await?);
                    Ok(7)
                })
                .await?;
            assert_eq!(result, Some(7));
            let result: openrust::Result<Option<()>> = owner
                .get_renewing(|| async {
                    other.force_release().await?;
                    assert!(other.acquire().await?);
                    tokio::time::sleep(ttl * 2).await;
                    panic!("失去租约的回调仍在执行");
                })
                .await;
            assert!(result.is_err());
            assert!(other.is_owned().await?);
            assert!(other.release().await?);
            Ok(())
        })
        .await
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
