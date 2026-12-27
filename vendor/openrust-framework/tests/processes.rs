use openrust::process::{Command, Error, Factory};
use openrust::time::ToSpan;

#[cfg(unix)]
#[tokio::test]
async fn booted_hook_awaits_native_process_in_application_root() {
    use openrust::{process, testing::TestApp};
    use std::sync::{Arc, Mutex};

    let observed = Arc::new(Mutex::new(Vec::new()));
    let first = observed.clone();
    let second = observed.clone();
    let mut app = TestApp::create(|builder| {
        builder
            .booted(move |_| async move {
                let result = process::run(["cat", "VERSION"])
                    .await?
                    .ensure_successful()?;
                first.lock().unwrap().push(result.output().into_owned());
                Ok::<_, openrust::Error>(())
            })
            .booted(move |_| async move {
                second.lock().unwrap().push("second".into());
            })
    })
    .unwrap();
    std::fs::write(app.root().join("VERSION"), "1.2.3").unwrap();
    app.boot().await.unwrap();
    app.boot().await.unwrap();
    assert_eq!(*observed.lock().unwrap(), ["1.2.3", "second"]);
}

#[tokio::test]
async fn native_process_fake_is_visible_to_http_consumers_only_in_its_application() {
    use openrust::{
        foundation::configuration::Routing, process, support::facades::Route, testing::TestApp,
    };

    fn app() -> TestApp {
        TestApp::create(|builder| {
            builder.with_route_files(Routing::default().routes(|| {
                Route::get("/process-report", || async {
                    let result = process::run(["report", "status"]).await?;
                    Ok::<_, openrust::Error>(result.output().into_owned())
                })?;
                Ok(())
            }))
        })
        .unwrap()
    }

    let mut left = app();
    let mut right = app();
    left.boot().await.unwrap();
    right.boot().await.unwrap();
    let left_fake = left
        .app()
        .scope(async {
            process::fake()
                .with("report *", "left")
                .prevent_stray_processes()
        })
        .await;
    let right_fake = right
        .app()
        .scope(async {
            process::fake()
                .with("report *", "right")
                .prevent_stray_processes()
        })
        .await;

    let (left_response, right_response) =
        tokio::join!(left.get("/process-report"), right.get("/process-report"));
    let left_response = left_response.unwrap();
    let right_response = right_response.unwrap();
    left_response.assert_ok();
    right_response.assert_ok();
    assert_eq!(left_response.text(), "left");
    assert_eq!(right_response.text(), "right");
    left_fake.assert_ran_times("report status", 1);
    right_fake.assert_ran_times("report status", 1);
}

#[cfg(unix)]
#[tokio::test]
async fn native_process_wait_does_not_wait_for_background_descendants() {
    use openrust::{process::Process, stream::StreamExt, testing::TestApp};
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let started = std::time::Instant::now();
            let result = Process::shell("sleep 5 & printf started")
                .run()
                .await
                .unwrap();
            assert!(started.elapsed() < std::time::Duration::from_secs(2));
            assert_eq!(result.output(), "started");
            let mut running = Process::shell("(sleep 1; printf late) & printf early")
                .start()
                .unwrap();
            let mut chunks = running.chunks();
            let mut output = Vec::new();
            while let Some(chunk) = chunks.next().await {
                output.extend_from_slice(chunk.bytes());
            }
            assert_eq!(output, b"early");
            assert!(running.wait().await.unwrap().successful());
        })
        .await;
}

#[cfg(unix)]
#[test]
fn native_process_logs_only_program_and_exit_status() {
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "native_process_log_subscriber_fixture",
            "--ignored",
            "--nocapture",
        ])
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "由原生进程日志测试在独立 tracing 注册表中启动"]
async fn native_process_log_subscriber_fixture() {
    use openrust::{process, testing::TestApp};
    use std::{
        fmt::Debug,
        sync::{Arc, Mutex},
    };
    use tracing::{
        Event, Metadata, Subscriber,
        field::{Field, Visit},
        span::{Attributes, Id, Record},
    };

    #[derive(Clone, Default)]
    struct Capture(Arc<Mutex<Vec<String>>>);
    impl Visit for Capture {
        fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
            self.0
                .lock()
                .unwrap()
                .push(format!("{}={value:?}", field.name()));
        }
    }
    impl Subscriber for Capture {
        fn enabled(&self, _: &Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &Attributes<'_>) -> Id {
            Id::from_u64(1)
        }
        fn record(&self, _: &Id, _: &Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, event: &Event<'_>) {
            if event
                .metadata()
                .target()
                .contains("process::invoked_process")
            {
                event.record(&mut self.clone());
            }
        }
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    let capture = Capture::default();
    let _guard = tracing::subscriber::set_default(capture.clone());
    app.app()
        .scope(async {
            let result = process::run(["sh", "-c", "exit 3", "private-argument"])
                .await
                .unwrap();
            assert_eq!(result.exit_code(), Some(3));
        })
        .await;
    let values = capture.0.lock().unwrap().join(" ");
    assert!(values.contains("Process finished"), "{values}");
    assert!(values.contains("program=sh"), "{values}");
    assert!(values.contains("exit_code=3"), "{values}");
    assert!(!values.contains("private-argument"), "{values}");
}

#[tokio::test]
async fn native_process_errors_retain_consumer_call_locations() {
    use openrust::{
        process::{self, Process, ProcessTimedOut},
        testing::TestApp,
    };
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let _fake = process::fake()
                .with(
                    "missing",
                    process::result().failed_to_start(std::io::ErrorKind::NotFound),
                )
                .with("slow", process::result().timed_out());
            let location = |error: &openrust::Error| {
                let location = error.location().unwrap();
                (location.file(), location.line())
            };
            let line = line!() + 1;
            let error = Process::new(["missing"]).start().unwrap_err();
            assert_eq!(location(&error), (file!(), line));
            let line = line!() + 1;
            let pending = process::run(["missing"]);
            assert_eq!(location(&pending.await.unwrap_err()), (file!(), line));
            let line = line!() + 1;
            let pending = Process::new(["slow"]).run();
            let error = pending.await.unwrap_err();
            assert!(error.is::<ProcessTimedOut>());
            assert_eq!(location(&error), (file!(), line));
            let running = Process::new(["slow"]).start().unwrap();
            let line = line!() + 1;
            let pending = running.wait();
            assert_eq!(location(&pending.await.unwrap_err()), (file!(), line));
            let running = Process::new(["slow"]).start().unwrap();
            let line = line!() + 1;
            let pending = running.stop(1.second());
            assert_eq!(location(&pending.await.unwrap_err()), (file!(), line));
        })
        .await;
}

