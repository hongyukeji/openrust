use openrust::{
    contracts::{
        container::Container as _,
        filesystem::{Factory as FsFactory, Filesystem},
        foundation::Application as _,
    },
    events::{Delivery, Dispatcher, EventContext},
    foundation::Application,
    log::{LogContext, LogManager},
};
use serde_json::json;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

#[tokio::test]
async fn builder_bindings_and_hooks_follow_provider_lifecycle_and_scopes() {
    let root = tempfile::tempdir().unwrap();
    let order = Arc::new(Mutex::new(Vec::new()));
    let transient = Arc::new(AtomicUsize::new(0));
    let counter = transient.clone();
    let builder = Application::configure_at(root.path().to_owned())
        .with_bindings::<usize, _>(move |_| Ok(Arc::new(counter.fetch_add(1, Ordering::SeqCst))))
        .with_singletons::<String, _>(|_| Ok(Arc::new("shared".into())))
        .with_scoped_singletons::<AtomicUsize, _>(|_| Ok(Arc::new(AtomicUsize::new(0))));
    let o = order.clone();
    let builder = builder.registered(move |app| {
        assert!(app.container().make::<String>().is_ok());
        o.lock().unwrap().push("registered");
        Ok(())
    });
    let o = order.clone();
    let builder = builder.booting(move |_| {
        o.lock().unwrap().push("booting");
        Ok(())
    });
    let o = order.clone();
    let mut app = builder
        .booted_sync(move |_| {
            o.lock().unwrap().push("booted");
            Ok(())
        })
        .create();
    assert!(order.lock().unwrap().is_empty());
    app.boot().await.unwrap();
    app.boot().await.unwrap();
    assert_eq!(*order.lock().unwrap(), ["registered", "booting", "booted"]);
    let c = app.container();
    assert_ne!(*c.make::<usize>().unwrap(), *c.make::<usize>().unwrap());
    assert!(Arc::ptr_eq(
        &c.make::<String>().unwrap(),
        &c.make::<String>().unwrap()
    ));
    c.scope(async {
        let v = c.make::<AtomicUsize>().unwrap();
        v.store(7, Ordering::SeqCst);
        assert_eq!(c.make::<AtomicUsize>().unwrap().load(Ordering::SeqCst), 7);
    })
    .await;
    c.scope(async {
        assert_eq!(c.make::<AtomicUsize>().unwrap().load(Ordering::SeqCst), 0);
    })
    .await;
}

