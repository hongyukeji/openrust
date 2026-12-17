#![cfg(any(unix, windows))]

use std::{
    path::Path,
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use openrust::{
    console::{AsyncCommandCallback, CommandSignal, ConsoleError},
    contracts::{container::Container as _, foundation::Application as _},
    foundation::{Application, configuration::Routing},
    support::facades::{Artisan, Route},
};
use serde_json::{Value, json};
use tokio::sync::Notify;

#[cfg(unix)]
const ORACLE: &str =
    include_str!("../../../.agents/project/audits/artisan-tutorial/artisan-signals-oracle.json");

#[cfg(unix)]
const PRIMARY: CommandSignal = CommandSignal::Terminate;
#[cfg(windows)]
const PRIMARY: CommandSignal = CommandSignal::Interrupt;
#[cfg(unix)]
const SECONDARY: CommandSignal = CommandSignal::Quit;
#[cfg(windows)]
const SECONDARY: CommandSignal = CommandSignal::Break;
#[cfg(unix)]
const FOLLOWUP: CommandSignal = CommandSignal::Raw(libc::SIGTERM);
#[cfg(windows)]
const FOLLOWUP: CommandSignal = PRIMARY;

#[cfg(unix)]
fn send_signal(signal: CommandSignal) {
    let name = if signal == PRIMARY { "TERM" } else { "QUIT" };
    assert!(
        Command::new("kill")
            .args(["-s", name, &std::process::id().to_string()])
            .status()
            .unwrap()
            .success()
    );
}

#[cfg(windows)]
fn send_signal(signal: CommandSignal) {
    use windows_sys::Win32::System::Console::{
        CTRL_BREAK_EVENT, CTRL_C_EVENT, GenerateConsoleCtrlEvent,
    };
    let event = if signal == PRIMARY {
        CTRL_C_EVENT
    } else {
        CTRL_BREAK_EVENT
    };
    // 子进程拥有独立控制台，组 0 只向该控制台内的进程投递。
    let sent = unsafe { GenerateConsoleCtrlEvent(event, 0) };
    assert_ne!(sent, 0, "{}", std::io::Error::last_os_error());
}

#[cfg(unix)]
#[test]
fn sigterm_returns_to_default_after_the_last_subscription() {
    use std::os::unix::process::ExitStatusExt as _;
    let result = Command::new(std::env::current_exe().unwrap())
        .args([
            "--ignored",
            "--exact",
            "isolated_subscription_driver",
            "--nocapture",
        ])
        .output()
        .unwrap();
    assert_eq!(result.status.signal(), Some(libc::SIGTERM), "{result:?}");
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("released-last-subscription"),
        "{result:?}"
    );
}

#[cfg(unix)]
#[tokio::test]
#[ignore = "由父测试核对最后一次 SIGTERM 的默认终止行为"]
async fn isolated_subscription_driver() {
    use openrust::console::unix::signal;
    use tokio::signal::unix::SignalKind;

    let mut first = signal(SignalKind::terminate()).unwrap();
    let mut second = signal(SignalKind::terminate()).unwrap();
    tokio::time::timeout(Duration::from_secs(5), async {
        send_signal(PRIMARY);
        assert_eq!(
            tokio::join!(first.recv(), second.recv()),
            (Some(()), Some(()))
        );
        let waiting = tokio::spawn(async move { first.recv().await });
        tokio::task::yield_now().await;
        waiting.abort();
        assert!(waiting.await.unwrap_err().is_cancelled());
        send_signal(PRIMARY);
        assert_eq!(second.recv().await, Some(()));
        drop(second);
        let mut renewed = signal(SignalKind::terminate()).unwrap();
        send_signal(PRIMARY);
        assert_eq!(renewed.recv().await, Some(()));
        drop(renewed);
    })
    .await
    .unwrap();
    eprintln!("released-last-subscription");
    send_signal(PRIMARY);
    panic!("最后一个订阅结束后 SIGTERM 未终止进程");
}

#[derive(Default)]
struct Observed {
    events: Mutex<Vec<(&'static str, String)>>,
    changed: Notify,
}

impl Observed {
    fn callback(
        self: &Arc<Self>,
        label: &'static str,
    ) -> impl Fn(CommandSignal) + Send + Sync + 'static {
        let this = Arc::clone(self);
        move |signal| {
            this.events
                .lock()
                .unwrap()
                .push((label, format!("{signal:?}")));
            this.changed.notify_one();
        }
    }

    async fn deliver(&self, signal: CommandSignal, expected: usize) {
        send_signal(signal);
        tokio::time::timeout(Duration::from_secs(4), async {
            while self.events.lock().unwrap().len() < expected {
                self.changed.notified().await;
            }
        })
        .await
        .unwrap_or_else(|_| panic!("命令未收到 {signal:?}，已记录 {}", self.value()));
    }

    fn value(&self) -> Value {
        json!(*self.events.lock().unwrap())
    }
}

