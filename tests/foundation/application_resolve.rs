use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use openrust::{
    contracts::{container::Container as _, foundation::Application as _},
    foundation::{Application, BootstrapError},
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};

#[derive(Debug)]
struct Service;

struct YieldOnBoot;
impl ServiceProvider for YieldOnBoot {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            tokio::task::yield_now().await;
            Ok(())
        })
    }
}

struct PanickingProvider {
    during_registration: bool,
}

impl ServiceProvider for PanickingProvider {
    fn register<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        assert!(!self.during_registration, "测试 Provider 注册 panic 来源");
        Box::pin(async { Ok(()) })
    }

    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        panic!("测试 Provider 启动 panic 来源");
    }
}

struct PausedBoot {
    entered: Arc<tokio::sync::Notify>,
    resume: Arc<tokio::sync::Notify>,
}

impl ServiceProvider for PausedBoot {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async {
            self.entered.notify_one();
            self.resume.notified().await;
            Ok(())
        })
    }
}

#[tokio::test]
async fn resolves_before_explicit_boot_and_waits_for_the_same_boot() {
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Application::configure_at(std::env::current_dir().unwrap())
        .with_providers(vec![Box::new(YieldOnBoot)])
        .with_singletons(|_| Ok(Arc::new(Service)))
        .booted_sync({
            let calls = calls.clone();
            move |app| {
                calls.fetch_add(1, Ordering::SeqCst);
                assert!(app.is_booted());
                Ok(())
            }
        })
        .create();
    assert!(!app.is_booted());
    let (first, second) = tokio::join!(app.resolve::<Service>(), app.resolve::<Service>());
    let first: Arc<Service> = first.into();
    let second: Arc<Service> = second.into();
    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn cancelling_the_first_resolution_does_not_cancel_boot() {
    let entered = Arc::new(tokio::sync::Notify::new());
    let resume = Arc::new(tokio::sync::Notify::new());
    let app = Arc::new(
        Application::configure_at(std::env::current_dir().unwrap())
            .with_providers(vec![Box::new(PausedBoot {
                entered: entered.clone(),
                resume: resume.clone(),
            })])
            .with_singletons(|_| Ok(Arc::new(Service)))
            .create(),
    );
    let first = tokio::spawn({
        let app = app.clone();
        async move { app.resolve::<Service>().await }
    });
    tokio::time::timeout(std::time::Duration::from_secs(5), entered.notified())
        .await
        .unwrap();
    first.abort();
    assert!(first.await.unwrap_err().is_cancelled());
    resume.notify_one();
    tokio::time::timeout(std::time::Duration::from_secs(5), app.resolve::<Service>())
        .await
        .unwrap();
    assert!(app.is_booted());
}

#[tokio::test]
async fn failed_boot_hook_cannot_be_observed_as_a_successful_lazy_boot() {
    let mut app = Application::configure_at(std::env::current_dir().unwrap())
        .registered(|app| {
            app.container().instance(Arc::new(Service))?;
            Ok(())
        })
        .booted_sync(|_| Err(std::io::Error::other("late failure").into()))
        .create();
    assert!(matches!(
        app.boot().await,
        Err(BootstrapError::LifecycleFailed { .. })
    ));
    let app = Arc::new(app);
    let resolve = {
        let app = app.clone();
        tokio::spawn(async move { app.resolve::<Service>().await })
    };
    assert!(resolve.await.unwrap_err().is_panic());
    assert!(!app.is_booted());
}

#[tokio::test]
async fn panicking_boot_hook_returns_startup_error_with_source_location() {
    use openrust::testing::TestApp;

    async fn fail_during_boot() {
        tokio::task::yield_now().await;
        panic!("测试启动回调 panic 来源");
    }

    let fixture = TestApp::create(|builder| builder).unwrap();
    let mut app = Application::configure_at(fixture.root().into())
        .booted(|_| fail_during_boot())
        .create();
    let error = app.boot().await.unwrap_err();
    let BootstrapError::LifecycleFailed { source } = error else {
        panic!("应保留启动回调错误分类：{error:?}");
    };
    let diagnostic = source.to_string();
    assert!(
        diagnostic.contains("application_resolve.rs:"),
        "{diagnostic}"
    );
    assert!(
        diagnostic.contains("测试启动回调 panic 来源"),
        "{diagnostic}"
    );
    assert!(matches!(
        app.boot().await,
        Err(BootstrapError::PreviousBootFailed)
    ));
}

#[tokio::test]
async fn panicking_provider_returns_startup_error_with_provider_name() {
    use openrust::testing::TestApp;

    for during_registration in [true, false] {
        let fixture = TestApp::create(|builder| builder).unwrap();
        let mut app = Application::configure_at(fixture.root().into())
            .with_providers(vec![Box::new(PanickingProvider {
                during_registration,
            })])
            .create();
        let error = app.boot().await.unwrap_err();
        let (name, source, message) = match (during_registration, error) {
            (true, BootstrapError::ProviderRegistrationFailed { name, source, .. }) => {
                (name, source, "测试 Provider 注册 panic 来源")
            }
            (false, BootstrapError::ProviderBootFailed { name, source, .. }) => {
                (name, source, "测试 Provider 启动 panic 来源")
            }
            (_, error) => panic!("应保留 Provider 启动错误分类：{error:?}"),
        };
        assert!(name.ends_with("::PanickingProvider"), "{name}");
        let diagnostic = source.to_string();
        assert!(
            diagnostic.contains("application_resolve.rs:"),
            "{diagnostic}"
        );
        assert!(diagnostic.contains(message), "{diagnostic}");
    }
}

#[tokio::test]
#[should_panic(expected = "服务解析失败")]
async fn missing_service_panics_after_boot() {
    let app = Application::configure_at(std::env::current_dir().unwrap()).create();
    let _ = app.resolve::<Service>().await;
}

async fn fetch(address: std::net::SocketAddr, method: &str, path: &str) -> String {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let mut socket = tokio::net::TcpStream::connect(address).await.unwrap();
    socket
        .write_all(
            format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .await
        .unwrap();
    let mut response = String::new();
    socket.read_to_string(&mut response).await.unwrap();
    response
}

async fn pause_explicit_boot(application: &mut Application, entered: &tokio::sync::Notify) {
    let mut boot = Box::pin(application.boot());
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        tokio::select! {
            result = &mut boot => panic!("启动钩子仍在等待：{result:?}"),
            () = entered.notified() => {}
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn custom_axum_server_boots_the_application_once_and_uses_its_http_kernel() {
    use openrust::{context::Context, foundation::configuration::Routing, support::facades::Route};

    let boots = Arc::new(AtomicUsize::new(0));
    let counters = boots.clone();
    let application = Application::configure_at(std::env::current_dir().unwrap())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                serde_json::json!({"env":"testing","locale":"en"}),
            )]
            .into())
        })
        .with_route_files(Routing::default().health("/up").web(|| {
            Route::get("/probe", || async {
                assert!(Context::current().unwrap().is_request());
                "embedded-router-response"
            })?;
            Ok(())
        }))
        .booted_sync(move |_| {
            assert!(!Context::current().unwrap().is_request());
            counters.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .create();

    let router = application.into_router();
    assert_eq!(boots.load(Ordering::SeqCst), 0);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let (probe, health) = tokio::join!(
        fetch(address, "GET", "/probe"),
        fetch(address, "GET", "/up")
    );
    assert!(probe.starts_with("HTTP/1.1 200"), "{probe}");
    assert!(probe.ends_with("embedded-router-response"), "{probe}");
    assert!(probe.contains("x-request-id:"), "{probe}");
    assert!(health.starts_with("HTTP/1.1 200"), "{health}");
    assert_eq!(boots.load(Ordering::SeqCst), 1);
    server.abort();
}

#[tokio::test]
async fn custom_axum_server_resumes_an_abandoned_explicit_boot() {
    use openrust::{foundation::configuration::Routing, testing::TestApp};
    use std::time::Duration;
    use tokio::sync::Notify;

    let fixture = TestApp::create(|builder| builder).unwrap();
    let entered = Arc::new(Notify::new());
    let resume = Arc::new(Notify::new());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut application = Application::configure_at(fixture.root().into())
        .with_route_files(Routing::default().health("/up"))
        .booted({
            let (entered, resume, calls) = (entered.clone(), resume.clone(), calls.clone());
            move |_| async move {
                calls.fetch_add(1, Ordering::SeqCst);
                entered.notify_one();
                resume.notified().await;
            }
        })
        .create();

    pause_explicit_boot(&mut application, &entered).await;
    resume.notify_one();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server =
        tokio::spawn(async move { axum::serve(listener, application.into_router()).await });
    let response = tokio::time::timeout(Duration::from_secs(5), fetch(address, "GET", "/up")).await;
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let response = response.unwrap();
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn dropping_the_application_releases_a_suspended_boot_hook() {
    use openrust::testing::TestApp;

    let fixture = TestApp::create(|builder| builder).unwrap();
    let entered = Arc::new(tokio::sync::Notify::new());
    let retained = Arc::new(());
    let observer = Arc::downgrade(&retained);
    let mut application = Application::configure_at(fixture.root().into())
        .booted({
            let entered = entered.clone();
            move |container| async move {
                let app = container.resolve::<Application>().await?;
                entered.notify_one();
                std::future::pending::<()>().await;
                drop(app);
                drop(retained);
                Ok(())
            }
        })
        .create();

    pause_explicit_boot(&mut application, &entered).await;
    assert!(observer.upgrade().is_some());
    drop(application);
    assert!(observer.upgrade().is_none());
}

#[tokio::test]
async fn custom_axum_server_rejects_requests_after_boot_failure() {
    use openrust::foundation::configuration::Routing;

    for (early_failure, panics) in [(true, false), (false, false), (false, true)] {
        let boots = Arc::new(AtomicUsize::new(0));
        let counters = boots.clone();
        let fail = move |_: &Application| {
            counters.fetch_add(1, Ordering::SeqCst);
            if panics {
                panic!("private startup diagnostic");
            }
            Err(std::io::Error::other("private startup diagnostic").into())
        };
        let builder = Application::configure_at(std::env::current_dir().unwrap());
        let builder = if early_failure {
            builder
                .with_route_files(Routing::default().health("ready/"))
                .registered(fail)
        } else {
            builder
                .with_routing(|routing, _| {
                    routing.health("ready/");
                })
                .booted_sync(fail)
        };
        let application = builder.create();

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, application.into_router())
                .await
                .unwrap();
        });
        let (get, head) = tokio::join!(
            fetch(address, "GET", "/ready?probe=1"),
            fetch(address, "HEAD", "/ready"),
        );
        for response in [&get, &head] {
            assert!(response.starts_with("HTTP/1.1 503"), "{response}");
            assert!(response.contains("x-request-id:"), "{response}");
            assert!(!response.contains("private startup diagnostic"));
        }
        assert!(get.contains("<title>Application down</title>"), "{get}");
        assert!(head.split_once("\r\n\r\n").unwrap().1.is_empty(), "{head}");

        for (method, path) in [("GET", "/probe"), ("POST", "/ready")] {
            let response = fetch(address, method, path).await;
            assert!(response.starts_with("HTTP/1.1 500"), "{response}");
            assert!(!response.contains("private startup diagnostic"));
        }
        assert_eq!(boots.load(Ordering::SeqCst), 1);
        server.abort();
        assert!(server.await.unwrap_err().is_cancelled());
    }
}