#[tokio::test]
async fn failed_async_booted_hook_stops_subsequent_hooks_and_repeated_boot() {
    let root = tempfile::tempdir().unwrap();
    let observed = Arc::new(AtomicUsize::new(0));
    let first = observed.clone();
    let second = observed.clone();
    let mut app = Application::configure_at(root.path().to_owned())
        .with_singletons::<String, _>(|_| Ok(Arc::new("shared".into())))
        .booted(move |container| async move {
            assert_eq!(container.resolve::<String>().await?.as_str(), "shared");
            first.fetch_add(1, Ordering::SeqCst);
            Err::<(), _>(openrust::Error::msg("启动钩子失败"))
        })
        .booted(move |_| async move {
            second.fetch_add(1, Ordering::SeqCst);
        })
        .create();
    assert!(app.boot().await.is_err());
    assert!(app.boot().await.is_err());
    assert_eq!(observed.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn filesystem_contracts_resolve_real_adapter_and_stream_and_copy_consumers() {
    let root = tempfile::tempdir().unwrap();
    let mut app=Application::configure_at(root.path().to_owned()).with_config(|_,_| Ok([("filesystems".into(),json!({"default":"local","cloud":"local","disks":{"local":{"driver":"local","root":"data"}}}))].into())).create();
    app.boot().await.unwrap();
    let factory = app.container().make::<dyn FsFactory>().unwrap();
    let filesystem = app.container().make::<dyn Filesystem>().unwrap();
    let disk = factory.disk(None).await.unwrap();
    filesystem
        .put("data.json", b"{\"n\":1}", &Default::default())
        .await
        .unwrap();
    assert_eq!(disk.json("data.json").await.unwrap(), Some(json!({"n":1})));
    assert!(filesystem.copy("data.json", "copy.json").await.unwrap());
    assert!(filesystem.r#move("copy.json", "move.json").await.unwrap());
    assert!(!filesystem.exists("copy.json").await.unwrap());
    assert!(disk.r#move("move.json", "move.json").await.unwrap());
    assert!(filesystem.exists("move.json").await.unwrap());
    disk.put("empty", b"").await.unwrap();
    disk.append("empty", "a", "|").await.unwrap();
    disk.prepend("empty", "b", "|").await.unwrap();
    assert_eq!(disk.get("empty").await.unwrap().unwrap(), b"b||a");
    assert!(!disk.copy("missing", "out").await.unwrap());
    assert!(disk.copy("../bad", "out").await.is_err());
    let mut stream = filesystem.read_stream("data.json").await.unwrap().unwrap();
    filesystem
        .write_stream("stream.json", stream.as_mut(), &Default::default())
        .await
        .unwrap();
    assert_eq!(
        disk.json("stream.json").await.unwrap(),
        Some(json!({"n":1}))
    );
    app.call(
        openrust::container::Callback::new(&[], move |_| async move {
            use openrust::support::facades::Storage;
            let mut input = Storage::read_stream("stream.json").await.unwrap().unwrap();
            assert!(
                Storage::write_stream("facade.json", &mut input)
                    .await
                    .unwrap()
            );
            assert_eq!(
                Storage::json("facade.json").await.unwrap(),
                Some(json!({"n":1}))
            );
            assert!(Storage::read_stream("missing").await.unwrap().is_none());
            Ok(())
        }),
        Default::default(),
    )
    .await
    .unwrap();
    disk.put("invalid.json", b"bad").await.unwrap();
    assert_eq!(disk.json("invalid.json").await.unwrap(), None);
    assert!(
        app.container()
            .make::<dyn openrust::contracts::filesystem::Cloud>()
            .is_ok()
    );
}

#[test]
fn views_render_conditions_each_empty_and_shared_data_through_blade() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(
        root.path().join("row.blade.html"),
        "{{ $key }}={{ $item }};{{ $shared }}",
    )
    .unwrap();
    std::fs::write(root.path().join("empty.blade.html"), "empty {{ $shared }}").unwrap();
    let views = openrust::view::Factory::new(
        openrust::view::FileViewFinder::new([root.path().to_path_buf()]),
        root.path().join("compiled"),
    );
    views.share("shared", "!");
    assert_eq!(views.get_shared()["shared"].as_str(), Some("!"));
    assert_eq!(
        views
            .render_when(false, "missing", &Default::default())
            .unwrap(),
        ""
    );
    assert_eq!(
        views
            .render_unless(true, "missing", &Default::default())
            .unwrap(),
        ""
    );
    assert!(
        views
            .render_when(true, "missing", &Default::default())
            .is_err()
    );
    assert_eq!(
        views
            .render_each(
                "row",
                [("x".into(), "A".into()), (2.into(), "B".into())],
                "item",
                "raw|none"
            )
            .unwrap(),
        "x=A;!2=B;!"
    );
    assert_eq!(
        views.render_each("row", [], "item", "raw|none").unwrap(),
        "none"
    );
    assert_eq!(
        views.render_each("row", [], "item", "empty").unwrap(),
        "empty !"
    );
}

#[tokio::test]
async fn pushed_events_repeat_flush_forget_and_obey_fake_selection() {
    let dispatcher = Dispatcher::new();
    let calls = Arc::new(AtomicUsize::new(0));
    dispatcher
        .register(|registry| {
            registry.listen(
                "audit",
                Arc::new(CountListener(calls.clone())),
                Delivery::Sync,
            )
        })
        .unwrap();
    dispatcher.push(Arc::new(NamedEvent::new("audit"))).unwrap();
    dispatcher.push(Arc::new(NamedEvent::new("audit"))).unwrap();
    dispatcher
        .flush("audit", &mut EventContext::new())
        .await
        .unwrap();
    dispatcher
        .flush("audit", &mut EventContext::new())
        .await
        .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    let fake = dispatcher.fake(&[]);
    dispatcher
        .flush("audit", &mut EventContext::new())
        .await
        .unwrap();
    fake.assert_dispatched_times("audit_pushed", 1);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    dispatcher.forget_pushed().unwrap();
}

#[test]
fn log_context_keeps_shared_defaults_and_resolved_channel_context_separate() {
    let root = tempfile::tempdir().unwrap();
    let manager=LogManager::new(Arc::new(openrust::config::Repository::new([("logging".into(),json!({"default":"one","channels":{"one":{"driver":"single","path":"one.log"},"two":{"driver":"single","path":"two.log"},"three":{"driver":"single","path":"three.log"}}}))].into())),root.path());
    let records = Arc::new(Mutex::new(Vec::new()));
    let r = records.clone();
    manager
        .listen(move |event| {
            r.lock().unwrap().push(event.context.clone());
            Ok(())
        })
        .unwrap();
    let one = manager.channel(Some("one")).unwrap();
    manager.share_context([("id".into(), json!(1))].into_iter().collect());
    let two = manager.channel(Some("two")).unwrap();
    one.with_context([("local".into(), json!(true))].into_iter().collect());
    one.info("one", &[("id".into(), json!(2))].into_iter().collect())
        .unwrap();
    two.info("two", &LogContext::new()).unwrap();
    manager.flush_shared_context();
    one.info("retained", &LogContext::new()).unwrap();
    manager
        .channel(Some("three"))
        .unwrap()
        .info("future", &LogContext::new())
        .unwrap();
    manager.without_context(Some(&["id"]));
    two.info("cleared", &LogContext::new()).unwrap();
    let r = records.lock().unwrap();
    assert_eq!(r[0]["id"], 2);
    assert_eq!(r[0]["local"], true);
    assert_eq!(r[1]["id"], 1);
    assert!(!r[1].contains_key("local"));
    assert_eq!(r[2]["id"], 1);
    assert!(r[3].is_empty());
    assert!(r[4].is_empty());
    drop(r);
    manager.share_context([("stack".into(), json!(true))].into_iter().collect());
    manager
        .stack(&["one", "two"], Some("audit-stack"))
        .unwrap()
        .info("stack", &LogContext::new())
        .unwrap();
    manager
        .build(&json!({"driver":"single","path":"ondemand.log"}))
        .unwrap()
        .info("ondemand", &LogContext::new())
        .unwrap();
    let records = records.lock().unwrap();
    assert_eq!(records[5]["stack"], true);
    assert_eq!(records[6]["stack"], true);
}

struct NamedEvent(&'static str);
impl NamedEvent {
    fn new(name: &'static str) -> Self {
        Self(name)
    }
}
impl openrust::contracts::events::Event for NamedEvent {
    fn name(&self) -> &str {
        self.0
    }
}

#[tokio::test]
async fn translation_contract_names_observe_nested_locales_and_fallback() {
    use openrust::{
        contracts::localization::Localizer as Contract,
        localization::{FileLoader, Localizer},
    };
    let root = tempfile::tempdir().unwrap();
    let mut localizer = Localizer::new(
        FileLoader::new(root.path().to_owned()),
        "en".into(),
        "en".into(),
    )
    .unwrap();
    {
        let contract: &mut dyn Contract = &mut localizer;
        contract.set_locale("zh-CN").unwrap();
        contract.set_fallback("en").unwrap();
        assert_eq!(contract.get_locale(), "zh-CN");
        assert_eq!(contract.get_fallback(), "en");
    }
    localizer
        .with_locale("fr", async {
            assert_eq!(Contract::get_locale(&localizer), "fr");
            localizer
                .with_locale("de", async {
                    assert_eq!(localizer.get_locale(), "de");
                })
                .await
                .unwrap();
            assert_eq!(localizer.get_locale(), "fr");
        })
        .await
        .unwrap();
    assert_eq!(localizer.get_locale(), "zh-CN");
    let (one, two) = tokio::join!(
        localizer.with_locale("en", async {
            tokio::task::yield_now().await;
            localizer.get_locale()
        }),
        localizer.with_locale("fr", async {
            tokio::task::yield_now().await;
            localizer.get_locale()
        })
    );
    assert_eq!(one.unwrap(), "en");
    assert_eq!(two.unwrap(), "fr");
}

#[tokio::test]
async fn url_policies_are_owned_by_each_generator_and_affect_named_and_signed_urls() {
    use openrust::{
        contracts::routing::Registrar as _, contracts::routing::UrlGenerator as _,
        foundation::configuration::Routing, http::StatusCode, routing::UrlGenerator,
    };
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"url":"http://example.test/base","key":"signing"}),
            )]
            .into())
        })
        .with_route_files(Routing::new(|_| {
            let mut router = openrust::routing::Router::new();
            router
                .add_route(
                    &[openrust::http::Method::GET],
                    "/items/{id}",
                    Arc::new(OkHandler),
                )?
                .name("items.show");
            router.group_with(
                openrust::routing::RouteGroup::new().domain("{tenant}.example.test"),
                |router| {
                    router
                        .add_route(
                            &[openrust::http::Method::GET],
                            "/tenant/{id}",
                            Arc::new(OkHandler),
                        )?
                        .name("tenant.show");
                    Ok(())
                },
            )?;
            Ok(router)
        }))
        .create();
    app.boot().await.unwrap();
    let original = app.container().make::<UrlGenerator>().unwrap();
    let mut urls = (*original).clone();
    urls.force_root_url(Some("http://forced.test"));
    urls.force_https(true);
    assert_eq!(urls.to("/a", &[], None).unwrap(), "https://forced.test/a");
    assert_eq!(
        original.to("/a", &[], None).unwrap(),
        "http://example.test/base/a"
    );
    urls.format_path_using(|path, _| format!("/prefix{path}"));
    assert_eq!(
        urls.route(
            "items.show",
            &[openrust::routing::RouteParameter::named("id", "7")],
            true
        )
        .unwrap(),
        "https://forced.test/prefix/items/7"
    );
    let signed = urls
        .signed_route(
            "items.show",
            &[openrust::routing::RouteParameter::named("id", "7")],
            None,
            openrust::routing::SignatureMode::Absolute,
        )
        .unwrap();
    let request = openrust::http::Request::from_parts(
        http::Request::get(&signed).body(()).unwrap().into_parts().0,
        openrust::http::Body::empty(),
    );
    assert!(
        urls.has_valid_signature(
            &request,
            openrust::routing::SignatureMode::Absolute,
            openrust::routing::SignatureQueryFilter::Keys(&[])
        )
        .unwrap()
    );
    let tampered = signed.replace("items/7", "items/8");
    let request = openrust::http::Request::from_parts(
        http::Request::get(tampered)
            .body(())
            .unwrap()
            .into_parts()
            .0,
        openrust::http::Body::empty(),
    );
    assert!(
        !urls
            .has_valid_signature(
                &request,
                openrust::routing::SignatureMode::Absolute,
                openrust::routing::SignatureQueryFilter::Keys(&[])
            )
            .unwrap()
    );
    assert_eq!(
        urls.route(
            "items.show",
            &[openrust::routing::RouteParameter::named("id", "a b")],
            false
        )
        .unwrap(),
        "/prefix/items/a%20b"
    );
    urls.format_host_using(|root, _| root.replace("example.test", "formatted.test"));
    assert_eq!(
        urls.route(
            "tenant.show",
            &[
                openrust::routing::RouteParameter::named("tenant", "team"),
                openrust::routing::RouteParameter::named("id", "a b")
            ],
            true
        )
        .unwrap(),
        "https://team.formatted.test/prefix/tenant/a%20b"
    );
    urls.force_https(false);
    assert!(urls.to("/a", &[], None).unwrap().starts_with("http://"));
    let first_request = openrust::http::Request::from_parts(
        http::Request::get("http://first.test/a")
            .body(())
            .unwrap()
            .into_parts()
            .0,
        openrust::http::Body::empty(),
    );
    let second_request = openrust::http::Request::from_parts(
        http::Request::get("http://second.test/a")
            .body(())
            .unwrap()
            .into_parts()
            .0,
        openrust::http::Body::empty(),
    );
    let mut first = original.for_request(&first_request);
    let second = original.for_request(&second_request);
    let (first, second) = tokio::join!(
        async move {
            first.force_https(true);
            tokio::task::yield_now().await;
            first.to("/value", &[], None).unwrap()
        },
        async move {
            tokio::task::yield_now().await;
            second.to("/value", &[], None).unwrap()
        }
    );
    assert_eq!(first, "https://first.test/value");
    assert_eq!(second, "http://second.test/value");
    assert_eq!(
        original.to("/value", &[], None).unwrap(),
        "http://example.test/base/value"
    );
    let _ = StatusCode::OK;
}