fn commands() -> Result<(), ConsoleError> {
    Artisan::command_with(
        "pipe:write",
        AsyncCommandCallback::new(|_, input, output| {
            Box::pin(async move {
                let mode = std::env::var("PIPE_MODE").unwrap();
                if mode == "buffer" {
                    output.stdout.push_str("buffered");
                } else if mode == "child" {
                    return Err(std::io::Error::from(std::io::ErrorKind::BrokenPipe).into());
                } else {
                    let mut io = input.io(output);
                    if mode == "markup" {
                        io.markup("<fg=red>first</>");
                    } else {
                        io.line("first");
                    }
                    io.line("second");
                    io.info("stderr survives");
                    if mode == "failure" {
                        return Err(ConsoleError::new("import failed"));
                    }
                    if mode == "explicit" {
                        let error = io.ensure_written().unwrap_err();
                        assert!(openrust::console::OutputClosed::is(&error.into()));
                        io.ensure_written()?;
                    }
                }
                Ok(0)
            })
        }),
    )?;
    Artisan::command_with(
        "signal:inner",
        AsyncCommandCallback::new(|app, input, output| {
            Box::pin(async move {
                let observed = app.make::<Observed>().await.unwrap();
                let io = input.io(output);
                io.trap_many([PRIMARY, SECONDARY], observed.callback("inner-many"))?;
                io.trap(PRIMARY, observed.callback("inner-last"))?;
                observed.deliver(PRIMARY, 3).await;
                observed.deliver(SECONDARY, 4).await;
                Ok(0)
            })
        }),
    )?;
    Artisan::command_with(
        "signal:outer",
        AsyncCommandCallback::new(|app, input, output| {
            Box::pin(async move {
                let observed = app.make::<Observed>().await.unwrap();
                let mut io = input.io(output);
                let signals: &[CommandSignal] = &[PRIMARY, PRIMARY];
                io.trap(signals, observed.callback("outer"))?;
                let code = io.call("signal:inner", &[]).await?;
                observed.deliver(PRIMARY, 5).await;
                io.untrap();
                io.trap(PRIMARY, observed.callback("replacement"))?;
                observed.deliver(PRIMARY, 6).await;
                io.line_with(&observed.value().to_string(), None, None)?;
                Ok(code)
            })
        }),
    )?;
    Artisan::command_with(
        "signal:after",
        AsyncCommandCallback::new(|app, input, output| {
            Box::pin(async move {
                let observed = app.make::<Observed>().await.unwrap();
                let mut io = input.io(output);
                let before = observed.events.lock().unwrap().len();
                assert!(
                    io.trap_many(
                        [PRIMARY, CommandSignal::Raw(9)],
                        observed.callback("invalid")
                    )
                    .is_err()
                );
                io.trap(FOLLOWUP, observed.callback("after"))?;
                observed.deliver(PRIMARY, before + 1).await;
                assert_eq!(observed.events.lock().unwrap().len(), before + 1);
                io.line_with(&observed.value().to_string(), None, None)?;
                Ok(0)
            })
        }),
    )?;
    Artisan::command_with(
        "signal:cancel",
        AsyncCommandCallback::new(|app, input, output| {
            Box::pin(async move {
                let observed = app.make::<Observed>().await.unwrap();
                input
                    .io(output)
                    .trap(PRIMARY, observed.callback("cancelled"))?;
                observed.changed.notify_one();
                std::future::pending().await
            })
        }),
    )?;
    Artisan::command_with(
        "signal:error",
        AsyncCommandCallback::new(|app, input, output| {
            Box::pin(async move {
                let observed = app.make::<Observed>().await.unwrap();
                input.io(output).trap(PRIMARY, observed.callback("error"))?;
                Err(ConsoleError::new("预期的错误退出"))
            })
        }),
    )?;
    Ok(())
}

fn routes() -> Result<(), openrust::routing::RoutingError> {
    Route::get("/signals", || async {
        let (status, output) =
            Artisan::call_captured("signal:outer", &[])
                .await
                .map_err(|source| openrust::http::HttpError::Internal {
                    source: Box::new(source),
                })?;
        let observed: Value = serde_json::from_str(&output.stdout).unwrap();
        openrust::http::Response::json(
            openrust::http::StatusCode::OK,
            json!({"status":status,"observed":observed}),
        )
    })?;
    Ok(())
}

#[test]
fn artisan_distinguishes_a_closed_reader_from_command_failures() {
    use std::{io::Write, process::Stdio};
    for (mode, status) in [
        ("direct", 141),
        ("markup", 141),
        ("buffer", 141),
        ("failure", 1),
        ("child", 1),
        ("explicit", 0),
    ] {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "isolated_pipe_driver",
                "--nocapture",
            ])
            .env("PIPE_MODE", mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // 先读取就绪行，避免测试运行器在命令启动前写入已关闭的管道。
        let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        while !line.contains("pipe-ready") {
            line.clear();
            assert_ne!(
                std::io::BufRead::read_line(&mut stdout, &mut line).unwrap(),
                0
            );
        }
        drop(stdout);
        child.stdin.take().unwrap().write_all(b"x").unwrap();
        let result = child.wait_with_output().unwrap();
        let diagnostics = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(status), "{mode}: {diagnostics}");
        if matches!(mode, "direct" | "markup" | "explicit" | "failure") {
            assert!(diagnostics.contains("stderr survives"));
        }
        assert!(!diagnostics.contains("控制台输出已关闭"));
        if mode == "failure" {
            assert!(diagnostics.contains("import failed"));
        }
    }
}