#[cfg(unix)]
#[tokio::test]
async fn native_process_output_preserves_utf8_across_reads_and_flushes_invalid_tail() {
    use openrust::{
        process::{OutputKind, Process},
        stream::StreamExt,
        testing::TestApp,
    };
    use std::sync::{Arc, Mutex};

    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app().scope(async {
        let observed = Arc::new(Mutex::new(Vec::new()));
        let callback = observed.clone();
        let mut running = Process::shell(r"printf '\342'; sleep 0.1; printf '\202\254'; printf '\360\237' >&2; sleep 0.1; printf '\230\200' >&2; printf '\342'")
            .on_output(move |output| callback.lock().unwrap().push(output.clone()))
            .start().unwrap();
        let mut stream = running.chunks();
        let mut chunks = Vec::new();
        while let Some(output) = stream.next().await {
            chunks.push(output);
        }
        assert_eq!(*observed.lock().unwrap(), chunks);
        let stdout = chunks.iter().filter(|chunk| chunk.kind() == OutputKind::Stdout).map(|chunk| chunk.text()).collect::<String>();
        let stderr = chunks.iter().filter(|chunk| chunk.kind() == OutputKind::Stderr).map(|chunk| chunk.text()).collect::<String>();
        assert_eq!(stdout, "€�");
        assert_eq!(stderr, "😀");
        let result = running.wait().await.unwrap();
        assert_eq!(result.output_bytes(), &[0xe2, 0x82, 0xac, 0xe2]);
        assert_eq!(result.error_output_bytes(), "😀".as_bytes());
    }).await;
}

#[cfg(unix)]
#[tokio::test]
async fn native_quiet_process_observes_output_and_idle_timeout() {
    use openrust::{
        process::{self, Process, ProcessTimedOut},
        stream::StreamExt,
        testing::TestApp,
    };
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let mut running = Process::shell("printf ready; sleep 2")
                .quietly()
                .forever()
                .idle_timeout(200.milliseconds())
                .start()
                .unwrap();
            assert_eq!(running.chunks().next().await.unwrap().text(), "ready");
            let error = running.wait().await.unwrap_err();
            let timeout = error.downcast_ref::<ProcessTimedOut>().unwrap();
            assert!(timeout.is_idle());
            assert_eq!(timeout.timeout(), std::time::Duration::from_millis(200));
            assert!(timeout.result().output_bytes().is_empty());
            let _fake = process::fake().with("slow", process::result().output("ready").timed_out());
            let error = Process::new(["slow"])
                .quietly()
                .forever()
                .idle_timeout(1.second())
                .run()
                .await
                .unwrap_err();
            let timeout = error.downcast_ref::<ProcessTimedOut>().unwrap();
            assert!(timeout.is_idle());
            assert_eq!(timeout.timeout(), std::time::Duration::from_secs(1));
            assert!(timeout.result().output_bytes().is_empty());
        })
        .await;
}

#[cfg(unix)]
#[tokio::test]
async fn native_run_and_quiet_start_drain_both_pipes_under_load() {
    use openrust::{
        process::{OutputKind, Process},
        testing::TestApp,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    const BYTES: usize = 1_048_576;
    let command = format!("head -c {BYTES} /dev/zero & head -c {BYTES} /dev/zero >&2 & wait");
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let full = Process::shell(&command).run().await.unwrap();
            assert!(full.successful());
            assert_eq!(full.output_bytes().len(), BYTES);
            assert_eq!(full.error_output_bytes().len(), BYTES);

            let counts = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
            let observed = counts.clone();
            let result = Process::shell(&command)
                .quietly()
                .on_output(move |output| {
                    let index = usize::from(output.kind() == OutputKind::Stderr);
                    observed[index].fetch_add(output.bytes().len(), Ordering::Relaxed);
                })
                .start()
                .unwrap()
                .wait()
                .await
                .unwrap();
            assert!(result.successful());
            assert!(result.output_bytes().is_empty());
            assert!(result.error_output_bytes().is_empty());
            assert_eq!(counts[0].load(Ordering::Relaxed), BYTES);
            assert_eq!(counts[1].load(Ordering::Relaxed), BYTES);
        })
        .await;
}

#[tokio::test]
async fn native_process_debug_describes_configuration_without_input_or_env_values() {
    use openrust::{
        process::{self, FakeHandler, Process},
        testing::TestApp,
    };
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let handler: FakeHandler = process::result().into();
            assert!(format!("{handler:?}").contains("FakeHandler"));
            let processes = process::fake().with("example", handler);
            let process = Process::new(["example"])
                .env("PROBE", "private-value")
                .input("private-input");
            let debug = format!("{process:?}");
            assert!(debug.contains("PROBE"));
            assert!(debug.contains("example"));
            assert!(!debug.contains("private-value"));
            assert!(!debug.contains("private-input"));
            process.run().await.unwrap();
            let invocation = format!("{:?}", processes.ran()[0]);
            assert!(invocation.contains("PROBE"));
            assert!(!invocation.contains("private-value"));
            assert!(!invocation.contains("private-input"));
            assert!(format!("{processes:?}").contains("example"));
        })
        .await;
}

