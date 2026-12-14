use openrust::{
    container::{
        AttributeParameter, AttributeValue, ClassAttribute, attributes::Context as ContextAttribute,
    },
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    log::{
        LogContext,
        context::{ContextError, Repository},
    },
};
use serde_json::json;

fn fields(key: &str, value: serde_json::Value) -> LogContext {
    LogContext::from_iter([(key.to_owned(), value)])
}

#[test]
fn manages_null_values_stacks_counters_and_hidden_fields() {
    let context = Repository::default();
    context.add("empty", json!(null));
    assert!(context.has("empty"));
    assert!(context.get("empty").is_none());
    assert!(!context.add_if("empty", json!(9)));
    assert!(
        context
            .remember("empty", || panic!("stored null is present"))
            .is_none()
    );
    assert_eq!(
        context.remember_hidden("cached", || {
            assert!(context.missing_hidden("cached"));
            json!("ready")
        }),
        Some(json!("ready"))
    );
    context.add_hidden("empty", json!("secret"));
    assert_eq!(context.get_hidden("empty"), Some(json!("secret")));
    assert_eq!(context.only(&["empty"]), fields("empty", json!(null)));
    assert_eq!(
        context.except_hidden(&["empty"]),
        fields("cached", json!("ready"))
    );
    assert_eq!(context.pull_hidden("empty"), Some(json!("secret")));
    assert!(context.missing_hidden("empty"));
    context.push("stack", [json!(1), json!("1")]).unwrap();
    assert!(context.stack_contains("stack", &json!(1)));
    assert!(!context.stack_contains("stack", &json!(true)));
    assert_eq!(context.pop("stack").unwrap(), json!("1"));
    assert!(matches!(
        context.push("empty", [json!(1)]),
        Err(ContextError::InvalidStack)
    ));
    assert!(matches!(
        context.pop("absent"),
        Err(ContextError::EmptyStack)
    ));
    assert_eq!(context.increment("attempt", 3).unwrap(), 3);
    assert_eq!(context.decrement("attempt", 2).unwrap(), 1);
    context.add("attempt", json!(i64::MAX));
    assert!(matches!(
        context.increment("attempt", 1),
        Err(ContextError::InvalidCounter)
    ));
    assert_eq!(context.get("attempt"), Some(json!(i64::MAX)));
    context.flush();
    assert!(context.is_empty());
}

#[tokio::test]
async fn sibling_overlays_restore_outer_fields_after_error_cancellation_and_panic() {
    let context = Repository::default();
    context.add("value", json!("base"));
    context.add_hidden("token", json!("base-secret"));
    let barrier = tokio::sync::Barrier::new(2);
    let left = context.scope(
        async {
            context.add_hidden("token", json!("left-secret"));
            barrier.wait().await;
            assert_eq!(context.get("value"), Some(json!("left")));
            assert_eq!(context.get_hidden("token"), Some(json!("left-secret")));
            Err::<(), _>("failed")
        },
        fields("value", json!("left")),
        LogContext::new(),
    );
    let right = context.scope(
        async {
            barrier.wait().await;
            assert_eq!(context.get("value"), Some(json!("right")));
            assert_eq!(context.get_hidden("token"), Some(json!("base-secret")));
        },
        fields("value", json!("right")),
        LogContext::new(),
    );
    assert_eq!(tokio::join!(left, right).0, Err("failed"));
    let pending = context.scope(
        async {
            context.flush();
            std::future::pending::<()>().await
        },
        LogContext::new(),
        LogContext::new(),
    );
    let mut pending = Box::pin(pending);
    std::future::poll_fn(|cx| {
        use std::future::Future as _;
        assert!(pending.as_mut().poll(cx).is_pending());
        std::task::Poll::Ready(())
    })
    .await;
    drop(pending);
    let panic = std::panic::catch_unwind(|| {
        context.scope_sync(
            || {
                context.flush();
                panic!("scope test panic");
            },
            LogContext::new(),
            LogContext::new(),
        );
    });
    assert!(panic.is_err());
    assert_eq!(context.get("value"), Some(json!("base")));
    assert_eq!(context.get_hidden("token"), Some(json!("base-secret")));
}