#[tokio::test]
#[ignore]
async fn isolated_pipe_driver() {
    use std::io::{Read, Write};
    let root = tempfile::tempdir().unwrap();
    let app = application(root.path());
    println!("pipe-ready");
    std::io::stdout().flush().unwrap();
    std::io::stdin().read_exact(&mut [0]).unwrap();
    let status = app.handle_command(&["pipe:write".into()]).await.unwrap();
    drop(root);
    std::process::exit(status);
}

fn application(root: &Path) -> Application {
    let app = Application::configure_at(root.into())
        .with_config(|_, _| {
            Ok([
                (
                    "app".into(),
                    json!({"env":"testing","locale":"en","key":"a".repeat(32)}),
                ),
                (
                    "session".into(),
                    json!({"driver":"array","lottery":[0,100]}),
                ),
            ]
            .into())
        })
        .with_route_files(Routing::default().web(routes).commands(commands))
        .create();
    app.container()
        .instance(Arc::new(Observed::default()))
        .unwrap();
    app
}

#[test]
fn real_artisan_and_http_match_nested_os_signal_oracle() {
    let binary = std::env::current_exe().unwrap();
    for scenario in ["cli", "http"] {
        let root = tempfile::tempdir().unwrap();
        let mut child = Command::new(&binary);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;
            child.creation_flags(CREATE_NEW_CONSOLE);
        }
        let output = child
            .args([
                "--ignored",
                "--exact",
                "isolated_signal_driver",
                "--nocapture",
            ])
            .env("SIGNAL_SCENARIO", scenario)
            .env("SIGNAL_TEST_ROOT", root.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{scenario}: {output:?}");
        println!("已验真实 {scenario} 信号消费者");
    }
}

#[tokio::test]
#[ignore = "由父测试独立执行以隔离进程信号"]
async fn isolated_signal_driver() {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
        // 清除父进程可能继承给子进程的 Ctrl+C 忽略标志。
        assert_ne!(unsafe { SetConsoleCtrlHandler(None, 0) }, 0);
    }
    let root = std::env::var_os("SIGNAL_TEST_ROOT").unwrap();
    let app = application(Path::new(&root));
    #[cfg(unix)]
    let oracle: Value = serde_json::from_str(ORACLE).unwrap();
    #[cfg(windows)]
    let oracle = json!({"status": 0, "observed": [
        ["inner-last", "Interrupt"], ["inner-many", "Interrupt"], ["outer", "Interrupt"],
        ["inner-many", "Break"], ["outer", "Interrupt"], ["replacement", "Interrupt"],
    ]});
    match std::env::var("SIGNAL_SCENARIO").unwrap().as_str() {
        "cli" => {
            use openrust::support::facades::{App, Facade as _};
            let observed = app.make::<Observed>().await.unwrap();
            let status = app.handle_command(&["signal:outer".into()]).await.unwrap();
            assert_eq!(status, oracle["status"]);
            assert_eq!(observed.value(), oracle["observed"]);

            let mut followup = application(Path::new(&root));
            followup.boot().await.unwrap();
            let next_observation = followup.make::<Observed>().await.unwrap();
            App::set_facade_application(Some(&followup), async {
                let mut call = Box::pin(Artisan::call_captured("signal:cancel", &[]));
                tokio::select! {
                    _ = &mut call => panic!("取消夹具不应完成"),
                    _ = next_observation.changed.notified() => {}
                    _ = tokio::time::sleep(Duration::from_secs(4)) => panic!("未注册取消夹具"),
                }
                drop(call);
                assert!(Artisan::call_captured("signal:error", &[]).await.is_err());
                let (status, _) = Artisan::call_captured("signal:after", &[]).await.unwrap();
                assert_eq!(status, 0);
            })
            .await;
            assert_eq!(
                next_observation.value(),
                json!([["after", format!("{FOLLOWUP:?}")]])
            );
            assert_eq!(observed.value(), oracle["observed"]);
        }
        "http" => {
            use axum::handler::Handler as _;
            use openrust::{contracts::http::Kernel as _, foundation::http::Kernel};
            async fn transport(
                axum::extract::State(kernel): axum::extract::State<Arc<Kernel>>,
                request: axum::extract::Request,
            ) -> axum::response::Response {
                kernel.handle_transport(request).await
            }
            let mut kernel = Kernel::new(app);
            kernel.bootstrap().await.unwrap();
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                axum::serve(
                    listener,
                    transport.with_state(Arc::new(kernel)).into_make_service(),
                )
                .await
                .unwrap();
            });
            let response = reqwest::get(format!("http://{address}/signals"))
                .await
                .unwrap();
            assert_eq!(response.status(), 200);
            let body: Value = response.json().await.unwrap();
            assert_eq!(body["status"], oracle["status"]);
            assert_eq!(body["observed"], oracle["observed"]);
            server.abort();
            let _ = server.await;
        }
        other => panic!("未知夹具 {other}"),
    }
}