struct OkHandler;
impl openrust::contracts::routing::Handler for OkHandler {
    fn handle<'a>(
        &'a self,
        _: &'a mut openrust::http::Request,
    ) -> openrust::http::HttpFuture<'a, Result<openrust::http::Response, openrust::http::HttpError>>
    {
        Box::pin(async { Ok(openrust::http::Response::from("ok")) })
    }
}

struct CountListener(Arc<AtomicUsize>);
impl openrust::contracts::events::Listener for CountListener {
    fn handle<'a>(
        &'a self,
        _: &'a dyn openrust::contracts::events::Event,
        _: &'a mut EventContext<'_>,
    ) -> openrust::events::EventFuture<
        'a,
        openrust::events::EventResult<Option<openrust::events::ListenerResponse>>,
    > {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(None) })
    }
}

#[test]
#[cfg(feature = "redis")]
fn redis_connectors_resolve_dependencies_and_discard_superseded_results() {
    use openrust::redis::{RedisError, RedisManager, connections::Connection};

    let config = openrust::config::Repository::new(
        [(
            "database".into(),
            json!({
                "redis": {
                    "client": "audit",
                    "first": {"dependency": "second"},
                    "second": {"dependency": "first"},
                    "replaced": {"replace": true}
                }
            }),
        )]
        .into(),
    );
    let manager = Arc::new(RedisManager::from_repository(Arc::new(config)));
    let weak = Arc::downgrade(&manager);
    manager.extend("audit", move |config, _| {
        let manager = weak.upgrade().unwrap();
        if let Some(name) = config["dependency"].as_str() {
            manager.connection(name)?;
        }
        if config["replace"] == true {
            manager.add_connection(
                "replaced",
                openrust::config::redis::ConnectionConfig::new("redis://localhost"),
            );
        }
        Ok(Connection::new(
            redis::Client::open("redis://localhost").unwrap(),
            Default::default(),
            if config["replace"] == true {
                "old:"
            } else {
                "new:"
            }
            .into(),
        ))
    });
    assert!(matches!(
        manager.connection("first"),
        Err(RedisError::InvalidConfiguration)
    ));
    manager.add_connection(
        "second",
        openrust::config::redis::ConnectionConfig::new("redis://localhost"),
    );
    assert_eq!(manager.connection("first").unwrap().name(), "first");
    let old = manager.raw_connection(Some("replaced")).unwrap();
    let new = manager.raw_connection(Some("replaced")).unwrap();
    assert_eq!(old.key("key"), "old:key");
    assert_eq!(new.key("key"), "new:key");
    assert!(Arc::ptr_eq(
        &new,
        &manager.raw_connection(Some("replaced")).unwrap()
    ));
}

#[cfg(feature = "redis")]
#[test]
fn redis_connector_cycle_across_threads_releases_waiters_and_allows_retry() {
    use openrust::redis::{RedisError, RedisManager, connections::Connection};
    use std::sync::{Barrier, mpsc};

    let config = openrust::config::Repository::new(
        [(
            "database".into(),
            json!({"redis": {
                "client": "audit", "left": {"needs":"right"}, "right": {"needs":"left"}
            }}),
        )]
        .into(),
    );
    let manager = Arc::new(RedisManager::from_repository(Arc::new(config)));
    let weak = Arc::downgrade(&manager);
    let ready = Barrier::new(2);
    let calls = AtomicUsize::new(0);
    manager.extend("audit", move |config, _| {
        // 首轮分别持有两个名称，失败后重新解析依赖时无需再次同步。
        if calls.fetch_add(1, Ordering::SeqCst) < 2 {
            ready.wait();
        }
        if let Some(name) = config["needs"].as_str() {
            weak.upgrade().unwrap().connection(name)?;
        }
        Ok(Connection::new(
            redis::Client::open("redis://localhost").unwrap(),
            Default::default(),
            String::new(),
        ))
    });
    let (done, results) = mpsc::channel();
    let threads = ["left", "right"].map(|name| {
        let manager = manager.clone();
        let done = done.clone();
        std::thread::spawn(move || {
            done.send(manager.connection(name).map(|_| ())).unwrap();
        })
    });
    drop(done);
    for _ in 0..2 {
        let result = results
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("循环依赖未解除等待");
        assert!(matches!(result, Err(RedisError::InvalidConfiguration)));
    }
    for thread in threads {
        thread.join().unwrap();
    }
    manager.add_connection(
        "right",
        openrust::config::redis::ConnectionConfig::new("redis://localhost"),
    );
    assert_eq!(manager.connection("left").unwrap().name(), "left");
}

