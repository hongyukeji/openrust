use std::{
    sync::{
        Arc, Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openrust::{
    cache::{ArrayStore, CacheError, CacheManager, CacheResult, Repository, events::CacheHit},
    contracts::{cache::Repository as _, container::Container as _, foundation::Application as _},
    foundation::{Application, configuration::ApplicationBuilder},
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider, facades::Cache},
    testing::TestApp,
};
use serde_json::{Value as Config, json};

struct ProjectCache;

impl ServiceProvider for ProjectCache {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            Cache::extend("project", |manager, config| {
                manager.repository(Arc::new(ArrayStore::new()), config)
            })?;
            Ok(())
        })
    }
}

async fn manager() -> (TestApp, Arc<CacheManager>) {
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    // 测试运行时添加、替换和清除驱动。启动配置里的驱动则必须在引导结束前注册。
    app.app()
        .container()
        .make::<dyn openrust::contracts::config::Repository>()
        .unwrap()
        .set(
            "cache",
            json!({
                "default": "reports",
                "stores": {
                    "reports": {"driver": "project", "label": "reports"},
                    "mirror": {"driver": "project", "label": "mirror"},
                    "builtin": {"driver": "array"},
                    "left": {"driver": "left"},
                    "right": {"driver": "right"},
                    "recover": {"driver": "recover"}
                }
            }),
        )
        .unwrap();
    let manager = app.app().container().make::<CacheManager>().unwrap();
    (app, manager)
}

fn configure_lazy(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_config(|_, _| {
        Ok([(
            "cache".into(),
            json!({"default":"reports","stores":{"reports":{"driver":"project"}}}),
        )]
        .into())
    })
}

#[derive(Default)]
struct Attempt {
    calls: AtomicUsize,
    started: tokio::sync::Notify,
    release: tokio::sync::Notify,
}

