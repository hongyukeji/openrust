use std::{
    error::Error,
    time::{Duration, UNIX_EPOCH},
};

use jiff::Timestamp;
use openrust::{
    Application,
    console::{Application as Artisan, ConsoleError},
    contracts::config::Repository,
    foundation::{StartupError, configuration::ApplicationBuilder},
    http::HttpFuture,
    schedule,
    support::{Date, DateTimezone, ProviderResult, ServiceProvider, facades::Schedule},
    testing::TestApp,
};
use serde_json::{Value, json};

type TestResult<T = ()> = Result<T, Box<dyn Error + Send + Sync>>;

#[tokio::test]
async fn declared_schedule_reports_invalid_tasks_before_boot_finishes() -> TestResult {
    for (command, expected) in [
        ("fixture:show '未闭合", "未闭合"),
        ("schedule:list", "不能调用调度命令"),
    ] {
        let mut app = TestApp::create(|builder| {
            configure(builder).with_schedule(move |schedule, _| {
                schedule.command(command);
            })
        })?;

        let error = app.boot().await.unwrap_err();
        assert!(
            matches!(&error, StartupError::Schedule(message) if message.contains(expected)),
            "{error:?}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn declared_schedule_checks_dependencies_after_booted_callbacks() -> TestResult {
    use openrust::{
        container::Inject,
        contracts::{container::Container as _, foundation::Application as _},
    };
    use std::sync::Arc;

    struct ScheduleDependency;

    fn declare(schedule: &mut schedule::Schedule, _: &openrust::config::Config) {
        schedule
            .call(|_: Inject<ScheduleDependency>| async {})
            .name("fixture-dependency");
    }

    let mut missing = TestApp::create(|builder| configure(builder).with_schedule(declare))?;
    let error = missing.boot().await.unwrap_err();
    assert!(
        matches!(&error, StartupError::Schedule(message)
            if message.contains("fixture-dependency") && message.contains("ScheduleDependency")),
        "{error:?}"
    );

    let mut ready = TestApp::create(|builder| {
        configure(builder)
            .with_schedule(declare)
            .booted_sync(|app| {
                app.container().instance(Arc::new(ScheduleDependency))?;
                Ok(())
            })
    })?;
    ready.boot().await?;
    let result = ready.artisan(["schedule:list", "--json"]).await;
    result.assert_successful();
    assert!(result.stdout.contains("fixture-dependency"));
    Ok(())
}

#[tokio::test]
async fn declared_schedule_resolves_dynamic_commands_during_artisan_registration() -> TestResult {
    let builder = |builder| {
        configure(builder).with_schedule(|schedule, _| {
            schedule.command("fixture:dynamic");
        })
    };

    let mut missing = TestApp::create(builder)?;
    missing.boot().await?;
    let result = missing.artisan(["schedule:list"]).await;
    result.assert_exit_code(1);
    assert!(result.stderr.contains("调度命令 fixture:dynamic 未注册"));

    let mut registered = TestApp::create(|app| {
        builder(app).with_artisan_commands(|artisan| {
            artisan.command("fixture:dynamic", |_| {})?;
            Ok(())
        })
    })?;
    registered.boot().await?;
    let result = registered.artisan(["schedule:list", "--json"]).await;
    result.assert_successful();
    assert!(result.stdout.contains("fixture:dynamic"));
    Ok(())
}

#[tokio::test]
async fn scheduler_work_requires_the_application_binary_and_run_can_suppress_idle_output()
-> TestResult {
    let mut app = TestApp::create(configure)?;
    let worker = app.artisan(["schedule:work"]).await;
    worker.assert_exit_code(1);
    assert!(worker.stdout.contains("schedule:run"));

    let idle = app.artisan(["schedule:run"]).await;
    idle.assert_successful();
    assert!(idle.stdout.contains("No scheduled commands"));
    for flag in ["--silent-when-idle", "--whisper"] {
        let silent = app.artisan(["schedule:run", flag]).await;
        silent.assert_successful();
        assert!(silent.stdout.is_empty());
    }
    Ok(())
}

#[tokio::test]
async fn blocking_task_delays_later_tasks_until_its_hooks_finish() -> TestResult {
    use std::sync::{Arc, Mutex};

    use openrust::{container::Inject, event::Event, schedule::TaskResult};
    use tokio::sync::Notify;

    #[derive(Default)]
    struct Tasks {
        order: Mutex<Vec<&'static str>>,
        blocking_started: Notify,
        first_confirmed: Notify,
        last_started: Notify,
    }

    let tasks = Arc::new(Tasks::default());
    let bound_tasks = tasks.clone();
    let mut app = TestApp::create(|builder| {
        configure(builder)
            .with_services(move |services| {
                services.instance_as(bound_tasks);
            })
            .with_schedule_fallible(|schedule| {
                schedule.call(|tasks: Inject<Tasks>| async move {
                    tasks.order.lock().unwrap().push("first started");
                    tasks.blocking_started.notified().await;
                    tasks.order.lock().unwrap().push("first confirmed");
                    tasks.first_confirmed.notify_one();
                    tasks.last_started.notified().await;
                    tasks.order.lock().unwrap().push("first ended");
                });
                schedule.blocking().group(|group| {
                    group
                        .call(|tasks: Inject<Tasks>| async move {
                            tasks.order.lock().unwrap().push("blocking started");
                            tasks.blocking_started.notify_one();
                            tasks.first_confirmed.notified().await;
                            tasks.order.lock().unwrap().push("blocking action ended");
                        })
                        .after(|_: Event<TaskResult>, tasks: Inject<Tasks>| async move {
                            tokio::task::yield_now().await;
                            tasks.order.lock().unwrap().push("blocking hook ended");
                        });
                    Ok(())
                })?;
                schedule.call(|tasks: Inject<Tasks>| async move {
                    tasks.order.lock().unwrap().push("last started");
                    tasks.last_started.notify_one();
                });
                Ok(())
            })
    })?;
    app.travel_to(date("2024-01-01T00:30:00Z"));
    tokio::time::timeout(Duration::from_secs(3), app.artisan(["schedule:run"]))
        .await?
        .assert_successful();
    assert_eq!(
        *tasks.order.lock().unwrap(),
        [
            "first started",
            "blocking started",
            "first confirmed",
            "blocking action ended",
            "blocking hook ended",
            "last started",
            "first ended",
        ]
    );
    Ok(())
}

#[tokio::test]
async fn active_sub_minute_task_skips_repeats_and_finishes_after_the_deadline() -> TestResult {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use openrust::container::Inject;

    #[derive(Default)]
    struct Counts {
        started: AtomicUsize,
        finished: AtomicUsize,
        ticks: AtomicUsize,
    }

    let counts = Arc::new(Counts::default());
    let bound_counts = counts.clone();
    let mut app = TestApp::create(|builder| {
        configure(builder)
            .with_services(move |services| {
                services.instance_as(bound_counts);
            })
            .with_schedule(|schedule, _| {
                schedule
                    .call(|counts: Inject<Counts>| async move {
                        counts.started.fetch_add(1, Ordering::Relaxed);
                        tokio::time::sleep(Duration::from_secs(3)).await;
                        counts.finished.fetch_add(1, Ordering::Relaxed);
                    })
                    .every_second();
                schedule
                    .call(|counts: Inject<Counts>| async move {
                        counts.ticks.fetch_add(1, Ordering::Relaxed);
                    })
                    .every_second();
            })
    })?;
    app.travel_to(date("2024-01-01T00:30:57.500Z"));
    tokio::time::timeout(Duration::from_secs(6), app.artisan(["schedule:run"]))
        .await?
        .assert_successful();
    assert_eq!(counts.started.load(Ordering::Relaxed), 1);
    assert_eq!(counts.finished.load(Ordering::Relaxed), 1);
    assert!(counts.ticks.load(Ordering::Relaxed) >= 2);
    Ok(())
}

#[tokio::test]
async fn typed_filters_order_injection_and_failures_in_artisan() -> TestResult {
    use std::sync::{Arc, Mutex};

    use openrust::{
        config::{ConfigSection, Section},
        container::Inject,
    };

    #[derive(serde::Deserialize)]
    struct AppSettings {
        schedule_timezone: String,
    }
    impl ConfigSection for AppSettings {
        const KEY: &'static str = "app";
    }

    #[derive(Default)]
    struct Calls(Mutex<Vec<&'static str>>);

    async fn admit(calls: Inject<Calls>, config: Section<AppSettings>) -> bool {
        calls.0.lock().unwrap().push("when");
        config.schedule_timezone == "Asia/Tokyo"
    }
    async fn decline(calls: Inject<Calls>) -> openrust::Result<bool> {
        calls.0.lock().unwrap().push("skip");
        Ok(true)
    }
    async fn fail_filter() -> openrust::Result<bool> {
        Err(openrust::fail("filter rejected"))
    }
    async fn panic_filter() -> bool {
        panic!("filter panicked");
    }
    async fn no_run() {
        panic!("excluded task ran");
    }
    async fn run(calls: Inject<Calls>) {
        calls.0.lock().unwrap().push("ran");
    }

    let calls = Arc::new(Calls::default());
    let bound_calls = calls.clone();
    let mut app = TestApp::create(|builder| {
        configure(builder)
            .with_services(move |services| {
                services.instance_as(bound_calls);
            })
            .with_schedule_fallible(|schedule| {
                schedule.skip(decline).when(admit).group(|group| {
                    group.call(no_run).name("group excluded");
                    Ok(())
                })?;
                schedule
                    .call(no_run)
                    .name("window excluded")
                    .between("01:00", "02:00")
                    .when(panic_filter);
                schedule
                    .call(no_run)
                    .name("condition error")
                    .when(fail_filter);
                schedule
                    .call(no_run)
                    .name("condition error before synchronous skip")
                    .skip_app(|_| true)
                    .when(fail_filter);
                schedule
                    .call(no_run)
                    .name("predicate panic")
                    .skip(panic_filter);
                schedule
                    .call(no_run)
                    .name("short circuit")
                    .when(|| async { false })
                    .skip(panic_filter);
                schedule
                    .skip_app(|_| panic!("synchronous skip ran for excluded group"))
                    .when_app(|_| false)
                    .group(|group| {
                        group.call(no_run).name("group short circuit");
                        Ok(())
                    })?;
                schedule
                    .skip_app(|_| true)
                    .when_app(|_| true)
                    .group(|group| {
                        group.call(no_run).name("group synchronous skip");
                        Ok(())
                    })?;
                schedule
                    .call(run)
                    .name("continued")
                    .skip_app(|_| false)
                    .skip(|| async { false });
                Ok(())
            })
    })?;
    app.travel_to(date("2024-01-01T00:30:00Z"));
    let result = app.artisan(["schedule:run"]).await;
    result.assert_exit_code(1);
    for name in ["condition error", "condition error before synchronous skip"] {
        assert!(
            result
                .stderr
                .contains(&format!("Scheduled task '{name}' failed: filter rejected")),
            "{}",
            result.stderr
        );
    }
    assert!(
        result
            .stderr
            .contains("Scheduled task 'predicate panic' failed:")
    );
    assert!(result.stderr.contains("filter panicked"));
    assert!(
        !result
            .stderr
            .contains("Scheduled task 'group short circuit' failed:")
    );
    assert!(
        !result
            .stderr
            .contains("synchronous skip ran for excluded group")
    );
    assert!(!result.stderr.contains("excluded task ran"));
    assert_eq!(*calls.0.lock().unwrap(), ["when", "skip", "ran"]);

    let mut missing = TestApp::create(|builder| {
        configure(builder).with_schedule(|schedule, _| {
            schedule.call(no_run).when(admit);
        })
    })?;
    let rejected = missing.artisan(["schedule:list", "--json"]).await;
    assert_ne!(rejected.status, 0);
    assert!(rejected.stderr.contains("::Calls"));
    Ok(())
}

#[tokio::test]
async fn typed_schedule_events_distinguish_lock_and_listener_failures() -> TestResult {
    use openrust::{
        console::AsyncCommandCallback,
        container::Inject,
        event::Event,
        schedule::events::{
            ScheduledTaskFailed, ScheduledTaskFinished, ScheduledTaskSkipped, ScheduledTaskStarting,
        },
    };
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct History(Mutex<Vec<String>>);

    impl History {
        fn record(&self, state: &str, name: &str) {
            self.0.lock().unwrap().push(format!("{state} {name}"));
        }
    }

    fn background(schedule: &mut schedule::Schedule) -> String {
        schedule
            .command("fixture:nonzero")
            .name("background")
            .daily_at("12:00")
            .unwrap()
            .run_in_background()
            .schedule_id()
    }

    let history = Arc::new(History::default());
    let shared = history.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .with_config(|root, _| {
                let bad = root.join("not-a-directory");
                std::fs::write(&bad, "blocked").unwrap();
                Ok([
                    ("app".into(), json!({"env":"testing"})),
                    (
                        "cache".into(),
                        json!({"default":"file","stores":{"file":{
                            "driver":"file","path":root.join("entries"),"lock_path":bad
                        }}}),
                    ),
                ]
                .into())
            })
            .with_services(move |services| {
                services.instance_as(shared);
            })
            .with_events(|events, _| {
                events.listen(
                    |event: Event<ScheduledTaskStarting>, log: Inject<History>| async move {
                        log.record("starting", &event.task.name);
                        if event.task.name == "listener" {
                            return Err(openrust::fail("scheduled listener failed"));
                        }
                        Ok(())
                    },
                );
                events.listen(
                    |event: Event<ScheduledTaskSkipped>, log: Inject<History>| async move {
                        log.record("skipped", &event.task.name);
                    },
                );
                events.listen(
                    |event: Event<ScheduledTaskFinished>, log: Inject<History>| async move {
                        log.record("finished", &event.result.task.name);
                    },
                );
                events.listen(
                    |event: Event<ScheduledTaskFailed>, log: Inject<History>| async move {
                        assert!(event.result.error.is_some());
                        let code = event.result.exit_code;
                        log.record(&format!("failed {code:?}"), &event.result.task.name);
                    },
                );
            })
            .with_artisan_commands(|artisan| {
                artisan.command_with(
                    "fixture:nonzero",
                    AsyncCommandCallback::new(|_, _, _| Box::pin(async { Ok(7) })),
                )?;
                Ok(())
            })
            .with_schedule(|schedule, _| {
                background(schedule);
                schedule
                    .call(|| async {})
                    .name("filtered")
                    .skip_app(|_| true)
                    .blocking();
                schedule
                    .call(|| async {})
                    .name("locked")
                    .without_overlapping()
                    .blocking();
                schedule
                    .command("fixture:nonzero")
                    .name("command")
                    .blocking();
                schedule
                    .call(|log: Inject<History>| async move {
                        log.record("ran", "listener");
                    })
                    .name("listener")
                    .blocking();
                schedule.call(|| async {}).name("last").blocking();
            })
    })?;
    app.travel_to(date("2024-01-01T00:30:00Z"));
    let result = app.artisan(["schedule:run"]).await;
    assert_eq!(result.status, 1, "{}", result.stderr);
    assert_eq!(
        *history.0.lock().unwrap(),
        [
            "skipped filtered",
            "failed None locked",
            "starting command",
            "finished command",
            "failed Some(7) command",
            "starting listener",
            "ran listener",
            "finished listener",
            "starting last",
            "finished last",
        ]
    );
    // 在真实的完成命令中执行先前已派发的任务，不再触发第二次开始事件。
    history.0.lock().unwrap().clear();
    let invalid = app
        .artisan(["schedule:finish", "0", "schedule:unknown"])
        .await;
    assert_ne!(invalid.status, 0);
    assert!(history.0.lock().unwrap().is_empty());
    let key = format!(
        "schedule:{}",
        background(&mut schedule::Schedule::default())
    );
    let finished = app.artisan(["schedule:finish", "0", &key]).await;
    assert_eq!(finished.status, 7, "{}", finished.stderr);
    assert_eq!(
        *history.0.lock().unwrap(),
        ["finished background", "failed Some(7) background"]
    );
    Ok(())
}

#[tokio::test]
async fn scheduled_commands_require_exact_names_and_keep_second_intervals_separate() -> TestResult {
    #[derive(clap::Parser)]
    #[command(name = "schedule:report", alias = "report-alias")]
    struct Report {
        label: String,
    }

    #[openrust::console::command]
    impl Report {
        async fn handle(self, console: &mut openrust::console::Console) {
            console.line(format!("scheduled {}", self.label));
        }
    }

    let build = |line: &'static str| {
        TestApp::create(move |builder| {
            configure(builder)
                .with_commands(|commands, _| {
                    commands.add::<Report>();
                })
                .with_schedule(move |schedule, _| {
                    schedule.command(line).blocking();
                })
        })
    };
    for line in ["schedule:report 'two words'", "report-alias 'two words'"] {
        let mut app = build(line)?;
        app.travel_to(date("2024-01-01T00:30:00Z"));
        app.artisan(["schedule:run"])
            .await
            .assert_successful()
            .expects_output("scheduled two words");
    }
    for line in ["schedule:repo abbreviated", "report-ali abbreviated"] {
        let mut app = build(line)?;
        let result = app.artisan(["schedule:list", "--json"]).await;
        assert_ne!(result.status, 0);
        assert!(
            result.stderr.contains("请使用完整命令名或别名"),
            "{}",
            result.stderr
        );
    }

    // 同一个五段 cron 不能让不同的秒级频率共用防重叠锁。
    let mut schedule = schedule::Schedule::default();
    let command = "schedule:report daily";
    let key = |schedule: &mut schedule::Schedule, seconds| {
        schedule
            .command(command)
            .every_seconds(seconds)
            .unwrap()
            .without_overlapping()
            .schedule_id()
    };
    let five = key(&mut schedule, 5);
    assert_ne!(five, key(&mut schedule, 10));
    assert_eq!(five, key(&mut schedule::Schedule::default(), 5));
    Ok(())
}