#[cfg(feature = "redis")]
#[tokio::test]
#[ignore = "需要隔离的只读副本和可写 Redis"]
async fn redis_readonly_reconnects_once_and_keeps_the_writable_connection() {
    use openrust::redis::{Value, connections::Connection};
    use tokio::net::{TcpListener, TcpStream};

    let port = |name| {
        std::env::var(name)
            .unwrap()
            .strip_prefix("redis://127.0.0.1:")
            .unwrap()
            .parse::<u16>()
            .unwrap()
    };
    let replica = port("TEST_REDIS_REPLICA_URL");
    let primary = port("TEST_REDIS_RECOVERY_URL");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client =
        redis::Client::open(format!("redis://{}", listener.local_addr().unwrap())).unwrap();
    let shared = Connection::new(client, Default::default(), String::new());
    let connections = Arc::new(AtomicUsize::new(0));
    let counter = connections.clone();
    let proxy = tokio::spawn(async move {
        loop {
            let (mut downstream, _) = listener.accept().await.unwrap();
            let target = if counter.fetch_add(1, Ordering::SeqCst) == 0 {
                replica
            } else {
                primary
            };
            tokio::spawn(async move {
                let mut server = TcpStream::connect(("127.0.0.1", target)).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut downstream, &mut server).await;
            });
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        let role = async || {
            let Value::Array(fields) = shared.command("ROLE", &[]).await.unwrap() else {
                panic!("无效的 Redis ROLE 响应")
            };
            fields.into_iter().next().unwrap()
        };
        assert_eq!(role().await, Value::BulkString(b"slave".to_vec()));
        let key = format!("openrust:readonly:{}", std::process::id());
        assert_eq!(
            shared.command("INCR", &[key.as_bytes()]).await.unwrap(),
            Value::Int(1)
        );
        assert_eq!(role().await, Value::BulkString(b"master".to_vec()));
        assert_eq!(shared.get(&key).await.unwrap().unwrap(), b"1");
        assert_eq!(connections.load(Ordering::SeqCst), 2);
    })
    .await
    .unwrap();
    proxy.abort();
}

#[cfg(feature = "redis")]
#[tokio::test]
#[ignore = "需要独立 Redis 验证回执丢失后的实际写入次数"]
async fn redis_lost_replies_retry_reads_but_never_replay_writes() {
    use openrust::redis::connections::Connection;
    use std::time::Duration;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::{TcpListener, TcpStream},
    };

    let url = std::env::var("TEST_REDIS_RECOVERY_URL").unwrap();
    let upstream = url
        .strip_prefix("redis://127.0.0.1:")
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let direct = Connection::new(
        redis::Client::open(url).unwrap(),
        Default::default(),
        String::new(),
    );
    for case in ["get", "incr", "pipeline", "transaction"] {
        let key = format!("openrust:lost-reply:{case}:{}", std::process::id());
        direct.set(&key, b"0").await.unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client =
            redis::Client::open(format!("redis://{}", listener.local_addr().unwrap())).unwrap();
        let shared = Connection::new(client, Default::default(), String::new());
        let armed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let gate = armed.clone();
        let (confirmed, dropped) = tokio::sync::oneshot::channel();
        let proxy = tokio::spawn(async move {
            let (mut downstream, _) = listener.accept().await.unwrap();
            let mut server = TcpStream::connect(("127.0.0.1", upstream)).await.unwrap();
            let (mut input, mut output) = downstream.split();
            let (mut replies, mut requests) = server.split();
            let mut buffer = [0; 4096];
            // 先转发握手和探活，收到指定操作的完整回执后关闭连接。
            let expected: &[u8] = match case {
                "get" => b"$1\r\n0\r\n",
                "incr" => b":1\r\n",
                "pipeline" => b":1\r\n:2\r\n",
                _ => b"+OK\r\n+QUEUED\r\n+QUEUED\r\n*2\r\n:1\r\n:2\r\n",
            };
            tokio::select! {
                result = tokio::io::copy(&mut input, &mut requests) => panic!("回执截断前连接已结束 {result:?}"),
                () = async {
                    loop {
                        let n = replies.read(&mut buffer).await.unwrap();
                        assert_ne!(n, 0);
                        if gate.load(Ordering::SeqCst) {
                            replies.read_exact(&mut buffer[n..expected.len()]).await.unwrap();
                            assert_eq!(&buffer[..expected.len()], expected);
                            break;
                        }
                        output.write_all(&buffer[..n]).await.unwrap();
                    }
                } => {}
            }
            drop(downstream);
            drop(server);
            confirmed.send(()).unwrap();
            // 后续连接正常转发，意外重放会改变真实计数。
            loop {
                let (mut downstream, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut server = TcpStream::connect(("127.0.0.1", upstream)).await.unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut downstream, &mut server).await;
                });
            }
        });
        tokio::time::timeout(Duration::from_secs(10), async {
            shared.command("PING", &[]).await.unwrap();
            armed.store(true, Ordering::SeqCst);
            match case {
                "get" => assert_eq!(shared.get(&key).await.unwrap().unwrap(), b"0"),
                "incr" => assert!(shared.command("INCR", &[key.as_bytes()]).await.is_err()),
                _ => {
                    let mut pipe = redis::pipe();
                    if case == "transaction" {
                        pipe.atomic();
                    }
                    pipe.incr(&key, 1).ignore().incr(&key, 1).ignore();
                    assert!(shared.pipeline(&pipe).await.is_err());
                }
            }
            dropped.await.expect("代理未确认截断回执");
            let expected = match case {
                "get" => b"0",
                "incr" => b"1",
                _ => b"2",
            };
            assert_eq!(shared.get(&key).await.unwrap().unwrap(), expected);
            assert_eq!(direct.get(&key).await.unwrap().unwrap(), expected);
        })
        .await
        .unwrap();
        proxy.abort();
    }
}

#[cfg(feature = "redis")]
#[tokio::test]
async fn redis_shared_connection_recovers_from_timeout_and_idle_disconnect() {
    use openrust::redis::{Value, connections::Connection};
    use std::time::Duration;
    let Ok(url) = std::env::var("TEST_REDIS_RECOVERY_URL") else {
        return;
    };
    let connect = || {
        Connection::new(
            redis::Client::open(url.as_str()).unwrap(),
            redis::aio::ConnectionManagerConfig::new()
                .set_response_timeout(Some(Duration::from_millis(500))),
            String::new(),
        )
    };
    let shared = connect();
    let id = async || match shared.command("CLIENT", &[b"ID"]).await.unwrap() {
        Value::Int(id) => id,
        other => panic!("意外的连接标识 {other:?}"),
    };
    let key = format!("openrust:recovery:{}", std::process::id());
    let first = id().await;
    let error = shared
        .command("BLPOP", &[key.as_bytes(), b"3"])
        .await
        .unwrap_err();
    assert!(error.is_temporarily_unavailable(), "{error:?}");
    let second = id().await;
    assert_ne!(first, second);
    tokio::time::sleep(Duration::from_secs(6)).await;
    assert_eq!(
        connect()
            .command("CLIENT", &[b"KILL", b"ID", second.to_string().as_bytes()])
            .await
            .unwrap(),
        Value::Int(1)
    );
    assert_eq!(
        shared.command("INCR", &[key.as_bytes()]).await.unwrap(),
        Value::Int(1)
    );
    assert_ne!(id().await, second);
    assert_eq!(
        shared.command("GETDEL", &[key.as_bytes()]).await.unwrap(),
        Value::BulkString(b"1".to_vec())
    );
}