#[cfg(unix)]
#[tokio::test]
async fn native_result_retains_typed_failure_and_timeout() {
    use openrust::{
        process::{Process, ProcessFailed, ProcessResult, ProcessTimedOut},
        testing::TestApp,
    };
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let result: ProcessResult =
                Process::shell("printf output; printf diagnostic >&2; exit 7")
                    .run()
                    .await
                    .unwrap();
            assert_eq!(result.exit_code(), Some(7));
            let failed: ProcessFailed = result.ensure_successful().unwrap_err();
            assert_eq!(failed.result().output(), "output");
            assert_eq!(failed.result().error_output_bytes(), b"diagnostic");
            assert_eq!(failed.into_result().exit_code(), Some(7));
            let error = Process::shell("printf waiting; sleep 2")
                .timeout(100.milliseconds())
                .run()
                .await
                .unwrap_err();
            let timeout = error.downcast_ref::<ProcessTimedOut>().unwrap();
            assert_eq!(timeout.timeout(), std::time::Duration::from_millis(100));
            assert!(!timeout.is_idle());
            assert_eq!(timeout.result().exit_code(), None);
            assert_eq!(timeout.result().output(), "waiting");
            let error = Process::shell("printf idle; sleep 2")
                .idle_timeout(100.milliseconds())
                .run()
                .await
                .unwrap_err();
            assert!(error.downcast_ref::<ProcessTimedOut>().unwrap().is_idle());
        })
        .await;
}

#[tokio::test]
async fn native_running_process_streams_unread_chunks_and_joins() {
    use openrust::{
        process::{self, OutputKind, Process, RunningProcess},
        stream::StreamExt,
        testing::TestApp,
    };

    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let _fake = process::fake().with(
                "import *",
                process::result()
                    .output("ready\nfinished\n")
                    .error_output("warning"),
            );
            let mut process: RunningProcess =
                Process::new(["import", "two words"]).start().unwrap();
            assert_eq!(process.command(), "import 'two words'");
            assert_eq!(process.id(), None);
            assert!(!process.running());
            assert!(
                process
                    .wait_until(|output| output.text() == "ready\n")
                    .await
            );
            let mut chunks = process.chunks();
            let stdout = chunks.next().await.unwrap();
            assert_eq!(stdout.kind(), OutputKind::Stdout);
            assert_eq!(stdout.text(), "finished\n");
            let stderr = chunks.next().await.unwrap();
            assert_eq!(stderr.kind(), OutputKind::Stderr);
            assert_eq!(stderr.bytes(), b"warning");
            assert!(chunks.next().await.is_none());
            let result = process.wait().await.unwrap();
            assert_eq!(result.output_bytes(), b"ready\nfinished\n");
            assert_eq!(result.error_output_bytes(), b"warning");

            let mut quiet = Process::new(["import", "two words"])
                .quietly()
                .start()
                .unwrap();
            assert!(quiet.wait_until(|output| output.text() == "ready\n").await);
            assert_eq!(quiet.chunks().next().await.unwrap().text(), "finished\n");
            assert!(quiet.stop(1.second()).await.unwrap().output().is_empty());
        })
        .await;
}

#[cfg(unix)]
#[tokio::test]
async fn native_running_process_reads_live_output_and_preserves_pid() {
    use openrust::{
        process::{OutputKind, Process},
        stream::StreamExt,
        testing::TestApp,
    };

    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let mut process = Process::shell("trap 'printf finished; exit 0' USR1; printf 'ready\n'; while :; do sleep 0.02; done")
                .timeout(4.seconds())
                .start()
                .unwrap();
            let pid = process.id().unwrap();
            assert!(
                process
                    .wait_until(|output| output.text().contains("ready"))
                    .await
            );
            assert!(process.signal(openrust::console::Signal::Unix(0)).is_err());
            process.signal(openrust::console::Signal::User1).unwrap();
            let mut chunks = process.chunks();
            let mut output = Vec::new();
            while let Some(chunk) = chunks.next().await {
                if chunk.kind() == OutputKind::Stdout {
                    output.extend_from_slice(chunk.bytes());
                }
            }
            assert_eq!(output, b"finished");
            assert_eq!(process.id(), Some(pid));
            let result = process.wait().await.unwrap();
            assert!(result.successful());
            assert_eq!(result.output_bytes(), b"ready\nfinished");
        })
        .await;
}

#[tokio::test]
async fn native_running_process_hides_legacy_fake_pid() {
    use openrust::{
        process::{Process, ProcessFacade},
        support::facades::Facade as _,
        testing::TestApp,
    };

    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let factory = ProcessFacade::get_facade_root().unwrap();
            factory.fake_command(
                "probe",
                Factory::describe().id(314).output("ready").result(),
            );

            let mut native = Process::new(["probe"]).start().unwrap();
            assert_eq!(native.id(), None);
            assert!(!native.running());
            assert!(native.wait_until(|output| output.text() == "ready\n").await);
            assert_eq!(native.wait().await.unwrap().output(), "ready\n");

            let legacy = factory.command("probe").start().unwrap();
            assert_eq!(legacy.id(), Some(314));
            assert_eq!(legacy.spawned_id(), Some(314));
            assert_eq!(legacy.wait().await.unwrap().output(), b"ready\n");
        })
        .await;
}

#[tokio::test]
async fn native_process_fake_assertions_report_the_call_site() {
    use openrust::{foundation::BootstrapError, process, testing::TestApp};

    for ran in [false, true] {
        let mut app = TestApp::create(move |builder| {
            builder.booted(move |_| async move {
                let fake = process::fake().with("probe", process::result());
                if ran {
                    process::run(["probe"]).await?.ensure_successful()?;
                    fake.assert_not_ran("probe");
                } else {
                    fake.assert_ran("probe");
                }
                Ok(())
            })
        })
        .unwrap();

        let error = app.boot().await.expect_err("进程替身断言应在启动时失败");
        let BootstrapError::LifecycleFailed { source } = error else {
            panic!("应返回启动钩子错误：{error:?}");
        };
        assert!(source.to_string().contains("processes.rs:"), "{source}");
    }
}