#[tokio::test]
async fn scheduled_command_line_and_literal_arguments_reach_artisan() -> TestResult {
    use openrust::console::AsyncCommandCallback;

    let mut app = TestApp::create(|builder| {
        configure(builder)
            .with_artisan_commands(|artisan| {
                artisan.command_with(
                    "fixture:literal {quoted} {dollar} {hash} {empty} {last}",
                    AsyncCommandCallback::new(|_, input, output| {
                        Box::pin(async move {
                            let actual = ["quoted", "dollar", "hash", "empty", "last"]
                                .map(|name| input.argument(name).unwrap());
                            assert_eq!(
                                actual,
                                [
                                    json!("a b"),
                                    json!("$HOME"),
                                    json!("#tag"),
                                    json!(""),
                                    json!("two words;still literal")
                                ]
                            );
                            output.stdout.push_str("received five arguments\n");
                            Ok(0)
                        })
                    }),
                )?;
                Ok(())
            })
            .with_schedule(|schedule, _| {
                schedule
                    .command("  fixture:literal 'a b' '$HOME' '#tag' # comment ")
                    .args(["", "two words;still literal"]);
            })
    })?;
    app.travel_to(date("2024-01-01T00:30:00Z"));
    app.artisan(["schedule:run"])
        .await
        .assert_successful()
        .expects_output("received five arguments");

    for (line, diagnostic) in [
        (" # comment", "调度命令名不能为空"),
        ("fixture:literal 'unfinished", "未闭合"),
        ("fixture:undefined", "fixture:undefined"),
        ("schedule:run", "不能调用调度命令"),
    ] {
        let mut invalid = TestApp::create(|builder| {
            configure(builder).with_schedule(move |schedule, _| {
                schedule.command(line);
            })
        })?;
        let result = invalid.artisan(["schedule:list", "--json"]).await;
        assert_ne!(result.status, 0);
        assert!(result.stderr.contains(diagnostic), "{}", result.stderr);
    }

    let mut invalid = TestApp::create(|builder| {
        configure(builder).with_schedule(|schedule, _| {
            schedule.shell("echo example").args(["unexpected"]);
        })
    })?;
    let result = invalid.artisan(["schedule:list", "--json"]).await;
    assert_ne!(result.status, 0);
    assert!(result.stderr.contains("可以追加参数"));
    Ok(())
}