#[test]
#[cfg(feature = "redis")]
fn redis_typed_names_are_independent_of_repository_fields() {
    use openrust::{
        config::redis::{ConnectionConfig, Redis},
        redis::{RedisError, RedisManager},
    };

    let mut settings = Redis {
        default: "options".into(),
        ..Default::default()
    };
    for name in ["options", "client", "clusters"] {
        settings.add_connection(name, ConnectionConfig::new("redis://127.0.0.1:6379"));
    }
    assert!(settings.clone().into_value().is_err());
    settings.add_connection("invalid", ConnectionConfig::new(""));
    settings.add_connection(
        "invalid-seeds",
        ConnectionConfig::cluster(["redis://localhost", " "]),
    );
    let manager = RedisManager::new(&settings);
    for name in ["invalid", "invalid-seeds"] {
        assert!(matches!(
            manager.connection(name),
            Err(RedisError::InvalidConfiguration)
        ));
    }
    assert_eq!(manager.default_connection().unwrap().name(), "options");
    for name in ["client", "clusters"] {
        assert_eq!(manager.connection(name).unwrap().name(), name);
    }
}

#[tokio::test]
#[ignore = "需要本批隔离 Redis 8；显式运行，缺配置必须失败"]
#[cfg(feature = "redis")]
async fn redis_purge_rebuilds_named_connections_and_custom_connectors_keep_old_arcs_usable() {
    use openrust::redis::{RedisManager, connections::Connection};
    let url = std::env::var("ALIGNMENT_REDIS_URL").expect("缺 Redis 隔离连接");
    let config=Arc::new(openrust::config::Repository::new([("database".into(),json!({"redis":{"client":"audit","options":{"prefix":"alignment:"},"default":{"url":url},"second":{"url":url}}}))].into()));
    let manager = RedisManager::from_repository(config);
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    manager.extend("audit", move |config, prefix| {
        counter.fetch_add(1, Ordering::SeqCst);
        Ok(Connection::new(
            redis::Client::open(config["url"].as_str().unwrap()).unwrap(),
            Default::default(),
            prefix.into(),
        ))
    });
    let events = Arc::new(Dispatcher::new());
    let event_count = Arc::new(AtomicUsize::new(0));
    events
        .register(|registry| {
            registry.listen(
                "OpenRust\\Redis\\Events\\CommandExecuted",
                Arc::new(CountListener(event_count.clone())),
                Delivery::Sync,
            )
        })
        .unwrap();
    manager.set_event_dispatcher(events);
    manager.enable_events();
    let old = manager.raw_connection(None).unwrap();
    old.set("key", b"one").await.unwrap();
    assert_eq!(event_count.load(Ordering::SeqCst), 1);
    assert!(Arc::ptr_eq(&old, &manager.raw_connection(None).unwrap()));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    manager.purge_raw(None);
    let new = manager.raw_connection(None).unwrap();
    assert!(!Arc::ptr_eq(&old, &new));
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    assert_eq!(old.get("key").await.unwrap(), Some(b"one".to_vec()));
    new.set("key", b"two").await.unwrap();
    assert_eq!(old.get("key").await.unwrap(), Some(b"two".to_vec()));
    let second = manager.raw_connection(Some("second")).unwrap();
    manager.purge_raw(Some("second"));
    assert!(!Arc::ptr_eq(
        &second,
        &manager.raw_connection(Some("second")).unwrap()
    ));
    assert!(manager.raw_connection(Some("missing")).is_err());
    let before = event_count.load(Ordering::SeqCst);
    manager
        .raw_connection(Some("second"))
        .unwrap()
        .get("key")
        .await
        .unwrap();
    assert_eq!(event_count.load(Ordering::SeqCst), before + 1);
    manager.disable_events();
    old.get("key").await.unwrap();
    assert_eq!(event_count.load(Ordering::SeqCst), before + 1);
    let replacement = Arc::new(Dispatcher::new());
    let replacement_count = Arc::new(AtomicUsize::new(0));
    replacement
        .register(|registry| {
            registry.listen(
                "OpenRust\\Redis\\Events\\CommandExecuted",
                Arc::new(CountListener(replacement_count.clone())),
                Delivery::Sync,
            )
        })
        .unwrap();
    manager.set_event_dispatcher(replacement);
    manager.enable_events();
    old.get("key").await.unwrap();
    new.get("key").await.unwrap();
    assert_eq!(replacement_count.load(Ordering::SeqCst), 2);
    assert_eq!(event_count.load(Ordering::SeqCst), before + 1);
    manager.extend("audit", |_, _| {
        Err(openrust::redis::RedisError::InvalidConfiguration)
    });
    manager.purge_raw(None);
    assert!(manager.raw_connection(None).is_err());
}