#[tokio::test]
async fn application_tasks_use_distinct_repository_instances() {
    let mut app = Application::configure(std::env::temp_dir())
        .create()
        .unwrap();
    app.boot().await.unwrap();
    let container = app.container();
    assert!(container.make::<Repository>().is_err());
    let first = container.scope(async {
        let context = container.make::<Repository>().unwrap();
        context.add("task", json!(1));
        context.add_hidden("task", json!("private-task"));
        let public = ClassAttribute::contextual(|| Ok(ContextAttribute::<u32>::new("task")));
        let hidden =
            ClassAttribute::contextual(|| Ok(ContextAttribute::<String>::new("task").hidden()));
        let missing = ClassAttribute::contextual(|| {
            Ok(ContextAttribute::<u32>::new("missing").with_default_using(|| Ok(3)))
        });
        let parameter = AttributeParameter {
            name: "task",
            variadic: false,
        };
        let AttributeValue::One(value) = container
            .resolve_from_attribute(&public, parameter)
            .unwrap()
        else {
            panic!("expected one value")
        };
        assert_eq!(*value.downcast::<u32>().unwrap(), 1);
        let AttributeValue::One(value) = container
            .resolve_from_attribute_async(&hidden, parameter)
            .await
            .unwrap()
        else {
            panic!("expected one value")
        };
        assert_eq!(value.downcast::<String>().unwrap().as_str(), "private-task");
        let AttributeValue::One(value) = container
            .resolve_from_attribute(&missing, parameter)
            .unwrap()
        else {
            panic!("expected one value")
        };
        assert_eq!(*value.downcast::<u32>().unwrap(), 3);
        let invalid =
            ClassAttribute::contextual(|| Ok(ContextAttribute::<u32>::new("task").hidden()));
        assert!(
            !container
                .resolve_from_attribute(&invalid, parameter)
                .unwrap_err()
                .to_string()
                .contains("private-task")
        );
        tokio::task::yield_now().await;
        assert_eq!(context.get("task"), Some(json!(1)));
        context
    });
    let second = container.scope(async {
        let context = container.make::<Repository>().unwrap();
        assert!(context.is_empty());
        context.add_hidden("task", json!(2));
        tokio::task::yield_now().await;
        assert!(context.missing("task"));
        context
    });
    let (first, second) = tokio::join!(first, second);
    assert!(!std::sync::Arc::ptr_eq(&first, &second));
    container
        .scope(async {
            assert!(container.make::<Repository>().unwrap().is_empty());
        })
        .await;
    assert!(container.make::<Repository>().is_err());
}

#[tokio::test]
async fn native_context_facade_macros_share_request_fields_without_leaking_hidden_values() {
    use openrust::{
        foundation::configuration::Routing, support::facades::Context, support::facades::Route,
        testing::TestApp,
    };
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/", || {
                assert!(Context::missing_hidden("token").unwrap());
                Context::add_many(fields("public", json!("visible"))).unwrap();
                Context::add_many_hidden(fields("token", json!("secret"))).unwrap();
                assert!(!Context::add_hidden_if("token", json!("changed")).unwrap());
                assert_eq!(
                    Context::remember_hidden("token", || panic!("already stored")).unwrap(),
                    Some(json!("secret"))
                );
                assert!(Context::has_hidden("token").unwrap());
                assert_eq!(
                    Context::only_hidden(&["token"]).unwrap(),
                    fields("token", json!("secret"))
                );
                assert!(Context::except_hidden(&["token"]).unwrap().is_empty());
                Context::push_hidden("stack", [json!(3)]).unwrap();
                assert!(Context::hidden_stack_contains("stack", &json!(3)).unwrap());
                assert!(Context::all_hidden().unwrap().contains_key("token"));
                assert_eq!(
                    Context::pull_hidden("token").unwrap(),
                    Some(json!("secret"))
                );
                Context::forget_hidden("stack").unwrap();
                assert!(Context::all_hidden().unwrap().is_empty());
                serde_json::to_string(&Context::all().unwrap()).unwrap()
            })?;
            Ok(())
        }))
    })
    .unwrap();
    for _ in 0..2 {
        let response = app.get("/").await.unwrap();
        response.assert_ok();
        let mut values: LogContext = serde_json::from_str(&response.text()).unwrap();
        assert!(values.remove("request_id").unwrap().is_string());
        assert_eq!(values, fields("public", json!("visible")));
    }
}