#[tokio::test]
async fn typed_schedule_callbacks_resolve_services_and_configuration() -> TestResult {
    use std::sync::{Arc, Mutex};

    use openrust::{
        config::{ConfigSection, Section},
        container::Inject,
    };

    #[derive(serde::Deserialize)]
    struct SchedulingConfig {
        schedule_timezone: String,
    }

    impl ConfigSection for SchedulingConfig {
        const KEY: &'static str = "app";
    }

    #[derive(Default)]
    struct Runs(Mutex<Vec<String>>);

    async fn record(runs: Inject<Runs>, config: Section<SchedulingConfig>) -> openrust::Result<()> {
        runs.0
            .lock()
            .unwrap()
            .push(config.schedule_timezone.clone());
        Ok(())
    }

    let runs = Arc::new(Runs::default());
    let create = |enabled| {
        TestApp::create(|builder| {
            let builder = configure(builder).with_schedule(|schedule, _| {
                schedule.call(record).every_minute();
                schedule.command("list --secret=private-argument").hourly();
                schedule.call(|| async {}).name("heartbeat").every_minute();
            });
            if enabled {
                let runs = runs.clone();
                builder.with_services(move |registrar| {
                    registrar.instance_as(runs.clone());
                })
            } else {
                builder
            }
        })
    };

    let mut app = create(true)?;
    app.travel_to(date("2024-01-01T00:30:00Z"));
    let listed = app.artisan(["schedule:list", "--json"]).await;
    listed.assert_successful();
    assert!(listed.stdout.contains("::record"));
    assert!(listed.stdout.contains("heartbeat"));
    let status = app.artisan(["schedule:list", "--status-json"]).await;
    status.assert_successful();
    let metadata: serde_json::Value = serde_json::from_str(&status.stdout).unwrap();
    assert_eq!(metadata["paused"], false);
    let tasks = metadata["tasks"].as_array().unwrap();
    assert!(tasks.iter().any(|task| task["name"] == "heartbeat"));
    assert!(tasks.iter().all(|task| task.get("command").is_none()));
    assert!(!status.stdout.contains("::record"));
    assert!(!status.stdout.contains("private-argument"));
    assert!(runs.0.lock().unwrap().is_empty());
    app.artisan(["schedule:run"]).await.assert_successful();
    app.artisan(["schedule:run"]).await.assert_successful();
    assert_eq!(*runs.0.lock().unwrap(), ["Asia/Tokyo", "Asia/Tokyo"]);

    let mut missing = create(false)?;
    let rejected = missing.artisan(["schedule:list", "--json"]).await;
    assert_ne!(rejected.status, 0);
    assert!(rejected.stderr.contains("::Runs"), "{}", rejected.stderr);
    Ok(())
}