#[cfg(windows)]
#[tokio::test]
async fn native_running_process_preserves_its_windows_pid_after_output_closes() {
    use openrust::{process::Process, stream::StreamExt as _, testing::TestApp};

    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    app.app()
        .scope(async {
            let mut process = Process::new(["cmd.exe", "/D", "/C", "echo ready"])
                .timeout(10.seconds())
                .start()
                .unwrap();
            let pid = process.id().expect("缺少已创建的 Windows 进程 ID");
            let mut chunks = process.chunks();
            let mut output = Vec::new();
            while let Some(chunk) = chunks.next().await {
                output.extend_from_slice(chunk.bytes());
            }
            assert_eq!(process.id(), Some(pid));
            let result = process.wait().await.unwrap();
            assert_eq!(result.exit_code(), Some(0));
            assert_eq!(result.output().trim(), "ready");
            assert_eq!(output, result.output_bytes());
        })
        .await;
}

#[tokio::test]
async fn native_process_fake_records_scoped_invocations_and_failures() {
    use openrust::{
        process::{self, Invocation, Process},
        testing::TestApp,
    };
    use std::{
        ffi::OsStr,
        io,
        sync::{Arc, Mutex},
    };

    let mut app = TestApp::create(|builder| builder).unwrap();
    let mut other = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    other.boot().await.unwrap();
    let root = app.root().to_path_buf();
    app.app()
        .scope(async {
            let processes = process::fake()
                .with("tool *", |invocation: &Invocation| {
                    process::result().output(invocation.command()).exit_code(3)
                })
                .with("sequence", process::sequence(["first", "second"]))
                .with("slow", process::result().output("one\ntwo").timed_out())
                .with(
                    "missing",
                    process::result().failed_to_start(io::ErrorKind::NotFound),
                )
                .prevent_stray_processes();
            processes.assert_nothing_ran();
            let result = Process::new(["tool", "two words"])
                .path("scripts")
                .env("MODE", "test")
                .remove_env("HOME")
                .without_inheriting_env()
                .input(b"")
                .timeout(5.seconds())
                .idle_timeout(2.seconds())
                .run()
                .await
                .unwrap();
            assert_eq!(result.output_bytes(), b"tool 'two words'");
            assert_eq!(result.exit_code(), Some(3));
            processes.assert_ran_where(|invocation| {
                invocation.program() == OsStr::new("tool")
                    && invocation.arguments() == [OsStr::new("two words")]
                    && invocation.path() == root.join("scripts")
                    && invocation.env("MODE") == Some(OsStr::new("test"))
                    && invocation.env("HOME").is_none()
                    && !invocation.inherits_env()
                    && invocation.input() == Some(b"".as_slice())
                    && invocation.timeout() == Some(5.seconds().into())
                    && invocation.idle_timeout() == Some(2.seconds().into())
            });
            let nested = process::fake().with("sequence", "nested");
            assert_eq!(
                process::run(["sequence"]).await.unwrap().output_bytes(),
                b"nested"
            );
            assert!(process::run(["unmatched"]).await.unwrap().successful());
            drop(nested);
            other
                .app()
                .scope(async {
                    let independent = process::fake().with("sequence", "other");
                    assert_eq!(
                        process::run(["sequence"]).await.unwrap().output_bytes(),
                        b"other"
                    );
                    independent.assert_ran("sequence");
                })
                .await;
            assert_eq!(
                process::run(["sequence"]).await.unwrap().output_bytes(),
                b"first"
            );
            assert_eq!(
                process::run(["sequence"]).await.unwrap().output_bytes(),
                b"second"
            );
            assert!(process::run(["sequence"]).await.unwrap_err().is::<Error>());
            assert!(process::run(["unmatched"]).await.unwrap_err().is::<Error>());
            let chunks = Arc::new(Mutex::new(Vec::new()));
            let observed = chunks.clone();
            let running = Process::new(["slow"])
                .on_output(move |output| {
                    observed.lock().unwrap().push(output.bytes().to_vec());
                })
                .start()
                .unwrap();
            let error = running.wait().await.unwrap_err();
            assert_eq!(
                error
                    .downcast_ref::<process::ProcessTimedOut>()
                    .unwrap()
                    .result()
                    .output(),
                "one\ntwo"
            );
            assert_eq!(
                *chunks.lock().unwrap(),
                [b"one\n".to_vec(), b"two".to_vec()]
            );
            assert_eq!(
                Process::new(["missing"])
                    .start()
                    .unwrap_err()
                    .downcast_ref::<io::Error>()
                    .unwrap()
                    .kind(),
                io::ErrorKind::NotFound
            );
            processes
                .assert_ran_times("sequence", 2)
                .assert_not_ran("unmatched")
                .assert_ran_in_order([
                    "tool 'two words'",
                    "sequence",
                    "sequence",
                    "slow",
                    "missing",
                ]);
        })
        .await;
}

#[cfg(unix)]
#[tokio::test]
async fn native_process_builder_uses_application_root_and_literal_arguments() {
    use openrust::{
        process::{self, Process},
        testing::TestApp,
    };
    let mut app = TestApp::create(|builder| builder).unwrap();
    app.boot().await.unwrap();
    let root = app.root().canonicalize().unwrap();
    std::fs::create_dir(root.join("scripts")).unwrap();
    app.app()
        .scope(async {
            let result = process::run(["/bin/pwd"]).await.unwrap();
            assert_eq!(result.output().trim(), root.to_string_lossy());
            let result = Process::new(["/bin/pwd"])
                .path("scripts")
                .run()
                .await
                .unwrap();
            assert_eq!(
                result.output().trim(),
                root.join("scripts").to_string_lossy()
            );
            let result = Process::new(["/usr/bin/printf", "%s", "literal argument with spaces"])
                .timeout(2.seconds())
                .run()
                .await
                .unwrap()
                .ensure_successful()
                .unwrap();
            assert_eq!(result.output_bytes(), b"literal argument with spaces");
        })
        .await;
}