#[tokio::test]
async fn native_context_values_and_captured_scope_share_http_lifecycle() {
    use openrust::{
        context::{self, Context},
        foundation::configuration::Routing,
        support::facades::Route,
        testing::TestApp,
    };
    use serde::{Serialize, Serializer};

    struct Unserializable;
    impl Serialize for Unserializable {
        fn serialize<S: Serializer>(&self, _: S) -> Result<S::Ok, S::Error> {
            Err(serde::ser::Error::custom("expected failure"))
        }
    }

    assert!(Context::current().is_none());
    assert!(std::panic::catch_unwind(context::all).is_err());
    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/", || async {
                assert!(!context::has("tenant"));
                let scope = Context::current().unwrap();
                assert!(scope.is_request());
                context::add("tenant", 42);
                context::add("tenant", Unserializable);
                context::add("nullable", Option::<u32>::None);
                context::add_hidden("token", "secret");
                assert_eq!(context::get::<u32>("tenant"), Some(42));
                assert_eq!(context::get::<String>("tenant"), None);
                assert_eq!(context::get::<Option<u32>>("nullable"), Some(None));
                assert!(context::has("nullable"));
                assert!(!context::has("token"));
                let copy = scope.clone();
                tokio::spawn(async move {
                    assert!(Context::current().is_none());
                    copy.scope(async {
                        assert!(Context::current().unwrap().is_request());
                        assert_eq!(
                            context::get_hidden::<String>("token").as_deref(),
                            Some("secret")
                        );
                        context::add("tenant", 43);
                        context::forget_hidden("token");
                    })
                    .await;
                    assert!(Context::current().is_none());
                })
                .await
                .unwrap();
                assert_eq!(context::get::<u32>("tenant"), Some(43));
                assert_eq!(context::get_hidden::<String>("token"), None);
                context::forget("nullable");
                let mut values = context::all();
                assert!(values.remove("request_id").unwrap().is_string());
                assert_eq!(values, fields("tenant", json!(43)));
                "ok"
            })?;
            Ok(())
        }))
    })
    .unwrap();
    for _ in 0..2 {
        app.get("/").await.unwrap().assert_ok();
    }
    assert!(Context::current().is_none());
}

#[tokio::test]
async fn native_once_shares_values_errors_and_inflight_work_per_http_request() {
    use openrust::{
        context, foundation::configuration::Routing, once, once_for, support::facades::Route,
        testing::TestApp,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};

    static RUNS: AtomicUsize = AtomicUsize::new(0);
    async fn count() -> usize {
        once(|| async {
            tokio::task::yield_now().await;
            RUNS.fetch_add(1, Ordering::SeqCst)
        })
        .await
    }
    async fn by_key(key: u32) -> Result<u32, u32> {
        once_for(key, |key| async move {
            let attempts = context::get::<u32>("attempts").unwrap_or_default();
            context::add("attempts", attempts + 1);
            if key == 0 { Err(key) } else { Ok(key) }
        })
        .await
    }

    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/", || async {
                let scope = context::Context::current().unwrap();
                let other = tokio::spawn(scope.scope(count()));
                let (first, second) = tokio::join!(count(), other);
                assert_eq!(first, second.unwrap());
                assert_eq!(count().await, first);
                assert_eq!(by_key(0).await, Err(0));
                assert_eq!(by_key(0).await, Err(0));
                assert_eq!(by_key(2).await, Ok(2));
                assert_eq!(by_key(2).await, Ok(2));
                assert_eq!(context::get::<u32>("attempts"), Some(2));
                first.to_string()
            })?;
            Ok(())
        }))
    })
    .unwrap();
    for expected in ["0", "1"] {
        let response = app.get("/").await.unwrap();
        response.assert_ok();
        assert_eq!(response.text(), expected);
    }
}