#[schedule::tasks]
fn declared_clock_tasks(schedule: &mut schedule::Schedule, config: &dyn Repository) {
    let zone = config.string("app.schedule_timezone").unwrap();
    schedule
        .call_with_output(move |_, output| {
            let zone = zone.clone();
            Box::pin(async move {
                output.stdout.push_str(&format!("configured: {zone}\n"));
                Ok(())
            })
        })
        .name("configured-task")
        .every_minute();
}

#[tokio::test]
async fn typed_task_hooks_keep_the_task_outcome_and_continue_after_hook_errors() -> TestResult {
    use std::sync::{Arc, Mutex};

    use futures_util::TryStreamExt as _;
    use openrust::{
        console::AsyncCommandCallback, container::Inject, event::Event, schedule::TaskResult,
    };

    #[derive(Default)]
    struct Calls(Mutex<Vec<&'static str>>);

    async fn before(calls: Inject<Calls>) -> openrust::Result<()> {
        calls.0.lock().unwrap().push("before");
        Err(openrust::fail("stopped by before hook"))
    }

    async fn blocked() {
        panic!("blocked action ran");
    }

    async fn panicked() {
        panic!("scheduled action panicked");
    }

    async fn unexpected_failure(_: Event<TaskResult>) {
        panic!("outcome changed");
    }

    async fn after(result: Event<TaskResult>, calls: Inject<Calls>) {
        assert_eq!(result.task.name, "blocked");
        assert_eq!(result.exit_code, None);
        assert!(
            result
                .error
                .as_ref()
                .unwrap()
                .to_string()
                .contains("stopped by before hook")
        );
        calls.0.lock().unwrap().push("after");
    }

    let calls = Arc::new(Calls::default());
    let bound_calls = calls.clone();
    let mut app = TestApp::create(|builder| {
        configure(builder)
            .with_services(move |registrar| {
                registrar.instance_as(bound_calls);
            })
            .with_artisan_commands(|artisan| {
                artisan.command_with(
                    "schedule:probe {label}",
                    AsyncCommandCallback::new(|_, _, output| {
                        Box::pin(async move {
                            output.stdout.push_str("payload\n");
                            Ok(7)
                        })
                    }),
                )?;
                Ok(())
            })
            .with_schedule(|schedule, _| {
                schedule
                    .call(blocked)
                    .name("blocked")
                    .blocking()
                    .before(before)
                    .after(after)
                    .on_failure(|_: Event<TaskResult>, calls: Inject<Calls>| async move {
                        calls.0.lock().unwrap().push("failure");
                    });

                schedule
                    .command_args("schedule:probe", ["label".into()])
                    .name("command-result")
                    .blocking()
                    .send_output_to("result.txt")
                    .after(|_: Event<TaskResult>| async {
                        Err(openrust::fail("completion hook rejected"))
                    })
                    .on_failure(
                        |result: Event<TaskResult>, calls: Inject<Calls>| async move {
                            assert_eq!(result.exit_code, Some(7));
                            assert_eq!(result.task.command.as_deref(), Some("schedule:probe"));
                            assert_eq!(result.task.arguments, ["label"]);
                            assert!(!result.succeeded());
                            let output = result.output.as_ref().unwrap();
                            assert_eq!(output.text().await.unwrap(), "payload\n");
                            assert_eq!(output.bytes().await.unwrap(), b"payload\n");
                            let chunks = output
                                .stream()
                                .await
                                .unwrap()
                                .try_collect::<Vec<_>>()
                                .await
                                .unwrap();
                            assert_eq!(
                                chunks
                                    .iter()
                                    .flat_map(|chunk| chunk.iter().copied())
                                    .collect::<Vec<_>>(),
                                b"payload\n"
                            );
                            calls.0.lock().unwrap().push("command failure");
                        },
                    );

                schedule.call(panicked).name("panic").blocking().on_failure(
                    |result: Event<TaskResult>, calls: Inject<Calls>| async move {
                        assert_eq!(result.exit_code, None);
                        assert!(
                            result
                                .error
                                .as_ref()
                                .unwrap()
                                .to_string()
                                .contains("scheduled action panicked")
                        );
                        calls.0.lock().unwrap().push("panic");
                    },
                );

                schedule
                    .call(|| async {})
                    .name("ok")
                    .after(|_: Event<TaskResult>| async { Err(openrust::fail("after error")) })
                    .on_success(
                        |result: Event<TaskResult>, calls: Inject<Calls>| async move {
                            assert!(result.succeeded());
                            assert!(result.output.is_none());
                            calls.0.lock().unwrap().push("success");
                        },
                    )
                    .on_failure(unexpected_failure);
            })
    })?;

    app.travel_to(date("2024-01-01T00:30:00Z"));
    let command = app.artisan(["schedule:run"]).await;
    command.assert_exit_code(1);
    assert!(command.stderr.contains("stopped by before hook"));
    assert!(command.stderr.contains("Artisan exited with status 7"));
    assert!(command.stderr.contains("after error"));
    assert_eq!(
        *calls.0.lock().unwrap(),
        [
            "before",
            "after",
            "failure",
            "command failure",
            "panic",
            "success"
        ]
    );
    Ok(())
}

#[schedule::tasks]
fn declared_static_tasks(schedule: &mut schedule::Schedule) {
    schedule
        .call_with_output(|_, output| {
            Box::pin(async move {
                output.stdout.push_str("static task ran\n");
                Ok(())
            })
        })
        .name("static-task")
        .every_minute();
}

#[schedule::tasks]
#[cfg(any())]
fn unavailable_task(_: &mut schedule::Schedule) {
    compile_error!("禁用的调度模块不应编译");
}

struct PackageSchedule;

impl ServiceProvider for PackageSchedule {
    fn register<'a>(&'a mut self, app: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(app.register_services(|registrar| {
            let zone = registrar.config().string("app.schedule_timezone").unwrap();
            registrar
                .schedule()
                .call_with_output(move |_, output| {
                    let zone = zone.clone();
                    Box::pin(async move {
                        output.stdout.push_str(&format!("provider: {zone}\n"));
                        Ok(())
                    })
                })
                .name("provider-task")
                .every_minute();
        }))
    }
}

