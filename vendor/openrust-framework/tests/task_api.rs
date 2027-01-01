use std::{cell::Cell, future::pending, rc::Rc, time::Duration};

use openrust::{
    foundation::configuration::Routing, support::facades::Route, task, testing::TestApp,
    time::ToSpan,
};

#[tokio::test]
async fn task_map_bounds_concurrency_preserves_order_and_cancels_on_error() {
    let active = Cell::new(0);
    let maximum = Cell::new(0);
    let values = task::map([30, 10, 20], 2, |value| {
        let active = &active;
        let maximum = &maximum;
        async move {
            active.set(active.get() + 1);
            maximum.set(maximum.get().max(active.get()));
            task::sleep(Duration::from_millis(value)).await;
            active.set(active.get() - 1);
            Ok::<_, ()>(value)
        }
    })
    .await
    .unwrap();
    assert_eq!(values, [30, 10, 20]);
    assert_eq!(maximum.get(), 2);
    let started = Rc::new(Cell::new(0));
    let dropped = Rc::new(Cell::new(0));
    struct Probe(Rc<Cell<u32>>);
    impl Drop for Probe {
        fn drop(&mut self) {
            self.0.set(self.0.get() + 1);
        }
    }
    let result = task::map(0..5, 2, |value| {
        started.set(started.get() + 1);
        let probe = Probe(dropped.clone());
        async move {
            let _probe = probe;
            if value == 1 {
                return Err("failure");
            }
            pending::<Result<(), &str>>().await
        }
    })
    .await;
    assert_eq!(result, Err("failure"));
    assert_eq!(started.get(), 2);
    assert_eq!(dropped.get(), 2);
}

#[tokio::test]
async fn task_apis_run_through_http_and_timeout_maps_to_gateway_timeout() {
    let mut app = TestApp::create(|builder| {
        builder.with_route_files(Routing::default().web(|| {
            Route::get("/tasks", || async {
                let (left, right) = task::join!(async { 1 }, async { 2 });
                let (a, b) = task::try_join!(async { Ok::<_, openrust::Error>(left) }, async {
                    Ok::<_, openrust::Error>(right)
                })?;
                let values = task::map([a, b], 2, |value| async move {
                    Ok::<_, openrust::Error>(value * 2)
                })
                .await?;
                let result =
                    task::select! { value = async { values.iter().sum::<i32>() } => value };
                Ok::<_, openrust::Error>(result.to_string())
            })?;
            Route::get("/task-timeout", || async {
                task::timeout(5.milliseconds(), pending::<()>()).await?;
                Ok::<_, openrust::Error>("unexpected")
            })?;
            Ok(())
        }))
    })
    .unwrap();
    let response = app.get("/tasks").await.unwrap();
    response.assert_ok();
    assert_eq!(response.text(), "6");
    app.get("/task-timeout").await.unwrap().assert_status(504);
    let error = task::timeout(1.milliseconds(), pending::<()>())
        .await
        .unwrap_err();
    assert_eq!(error.status().as_u16(), 504);
    assert_eq!(
        error.downcast_ref::<task::TimedOut>().unwrap().limit(),
        Duration::from_millis(1)
    );
}

#[tokio::test]
async fn background_tasks_start_in_http_scope_report_failures_and_wait_at_shutdown() {
    use std::sync::Arc;
    use tokio::sync::Notify;

    let started = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let finished = Arc::new(Notify::new());
    let probe = BackgroundProbe {
        started: started.clone(),
        release: release.clone(),
        finished: finished.clone(),
    };
    let mut app = TestApp::create(|builder| {
        builder
            .with_services(move |services| {
                services.instance(probe.clone());
            })
            .with_route_files(Routing::default().web(|| {
                Route::get(
                    "/task-background",
                    |probe: openrust::container::Inject<BackgroundProbe>| async move {
                        task::background(async move {
                            probe.started.notify_one();
                            probe.release.notified().await;
                            probe.finished.notify_one();
                            Ok(())
                        })?;
                        Ok::<_, openrust::Error>("accepted")
                    },
                )?;
                Ok(())
            }))
    })
    .unwrap();
    let fake = app.fake_exceptions(&[]).await.unwrap();
    let response = app.get("/task-background").await.unwrap();
    response.assert_ok();
    assert_eq!(response.text(), "accepted");
    task::timeout(5.seconds(), started.notified())
        .await
        .unwrap();
    app.app()
        .scope(async {
            task::background(async { Err(openrust::fail("background task failure")) }).unwrap();
            task::background(async {
                panic!("background task panic");
            })
            .unwrap();
            app.app().begin_shutdown();
            let error = task::background(async { Ok(()) }).unwrap_err();
            assert_eq!(error.status().as_u16(), 503);
        })
        .await;
    release.notify_one();
    app.app().finish_background().await;
    task::timeout(5.seconds(), finished.notified())
        .await
        .unwrap();
    fake.assert_reported_count(2);
}

