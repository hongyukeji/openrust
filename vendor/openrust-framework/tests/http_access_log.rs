use std::{io, net::SocketAddr, path::Path, sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use futures_util::stream;
use openrust::{
    console::theme::elapsed,
    contracts::http::Kernel as _,
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{Body, File, Response, StatusCode, Streamed},
    support::facades::Route,
    testing::TestApp,
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
};

const TIMEOUT: Duration = Duration::from_secs(5);

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    incoming: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(incoming).await
}

fn configuration(environment: &str) -> std::collections::BTreeMap<String, Value> {
    [
        ("app".into(), json!({"env": environment, "locale": "en"})),
        (
            "logging".into(),
            json!({
                "default": "http",
                "channels": {"http": {
                    "driver": "single", "formatter": "json", "path": "http.log", "level": "debug"
                }}
            }),
        ),
    ]
    .into()
}

async fn listen(root: &Path, local: bool) -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let app = Application::configure(root.to_path_buf())
        .with_config(if local {
            |_, _| Ok(configuration("local"))
        } else {
            |_, _| Ok(configuration("production"))
        })
        .with_routing(Routing::default().api(|| {
            Route::get("/file", || File::new("payload.txt"))?;
            Route::get("/empty", || File::new("empty.txt"))?;
            Route::get("/no-content", || StatusCode::NO_CONTENT)?;
            Route::get("/stream", || Streamed::new(stream::iter(["one", "two"])))?;
            Route::get("/held", || {
                Streamed::channel(|sender| async move {
                    sender.send("stream-ready").await?;
                    std::future::pending().await
                })
            })?;
            Route::get("/failed", || {
                let chunks = stream::unfold(0, |part| async move {
                    match part {
                        0 => Some((Ok::<_, io::Error>("error-start"), 1)),
                        1 => {
                            sleep(Duration::from_millis(50)).await;
                            Some((Err(io::Error::other("body error")), 2))
                        }
                        _ => None,
                    }
                });
                Response::new((StatusCode::ACCEPTED, Body::from_stream(chunks)))
            })?;
            Ok(())
        }))
        .create()
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = transport.with_state(Arc::new(kernel)).into_make_service();
    let task = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    (address, task)
}

async fn request(
    address: SocketAddr,
    method: &str,
    target: &str,
    id: &str,
    headers: &str,
) -> TcpStream {
    let mut client = TcpStream::connect(address).await.unwrap();
    client
        .write_all(
            format!(
                "{method} {target} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nX-Request-Id: {id}\r\n{headers}\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    client
}

fn records(root: &Path) -> Vec<Value> {
    std::fs::read_to_string(root.join("http.log"))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

async fn record(root: &Path, id: &str) -> Value {
    timeout(TIMEOUT, async {
        loop {
            if let Some(record) = records(root)
                .into_iter()
                .find(|record| record["context"]["request_id"] == id)
            {
                return record;
            }
            sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("缺少请求 {id} 的访问日志"))
}

#[tokio::test]
async fn completed_transports_record_the_response_status_once() {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("payload.txt"), "0123456789").unwrap();
    std::fs::write(root.path().join("empty.txt"), []).unwrap();
    let (address, task) = listen(root.path(), true).await;

    for (id, method, path, headers, status, payload) in [
        ("whole", "GET", "/file", "", 200, "0123456789"),
        ("range", "GET", "/file", "Range: bytes=2-4\r\n", 206, "234"),
        ("head", "HEAD", "/file", "", 200, ""),
        ("empty", "GET", "/empty", "", 200, ""),
        ("no-content", "GET", "/no-content", "", 204, ""),
        ("stream", "GET", "/stream", "", 200, "one\r\n3\r\ntwo"),
    ] {
        let target = format!("/api{path}?token=secret");
        let mut client = request(address, method, &target, id, headers).await;
        let mut raw = String::new();
        timeout(TIMEOUT, client.read_to_string(&mut raw))
            .await
            .unwrap()
            .unwrap();
        assert!(raw.starts_with(&format!("HTTP/1.1 {status} ")), "{raw}");
        let body = raw.split_once("\r\n\r\n").unwrap().1;
        if payload.is_empty() {
            assert!(body.is_empty(), "{raw}");
        } else {
            assert!(body.contains(payload), "{raw}");
        }
        let line = record(root.path(), id).await;
        assert_eq!(line["level"], 200);
        assert_eq!(line["context"]["status"], status);
        assert_eq!(line["context"]["method"], method);
        assert_eq!(line["context"]["path"], format!("/api{path}"));
        let duration_ms = line["context"]["duration_ms"].as_f64().unwrap();
        let rendered = elapsed(Duration::from_secs_f64(duration_ms / 1000.0));
        assert_eq!(
            line["message"],
            format!("{method} /api{path} {status} {rendered}")
        );
        assert!(!line.to_string().contains("token=secret"));
    }
    assert_eq!(records(root.path()).len(), 6);
    task.abort();
}

#[tokio::test]
async fn artisan_formats_elapsed_times_at_rounded_unit_boundaries() {
    use std::fmt::Write as _;

    const CASES: [(Duration, &str); 10] = [
        (Duration::ZERO, "0.0ms"),
        (Duration::from_micros(12_340), "12.3ms"),
        (Duration::from_micros(999_949), "999.9ms"),
        (Duration::from_micros(999_950), "1.00s"),
        (Duration::from_micros(59_994_999), "59.99s"),
        (Duration::from_micros(59_995_000), "1m"),
        (Duration::from_millis(65_900), "1m 5s"),
        (Duration::from_secs(8_100), "2h 15m"),
        (Duration::from_secs(367_200), "4d 6h"),
        (Duration::from_secs(86_460), "1d"),
    ];
    let mut app = TestApp::create(|builder| {
        builder.with_artisan_commands(|artisan| {
            artisan.command("test:elapsed", |output| {
                for (duration, _) in CASES {
                    writeln!(output.stdout, "{}", elapsed(duration)).unwrap();
                }
            })?;
            Ok(())
        })
    })
    .unwrap();

    let command = app.artisan(["test:elapsed"]).await;
    command.assert_successful();
    assert_eq!(
        command.stdout.lines().collect::<Vec<_>>(),
        CASES.map(|(_, expected)| expected)
    );
}

#[tokio::test]
async fn client_disconnect_and_body_failure_are_recorded_at_transport_end() {
    let root = tempfile::tempdir().unwrap();
    let (address, task) = listen(root.path(), false).await;
    let mut held = request(address, "GET", "/api/held", "cancelled", "").await;
    let mut received = Vec::new();
    timeout(TIMEOUT, async {
        while !received.windows(12).any(|bytes| bytes == b"stream-ready") {
            assert_ne!(held.read_buf(&mut received).await.unwrap(), 0);
        }
    })
    .await
    .unwrap();
    assert!(records(root.path()).is_empty());
    drop(held);
    let cancelled = record(root.path(), "cancelled").await;
    assert_eq!(cancelled["level"], 100);
    assert_eq!(cancelled["context"]["status"], 499);

    let mut failed = request(address, "GET", "/api/failed", "failed", "").await;
    let mut raw = String::new();
    timeout(TIMEOUT, failed.read_to_string(&mut raw))
        .await
        .unwrap()
        .unwrap();
    assert!(raw.starts_with("HTTP/1.1 202 "), "{raw}");
    assert!(raw.contains("error-start"), "{raw}");
    assert!(!raw.ends_with("0\r\n\r\n"), "{raw}");
    let failure = record(root.path(), "failed").await;
    assert_eq!(failure["context"]["status"], 202);
    assert_eq!(records(root.path()).len(), 2);
    task.abort();
}