async fn lazy_store(attempt: Arc<Attempt>, fail_first: bool) -> (TestApp, Arc<Repository>) {
    let mut app = TestApp::create(|builder| {
        configure_lazy(builder).with_services(move |services| {
            services.cache().extend_value("project", move |_, _| {
                let attempt = attempt.clone();
                async move {
                    if attempt.calls.fetch_add(1, Ordering::SeqCst) == 0 {
                        attempt.started.notify_one();
                        attempt.release.notified().await;
                        if fail_first {
                            return Err(openrust::fail("首次初始化失败"));
                        }
                    }
                    Ok(ArrayStore::new())
                }
            });
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    let store = app
        .app()
        .container()
        .make::<CacheManager>()
        .unwrap()
        .store(None)
        .unwrap();
    (app, store)
}

#[tokio::test]
async fn lazy_driver_shares_results_and_survives_all_waiters_cancelling() {
    for (fail, cancel) in [(false, false), (true, false), (false, true)] {
        let attempt = Arc::new(Attempt::default());
        let (_app, store) = lazy_store(attempt.clone(), fail).await;
        let mut first = Box::pin(store.get("a"));
        tokio::select! {
            result = &mut first => panic!("工厂提前返回 {result:?}"),
            _ = attempt.started.notified() => {}
        }
        let mut second = Box::pin(store.get("b"));
        std::future::poll_fn(|cx| {
            assert!(second.as_mut().poll(cx).is_pending());
            std::task::Poll::Ready(())
        })
        .await;
        if cancel {
            drop((first, second));
            attempt.release.notify_one();
        } else {
            attempt.release.notify_one();
            let (a, b) = tokio::join!(first, second);
            assert_eq!(a.is_err(), fail);
            assert_eq!(b.is_err(), fail);
        }
        assert_eq!(store.get("c").await.unwrap(), None);
        assert_eq!(
            attempt.calls.load(Ordering::SeqCst),
            if fail { 2 } else { 1 }
        );
    }
}

#[test]
fn lazy_driver_retries_after_the_initial_runtime_stops() {
    let runtime = || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    };
    let attempt = Arc::new(Attempt::default());
    let first = runtime();
    let (_app, store) = first.block_on(lazy_store(attempt.clone(), false));
    first.block_on(async {
        tokio::select! {
            result = store.get("a") => panic!("工厂提前返回 {result:?}"),
            _ = attempt.started.notified() => {}
        }
    });
    drop(first);
    runtime().block_on(async {
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(3), store.get("b"))
                .await
                .unwrap()
                .unwrap(),
            None
        );
        assert_eq!(attempt.calls.load(Ordering::SeqCst), 2);
    });
}

#[tokio::test]
async fn lazy_driver_and_service_detect_cycles_and_retry_in_the_same_application() {
    use openrust::contracts::container::BindingResolutionError;
    struct Report;
    for concurrent in [false, true] {
        let calls = Arc::new(AtomicUsize::default());
        let counter = calls.clone();
        let mut app = TestApp::create(|builder| {
            configure_lazy(builder).with_services(move |services| {
                let ready = Arc::new(tokio::sync::Barrier::new(if concurrent { 2 } else { 1 }));
                let gate = ready.clone();
                let service_calls = AtomicUsize::default();
                services.singleton(move |container| {
                    let gate = gate.clone();
                    let initial = service_calls.fetch_add(1, Ordering::SeqCst) == 0;
                    Box::pin(async move {
                        if initial {
                            gate.wait().await;
                        }
                        let manager = container.make::<CacheManager>()?;
                        manager
                            .store(None)
                            .unwrap()
                            .get("report")
                            .await
                            .map_err(|error| BindingResolutionError::FactoryFailed {
                                service: "Report",
                                source: Box::new(error),
                            })?;
                        Ok(Report)
                    })
                });
                services
                    .cache()
                    .extend_value("project", move |container, _| {
                        let ready = ready.clone();
                        let initial = counter.fetch_add(1, Ordering::SeqCst) == 0;
                        async move {
                            if initial {
                                ready.wait().await;
                                container.resolve::<Report>().await?;
                            }
                            Ok(ArrayStore::new())
                        }
                    });
            })
        })
        .unwrap();
        app.boot().await.unwrap();
        let container = app.app().container();
        let store = container
            .make::<CacheManager>()
            .unwrap()
            .store(None)
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            if concurrent {
                let (service, driver) =
                    tokio::join!(container.resolve::<Report>(), store.get("report"));
                assert!(service.is_err() && driver.is_err());
            } else {
                assert!(store.get("report").await.is_err());
            }
            assert_eq!(calls.load(Ordering::SeqCst), 1);
            container.resolve::<Report>().await.unwrap();
            assert_eq!(store.get("report").await.unwrap(), None);
            assert_eq!(calls.load(Ordering::SeqCst), 2);
        })
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn custom_driver_lifetime_dispatch_and_named_configuration() {
    let (app, manager) = manager().await;
    let (_second_app, second) = self::manager().await;
    let owner = manager.get_container().unwrap();
    assert!(std::ptr::eq(owner.as_ref(), app.app().container()));
    let container = Arc::downgrade(&owner);
    let settings = Arc::new(std::sync::Mutex::new(Vec::new()));
    let resolved = settings.clone();

    manager
        .extend("project", move |manager, config| {
            assert!(Arc::ptr_eq(
                &manager.get_container().unwrap(),
                &container.upgrade().unwrap()
            ));
            let _ = manager.store(Some("builtin"))?;
            resolved.lock().unwrap().push(config.clone());
            manager.repository(Arc::new(ArrayStore::new()), config)
        })
        .unwrap();
    assert!(settings.lock().unwrap().is_empty());
    assert!(matches!(
        second.store(None),
        Err(CacheError::UnsupportedDriver)
    ));

    let first = manager.driver(None).unwrap();
    let mirror = manager.store(Some("mirror")).unwrap();
    assert!(Arc::ptr_eq(
        &first,
        &manager.store(Some("reports")).unwrap()
    ));
    assert!(first.forever("status", &"ready".into()).await.unwrap());
    assert_eq!(mirror.get("status").await.unwrap(), None);
    assert_eq!(settings.lock().unwrap()[0]["store"], "reports");
    assert_eq!(settings.lock().unwrap()[1]["label"], "mirror");
    let on_demand = manager
        .build(json!({"driver":"project", "name": "scratch"}))
        .unwrap();
    assert_eq!(on_demand.get("status").await.unwrap(), None);
    assert_eq!(settings.lock().unwrap()[2]["store"], "scratch");
    assert!(matches!(
        manager.store(Some("scratch")),
        Err(CacheError::UnknownStore { .. })
    ));
    let ad_hoc = manager.resolve("reports").unwrap();
    assert_eq!(ad_hoc.get("status").await.unwrap(), None);
    assert_eq!(settings.lock().unwrap().len(), 4);

    manager
        .extend("project", |_, _| Err(CacheError::InvalidValue))
        .unwrap();
    assert_eq!(
        manager.store(None).unwrap().get("status").await.unwrap(),
        Some("ready".into())
    );
    manager.purge(None).unwrap();
    assert!(matches!(manager.store(None), Err(CacheError::InvalidValue)));
    manager
        .extend("project", |manager, config| {
            manager.repository(Arc::new(ArrayStore::new()), config)
        })
        .unwrap();
    assert_eq!(
        manager.store(None).unwrap().get("status").await.unwrap(),
        None
    );
    assert!(Arc::ptr_eq(
        &mirror,
        &manager.store(Some("mirror")).unwrap()
    ));
    manager.set_default_driver("mirror").unwrap();
    assert!(Arc::ptr_eq(&mirror, &manager.store(None).unwrap()));
}

#[tokio::test]
async fn boot_rejects_an_unregistered_configured_cache_driver() {
    let mut app = TestApp::create(configure_lazy).unwrap();
    let error = app.boot().await.unwrap_err().to_string();
    assert!(
        error.contains("reports") && error.contains("project"),
        "{error}"
    );
}

#[tokio::test]
async fn custom_driver_facade_runs_before_artisan() {
    let mut app = TestApp::create(|builder| {
        configure_lazy(builder).with_providers(vec![Box::new(ProjectCache)])
    })
    .unwrap();
    let events = app.fake_events(&[CacheHit::NAME]).await.unwrap();
    let store = app
        .app()
        .container()
        .make::<CacheManager>()
        .unwrap()
        .store(None)
        .unwrap();
    assert!(store.forever("status", &"ready".into()).await.unwrap());
    assert_eq!(store.get("status").await.unwrap(), Some("ready".into()));
    assert_eq!(
        events.dispatched(CacheHit::NAME)[0]
            .downcast_ref::<CacheHit>()
            .unwrap()
            .store_name
            .as_deref(),
        Some("reports")
    );
    let command = app.artisan(["cache:clear", "reports"]).await;
    assert_eq!(command.status, 0, "{}", command.stderr);
    assert_eq!(store.get("status").await.unwrap(), None);
}

#[tokio::test]
async fn concurrent_resolvers_share_the_completed_repository() {
    let (_app, manager) = manager().await;
    let calls = Arc::new(AtomicUsize::default());
    let counter = calls.clone();
    manager
        .extend("project", move |manager, config| {
            counter.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(40));
            manager.repository(Arc::new(ArrayStore::new()), config)
        })
        .unwrap();
    let ready = Arc::new(Barrier::new(6));
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let (manager, ready) = (manager.clone(), ready.clone());
            std::thread::spawn(move || {
                ready.wait();
                manager.store(None).unwrap()
            })
        })
        .collect();
    let stores: Vec<_> = tasks.into_iter().map(|task| task.join().unwrap()).collect();
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert!(stores.iter().all(|store| Arc::ptr_eq(store, &stores[0])));
}