#[tokio::test]
async fn custom_axum_server_rejects_non_object_cache_configuration() {
    use openrust::testing::TestApp;
    use serde_json::json;

    let fixture = TestApp::create(|builder| builder).unwrap();
    let application = Application::configure_at(fixture.root().into())
        .with_routing(|routing, _| {
            routing.health("ready/");
        })
        .booted_sync(|app| {
            app.config()?.set("cache", json!(false))?;
            Ok(())
        })
        .create();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(listener, application.into_router())
            .await
            .unwrap();
    });

    let response = fetch(address, "GET", "/ready").await;
    assert!(response.starts_with("HTTP/1.1 503"), "{response}");
    assert!(!response.contains("cache"), "{response}");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn provider_migration_conflicts_keep_the_migration_startup_error() {
    use openrust::{database::migrations::MigrationEntry, testing::TestApp};

    mod migration {
        openrust::cache::tables!();
    }

    const NAME: &str = "2026_01_01_000001_create_cache_tables";
    static APPLICATION: &[MigrationEntry] = &[MigrationEntry::new(
        "database/migrations/2026_01_01_000001_create_cache_tables.rs",
        &migration::Definition,
    )];
    static PACKAGE: &[MigrationEntry] = &[MigrationEntry::new(
        "package/migrations/2026_01_01_000001_create_cache_tables.rs",
        &migration::Definition,
    )];

    struct MigrationProvider;

    impl ServiceProvider for MigrationProvider {
        fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
            Box::pin(app.register_services(|registrar| {
                registrar.migrations().add(PACKAGE);
            }))
        }
    }

    let fixture = || {
        TestApp::create(|builder| {
            builder
                .with_migrations(APPLICATION)
                .with_providers(vec![Box::new(MigrationProvider)])
        })
        .unwrap()
    };
    let mut app = fixture();
    let error = app.boot().await.expect_err("同名迁移应阻止启动");
    assert!(
        matches!(error, BootstrapError::Migrations(ref message)
            if message.contains(NAME) && message.contains("MigrationProvider")),
        "{error:?}"
    );
    let mut app = fixture();
    let result = app.artisan(["migrate", "--force"]).await;
    result.assert_exit_code(1);
    assert!(
        result.stderr.contains("迁移配置无效")
            && result.stderr.contains(NAME)
            && result.stderr.contains("MigrationProvider"),
        "{result:?}"
    );
}