#[tokio::test]
async fn artisan_discovers_tasks_in_selected_crates_once_per_application() -> TestResult {
    let mut app = TestApp::create(|builder| {
        configure(builder)
            .with_providers(vec![Box::new(PackageSchedule)])
            .discover_services(env!("CARGO_CRATE_NAME"))
            .discover_services(env!("CARGO_CRATE_NAME"))
            .with_schedule(move |schedule, config| {
                let zone = config.string("app.schedule_timezone").unwrap();
                schedule
                    .call_with_output(move |_, output| {
                        let zone = zone.clone();
                        Box::pin(async move {
                            output.stdout.push_str(&format!("builder: {zone}\n"));
                            Ok(())
                        })
                    })
                    .name("builder-task")
                    .every_minute();
            })
            .with_schedule_fallible(|schedule| {
                schedule
                    .call_with_output(|_, _| Box::pin(async { Ok(()) }))
                    .name("explicit-task")
                    .every_minute();
                Ok(())
            })
    })?;
    let listed = app.artisan(["schedule:list", "--json"]).await;
    listed.assert_successful();
    let tasks: Value = serde_json::from_str(&listed.stdout)?;
    let descriptions: Vec<_> = tasks
        .as_array()
        .unwrap()
        .iter()
        .map(|task| task["description"].as_str().unwrap())
        .collect();
    assert_eq!(
        descriptions,
        [
            "provider-task",
            "configured-task",
            "static-task",
            "builder-task",
            "explicit-task",
        ]
    );

    let run = app.artisan(["schedule:run"]).await;
    run.assert_successful();
    assert_eq!(run.stdout.matches("configured: Asia/Tokyo").count(), 1);
    assert_eq!(run.stdout.matches("static task ran").count(), 1);
    let lines: Vec<_> = run
        .stdout
        .lines()
        .filter(|line| line.contains("Asia/Tokyo") || *line == "static task ran")
        .collect();
    assert_eq!(
        lines,
        [
            "provider: Asia/Tokyo",
            "configured: Asia/Tokyo",
            "static task ran",
            "builder: Asia/Tokyo",
        ]
    );

    let mut unrelated =
        TestApp::create(|builder| configure(builder).discover_services("other_crate"))?;
    let listed = unrelated.artisan(["schedule:list", "--json"]).await;
    listed.assert_successful();
    assert_eq!(serde_json::from_str::<Value>(&listed.stdout)?, json!([]));
    Ok(())
}

fn date(value: &str) -> Date {
    let time = value.parse::<Timestamp>().unwrap();
    Date::from_utc(time, DateTimezone::UTC)
}