#[tokio::test]
async fn builder_schedule_registers_lazily_and_long_task_thresholds_cover_success_failure_and_missing_runtime()
 {
    use openrust::{
        console::events::{ScheduledTaskFailed, ScheduledTaskFinished},
        container::Callback,
        contracts::events::Dispatcher as _,
        support::facades::{Event, Facade},
        testing::TestApp,
    };
    use std::time::Duration;
    let tasks = Arc::new(Mutex::new(Vec::new()));
    let captured = tasks.clone();
    let configured = Arc::new(AtomicUsize::new(0));
    let registered = configured.clone();
    let mut app = TestApp::create(|builder| {
        builder.with_schedule_fallible(move |schedule| {
            registered.fetch_add(1, Ordering::SeqCst);
            let captured = captured.clone();
            schedule
                .when_task_runs_longer_than(Duration::ZERO, move |task, runtime| {
                    captured.lock().unwrap().push((task.clone(), runtime));
                    Ok(())
                })
                .map_err(|error| openrust::console::ConsoleError::new(error.to_string()))?;
            #[cfg(windows)]
            schedule
                .exec("cmd.exe")
                .args(["/D", "/C", "exit", "0"])
                .every_minute();
            #[cfg(not(windows))]
            schedule.exec("true").every_minute();
            Ok(())
        })
    })
    .unwrap();
    app.boot().await.unwrap();
    assert_eq!(configured.load(Ordering::SeqCst), 0);
    app.artisan(["schedule:run"]).await.assert_successful();
    assert_eq!(configured.load(Ordering::SeqCst), 1);
    let task = tasks.lock().unwrap()[0].0.clone();
    let exact = Arc::new(AtomicUsize::new(0));
    let count = exact.clone();
    app.app()
        .call(
            Callback::new(&[], move |_| async move {
                let schedule = openrust::console::scheduling::Schedule::default();
                schedule
                    .when_task_runs_longer_than(Duration::from_secs(1), move |_, _| {
                        count.fetch_add(1, Ordering::SeqCst);
                        Ok(())
                    })
                    .unwrap();
                let dispatcher = Event::get_facade_root().unwrap();
                for runtime in [
                    Duration::from_millis(500),
                    Duration::from_secs(1),
                    Duration::from_millis(1001),
                ] {
                    dispatcher
                        .dispatch(
                            Arc::new(ScheduledTaskFinished {
                                task: task.clone(),
                                runtime,
                            }),
                            &mut EventContext::new(),
                        )
                        .await
                        .unwrap();
                }
                for runtime in [
                    None,
                    Some(Duration::from_secs(1)),
                    Some(Duration::from_secs(2)),
                ] {
                    dispatcher
                        .dispatch(
                            Arc::new(ScheduledTaskFailed {
                                task: task.clone(),
                                runtime,
                                exception: Arc::new(std::io::Error::other("失败路径")),
                            }),
                            &mut EventContext::new(),
                        )
                        .await
                        .unwrap();
                }
                // 固定上游只监听 Finished / Failed；后台完成事件不能重复触发时长回调。
                dispatcher
                    .dispatch(
                        Arc::new(openrust::console::events::ScheduledBackgroundTaskFinished {
                            task: task.clone(),
                            exit_code: 0,
                        }),
                        &mut EventContext::new(),
                    )
                    .await
                    .unwrap();
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
    assert_eq!(exact.load(Ordering::SeqCst), 2);
}

struct AddressMail;
impl openrust::mail::Mailable for AddressMail {
    fn envelope(&self) -> openrust::mail::MailResult<openrust::mail::mailables::Envelope> {
        Ok(openrust::mail::mailables::Envelope {
            subject: "地址回归".into(),
            to: vec!["to@example.test".into()],
            cc: vec!["cc@example.test".into()],
            bcc: vec!["bcc@example.test".into()],
            ..Default::default()
        })
    }
    fn content(&self) -> openrust::mail::MailResult<openrust::mail::mailables::Content> {
        Ok(openrust::mail::mailables::Content {
            text: Some("消息".into()),
            ..Default::default()
        })
    }
}
#[tokio::test]
async fn mail_global_addresses_inherit_boot_defaults_without_leaking_between_requests() {
    use openrust::mail::MailManager;
    let root = tempfile::tempdir().unwrap();
    let mut app=Application::configure_at(root.path().to_owned()).with_config(|_,_|Ok([("mail".into(),json!({"default":"one","from":{"address":"from@example.test"},"mailers":{"one":{"transport":"array"},"two":{"transport":"array"}}}))].into())).create();
    app.boot().await.unwrap();
    let manager = app.container().make::<MailManager>().unwrap();
    let mailer = manager.mailer(None).unwrap();
    mailer.always_from("boot@example.test").unwrap();
    mailer.always_reply_to("reply@example.test").unwrap();
    mailer.always_return_path("bounce@example.test").unwrap();
    let container = app.container();
    container
        .scope(async {
            mailer.always_to("scope@example.test").unwrap();
            let sent = mailer.send_now(&AddressMail).await.unwrap().unwrap();
            let envelope = sent.message.envelope();
            assert_eq!(envelope.from.as_ref().unwrap().address, "boot@example.test");
            assert_eq!(envelope.to[0].address, "scope@example.test");
            assert!(envelope.cc.is_empty() && envelope.bcc.is_empty());
            assert_eq!(envelope.reply_to[0].address, "reply@example.test");
            assert_eq!(envelope.return_path.as_deref(), Some("bounce@example.test"));
            assert!(
                String::from_utf8(sent.message.formatted())
                    .unwrap()
                    .contains("Return-Path: <bounce@example.test>")
            );
            assert_eq!(
                manager
                    .mailer(Some("two"))
                    .unwrap()
                    .send_now(&AddressMail)
                    .await
                    .unwrap()
                    .unwrap()
                    .message
                    .envelope()
                    .to[0]
                    .address,
                "to@example.test"
            );
        })
        .await;
    container
        .scope(async {
            let sent = mailer.send_now(&AddressMail).await.unwrap().unwrap();
            assert_eq!(sent.message.envelope().to[0].address, "to@example.test");
            assert_eq!(
                sent.message.envelope().from.as_ref().unwrap().address,
                "boot@example.test"
            );
            assert_eq!(sent.message.envelope().cc.len(), 1);
        })
        .await;
}

struct OrderedListener(&'static str, Arc<Mutex<Vec<&'static str>>>);
impl openrust::contracts::events::Listener for OrderedListener {
    fn handle<'a>(
        &'a self,
        _: &'a dyn openrust::contracts::events::Event,
        _: &'a mut EventContext<'_>,
    ) -> openrust::events::EventFuture<
        'a,
        openrust::events::EventResult<Option<openrust::events::ListenerResponse>>,
    > {
        self.1.lock().unwrap().push(self.0);
        Box::pin(async { Ok(None) })
    }
}
#[tokio::test]
async fn pushed_events_preserve_listener_order_and_forget_only_the_current_request() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_owned()).create();
    app.boot().await.unwrap();
    let dispatcher = app.container().make::<Dispatcher>().unwrap();
    let calls = Arc::new(Mutex::new(Vec::new()));
    dispatcher
        .register(|r| {
            r.listen(
                "item",
                Arc::new(OrderedListener("item", calls.clone())),
                Delivery::Sync,
            )?;
            r.listen(
                "item_pushed",
                Arc::new(OrderedListener("first", calls.clone())),
                Delivery::Sync,
            )
        })
        .unwrap();
    app.container()
        .scope(async {
            dispatcher.push(Arc::new(NamedEvent("item"))).unwrap();
            dispatcher
                .register(|r| {
                    r.listen(
                        "item_pushed",
                        Arc::new(OrderedListener("last", calls.clone())),
                        Delivery::Sync,
                    )?;
                    r.listen(
                        "*_pushed",
                        Arc::new(OrderedListener("wild", calls.clone())),
                        Delivery::Sync,
                    )
                })
                .unwrap();
            assert!(
                dispatcher
                    .listing()
                    .iter()
                    .any(|(name, labels)| name == "item_pushed" && labels.len() == 3)
            );
            dispatcher
                .flush("item", &mut EventContext::new())
                .await
                .unwrap();
            assert_eq!(*calls.lock().unwrap(), ["first", "item", "last", "wild"]);
            calls.lock().unwrap().clear();
            dispatcher.forget_pushed().unwrap();
            dispatcher
                .flush("item", &mut EventContext::new())
                .await
                .unwrap();
            assert_eq!(*calls.lock().unwrap(), ["wild"]);
            calls.lock().unwrap().clear();
            dispatcher.push(Arc::new(NamedEvent("item"))).unwrap();
            dispatcher
                .flush("item", &mut EventContext::new())
                .await
                .unwrap();
            assert_eq!(*calls.lock().unwrap(), ["item", "wild"]);
        })
        .await;
    calls.lock().unwrap().clear();
    app.container()
        .scope(async {
            dispatcher
                .flush("item", &mut EventContext::new())
                .await
                .unwrap();
            assert_eq!(*calls.lock().unwrap(), ["first", "last", "wild"]);
        })
        .await;
}