#[tokio::test]
async fn streamed_fake_output_reaches_the_callback_without_replay() {
    use openrust::process::OutputStream;
    use std::sync::{Arc, Mutex};

    let factory = Factory::new();
    factory.fake_command(
        "sequence",
        Factory::describe()
            .output("one")
            .error_output("two")
            .result(),
    );
    factory.fake_command("result", Factory::result("one\n", "two\n", 0));

    for command in ["sequence", "result"] {
        let chunks = Arc::new(Mutex::new(Vec::new()));
        let observed = chunks.clone();
        let mut process = factory
            .command(command)
            .start_with_streamed_output(move |stream, bytes| {
                observed.lock().unwrap().push((stream, bytes.to_vec()));
            })
            .unwrap();
        assert!(matches!(
            process.wait_until(|_, _| true).await,
            Err(Error::OutputUnavailable)
        ));
        let result = process.wait().await.unwrap();
        assert_eq!(
            *chunks.lock().unwrap(),
            [
                (OutputStream::Stdout, b"one\n".to_vec()),
                (OutputStream::Stderr, b"two\n".to_vec()),
            ]
        );
        assert!(result.output().is_empty() && result.error_output().is_empty());
    }
}

#[tokio::test]
async fn fake_configuration_and_results_are_isolated() {
    let left = Factory::new();
    let right = Factory::new();
    left.fake_command("tool *", Factory::result("left", "stderr", 3));
    right.fake_command("tool *", Factory::result("right", "", 0));
    left.prevent_stray_processes(true);
    right.prevent_stray_processes(true);

    let left_run = left
        .command(["tool", "value with spaces"])
        .env([("MODE", "test")])
        .remove_env("HOME")
        .input(b"payload")
        .timeout(5.minutes())
        .idle_timeout(30.seconds())
        .run();
    let right_run = right
        .command(["tool", "value with spaces"])
        .timeout((-1).seconds())
        .idle_timeout(0.seconds())
        .run();
    let (left_result, right_result) = tokio::join!(left_run, right_run);
    let left_result = left_result.unwrap();
    assert_eq!(left_result.exit_code(), 3);
    assert_eq!(
        left_result.command(),
        &Command::from(["tool", "value with spaces"])
    );
    assert_eq!(left_result.error_output(), b"stderr");
    assert!(matches!(left_result.throw(), Err(Error::Failed(_))));
    assert_eq!(right_result.unwrap().output(), b"right");
    left.assert_ran(|process, result| {
        result.is_some_and(|result| result.exit_code() == 3)
            && process.timeout() == Some(5.minutes().into())
            && process.idle_timeout() == Some(30.seconds().into())
            && process
                .environment
                .get(std::ffi::OsStr::new("MODE"))
                .is_some_and(|mode| mode.as_ref().is_some_and(|mode| mode == "test"))
            && process.environment.get(std::ffi::OsStr::new("HOME")) == Some(&None)
            && process.input == b"payload"
    });
    right.assert_ran_times(
        |process, _| process.timeout().is_none() && process.idle_timeout().is_none(),
        1,
    );
    assert!(matches!(
        left.run(["other"]).await,
        Err(Error::StrayProcess)
    ));
    left.assert_didnt_run(|process, _| process.command == Command::from(["other"]));
}

#[tokio::test]
async fn uses_registered_fakes_and_keeps_the_recording_across_reconfiguration() {
    let factory = Factory::new();
    factory.prevent_stray_processes(true);
    factory.fake_sequence(
        "example",
        [
            Ok(Factory::result("first", "", 0)),
            Ok(Factory::result("second", "", 1)),
        ],
    );
    assert_eq!(factory.run("example").await.unwrap().output(), b"first");
    assert_eq!(factory.run("example").await.unwrap().exit_code(), 1);
    assert!(matches!(
        factory.run("example").await,
        Err(Error::SequenceExhausted)
    ));
    factory.fake(|_| Some(Ok(Factory::result("replaced", "", 0))));
    assert_eq!(factory.run("example").await.unwrap().output(), b"replaced");
    factory.assert_ran_times(|process, _| process.command == Command::from("example"), 4);
}

#[tokio::test]
async fn artisan_resolves_process_fakes_from_each_application() {
    use openrust::{
        console::{
            Application as Artisan, ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture,
            Input, Output,
        },
        contracts::{container::Container as _, foundation::Application as _},
        foundation::Application,
        support::{ProviderResult, ServiceProvider, facades::Process},
    };

    struct Stub(u8);
    impl ServiceProvider for Stub {
        fn boot<'a>(
            &'a mut self,
            app: &'a Application,
        ) -> openrust::http::HttpFuture<'a, ProviderResult> {
            Box::pin(async move {
                let factory = app.container().make::<Factory>()?;
                factory.fake_command("example", Factory::result("", "", i32::from(self.0)));
                factory.prevent_stray_processes(true);
                Ok(())
            })
        }
    }

    struct Probe(CommandDefinition);
    impl ArtisanCommand for Probe {
        fn definition(&self) -> &CommandDefinition {
            &self.0
        }

        fn handle<'a>(
            &'a self,
            _: &'a Application,
            _: &'a Input,
            _: &'a mut Output,
        ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
            Box::pin(async {
                let result = Process::run("example")
                    .await
                    .map_err(|error| ConsoleError::new(error.to_string()))?;
                Ok(result.exit_code())
            })
        }
    }

    fn register(artisan: &mut Artisan) -> Result<(), ConsoleError> {
        artisan.add_command(Box::new(Probe(CommandDefinition::new(clap::Command::new(
            "process:probe",
        )))))
    }

    async fn invoke(code: u8) -> i32 {
        Application::configure_at(std::env::temp_dir())
            .with_providers(vec![Box::new(Stub(code))])
            .with_artisan_commands(register)
            .create()
            .handle_command(&["process:probe".into()])
            .await
            .unwrap()
    }

    let (left, right) = tokio::join!(invoke(4), invoke(7));
    assert_eq!((left, right), (4, 7));
}