fn configure(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder.with_config(|_, _| {
        Ok([
            (
                "app".into(),
                serde_json::json!({"env": "testing", "schedule_timezone": "Asia/Tokyo"}),
            ),
            (
                "cache".into(),
                serde_json::json!({"default": "array", "stores": {"array": {"driver": "array"}}}),
            ),
        ]
        .into())
    })
}

fn daily(schedule: &mut openrust::console::scheduling::Schedule) -> Result<(), ConsoleError> {
    schedule
        .call_with_output(|_, output| {
            Box::pin(async move {
                output.stdout.push_str("clock task ran\n");
                Ok(())
            })
        })
        .name("Clock task")
        .daily_at("09:30")?;
    Ok(())
}

fn register(_: &mut Artisan) -> Result<(), ConsoleError> {
    Schedule::configure(daily)
}

#[tokio::test]
async fn manual_schedule_requires_opt_in_and_obeys_environment_and_pause() -> TestResult {
    fn commands(_: &mut Artisan) -> Result<(), ConsoleError> {
        Schedule::configure(|s| {
            daily(s)?;
            s.call_with_output(|_, out| {
                Box::pin(async move {
                    out.stdout.push_str("manual fixture ran\n");
                    Ok(())
                })
            })
            .name("allowed")
            .allow_manual_run();
            s.call_with_output(|_, _| Box::pin(async { panic!("不应跨环境执行") }))
                .name("blocked")
                .environments(["production"])
                .allow_manual_run();
            Ok(())
        })
    }
    let mut app = TestApp::create(|builder| configure(builder).with_artisan_commands(commands))?;
    let list = app.artisan(["schedule:list", "--status-json"]).await;
    let data: Value = serde_json::from_str(&list.stdout)?;
    let arg = |name: &str| {
        format!(
            "--manual-id={}",
            data["tasks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|t| t["name"] == name)
                .unwrap()["id"]
                .as_str()
                .unwrap()
        )
    };
    app.artisan(["schedule:run", &arg("Clock task")])
        .await
        .assert_exit_code(2);
    app.artisan(["schedule:run", &arg("blocked")])
        .await
        .assert_exit_code(3);
    let ran = app.artisan(["schedule:run", &arg("allowed")]).await;
    ran.assert_successful();
    assert!(ran.stdout.contains("manual fixture ran"));
    app.artisan(["schedule:pause"]).await.assert_successful();
    app.artisan(["schedule:run", &arg("allowed")])
        .await
        .assert_exit_code(3);
    Ok(())
}

fn custom(_: &mut Artisan) -> Result<(), ConsoleError> {
    Schedule::configure(|schedule| {
        schedule.use_clock(|| UNIX_EPOCH + Duration::from_secs(30 * 60));
        daily(schedule)
    })
}

fn repeating(_: &mut Artisan) -> Result<(), ConsoleError> {
    Schedule::configure(|schedule| {
        schedule
            .call_with_output(|_, output| {
                Box::pin(async move {
                    output.stdout.push_str("tick\n");
                    Ok(())
                })
            })
            .name("Clock repeat")
            .every_second();
        schedule
            .call_with_output(|_, _| Box::pin(async { Ok(()) }))
            .name("Five-second repeat")
            .every_five_seconds();
        Ok(())
    })
}

#[test]
fn artisan_and_scheduled_tasks_expose_span_names_and_results() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "console_span_subscriber_fixture"])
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
async fn console_span_subscriber_fixture() -> TestResult {
    use openrust::console::AsyncCommandCallback;
    use std::{
        collections::BTreeMap,
        fmt::Debug,
        sync::{Arc, Mutex},
    };
    use tracing::{
        Event, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Default)]
    struct Fields(BTreeMap<&'static str, String>);

    impl Visit for Fields {
        fn record_str(&mut self, field: &Field, value: &str) {
            self.0.insert(field.name(), value.to_owned());
        }

        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0.insert(field.name(), format!("{value:?}"));
        }
    }

    #[derive(Clone, Default)]
    struct Collector(Arc<Mutex<Vec<Fields>>>);

    impl Subscriber for Collector {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }

        fn new_span(&self, attributes: &Attributes<'_>) -> Id {
            let mut fields = Fields::default();
            attributes.record(&mut fields);
            let mut spans = self.0.lock().unwrap();
            spans.push(fields);
            Id::from_u64(spans.len() as u64)
        }

        fn record(&self, span: &Id, values: &Record<'_>) {
            values.record(&mut self.0.lock().unwrap()[span.into_u64() as usize - 1]);
        }

        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &Event<'_>) {}
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    fn register_traced_commands(artisan: &mut Artisan) -> Result<(), ConsoleError> {
        artisan.command_with(
            "span:parent",
            AsyncCommandCallback::new(|_, input, output| {
                Box::pin(async move {
                    let current = || {
                        let context = openrust::context::Context::current().unwrap();
                        openrust::console::command_span(&context).id().unwrap()
                    };
                    let parent = current();
                    let mut io = input.io(output);
                    let code = io
                        .call("span:child", &[parent.into_u64().to_string().into()])
                        .await?;
                    assert_eq!(code, 23);
                    assert_eq!(current(), parent);
                    assert_eq!(io.call("span:daemon", &[]).await?, 0);
                    assert_eq!(current(), parent);
                    Ok(0)
                })
            }),
        )?;
        artisan.command_with(
            "span:child {parent}",
            AsyncCommandCallback::new(|_, input, _| {
                Box::pin(async move {
                    let parent = input.argument("parent").unwrap();
                    tokio::task::yield_now().await;
                    let context = openrust::context::Context::current().unwrap();
                    let child = openrust::console::command_span(&context).id().unwrap();
                    assert_ne!(parent.as_str().unwrap(), child.into_u64().to_string());
                    Ok(23)
                })
            }),
        )?;
        artisan
            .command("span:daemon", |output| {
                let context = openrust::context::Context::current().unwrap();
                assert!(openrust::console::command_span(&context).is_disabled());
                output.stdout.push_str("daemon ran\n")
            })?
            .long_running();
        artisan.command("span:pass {token}", |output| {
            let context = openrust::context::Context::current().unwrap();
            let span = openrust::console::command_span(&context);
            assert_eq!(span.metadata().unwrap().name(), "command");
            output.stdout.push_str("command ran\n");
        })?;
        artisan.command_with(
            "span:fail",
            AsyncCommandCallback::new(|_, _, _| {
                Box::pin(async {
                    let context = openrust::context::Context::current().unwrap();
                    let expected = openrust::console::command_span(&context).id().unwrap();
                    context
                        .scope(async {
                            tokio::task::yield_now().await;
                            let restored = openrust::context::Context::current().unwrap();
                            assert_eq!(
                                openrust::console::command_span(&restored).id(),
                                Some(expected)
                            );
                        })
                        .await;
                    Ok(23)
                })
            }),
        )?;
        Schedule::configure(|schedule| {
            schedule.command_args("span:pass", ["private-argument".into()]);
            schedule.command_args("span:fail", []).name("selected task");
            schedule
                .call_with_output(|_, _| {
                    Box::pin(async { Err(ConsoleError::new("private-error")) })
                })
                .name("failing callback");
            schedule
                .call_with_output(|_, _| Box::pin(async { panic!("跳过的任务不应执行") }))
                .name("skipped task")
                .when_app(|_| false);
            Ok(())
        })
    }

    let spans = Collector::default();
    tracing::subscriber::set_global_default(spans.clone()).unwrap();
    let mut app = TestApp::create(|builder| {
        configure(builder)
            .with_artisan_commands(register_traced_commands)
            .with_route_files(
                openrust::foundation::configuration::Routing::default().commands(|| {
                    openrust::support::facades::Artisan::command("span:facade-daemon", |output| {
                        output.stdout.push_str("facade daemon ran\n")
                    })?
                    .long_running()
                }),
            )
    })?;
    app.travel_to(date("2024-01-01T00:30:04Z"));
    app.artisan(["span:pass", "private-argument"])
        .await
        .assert_successful();
    app.artisan(["span:fail"]).await.assert_exit_code(23);
    app.artisan(["span:parent"]).await.assert_successful();
    app.artisan(["span:daemon"])
        .await
        .assert_successful()
        .expects_output("daemon ran");
    app.artisan(["span:facade-daemon"])
        .await
        .assert_successful()
        .expects_output("facade daemon ran");
    app.artisan(["schedule:run"])
        .await
        .assert_exit_code(1)
        .expects_output("command ran");
    app.artisan(["schedule:test", "--name=span:fail"])
        .await
        .assert_successful();

    let spans = spans.0.lock().unwrap();
    for (op, name, exit, error, count) in [
        ("console.command", "span:pass", Some("0"), None, 2),
        ("console.command", "span:fail", Some("23"), Some("ERROR"), 3),
        ("console.command", "span:parent", Some("0"), None, 1),
        (
            "console.command",
            "span:child",
            Some("23"),
            Some("ERROR"),
            1,
        ),
        ("console.command", "span:daemon", None, None, 0),
        ("console.command", "span:facade-daemon", None, None, 0),
        (
            "console.command",
            "schedule:run",
            Some("1"),
            Some("ERROR"),
            1,
        ),
        ("console.command", "schedule:test", Some("0"), None, 1),
        ("schedule.task", "span:pass", None, None, 1),
        ("schedule.task", "selected task", None, Some("ERROR"), 2),
        ("schedule.task", "failing callback", None, Some("ERROR"), 1),
        ("schedule.task", "skipped task", None, None, 0),
    ] {
        let matched: Vec<_> = spans
            .iter()
            .map(|span| &span.0)
            .filter(|fields| {
                fields.get("sentry.op").is_some_and(|value| value == op)
                    && fields.get("sentry.name").is_some_and(|value| value == name)
            })
            .collect();
        assert_eq!(matched.len(), count, "{op} {name}");
        for fields in matched {
            assert_eq!(fields.get("process.exit.code").map(String::as_str), exit);
            assert_eq!(fields.get("otel.status_code").map(String::as_str), error);
            assert!(fields.values().all(|value| !value.contains("private-")));
        }
    }
    Ok(())
}