#[tokio::test]
async fn native_once_retries_panics_and_computations_with_no_remaining_waiters() {
    use futures_util::FutureExt;
    use openrust::{once, testing::TestApp};
    use std::{
        future::poll_fn,
        panic::AssertUnwindSafe,
        sync::atomic::{AtomicUsize, Ordering},
        task::Poll,
    };

    static PANICS: AtomicUsize = AtomicUsize::new(0);
    static CANCELS: AtomicUsize = AtomicUsize::new(0);
    static RELEASE: tokio::sync::Notify = tokio::sync::Notify::const_new();
    async fn flaky() -> usize {
        once(|| async {
            let attempt = PANICS.fetch_add(1, Ordering::SeqCst);
            tokio::task::yield_now().await;
            assert!(attempt > 0, "first attempt");
            attempt
        })
        .await
    }
    async fn cancellable() -> usize {
        once(|| async {
            let attempt = CANCELS.fetch_add(1, Ordering::SeqCst);
            RELEASE.notified().await;
            attempt
        })
        .await
    }
    let app = TestApp::create(|builder| builder).unwrap();
    app.app()
        .scope(async {
            let (a, b) = tokio::join!(
                AssertUnwindSafe(flaky()).catch_unwind(),
                AssertUnwindSafe(flaky()).catch_unwind()
            );
            for result in [a, b] {
                assert_eq!(
                    result
                        .unwrap_err()
                        .downcast_ref::<String>()
                        .map(String::as_str),
                    Some("first attempt")
                );
            }
            assert_eq!(flaky().await, 1);

            let mut first = Box::pin(cancellable());
            let mut second = Box::pin(cancellable());
            poll_fn(|cx| {
                assert!(first.as_mut().poll(cx).is_pending());
                assert!(second.as_mut().poll(cx).is_pending());
                assert_eq!(CANCELS.load(Ordering::SeqCst), 1);
                Poll::Ready(())
            })
            .await;
            drop(first);
            RELEASE.notify_one();
            assert_eq!(second.await, 0);
        })
        .await;
    app.app()
        .scope(async {
            let mut waiting = Box::pin(cancellable());
            poll_fn(|cx| {
                assert!(waiting.as_mut().poll(cx).is_pending());
                Poll::Ready(())
            })
            .await;
            drop(waiting);
            RELEASE.notify_one();
            assert_eq!(cancellable().await, 2);
        })
        .await;
}

#[tokio::test]
async fn once_attribute_memoizes_arguments_patterns_and_associated_functions() {
    use openrust::{
        context, foundation::configuration::Routing, support::facades::Route, testing::TestApp,
    };

    #[openrust::once]
    async fn lookup(id: u64, (first, last): (String, String)) -> Result<String, &'static str> {
        let attempts = context::get::<u32>("attribute_attempts").unwrap_or_default();
        context::add("attribute_attempts", attempts + 1);
        if id == 0 {
            Err("missing")
        } else {
            Ok(format!("{id}: {first} {last}"))
        }
    }

    #[derive(Clone, Debug, PartialEq)]
    struct Team(u32);
    impl Team {
        #[openrust::once]
        async fn current() -> Self {
            let attempts = context::get::<u32>("team_attempts").unwrap_or_default() + 1;
            context::add("team_attempts", attempts);
            Self(attempts)
        }
    }

    #[openrust::once]
    async fn patterns(mut name: String, _: &'static str, ref value: u32) -> String {
        name.push_str(&value.to_string());
        name
    }

    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/", || async {
                let names = || ("Ada".to_owned(), "Lovelace".to_owned());
                assert_eq!(lookup(1, names()).await.unwrap(), "1: Ada Lovelace");
                assert_eq!(lookup(1, names()).await.unwrap(), "1: Ada Lovelace");
                assert_eq!(lookup(0, names()).await, Err("missing"));
                assert_eq!(lookup(0, names()).await, Err("missing"));
                assert_eq!(lookup(2, names()).await.unwrap(), "2: Ada Lovelace");
                assert_eq!(context::get::<u32>("attribute_attempts"), Some(3));
                assert_eq!(Team::current().await, Team(1));
                assert_eq!(Team::current().await, Team(1));
                assert_eq!(patterns("team".to_owned(), "name", 2).await, "team2");
                "ok"
            })?;
            Ok(())
        }))
    })
    .unwrap();
    for _ in 0..2 {
        app.get("/").await.unwrap().assert_ok();
    }
}