#[tokio::test]
async fn scripted_fakes_play_ordered_chunks_and_track_signals() {
    use openrust::process::{OutputStream, Signal};
    use std::sync::{Arc, Mutex};

    let factory = Factory::new();
    factory.prevent_stray_processes(true);
    factory.fake_command(
        "script",
        Factory::describe()
            .id(314)
            .runs_for(2)
            .output("replaced")
            .error_output("diagnostic")
            .replace_output("ready\n\n")
            .output("finished")
            .exit_code(7)
            .result(),
    );
    let observed = Arc::new(Mutex::new(Vec::new()));
    let capture = observed.clone();
    let mut process = factory
        .command("script")
        .start_with_output(move |stream, bytes| {
            capture.lock().unwrap().push((stream, bytes.to_vec()));
        })
        .unwrap();
    assert_eq!(process.id(), Some(314));
    assert!(process.running());
    assert_eq!(process.latest_error_output(), b"diagnostic\n");
    process.signal(Signal::Raw(10)).await.unwrap();
    process.signal_leader(Signal::Terminate).await.unwrap();
    assert!(process.has_received_signal(Signal::Raw(10)));
    assert!(process.has_received_signal(Signal::Terminate));
    assert!(!process.has_received_signal(Signal::Kill));
    let mut staged = Vec::new();
    assert!(
        process
            .wait_until(|stream, bytes| {
                staged.push((stream, bytes.to_vec()));
                bytes == b"ready\n"
            })
            .await
            .unwrap()
    );
    assert_eq!(
        staged,
        [
            (OutputStream::Stderr, b"diagnostic\n".to_vec()),
            (OutputStream::Stdout, b"ready\n".to_vec())
        ]
    );
    assert!(process.running());
    assert!(!process.running());

    let mut remaining = Vec::new();
    let result = process
        .wait_with_output(|stream, bytes| {
            remaining.push((stream, bytes.to_vec()));
        })
        .await
        .unwrap();
    assert_eq!(remaining, [(OutputStream::Stdout, b"finished\n".to_vec())]);
    assert_eq!(result.exit_code(), 7);
    assert_eq!(result.output(), b"ready\nfinished\n");
    assert_eq!(result.error_output(), b"diagnostic\n");
    assert_eq!(observed.lock().unwrap().len(), 3);
    factory.assert_ran_times(|probe, _| probe.command == "script".into(), 1);
    assert_eq!(
        factory.recorded()[0].1.as_ref().unwrap().output(),
        result.output()
    );
}