#[tokio::test]
async fn schedule_commands_read_each_fixtures_clock_and_timezone() -> TestResult {
    let mut first = TestApp::create(|builder| configure(builder).with_artisan_commands(register))?;
    let mut second = TestApp::create(|builder| configure(builder).with_artisan_commands(register))?;
    first.travel_to(date("2024-01-01T00:30:04Z"));
    second.travel_to(date("1969-12-31T00:31:04Z"));

    let (left, right) = tokio::join!(
        first.artisan(["schedule:run"]),
        second.artisan(["schedule:run"])
    );
    left.assert_successful().expects_output("clock task ran");
    right.assert_successful();
    assert!(!right.stdout.contains("clock task ran"));
    let list = second
        .artisan(["schedule:list", "--timezone=Asia/Tokyo", "-v"])
        .await;
    list.assert_successful();
    assert!(
        list.stdout.contains("1970-01-01 09:30:00 +09:00"),
        "{}",
        list.stdout
    );

    first
        .travel_to_for(date("2030-01-02T00:31:04Z"), async |fixture, _| {
            let command = fixture.artisan(["schedule:run"]).await;
            command.assert_successful();
            assert!(!command.stdout.contains("clock task ran"));
            Ok(())
        })
        .await?;
    first
        .artisan(["schedule:run"])
        .await
        .assert_successful()
        .expects_output("clock task ran");
    Ok(())
}

#[tokio::test]
async fn explicit_scheduler_clock_takes_precedence_over_the_fixture_clock() -> TestResult {
    let mut app = TestApp::create(|builder| configure(builder).with_artisan_commands(custom))?;
    app.travel_to(date("2024-01-01T00:31:04Z"));
    app.artisan(["schedule:run"])
        .await
        .assert_successful()
        .expects_output("clock task ran");
    let list = app
        .artisan(["schedule:list", "--timezone=Asia/Tokyo", "-v"])
        .await;
    list.assert_successful();
    assert!(
        list.stdout.contains("1970-01-02 09:30:00 +09:00"),
        "{}",
        list.stdout
    );
    Ok(())
}