#[derive(Clone)]
struct BackgroundProbe {
    started: std::sync::Arc<tokio::sync::Notify>,
    release: std::sync::Arc<tokio::sync::Notify>,
    finished: std::sync::Arc<tokio::sync::Notify>,
}

#[tokio::test]
async fn named_ticks_use_services_from_the_application_and_preserve_failures() {
    use openrust::container::Inject;
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Count(AtomicUsize);
    let mut app = TestApp::create(|builder| {
        builder
            .with_services(|services| {
                services.instance(Count(AtomicUsize::new(0)));
                services
                    .ticks()
                    .every(1.minutes(), |count: Inject<Count>| async move {
                        count.0.fetch_add(1, Ordering::SeqCst);
                    })
                    .name("provider-count");
            })
            .with_ticks(|ticks, _| {
                ticks
                    .every(1.minutes(), |count: Inject<Count>| async move {
                        count.0.fetch_add(1, Ordering::SeqCst);
                    })
                    .name("count")
                    .when(|_| false);
                ticks
                    .every(1.minutes(), || async { Err(openrust::fail("tick failed")) })
                    .name("failed");
                ticks
                    .every(1.minutes(), || async { panic!("tick panic") as () })
                    .name("panic");
            })
    })
    .unwrap();
    app.boot().await.unwrap();
    app.app().tick("provider-count").await.unwrap();
    app.app().tick("count").await.unwrap();
    let count = app.app().make::<Count>().await.unwrap();
    assert_eq!(count.0.load(Ordering::SeqCst), 2);
    assert!(
        app.app()
            .tick("failed")
            .await
            .unwrap_err()
            .to_string()
            .contains("tick failed")
    );
    assert!(
        app.app()
            .tick("panic")
            .await
            .unwrap_err()
            .to_string()
            .contains("tick panic")
    );
}

#[tokio::test]
async fn ticks_validate_each_group_before_checking_conflicts_across_groups() {
    use openrust::task::Ticks;
    let mut ticks = Ticks::default();
    ticks.every(1.seconds(), || async {}).name("refresh");
    ticks.validate().unwrap();
    ticks.every(2.seconds(), || async {}).name("refresh");
    assert!(ticks.validate().unwrap_err().contains("refresh"));

    let mut ticks = Ticks::default();
    ticks
        .every(2.seconds(), || async {})
        .jitter(2.seconds())
        .name("jitter");
    assert!(ticks.validate().unwrap_err().contains("jitter"));

    let mut app = TestApp::create(|builder| {
        builder
            .with_ticks(|ticks, _| {
                ticks.every(1.seconds(), || async {}).name("shared");
                ticks.validate().unwrap();
            })
            .with_ticks(|ticks, _| {
                ticks.every(2.seconds(), || async {}).name("shared");
                ticks.validate().unwrap();
            })
    })
    .unwrap();
    let Err(openrust::foundation::BootstrapError::Ticks(message)) = app.boot().await else {
        panic!("跨组重名未在应用启动阶段拒绝");
    };
    assert!(message.contains("shared"));
}