struct CancelMail {
    stop: bool,
    sent: Arc<AtomicUsize>,
}
impl openrust::contracts::events::Listener for CancelMail {
    fn handle<'a>(
        &'a self,
        event: &'a dyn openrust::contracts::events::Event,
        _: &'a mut EventContext<'_>,
    ) -> openrust::events::EventFuture<
        'a,
        openrust::events::EventResult<Option<openrust::events::ListenerResponse>>,
    > {
        let response = if event.name() == "MessageSending" {
            Some(if self.stop {
                openrust::events::ListenerResponse::Stop
            } else {
                openrust::events::ListenerResponse::Value(Box::new(false))
            })
        } else {
            self.sent.fetch_add(1, Ordering::SeqCst);
            None
        };
        Box::pin(async move { Ok(response) })
    }
}
#[tokio::test]
async fn mail_cancellation_returns_none_through_contract_facade_and_pending_without_transport_or_sent_event()
 {
    use openrust::{contracts::mail::Mailer as Contract, support::facades::Mail};
    for stop in [false, true] {
        let root = tempfile::tempdir().unwrap();
        let mut app = Application::configure_at(root.path().to_owned()).with_config(|_,_|Ok([("mail".into(),json!({"default":"one","from":{"address":"from@example.test"},"mailers":{"one":{"transport":"array"}}}))].into())).create();
        app.boot().await.unwrap();
        let count = Arc::new(AtomicUsize::new(0));
        let listener = Arc::new(CancelMail {
            stop,
            sent: count.clone(),
        });
        app.container()
            .make::<Dispatcher>()
            .unwrap()
            .register(|r| {
                r.listen("MessageSending", listener.clone(), Delivery::Sync)?;
                r.listen("MessageSent", listener.clone(), Delivery::Sync)
            })
            .unwrap();
        app.call(
            openrust::container::Callback::new(&[], move |_| async move {
                let mailer = Mail::mailer(None).unwrap();
                let contract: &dyn Contract = mailer.as_ref();
                assert!(contract.send(&AddressMail).await.unwrap().is_none());
                assert!(contract.send_now(&AddressMail).await.unwrap().is_none());
                assert!(Mail::send_now(&AddressMail).await.unwrap().is_none());
                assert!(
                    Mail::to("pending@example.test")
                        .unwrap()
                        .send_now(&AddressMail)
                        .await
                        .unwrap()
                        .is_none()
                );
                assert!(mailer.sent().unwrap().is_empty());
                Ok(())
            }),
            Default::default(),
        )
        .await
        .unwrap();
        assert_eq!(count.load(Ordering::SeqCst), 0);
    }
}
#[tokio::test]
async fn log_boot_context_is_inherited_and_request_context_is_isolated_even_with_shared_channels() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "logging".into(),
                json!({"default":"one","channels":{"one":{"driver":"single","path":"one.log"}}}),
            )]
            .into())
        })
        .create();
    app.boot().await.unwrap();
    let manager = app.container().make::<LogManager>().unwrap();
    manager.share_context([("boot".into(), json!(true))].into_iter().collect());
    let one = manager.channel(None).unwrap();
    let records = Arc::new(Mutex::new(Vec::new()));
    let captured = records.clone();
    manager
        .listen(move |event| {
            captured.lock().unwrap().push(event.context.clone());
            Ok(())
        })
        .unwrap();
    let container = app.container();
    tokio::join!(
        container.scope(async {
            one.with_context([("request".into(), json!(1))].into_iter().collect());
            tokio::task::yield_now().await;
            one.info("one", &LogContext::new()).unwrap();
        }),
        container.scope(async {
            one.with_context([("request".into(), json!(2))].into_iter().collect());
            tokio::task::yield_now().await;
            one.info("two", &LogContext::new()).unwrap();
        })
    );
    container
        .scope(async {
            one.info("clean", &LogContext::new()).unwrap();
        })
        .await;
    let records = records.lock().unwrap();
    assert_eq!(records.len(), 3);
    for record in records.iter() {
        assert_eq!(record["boot"], true);
    }
    let mut requests = records[..2]
        .iter()
        .map(|r| r["request"].as_i64().unwrap())
        .collect::<Vec<_>>();
    requests.sort();
    assert_eq!(requests, [1, 2]);
    assert!(!records[2].contains_key("request"));
}

#[cfg(not(feature = "s3"))]
#[test]
fn disabled_s3_rejects_the_disk_before_accessing_a_backend() {
    use openrust::filesystem::{FilesystemError, FilesystemManager};

    let config = openrust::config::Repository::new(
        [(
            "filesystems".into(),
            json!({"default":"remote","disks":{"remote":{"driver":"s3"}}}),
        )]
        .into(),
    );
    let manager = FilesystemManager::new(Arc::new(config), ".".into());
    assert!(matches!(
        manager.disk(None),
        Err(FilesystemError::UnsupportedOperation)
    ));
}