fn load_with_dependency(
    manager: &CacheManager,
    config: &Config,
    dependency: &str,
    first: &AtomicUsize,
    ready: &Barrier,
) -> CacheResult<Repository> {
    if first.fetch_add(1, Ordering::SeqCst) == 0 {
        ready.wait();
    }
    manager.store(Some(dependency))?;
    manager.repository(Arc::new(ArrayStore::new()), config)
}

#[tokio::test]
async fn dependency_cycles_and_factory_failures_allow_resolution_to_retry() {
    let (_app, manager) = manager().await;
    let ready = Arc::new(Barrier::new(2));
    for (driver, dependency) in [("left", "right"), ("right", "left")] {
        let ready = ready.clone();
        let first = AtomicUsize::default();
        manager
            .extend(driver, move |manager, config| {
                load_with_dependency(manager, config, dependency, &first, &ready)
            })
            .unwrap();
    }
    let (sender, results) = std::sync::mpsc::channel();
    for name in ["left", "right"] {
        let (manager, sender) = (manager.clone(), sender.clone());
        std::thread::spawn(move || {
            sender.send(manager.store(Some(name))).unwrap();
        });
    }
    for _ in 0..2 {
        assert!(matches!(
            results.recv_timeout(Duration::from_secs(5)).unwrap(),
            Err(CacheError::StoreResolutionCycle)
        ));
    }

    let attempts = AtomicUsize::default();
    manager
        .extend("recover", move |manager, config| {
            if attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(CacheError::InvalidValue);
            }
            manager.repository(Arc::new(ArrayStore::new()), config)
        })
        .unwrap();
    assert!(matches!(
        manager.store(Some("recover")),
        Err(CacheError::InvalidValue)
    ));
    assert_eq!(
        manager
            .store(Some("recover"))
            .unwrap()
            .get("empty")
            .await
            .unwrap(),
        None
    );
}

#[tokio::test]
async fn purging_during_creation_does_not_publish_a_stale_repository() {
    let (_app, manager) = manager().await;
    let (entered, release) = (Arc::new(Barrier::new(2)), Arc::new(Barrier::new(2)));
    let (before, after) = (entered.clone(), release.clone());
    let calls = AtomicUsize::default();
    manager
        .extend("project", move |manager, config| {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                before.wait();
                after.wait();
            }
            manager.repository(Arc::new(ArrayStore::new()), config)
        })
        .unwrap();
    let pending = manager.clone();
    let first = std::thread::spawn(move || pending.store(None).unwrap());
    entered.wait();
    manager.forget_driver(None).unwrap();
    let current = manager.store(None).unwrap();
    release.wait();
    let stale = first.join().unwrap();
    assert!(!Arc::ptr_eq(&stale, &current));
    assert!(Arc::ptr_eq(&current, &manager.store(None).unwrap()));
}