#[cfg(unix)]
mod unix {
    use super::*;
    use openrust::process::{OutputStream, Signal};
    use std::{
        path::PathBuf,
        sync::{Arc, Mutex},
        time::{Duration, SystemTime},
    };

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "openrust-process-{}-{}",
                std::process::id(),
                fastrand::u64(..)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path.canonicalize().unwrap())
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn runs_shell_and_literal_arguments_with_cwd_env_and_input() {
        let factory = Factory::new();
        let directory = TestDirectory::new();
        let result = factory
            .command(r#"printf '%s\n' "$MODE"; pwd -P; cat; printf 'warning' >&2; exit 7"#)
            .path(&directory.0)
            .env([("MODE", "test")])
            .input(b"from stdin")
            .run()
            .await
            .unwrap();
        assert_eq!(
            result.output(),
            format!("test\n{}\nfrom stdin", directory.0.display()).as_bytes()
        );
        assert_eq!(result.error_output(), b"warning");
        assert_eq!(result.exit_code(), 7);
        assert!(result.see_in_output("from stdin"));
        assert!(result.see_in_error_output("warning"));
        assert!(result.throw_if(false).is_ok());

        let literal = factory
            .run(["/usr/bin/printf", "%s", "literal $(exit 9); a b"])
            .await
            .unwrap();
        assert_eq!(literal.output(), b"literal $(exit 9); a b");
        let quiet = factory
            .command("printf out; printf err >&2")
            .quietly()
            .run()
            .await
            .unwrap();
        assert!(quiet.output().is_empty() && quiet.error_output().is_empty());
        assert!(
            matches!(factory.run(["/missing-fixture-executable"]).await, Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound)
        );
    }

    #[tokio::test]
    async fn streams_output_once_and_returns_the_complete_result() {
        let factory = Factory::new();
        let chunks = Arc::new(Mutex::new(Vec::new()));
        let captured = chunks.clone();
        let mut process = factory
            .command("printf first; sleep 0.1; printf second; printf problem >&2; sleep 0.1")
            .start_with_output(move |stream, bytes| {
                captured.lock().unwrap().push((stream, bytes.to_vec()))
            })
            .unwrap();
        assert!(process.id().is_some());
        let first = wait_for_output(&mut process, b"first").await;
        assert!(first.starts_with(b"first"));
        let result = process.wait().await.unwrap();
        assert_eq!(result.output(), b"firstsecond");
        assert_eq!(result.error_output(), b"problem");
        let chunks = chunks.lock().unwrap();
        let stdout: Vec<u8> = chunks
            .iter()
            .filter(|(stream, _)| *stream == OutputStream::Stdout)
            .flat_map(|(_, bytes)| bytes.iter().copied())
            .collect();
        assert_eq!(stdout, result.output());
    }

    #[tokio::test]
    async fn streams_large_native_output_without_retaining_it() {
        use std::sync::atomic::{AtomicUsize, Ordering};

        let totals = Arc::new([AtomicUsize::new(0), AtomicUsize::new(0)]);
        let observed = totals.clone();
        let result = Factory::new()
            .command("head -c 67108864 /dev/zero; printf last >&2; exit 7")
            .start_with_streamed_output(move |stream, bytes| {
                let index = usize::from(stream == OutputStream::Stderr);
                observed[index].fetch_add(bytes.len(), Ordering::Relaxed);
            })
            .unwrap()
            .wait()
            .await
            .unwrap();
        assert_eq!(totals[0].load(Ordering::Relaxed), 67108864);
        assert_eq!(totals[1].load(Ordering::Relaxed), 4);
        assert_eq!(result.exit_code(), 7);
        assert!(result.output().is_empty() && result.error_output().is_empty());
    }
    #[tokio::test]
    async fn timeouts_and_cancellation_kill_the_unix_process_group() {
        use openrust::time::ToSpan;
        let factory = Factory::new();
        let directory = TestDirectory::new();
        let script = "(sleep 0.45; printf survived > marker) & printf ready; wait";
        let started = SystemTime::now();
        let result = factory
            .command(script)
            .path(&directory.0)
            .timeout(100.milliseconds())
            .run()
            .await;
        assert!(matches!(result, Err(Error::TimedOut { idle: false, .. })));
        assert!(started.elapsed().unwrap() < Duration::from_secs(2));

        let result = factory
            .command(script)
            .path(&directory.0)
            .idle_timeout(100.milliseconds())
            .run()
            .await;
        assert!(matches!(result, Err(Error::TimedOut { idle: true, .. })));
        let mut process = factory.command(script).path(&directory.0).start().unwrap();
        wait_for_output(&mut process, b"ready").await;
        drop(process);
        tokio::time::sleep(Duration::from_millis(550)).await;
        assert!(!directory.0.join("marker").exists());
    }

    #[tokio::test]
    async fn stop_allows_term_traps_and_normal_exit_kills_remaining_group_members() {
        use openrust::time::ToSpan;

        let factory = Factory::new();
        let directory = TestDirectory::new();
        let mut process = factory
            .command(
                "trap 'printf stopped; exit 0' TERM; printf ready; while :; do sleep 0.05; done",
            )
            .start()
            .unwrap();
        wait_for_output(&mut process, b"ready").await;
        let result = process.stop(1.second()).await.unwrap();
        assert!(result.successful());
        assert!(result.see_in_output("stopped"));

        let mut process = factory
            .command("trap 'exit 4' INT; printf ready; while :; do sleep 0.05; done")
            .start()
            .unwrap();
        wait_for_output(&mut process, b"ready").await;
        process.signal(Signal::Interrupt).await.unwrap();
        assert_eq!(process.wait().await.unwrap().exit_code(), 4);

        let result = factory
            .command("(trap '' TERM; sleep 0.3; printf survived > marker) & exit 0")
            .path(&directory.0)
            .run()
            .await
            .unwrap();
        assert!(result.successful());
        tokio::time::sleep(Duration::from_millis(420)).await;
        assert!(!directory.0.join("marker").exists());
    }

    #[tokio::test]
    async fn process_pool_accepts_native_grace_period() {
        use openrust::time::ToSpan;

        let factory = Factory::new();
        let command =
            "trap 'printf stopped; exit 0' TERM; printf ready; while :; do sleep 0.05; done";
        let pool = factory
            .pool(|pool| {
                pool.r#as("first", command, |process| process)
                    .r#as("second", command, |process| process);
            })
            .start()
            .unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            while !["first", "second"]
                .iter()
                .all(|name| pool.get(name).unwrap().output().starts_with(b"ready"))
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let results = pool.stop(1.second()).await;
        assert_eq!(results.len(), 2);
        for result in results.values() {
            let result = result.as_ref().unwrap();
            assert!(result.successful());
            assert!(result.see_in_output("stopped"));
        }
    }

    #[tokio::test]
    async fn pipes_stop_on_failure_and_pools_run_named_children_together() {
        let factory = Factory::new();
        let piped = factory
            .pipe(["printf 'a b'", "tr 'a-z' 'A-Z'"])
            .await
            .unwrap();
        assert_eq!(piped.output(), b"A B");
        let failed = factory
            .pipe(["printf failure >&2; exit 4", "printf unexpected"])
            .await
            .unwrap();
        assert_eq!(failed.error_output(), b"failure");
        assert_eq!(failed.exit_code(), 4);

        let directory = TestDirectory::new();
        let results = factory
            .concurrently(|pool| {
                pool.r#as(
                    "first",
                    "while [ ! -f started ]; do sleep 0.02; done; printf first",
                    |command| command.path(&directory.0).timeout(Duration::from_secs(2)),
                )
                .r#as(
                    "second",
                    "touch started; printf second; exit 7",
                    |command| command.path(&directory.0),
                );
            })
            .await
            .unwrap();
        assert_eq!(
            results.keys().map(String::as_str).collect::<Vec<_>>(),
            ["first", "second"]
        );
        assert_eq!(results["first"].as_ref().unwrap().output(), b"first");
        assert_eq!(results["second"].as_ref().unwrap().exit_code(), 7);
    }

    async fn wait_for_output(
        process: &mut openrust::process::InvokedProcess,
        expected: &[u8],
    ) -> Vec<u8> {
        tokio::time::timeout(Duration::from_secs(3), async {
            let mut observed = Vec::new();
            loop {
                observed.extend(process.latest_output());
                if observed.starts_with(expected) {
                    return observed;
                }
                assert!(
                    process.running(),
                    "process exited before producing expected output"
                );
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn wait_until_observes_live_chunks_without_consuming_the_process() {
        let directory = TestDirectory::new();
        let mut process = Factory::new().command(
            "printf ready >&2; while [ ! -f proceed ]; do sleep 0.02; done; printf done; exit 4",
        ).path(&directory.0).tty(false).timeout(Duration::from_secs(4)).start().unwrap();
        assert!(
            process
                .wait_until(|stream, bytes| stream == OutputStream::Stderr && bytes == b"ready")
                .await
                .unwrap()
        );
        assert!(process.running());
        assert_eq!(process.latest_error_output(), b"ready");
        assert!(process.latest_error_output().is_empty());
        assert_eq!(process.error_output(), b"ready");

        assert!(
            tokio::time::timeout(Duration::from_millis(15), process.wait_until(|_, _| false))
                .await
                .is_err()
        );
        assert!(process.running());
        std::fs::write(directory.0.join("proceed"), b"").unwrap();
        let mut remaining = Vec::new();
        let result = process
            .wait_with_output(|stream, bytes| {
                if stream == OutputStream::Stdout {
                    remaining.extend_from_slice(bytes);
                }
            })
            .await
            .unwrap();
        assert_eq!(result.exit_code(), 4);
        assert!(result.see_in_output("done"));
        assert_eq!(remaining, b"done");
    }

    #[tokio::test]
    async fn repeated_wait_until_preserves_remaining_output_and_exit_status() {
        let directory = TestDirectory::new();
        let mut process = Factory::new().command(
            "printf ready; while [ ! -f proceed ]; do sleep 0.02; done; printf done; printf diagnostic >&2; exit 4",
        ).path(&directory.0).timeout(Duration::from_secs(4)).start().unwrap();
        assert!(
            process
                .wait_until(|stream, bytes| stream == OutputStream::Stdout && bytes == b"ready")
                .await
                .unwrap()
        );
        assert!(process.running());
        std::fs::write(directory.0.join("proceed"), b"").unwrap();
        assert!(
            !process
                .wait_until(|_, bytes| bytes == b"not printed")
                .await
                .unwrap()
        );
        assert!(!process.running());
        let result = process.wait().await.unwrap();
        assert_eq!(result.exit_code(), 4);
        assert_eq!(result.output(), b"readydone");
        assert_eq!(result.error_output(), b"diagnostic");
    }

    #[tokio::test]
    async fn wait_until_timeout_retains_output_and_reaps_the_process_group() {
        let directory = TestDirectory::new();
        let mut process = Factory::new()
            .command(
                "(sleep 0.4; printf survived > marker) & printf ready; printf warning >&2; wait",
            )
            .path(&directory.0)
            .idle_timeout(Duration::from_millis(100))
            .start()
            .unwrap();
        let error = process.wait_until(|_, _| false).await.unwrap_err();
        assert!(matches!(error, Error::TimedOut { idle: true, .. }));
        assert_eq!(error.result().unwrap().output(), b"ready");
        assert_eq!(error.result().unwrap().error_output(), b"warning");
        assert!(matches!(
            process.ensure_not_timed_out().await,
            Err(Error::TimedOut { idle: true, .. })
        ));
        assert!(matches!(
            process.wait().await,
            Err(Error::TimedOut { idle: true, .. })
        ));
        tokio::time::sleep(Duration::from_millis(450)).await;
        assert!(!directory.0.join("marker").exists());
    }
    #[tokio::test]
    async fn sends_a_numeric_unix_signal_and_rejects_invalid_numbers() {
        let mut child = Factory::new()
            .command(
                "trap 'printf caught; exit 6' USR1; printf ready; while :; do sleep 0.02; done",
            )
            .timeout(Duration::from_secs(3))
            .start()
            .unwrap();
        assert!(
            child
                .wait_until(|_, bytes| bytes == b"ready")
                .await
                .unwrap()
        );
        assert!(
            matches!(child.signal(Signal::Raw(0)).await, Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::InvalidInput)
        );
        assert!(
            matches!(child.signal(Signal::Raw(i32::MAX)).await, Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::InvalidInput)
        );
        child.signal(Signal::Raw(libc::SIGUSR1)).await.unwrap();
        let result = child.wait().await.unwrap();
        assert_eq!(result.exit_code(), 6);
        assert_eq!(result.output(), b"readycaught");
    }

    #[tokio::test]
    async fn leader_signal_preserves_the_rest_of_the_process_group() {
        let directory = TestDirectory::new();
        let mut child = Factory::new()
            .command(
                r#"
trap 'printf leader' USR1
(
    trap 'printf follower > follower-signal' USR1
    printf ready > follower-ready
    while [ ! -e follower-check ]; do sleep 0.02; done
    printf checked > follower-checked
    while :; do sleep 0.02; done
) &
while [ ! -s follower-ready ]; do sleep 0.02; done
printf ready
while :; do sleep 0.02; done
"#,
            )
            .path(&directory.0)
            .timeout(Duration::from_secs(5))
            .start()
            .unwrap();
        assert!(
            child
                .wait_until(|_, bytes| bytes == b"ready")
                .await
                .unwrap()
        );
        child
            .signal_leader(Signal::Raw(libc::SIGUSR1))
            .await
            .unwrap();
        assert!(
            child
                .wait_until(|_, bytes| bytes == b"leader")
                .await
                .unwrap()
        );
        let follower = directory.0.join("follower-signal");
        std::fs::write(directory.0.join("follower-check"), b"check").unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while !directory.0.join("follower-checked").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        assert!(!follower.exists());
        child.signal(Signal::Raw(libc::SIGUSR1)).await.unwrap();
        tokio::time::timeout(Duration::from_secs(2), async {
            while !follower.exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        child.stop(Duration::ZERO).await.unwrap();
    }

    #[test]
    fn detached_process_survives_its_runtime_and_finishes() {
        let directory = TestDirectory::new();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let process = Factory::new()
                .command("sleep 0.2; printf completed > marker")
                .path(&directory.0)
                .forever()
                .quietly()
                .start()
                .unwrap();
            process.detach().await.unwrap();
        });
        drop(runtime);
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while std::fs::read(directory.0.join("marker")).as_deref().ok() != Some(b"completed")
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(
            std::fs::read(directory.0.join("marker")).unwrap(),
            b"completed"
        );
    }
}

#[tokio::test]
async fn ordered_and_negative_assertions_inspect_real_record_order_and_results() {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let factory = Factory::new();
    factory.assert_nothing_ran().assert_ran_in_order(&[]);
    factory.fake_command("*", Factory::result("output", "", 0));
    factory.run(["tool", "first"]).await.unwrap();
    factory.run(["tool", "second"]).await.unwrap();
    let first = |process: &openrust::process::RecordedProcess,
                 result: Option<&openrust::process::FactoryProcessResult>| {
        process.command == Command::from(["tool", "first"])
            && result.is_some_and(|result| result.output() == b"output")
    };
    let second = |process: &openrust::process::RecordedProcess,
                  _: Option<&openrust::process::FactoryProcessResult>| {
        process.command == Command::from(["tool", "second"])
    };
    factory
        .assert_ran_in_order(&[&first, &second])
        .assert_not_ran(|process, _| process.command == Command::from("missing"));
    assert!(
        catch_unwind(AssertUnwindSafe(
            || factory.assert_ran_in_order(&[&second, &first])
        ))
        .is_err()
    );
    assert!(catch_unwind(AssertUnwindSafe(|| factory.assert_ran_in_order(&[&first]))).is_err());
    assert!(catch_unwind(AssertUnwindSafe(|| factory.assert_not_ran(first))).is_err());
    assert!(catch_unwind(AssertUnwindSafe(|| factory.assert_nothing_ran())).is_err());
    Factory::new().assert_nothing_ran();
}
