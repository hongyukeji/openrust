use std::{path::PathBuf, process::Stdio};

use tokio::{
    fs,
    io::{AsyncBufReadExt as _, BufReader},
    process::Command,
    time::sleep,
};

use super::{
    Application, BorrowedNext, HttpError, HttpFuture, Middleware, Request, RequestParts, Response,
    ResponseParts, Routing, StatusCode, TIMEOUT, TerminableMiddleware, routes, send,
};
use openrust::{
    http::{Streamed, sse::EventStream},
    support::facades::Route,
};
use serde_json::json;
use std::{net::SocketAddr, sync::Arc, time::Duration};
use tokio::{io::AsyncWriteExt as _, net::TcpStream, time::timeout};

const ROOT: &str = "TEST_HTTP_SHUTDOWN_ROOT";
const POLL: Duration = Duration::from_millis(20);

struct ProducerDrop(PathBuf);

impl Drop for ProducerDrop {
    fn drop(&mut self) {
        std::fs::write(&self.0, []).unwrap();
    }
}

#[tokio::test]
async fn stream_producers_are_released_on_graceful_shutdown_and_cutoff() {
    use tokio::io::AsyncReadExt as _;

    const STREAM_ROOT: &str = "TEST_STREAM_SHUTDOWN_ROOT";
    const MODE: &str = "TEST_STREAM_SHUTDOWN_MODE";
    if let Some(root) = std::env::var_os(STREAM_ROOT).map(PathBuf::from) {
        let sse = std::env::var(MODE).unwrap() == "sse";
        let state = root.clone();
        Application::configure(root.clone())
            .with_config(|_, _| {
                let sse = std::env::var(MODE).unwrap() == "sse";
                Ok([
                    (
                        "app".into(),
                        json!({"host": "127.0.0.1", "port": 0, "locale": "en"}),
                    ),
                    (
                        "server".into(),
                        json!({"shutdown_timeout": if sse { 5 } else { 1 }}),
                    ),
                ]
                .into())
            })
            .with_routing(Routing::default().api(move || {
                if sse {
                    Route::get("/held", move || {
                        let producer = ProducerDrop(state.join("producer-dropped"));
                        let closed = state.join("sender-closed");
                        EventStream::channel(async move |sender| {
                            let _producer = producer;
                            let watcher = sender.clone();
                            tokio::spawn(async move {
                                watcher.closed().await;
                                fs::write(closed, []).await.unwrap();
                            });
                            sender.send("stream-ready").await?;
                            std::future::pending().await
                        })
                    })?;
                } else {
                    Route::get("/held", move || {
                        let producer = ProducerDrop(state.join("producer-dropped"));
                        let closed = state.join("sender-closed");
                        Streamed::channel(async move |sender| {
                            let _producer = producer;
                            let watcher = sender.clone();
                            tokio::spawn(async move {
                                watcher.closed().await;
                                fs::write(closed, []).await.unwrap();
                            });
                            sender.send("stream-ready").await?;
                            std::future::pending().await
                        })
                    })?;
                }
                Ok(())
            }))
            .create()
            .unwrap()
            .start()
            .await
            .unwrap();
        // 在测试运行时真正关闭前确认生产者和独立发送任务都已观察到关闭。
        timeout(Duration::from_secs(2), async {
            while !root.join("producer-dropped").is_file() || !root.join("sender-closed").is_file()
            {
                sleep(POLL).await;
            }
        })
        .await
        .expect("服务停止后通道任务未释放");
        return;
    }

    for mode in ["sse", "streamed"] {
        let root = tempfile::tempdir().unwrap();
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "shutdown::stream_producers_are_released_on_graceful_shutdown_and_cutoff",
                "--nocapture",
            ])
            .env(STREAM_ROOT, root.path())
            .env(MODE, mode)
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
        let address: SocketAddr = timeout(TIMEOUT, async {
            while let Some(line) = lines.next_line().await.unwrap() {
                if let Some((_, address)) = line.split_once("Server running on http://") {
                    return address.parse().unwrap();
                }
            }
            panic!("{mode} 服务未公布监听地址");
        })
        .await
        .unwrap();
        let mut client = TcpStream::connect(address).await.unwrap();
        client
            .write_all(b"GET /api/held HTTP/1.1\r\nHost: app.test\r\nConnection: close\r\n\r\n")
            .await
            .unwrap();
        let mut wire = Vec::new();
        timeout(TIMEOUT, async {
            let mut chunk = [0; 1024];
            while !wire.windows(12).any(|bytes| bytes == b"stream-ready") {
                let count = client.read(&mut chunk).await.unwrap();
                assert!(
                    count > 0,
                    "{mode} 在发送首块前关闭: {}",
                    String::from_utf8_lossy(&wire)
                );
                wire.extend_from_slice(&chunk[..count]);
            }
        })
        .await
        .unwrap_or_else(|_| panic!("{mode} 未发送首块: {}", String::from_utf8_lossy(&wire)));
        assert!(wire.starts_with(b"HTTP/1.1 200"));
        assert!(!root.path().join("producer-dropped").exists());
        let signal = std::time::Instant::now();
        assert!(
            Command::new("kill")
                .args(["-INT", &child.id().unwrap().to_string()])
                .status()
                .await
                .unwrap()
                .success()
        );
        timeout(TIMEOUT, client.read_to_end(&mut wire))
            .await
            .unwrap()
            .unwrap();
        let complete = wire.ends_with(b"0\r\n\r\n");
        if mode == "sse" {
            assert!(complete);
            assert!(!String::from_utf8_lossy(&wire).contains("</stream>"));
            assert!(signal.elapsed() < Duration::from_secs(3));
        } else {
            assert!(!complete);
            assert!(signal.elapsed() >= Duration::from_secs(1));
        }
        assert!(
            timeout(TIMEOUT, child.wait())
                .await
                .unwrap()
                .unwrap()
                .success(),
            "{mode}"
        );
        assert!(root.path().join("producer-dropped").is_file());
        assert!(root.path().join("sender-closed").is_file());
    }
}