#[tokio::test]
async fn invalid_ticks_fail_application_boot() {
    struct Missing;
    let mut app = TestApp::create(|builder| {
        builder.with_ticks(|ticks, _| {
            ticks.every(0.seconds(), || async {}).name("invalid");
        })
    })
    .unwrap();
    let Err(openrust::foundation::BootstrapError::Ticks(message)) = app.boot().await else {
        panic!("未拒绝零间隔");
    };
    assert!(message.contains("invalid"));
    let mut app = TestApp::create(|builder| {
        builder.with_ticks(|ticks, _| {
            ticks
                .every(
                    1.seconds(),
                    |_: openrust::container::Inject<Missing>| async {},
                )
                .name("missing");
            ticks.validate().unwrap();
        })
    })
    .unwrap();
    let Err(openrust::foundation::BootstrapError::Ticks(message)) = app.boot().await else {
        panic!("未拒绝缺失服务");
    };
    assert!(message.contains("missing") && message.contains("Missing"));
}

#[cfg(unix)]
#[tokio::test]
async fn server_ticks_repeat_without_overlap_and_flush_after_shutdown() {
    use tokio::io::{AsyncBufReadExt, BufReader};
    let root = tempfile::tempdir().unwrap();
    let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "server_tick_process_fixture",
            "--nocapture",
        ])
        .env("TICK_TEST_ROOT", root.path())
        .stdout(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let url = task::timeout(10.seconds(), async {
        loop {
            let line = lines.next_line().await.unwrap().expect("HTTP 服务提前退出");
            if let Some((_, url)) = line.split_once("Server running on ") {
                break url.to_owned();
            }
        }
    })
    .await
    .unwrap();
    assert_eq!(
        reqwest::get(format!("{url}/tick-host"))
            .await
            .unwrap()
            .text()
            .await
            .unwrap(),
        "server"
    );
    task::timeout(5.seconds(), async {
        while !root.path().join("second").exists() {
            task::sleep(10.milliseconds()).await;
        }
    })
    .await
    .unwrap();
    assert!(
        std::process::Command::new("kill")
            .args(["-TERM", &child.id().unwrap().to_string()])
            .status()
            .unwrap()
            .success()
    );
    task::sleep(50.milliseconds()).await;
    assert!(child.try_wait().unwrap().is_none());
    assert!(!root.path().join("shutdown").exists());
    std::fs::write(root.path().join("release"), b"release").unwrap();
    assert!(
        task::timeout(5.seconds(), child.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    assert!(root.path().join("shutdown").exists());
    assert!(!root.path().join("overlap").exists());
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "由 HTTP 周期任务消费者启动"]
async fn server_tick_process_fixture() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let root = std::path::PathBuf::from(std::env::var_os("TICK_TEST_ROOT").unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let app = openrust::Application::configure_at(root.clone())
        .with_config(|_, _| {
            Ok([
                (
                    "app".into(),
                    serde_json::json!({"locale":"en", "host":"127.0.0.1", "port":0}),
                ),
                ("server".into(), serde_json::json!({"shutdown_timeout":4})),
            ]
            .into())
        })
        .with_ticks(move |ticks, _| {
            let path = root.clone();
            ticks
                .every(20.milliseconds(), move || {
                    let count = count.clone();
                    let path = path.clone();
                    async move {
                        assert!(openrust::foundation::host().unwrap().is_server());
                        match count.fetch_add(1, Ordering::SeqCst) {
                            0 => {}
                            1 => {
                                std::fs::write(path.join("second"), b"second").unwrap();
                                while !path.join("release").exists() {
                                    task::sleep(10.milliseconds()).await;
                                }
                            }
                            _ => {
                                std::fs::write(path.join("overlap"), b"overlap").unwrap();
                            }
                        }
                    }
                })
                .name("repeat")
                .immediately()
                .when(|host| host.is_server());
            ticks
                .every(1.hours(), move || {
                    let path = root.clone();
                    async move {
                        std::fs::write(path.join("shutdown"), b"shutdown").unwrap();
                    }
                })
                .name("flush")
                .run_on_shutdown();
        })
        .with_route_files(Routing::default().web(|| {
            Route::get("/tick-host", || async {
                if openrust::foundation::host().is_some_and(|host| host.is_server()) {
                    "server"
                } else {
                    "missing"
                }
            })?;
            Ok(())
        }))
        .create();
    app.start().await.unwrap();
}

#[cfg(unix)]
#[tokio::test]
async fn terminal_worker_and_opted_in_command_run_ticks() {
    for mode in ["worker", "command", "ordinary"] {
        let root = tempfile::tempdir().unwrap();
        let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "terminal_tick_process_fixture",
                "--nocapture",
            ])
            .env("TICK_TEST_ROOT", root.path())
            .env("TICK_TEST_MODE", mode)
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        if mode != "ordinary" {
            task::timeout(5.seconds(), async {
                while !root.path().join("tick").exists() {
                    task::sleep(10.milliseconds()).await;
                }
            })
            .await
            .unwrap();
            if mode == "worker" {
                assert!(
                    std::process::Command::new("kill")
                        .args(["-TERM", &child.id().unwrap().to_string()])
                        .status()
                        .unwrap()
                        .success()
                );
            } else {
                std::fs::write(root.path().join("release"), b"release").unwrap();
            }
        }
        assert!(
            task::timeout(10.seconds(), child.wait())
                .await
                .unwrap()
                .unwrap()
                .success(),
            "{mode}"
        );
        assert_eq!(root.path().join("tick").exists(), mode != "ordinary");
        assert_eq!(root.path().join("shutdown").exists(), mode != "ordinary");
    }
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "由终端周期任务消费者启动"]
async fn terminal_tick_process_fixture() {
    use openrust::{console::AsyncCommandCallback, foundation::Host};
    let root = std::path::PathBuf::from(std::env::var_os("TICK_TEST_ROOT").unwrap());
    let mode = std::env::var("TICK_TEST_MODE").unwrap();
    let app = openrust::Application::configure_at(root.clone())
        .with_config(|_, _| {
            Ok([
                ("app".into(), serde_json::json!({"locale":"en"})),
                (
                    "queue".into(),
                    serde_json::json!({"default":"null", "connections":{"null":{"driver":"null"}}}),
                ),
                ("server".into(), serde_json::json!({"shutdown_timeout":4})),
            ]
            .into())
        })
        .with_ticks(move |ticks, _| {
            let path = root.clone();
            ticks
                .every(10.milliseconds(), move || {
                    let path = path.clone();
                    async move {
                        std::fs::write(path.join("tick"), b"tick").unwrap();
                    }
                })
                .immediately()
                .when(|host| match host {
                    Host::Worker { connection, queues } => {
                        connection == "null" && queues == &["priority".to_owned()]
                    }
                    Host::Command(name) => name == "tick:watch",
                    _ => false,
                });
            ticks
                .every(1.hours(), move || {
                    let path = root.clone();
                    async move {
                        std::fs::write(path.join("shutdown"), b"shutdown").unwrap();
                    }
                })
                .run_on_shutdown();
        })
        .with_artisan_commands(|artisan| {
            artisan
                .command_with(
                    "tick:watch",
                    AsyncCommandCallback::new(|app, _, _| {
                        Box::pin(async move {
                            assert_eq!(app.host(), Some(Host::Command("tick:watch".into())));
                            let root = std::path::PathBuf::from(
                                std::env::var_os("TICK_TEST_ROOT").unwrap(),
                            );
                            while !root.join("release").exists() {
                                task::sleep(10.milliseconds()).await;
                            }
                            Ok(0)
                        })
                    }),
                )?
                .with_ticks();
            artisan.command("tick:ordinary", |_| {
                assert!(openrust::foundation::host().is_none());
            })?;
            Ok(())
        })
        .create();
    let arguments: Vec<std::ffi::OsString> = match mode.as_str() {
        "worker" => vec![
            "queue:work",
            "null",
            "--queue=priority",
            "--sleep=1",
            "--memory=0",
        ],
        "command" => vec!["tick:watch"],
        _ => vec!["tick:ordinary"],
    }
    .into_iter()
    .map(Into::into)
    .collect();
    assert_eq!(app.handle_command(&arguments).await.unwrap(), 0);
}