#[tokio::test]
async fn application_scope_boots_once_and_exposes_services_and_routes() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use openrust::{
        context::{self, Context},
        foundation::configuration::Routing,
        support::facades::Route,
    };

    async fn status() -> &'static str {
        "ready"
    }

    let root = tempfile::tempdir().unwrap();
    let boots = Arc::new(AtomicUsize::new(0));
    let boot_counter = boots.clone();
    let app = Application::configure(root.path().to_owned())
        .with_config(|_, _| {
            Ok([(
                "app".into(),
                json!({"url":"https://scope.example.test","locale":"en"}),
            )]
            .into())
        })
        .with_services(|services| {
            services.instance(42_u64);
        })
        .with_routing(Routing::default().web(|| {
            Route::get("/status", status)?;
            Ok(())
        }))
        .booted_sync(move |_| {
            boot_counter.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .create()
        .unwrap();
    assert!(!app.is_booted());

    let mut borrowed = String::new();
    let ((), value) = tokio::join!(
        app.scope(async || {
            assert!(!Context::current().unwrap().is_request());
            context::add("partition", "callback");
            tokio::task::yield_now().await;
            assert_eq!(
                context::get::<String>("partition").as_deref(),
                Some("callback")
            );
            borrowed.push_str(&openrust::url::route(status, ()).unwrap());
        }),
        app.scope(async {
            assert!(!context::has("partition"));
            (
                *openrust::resolve::<u64>().await.unwrap(),
                openrust::url::to("/status"),
            )
        })
    );
    assert_eq!(value, (42, "https://scope.example.test/status".to_owned()));
    assert_eq!(borrowed, value.1);
    assert!(app.is_booted());
    assert_eq!(boots.load(Ordering::SeqCst), 1);
    assert!(Context::current().is_none());
}

#[tokio::test]
async fn application_scope_does_not_invoke_its_callback_when_boot_fails() {
    use futures_util::FutureExt as _;
    use openrust::{config::ConfigError, foundation::BootstrapError};
    use std::panic::AssertUnwindSafe;

    let root = tempfile::tempdir().unwrap();
    let create = || {
        Application::configure(root.path().to_owned())
            .with_config(|_, _| {
                Err(ConfigError::UnknownMacro(
                    "scope configuration probe".into(),
                ))
            })
            .create()
            .unwrap()
    };
    let app = create();
    let mut entered = false;
    let failure = AssertUnwindSafe(app.scope(async || entered = true))
        .catch_unwind()
        .await
        .unwrap_err();
    let message = failure.downcast_ref::<String>().unwrap();
    assert!(message.contains("scope configuration probe"), "{message}");
    assert!(!entered);
    let mut second = create();
    assert!(matches!(
        second.boot().await,
        Err(BootstrapError::ConfigurationFailed { .. })
    ));
}

#[tokio::test]
async fn application_scope_creates_a_fresh_context_and_restores_http_scope() {
    use openrust::{
        context,
        foundation::configuration::Routing,
        support::facades::{App, Facade, Route},
        testing::TestApp,
    };

    #[openrust::once]
    async fn memo() -> String {
        context::get::<String>("value").unwrap()
    }

    let mut app = TestApp::create(|builder| {
        builder.with_routing(Routing::default().web(|| {
            Route::get("/", || async {
                let app = App::get_facade_root().unwrap();
                let request_scope = context::Context::current().unwrap();
                assert!(request_scope.is_request());
                context::add("value", "request");
                assert_eq!(memo().await, "request");
                app.scope(async {
                    assert!(!context::Context::current().unwrap().is_request());
                    assert!(!context::has("value"));
                    context::add("value", "application");
                    assert_eq!(memo().await, "application");
                    let app_scope = context::Context::current().unwrap();
                    request_scope
                        .clone()
                        .scope(async {
                            assert!(context::Context::current().unwrap().is_request());
                            assert_eq!(memo().await, "request");
                            app_scope
                                .scope(async {
                                    assert!(!context::Context::current().unwrap().is_request());
                                    assert_eq!(memo().await, "application");
                                })
                                .await;
                            assert!(context::Context::current().unwrap().is_request());
                        })
                        .await;
                    assert!(!context::Context::current().unwrap().is_request());
                    assert_eq!(memo().await, "application");
                })
                .await;
                assert!(context::Context::current().unwrap().is_request());
                assert_eq!(memo().await, "request");
                "ok"
            })?;
            Ok(())
        }))
    })
    .unwrap();
    app.get("/").await.unwrap().assert_ok();
    assert!(context::Context::current().is_none());
}

#[tokio::test]
async fn captured_context_restores_distinct_applications() {
    use openrust::{context, testing::TestApp};
    #[openrust::once]
    async fn memo() -> u32 {
        context::get("scope").unwrap()
    }
    let mut outer = TestApp::create(|builder| builder).unwrap();
    let mut inner = TestApp::create(|builder| builder).unwrap();
    outer.boot().await.unwrap();
    inner.boot().await.unwrap();
    outer
        .app()
        .scope(async {
            context::add("scope", 1_u32);
            assert_eq!(memo().await, 1);
            let captured = context::Context::current().unwrap();
            inner
                .app()
                .scope(async {
                    context::add("scope", 2_u32);
                    assert_eq!(memo().await, 2);
                    captured
                        .scope(async {
                            assert_eq!(context::get::<u32>("scope"), Some(1));
                            assert_eq!(memo().await, 1);
                        })
                        .await;
                    assert_eq!(context::get::<u32>("scope"), Some(2));
                    assert_eq!(memo().await, 2);
                })
                .await;
            assert_eq!(context::get::<u32>("scope"), Some(1));
        })
        .await;
    assert!(context::Context::current().is_none());
}

#[tokio::test]
async fn native_context_is_available_in_an_independent_artisan_process() {
    let root = tempfile::tempdir().unwrap();
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "native_context_artisan_fixture",
                "--ignored",
                "--nocapture",
            ])
            .env("CONTEXT_ARTISAN_ROOT", root.path())
            .kill_on_drop(true)
            .output(),
    )
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(root.path().join("context-ok").is_file());
}