#[cfg(feature = "s3")]
#[tokio::test]
async fn s3_copy_and_move_use_encoded_source_preserve_acl_and_do_not_delete_on_copy_failure() {
    use axum::{
        body::Body,
        extract::State,
        http::{Request, Response, StatusCode},
    };
    type Captured = Arc<Mutex<Vec<(String, String, http::HeaderMap)>>>;
    async fn service(State(calls): State<Captured>, request: Request<Body>) -> Response<Body> {
        calls.lock().unwrap().push((
            request.method().to_string(),
            request.uri().to_string(),
            request.headers().clone(),
        ));
        if request.uri().path().ends_with("denied") {
            return Response::builder()
                .status(StatusCode::FORBIDDEN)
                .body(Body::from(
                    "<Error><Code>AccessDenied</Code><Message>denied</Message></Error>",
                ))
                .unwrap();
        }
        let body = if request.method() == http::Method::GET {
            "<AccessControlPolicy><Owner><ID>owner</ID></Owner><AccessControlList><Grant><Grantee xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:type=\"Group\"><URI>http://acs.amazonaws.com/groups/global/AllUsers</URI></Grantee><Permission>READ</Permission></Grant></AccessControlList></AccessControlPolicy>"
        } else {
            "<CopyObjectResult><ETag>\"copy\"</ETag><LastModified>2026-11-21T00:00:00Z</LastModified></CopyObjectResult>"
        };
        Response::builder()
            .status(if request.method() == http::Method::DELETE {
                204
            } else {
                200
            })
            .header("content-type", "application/xml")
            .body(if request.method() == http::Method::DELETE {
                Body::empty()
            } else {
                Body::from(body)
            })
            .unwrap()
    }
    let calls: Captured = Arc::default();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let captured = calls.clone();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            axum::Router::new().fallback(service).with_state(captured),
        )
        .await
        .unwrap();
    });
    let manager=openrust::filesystem::FilesystemManager::new(Arc::new(openrust::config::Repository::new([("filesystems".into(),json!({"default":"s3","disks":{"s3":{"driver":"s3","bucket":"bucket","root":"root","region":"us-east-1","key":"key","secret":"secret","endpoint":format!("http://{address}"),"use_path_style_endpoint":true,"throw":true}}}))].into())),".".into());
    let disk = manager.disk(None).unwrap();
    assert!(disk.copy("dir/a b", "copy").await.unwrap());
    assert!(disk.r#move("dir/a b", "moved").await.unwrap());
    assert!(disk.r#move("dir/a b", "denied").await.is_err());
    let calls = calls.lock().unwrap();
    let copies = calls
        .iter()
        .filter(|(method, _, _)| method == "PUT")
        .collect::<Vec<_>>();
    assert_eq!(copies.len(), 3);
    for (_, _, headers) in copies {
        assert_eq!(
            percent_encoding::percent_decode_str(headers["x-amz-copy-source"].to_str().unwrap())
                .decode_utf8()
                .unwrap(),
            "bucket/root/dir/a b"
        );
        assert_eq!(headers["x-amz-acl"], "public-read");
    }
    assert_eq!(
        calls
            .iter()
            .filter(|(method, _, _)| method == "DELETE")
            .count(),
        1
    );
    server.abort();
}

#[tokio::test]
async fn view_and_translation_facades_keep_boot_defaults_and_concurrent_scopes_separate() {
    use openrust::support::facades::{Lang, View};
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("resources/views")).unwrap();
    std::fs::write(
        root.path().join("resources/views/row.blade.html"),
        "{{ $shared }}:{{ $item }}",
    )
    .unwrap();
    std::fs::create_dir_all(root.path().join("lang/en")).unwrap();
    std::fs::write(
        root.path().join("lang/en/messages.json"),
        r#"{"only":"fallback"}"#,
    )
    .unwrap();
    let mut app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"locale": "en", "fallback_locale": "en"}),
            )]
            .into())
        })
        .create();
    app.boot().await.unwrap();
    app.container()
        .make::<openrust::view::Factory>()
        .unwrap()
        .share("shared", "boot");
    let localizer = app
        .container()
        .make::<openrust::localization::Localizer>()
        .unwrap();
    localizer.set_locale("en").unwrap();
    localizer.set_fallback("en").unwrap();
    let [one, two] = ["fr", "de"].map(|expected| {
        let expected = expected.to_owned();
        app.container().scope(app.call(
            openrust::container::Callback::new(&[], move |_| async move {
                assert_eq!(Lang::get_locale().unwrap(), "en");
                assert_eq!(View::get_shared().unwrap()["shared"].as_str(), Some("boot"));
                Lang::set_locale(&expected).unwrap();
                Lang::set_fallback("en").unwrap();
                View::share("shared", expected.clone()).unwrap();
                tokio::task::yield_now().await;
                assert_eq!(Lang::get_locale().unwrap(), expected);
                assert_eq!(Lang::get_fallback().unwrap(), "en");
                assert_eq!(
                    Lang::get("messages.only", &Default::default(), None).unwrap(),
                    "fallback"
                );
                assert!(Lang::set_locale("../bad").is_err());
                assert_eq!(
                    View::render_when(false, "missing", &Default::default()).unwrap(),
                    ""
                );
                assert_eq!(
                    View::render_unless(true, "missing", &Default::default()).unwrap(),
                    ""
                );
                assert_eq!(
                    View::render_each("row", [(0.into(), "x".into())], "item", "raw|none").unwrap(),
                    format!("{expected}:x")
                );
                Ok(())
            }),
            Default::default(),
        ))
    });
    let (one, two) = tokio::join!(one, two);
    one.unwrap();
    two.unwrap();
    assert_eq!(localizer.get_locale(), "en");
    assert_eq!(
        app.container()
            .make::<openrust::view::Factory>()
            .unwrap()
            .get_shared()["shared"]
            .as_str(),
        Some("boot")
    );
}

#[tokio::test]
async fn failed_registered_hook_prevents_boot_phases_and_repeated_boot() {
    let root = tempfile::tempdir().unwrap();
    let later = Arc::new(AtomicUsize::new(0));
    let called = later.clone();
    let mut app = Application::configure_at(root.path().to_owned())
        .registered(|_| Err(std::io::Error::other("注册失败").into()))
        .booting(move |_| {
            called.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .create();
    assert!(app.boot().await.is_err());
    assert!(app.boot().await.is_err());
    assert_eq!(later.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn translation_defaults_come_from_cached_configuration_without_reloading_environment() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("storage/framework")).unwrap();
    std::fs::write(
        root.path().join("storage/framework/config.json"),
        json!({"app":{"locale":"zh-CN","fallback_locale":"en"}}).to_string(),
    )
    .unwrap();
    let mut app = Application::configure_at(root.path().to_owned())
        .with_config(|_, _| panic!("缓存命中不能执行配置加载器"))
        .create();
    app.boot().await.unwrap();
    let localizer = app
        .container()
        .make::<openrust::localization::Localizer>()
        .unwrap();
    assert_eq!(localizer.get_locale(), "zh-CN");
    assert_eq!(localizer.get_fallback(), "en");
    app.container()
        .scope(async {
            localizer.set_locale("fr").unwrap();
            localizer.set_fallback("de").unwrap();
            assert_eq!(localizer.get_locale(), "fr");
        })
        .await;
    assert_eq!(localizer.get_locale(), "zh-CN");
    assert_eq!(localizer.get_fallback(), "en");
}

#[tokio::test]
async fn pushed_events_stay_in_concurrent_scopes_and_defer_original_delivery() {
    let root = tempfile::tempdir().unwrap();
    let mut app = Application::configure_at(root.path().to_owned()).create();
    app.boot().await.unwrap();
    let dispatcher = app.container().make::<Dispatcher>().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    dispatcher
        .register(|registry| {
            registry.listen(
                "audit",
                Arc::new(CountListener(calls.clone())),
                Delivery::Sync,
            )
        })
        .unwrap();
    let barrier = tokio::sync::Barrier::new(2);
    let run = || {
        app.container().scope(async {
            dispatcher.push(Arc::new(NamedEvent("audit"))).unwrap();
            barrier.wait().await;
            dispatcher
                .defer(Some(&["audit"]), async {
                    dispatcher.flush("audit", &mut EventContext::new()).await?;
                    // 当前作用域的原始事件尚未派发；另一作用域最多完成一次派发。
                    assert!(calls.load(Ordering::SeqCst) <= 1);
                    Ok(())
                })
                .await
                .unwrap();
        })
    };
    tokio::join!(run(), run());
    assert_eq!(calls.load(Ordering::SeqCst), 2);
    app.container()
        .scope(async {
            dispatcher
                .flush("audit", &mut EventContext::new())
                .await
                .unwrap();
        })
        .await;
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}