struct WaitForRelease(PathBuf);

impl Middleware for WaitForRelease {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move { Ok(next.run(request).await) })
    }
}

impl TerminableMiddleware for WaitForRelease {
    fn terminate<'a>(
        &'a self,
        request: &'a RequestParts,
        response: &'a ResponseParts,
    ) -> HttpFuture<'a, ()> {
        Box::pin(async move {
            assert_eq!(request.uri.path(), "/api/data");
            assert_eq!(response.status, StatusCode::OK);
            let mut log = fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(self.0.join("callbacks"))
                .await
                .unwrap();
            log.write_all(b"entered\n").await.unwrap();
            log.flush().await.unwrap();
            while !self.0.join("release").exists() {
                sleep(POLL).await;
            }
            log.write_all(b"finished\n").await.unwrap();
            log.flush().await.unwrap();
        })
    }
}

#[tokio::test]
async fn graceful_shutdown_waits_for_termination_after_closing_the_listener() {
    if let Some(root) = std::env::var_os(ROOT).map(PathBuf::from) {
        Application::configure(root.clone())
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"host": "127.0.0.1", "port": 0, "locale": "en"}),
                )]
                .into())
            })
            .with_routing(Routing::default().api(routes))
            .with_middleware(move |middleware| {
                middleware.append_terminable(Arc::new(WaitForRelease(root)));
            })
            .create()
            .unwrap()
            .start()
            .await
            .unwrap();
        return;
    }

    let root = tempfile::tempdir().unwrap();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "shutdown::graceful_shutdown_waits_for_termination_after_closing_the_listener",
            "--nocapture",
        ])
        .env(ROOT, root.path())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let address: SocketAddr = timeout(TIMEOUT, async {
        while let Some(line) = lines.next_line().await.unwrap() {
            if let Some((_, address)) = line.split_once("Server running on http://") {
                return address.parse().unwrap();
            }
        }
        panic!("child exited before announcing the listener");
    })
    .await
    .unwrap();
    let response = send(
        address,
        "GET /api/data HTTP/1.1\r\nHost: app.test\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200 "));
    assert!(response.ends_with("data"));

    let callbacks = root.path().join("callbacks");
    timeout(TIMEOUT, async {
        while fs::read(&callbacks).await.as_deref().ok() != Some(b"entered\n") {
            sleep(POLL).await;
        }
    })
    .await
    .expect("terminable callback did not start");
    assert!(
        Command::new("kill")
            .args(["-INT", &child.id().unwrap().to_string()])
            .status()
            .await
            .unwrap()
            .success()
    );
    timeout(TIMEOUT, async {
        while TcpStream::connect(address).await.is_ok() {
            sleep(POLL).await;
        }
    })
    .await
    .expect("HTTP listener remained open after SIGINT");
    assert!(
        timeout(Duration::from_millis(100), child.wait())
            .await
            .is_err(),
        "process exited before the callback was released"
    );
    fs::write(root.path().join("release"), []).await.unwrap();
    assert!(
        timeout(TIMEOUT, child.wait())
            .await
            .unwrap()
            .unwrap()
            .success()
    );
    assert_eq!(fs::read(callbacks).await.unwrap(), b"entered\nfinished\n");
}