#[tokio::test]
#[ignore = "由独立 Artisan 消费者启动"]
async fn native_context_artisan_fixture() {
    use openrust::{console::AsyncCommandCallback, context};
    #[openrust::once]
    async fn memo() -> String {
        context::get("value").unwrap()
    }
    let root = std::path::PathBuf::from(std::env::var_os("CONTEXT_ARTISAN_ROOT").unwrap());
    let app = Application::configure(root.clone())
        .with_config(|_, _| Ok([("app".into(), json!({"locale":"en"}))].into()))
        .with_artisan_commands(|artisan| {
            artisan.command_with(
                "context:probe",
                AsyncCommandCallback::new(|app, _, _| {
                    Box::pin(async move {
                        let scope = context::Context::current().unwrap();
                        assert!(!scope.is_request());
                        assert!(!context::has("value"));
                        context::add("value", "console");
                        context::add_hidden("token", "secret");
                        assert_eq!(memo().await, "console");
                        context::add("value", "changed");
                        assert_eq!(
                            tokio::spawn(scope.scope(async {
                                assert_eq!(
                                    context::get_hidden::<String>("token").as_deref(),
                                    Some("secret")
                                );
                                memo().await
                            }))
                            .await
                            .unwrap(),
                            "console"
                        );
                        app.scope(async {
                            assert!(!context::has("value"));
                            context::add("value", "nested");
                            assert_eq!(memo().await, "nested");
                        })
                        .await;
                        assert_eq!(memo().await, "console");
                        std::fs::write(
                            std::path::PathBuf::from(
                                std::env::var_os("CONTEXT_ARTISAN_ROOT").unwrap(),
                            )
                            .join("context-ok"),
                            b"ok",
                        )
                        .unwrap();
                        Ok(0)
                    })
                }),
            )?;
            Ok(())
        })
        .create()
        .unwrap();
    assert_eq!(
        app.handle_command(&["context:probe".into()]).await.unwrap(),
        0
    );
    assert!(context::Context::current().is_none());
}