#[tokio::test]
async fn sub_minute_tasks_keep_the_elapsed_time_deadline() -> TestResult {
    let mut app = TestApp::create(|builder| configure(builder).with_artisan_commands(repeating))?;
    for (at, task, next) in [
        (
            "1969-12-31T23:59:59.900Z",
            "Clock repeat",
            "1970-01-01 09:00:00 +09:00",
        ),
        (
            "2024-01-01T00:30:14.125Z",
            "Clock repeat",
            "2024-01-01 09:30:15 +09:00",
        ),
        (
            "2024-01-01T00:30:55.000Z",
            "Five-second repeat",
            "2024-01-01 09:31:00 +09:00",
        ),
        (
            "2024-01-01T00:30:59.900Z",
            "Clock repeat",
            "2024-01-01 09:31:00 +09:00",
        ),
    ] {
        app.travel_to(date(at));
        let listing = app
            .artisan(["schedule:list", "--timezone=Asia/Tokyo", "-v"])
            .await;
        listing.assert_successful();
        assert!(
            listing
                .stdout
                .lines()
                .any(|line| line.contains(task) && line.ends_with(next)),
            "{}",
            listing.stdout
        );
    }
    app.travel_to(date("2024-01-01T00:30:59.900Z"));
    let result =
        tokio::time::timeout(Duration::from_secs(2), app.artisan(["schedule:run"])).await?;
    result.assert_successful().expects_output("tick");
    assert_eq!(
        result.stdout.lines().filter(|line| *line == "tick").count(),
        1
    );
    Ok(())
}

const CONVERSIONS: &[(&str, &str, &[&str])] = &[
    ("* * * * *", "Asia/Kathmandu", &["* * * * *"]),
    ("0 */2 * * *", "Asia/Tokyo", &["0 1-23/2 * * *"]),
    (
        "15,45 8 * * *",
        "Asia/Kolkata",
        &["45 2 * * *", "15 3 * * *"],
    ),
    ("0 8 * * 1-5", "Asia/Tokyo", &["0 23 * * 0-4"]),
    ("0 1 1 1 *", "Asia/Tokyo", &["0 16 31 12 *"]),
    ("0 1 1 3 *", "Asia/Tokyo", &["0 1 1 3 *"]),
    (
        "0 0 1 1-12/3 *",
        "Asia/Tokyo",
        &["0 15 31 3,12 *", "0 15 30 6,9 *"],
    ),
    ("0 8 * * MON-FRI", "Asia/Tokyo", &["0 8 * * MON-FRI"]),
    ("0 1 1 3 1", "Asia/Tokyo", &["0 1 1 3 1"]),
    ("0 8 L * *", "Asia/Tokyo", &["0 8 L * *"]),
    ("0 1 29 2 *", "Asia/Tokyo", &["0 1 29 2 *"]),
    (
        "0 1 * 1 *",
        "Asia/Tokyo",
        &["0 16 31 12 *", "0 16 1-30 1 *"],
    ),
    ("0 0 30 10 *", "Europe/London", &["0 0 30 10 *"]),
    ("0 0 30 6 *", "Europe/London", &["0 23 29 6 *"]),
];

fn list_json(_: &mut Artisan) -> Result<(), ConsoleError> {
    Schedule::configure(|schedule| {
        for (index, (cron, timezone, _)) in CONVERSIONS.iter().enumerate() {
            let event = schedule
                .command_args(format!("fixture:{index}"), [])
                .cron(cron)?
                .timezone(Date::timezone(timezone).unwrap())
                .environments(["production"]);
            if index == 0 {
                event.on_one_server();
            }
        }
        schedule
            .call_with_output(|_, _| Box::pin(async { Ok(()) }))
            .every_five_seconds();
        Ok(())
    })
}

fn relative_list(_: &mut Artisan) -> Result<(), ConsoleError> {
    Schedule::configure(|schedule| {
        for (name, cron) in [
            ("fixture:february", "0 0 28 2 *"),
            ("fixture:march", "0 0 1 3 *"),
        ] {
            schedule
                .command_args(name, [])
                .cron(cron)?
                .timezone(jiff::tz::TimeZone::UTC);
        }
        Ok(())
    })
}

#[tokio::test]
async fn schedule_list_json_shifts_cron_and_keeps_reference_metadata() -> TestResult {
    let mut app = TestApp::create(|builder| configure(builder).with_artisan_commands(list_json))?;
    app.travel_to(date("2023-10-29T00:00:00Z"));
    let reply = app
        .artisan([
            "schedule:list",
            "--json",
            "--next",
            "--environment=production",
        ])
        .await;
    reply.assert_successful();
    let entries: Vec<Value> = serde_json::from_str(&reply.stdout)?;
    let callback = &entries[0];
    let location = callback["command"].as_str().unwrap();
    assert!(location.starts_with("Closure at: ") && location.contains("schedule_clock.rs:"));
    assert_eq!(callback["next_due_date"], "2023-10-29 00:00:05 +00:00");
    assert_eq!(callback["next_due_date_human"], "5 seconds from now");
    assert_eq!(callback["repeat_seconds"], 5);
    assert_eq!(callback["on_one_server"], false);
    assert_eq!(callback["description"], Value::Null);
    assert_eq!(callback["environments"], json!([]));
    assert_eq!(callback["has_mutex"], false);
    for (index, (_, _, expressions)) in CONVERSIONS.iter().enumerate() {
        let command = format!("./artisan fixture:{index}");
        let matched: Vec<_> = entries
            .iter()
            .filter(|row| row["command"] == command)
            .collect();
        assert_eq!(matched.len(), expressions.len(), "{command}");
        for (row, expression) in matched.into_iter().zip(*expressions) {
            assert_eq!(row["expression"], *expression, "{command}");
            assert_eq!(row["timezone"], "UTC");
            assert_eq!(row["environments"], json!(["production"]));
            assert_eq!(row["repeat_seconds"], Value::Null);
            assert_eq!(row["on_one_server"], index == 0);
        }
    }
    let filtered = app
        .artisan(["schedule:list", "--json", "--environment=local"])
        .await;
    filtered.assert_successful();
    let entries: Vec<Value> = serde_json::from_str(&filtered.stdout)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0]["command"], callback["command"]);

    let empty = TestApp::create(configure)?
        .artisan(["schedule:list", "--json"])
        .await;
    empty.assert_successful();
    assert_eq!(empty.stdout, "[]\n");
    Ok(())
}

#[tokio::test]
async fn schedule_list_json_uses_complete_calendar_units_for_relative_dates() -> TestResult {
    let mut app =
        TestApp::create(|builder| configure(builder).with_artisan_commands(relative_list))?;
    app.travel_to(date("2023-01-31T00:00:00Z"));
    let reply = app.artisan(["schedule:list", "--json"]).await;
    reply.assert_successful();
    let entries: Vec<Value> = serde_json::from_str(&reply.stdout)?;
    assert_eq!(entries[0]["next_due_date_human"], "4 weeks from now");
    assert_eq!(entries[1]["next_due_date_human"], "1 month from now");
    Ok(())
}
