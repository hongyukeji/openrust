use std::{net::SocketAddr, sync::Arc, time::Duration};

use openrust::{
    foundation::{Application, configuration::Routing},
    http::HttpFuture,
    support::{ProviderResult, ServiceProvider},
};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    sync::Notify,
    time::{sleep, timeout},
};

struct BootstrapGate {
    release: Arc<Notify>,
    fail: bool,
}

impl ServiceProvider for BootstrapGate {
    fn boot<'a>(&'a mut self, _: &'a Application) -> HttpFuture<'a, ProviderResult> {
        Box::pin(async move {
            self.release.notified().await;
            if self.fail {
                return Err(std::io::Error::other("fixture bootstrap failure").into());
            }
            Ok(())
        })
    }
}

async fn request(address: SocketAddr, method: &str, path: &str, accept: &str) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = loop {
            match TcpStream::connect(address).await {
                Ok(stream) => break stream,
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                    sleep(Duration::from_millis(15)).await;
                }
                Err(error) => panic!("{error}"),
            }
        };
        let wire = format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nAccept: {accept}\r\nConnection: close\r\n\r\n");
        stream.write_all(wire.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        response
    })
    .await
    .unwrap()
}

fn assert_access_log(root: &std::path::Path, response: &str, path: &str, status: u16) {
    let id = response
        .lines()
        .find_map(|line| line.strip_prefix("x-request-id: "))
        .expect("HTTP 响应应带有请求标识");
    let log = std::fs::read_to_string(root.join("access.log")).unwrap();
    let entries: Vec<_> = log
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|entry| entry["context"]["request_id"] == id)
        .collect();
    assert_eq!(entries.len(), 1, "每个请求只应产出一条访问日志");
    assert_eq!(entries[0]["context"]["path"], path);
    assert_eq!(entries[0]["context"]["status"], status);
    assert!(!log.contains("fixture-bypass"));
}

async fn verify_startup(
    fail: bool,
    health: &'static str,
    other_health: &'static str,
    custom_storage: bool,
) {
    let directory = tempfile::tempdir().unwrap();
    let probe = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = probe.local_addr().unwrap();
    drop(probe);
    std::fs::write(directory.path().join("port"), address.port().to_string()).unwrap();
    let storage = directory.path().join(if custom_storage {
        "custom-storage"
    } else {
        "storage"
    });
    let marker = storage.join("framework/down");
    std::fs::create_dir_all(marker.parent().unwrap()).unwrap();
    std::fs::write(
        &marker,
        json!({
            "template": "<h1>Early maintenance snapshot</h1>",
            "retry": 60,
            "redirect": "/offline",
            "secret": "fixture-bypass",
            "status": 503
        })
        .to_string(),
    )
    .unwrap();

    let release = Arc::new(Notify::new());
    let app = Application::configure(directory.path().to_path_buf())
        .with_config(|base, _| {
            let port: u16 = std::fs::read_to_string(base.join("port"))
                .unwrap()
                .parse()
                .unwrap();
            Ok([
                (
                    "app".to_owned(),
                    json!({"host":"127.0.0.1","port":port,"locale":"en"}),
                ),
                (
                    "logging".to_owned(),
                    json!({"default":"access","channels":{"access":{
                        "driver":"single","path":"access.log","formatter":"json","level":"debug"
                    }}}),
                ),
            ]
            .into())
        })
        .with_providers(vec![Box::new(BootstrapGate {
            release: release.clone(),
            fail,
        })])
        .with_routing(Routing::default().health(health))
        .create()
        .unwrap();

    if custom_storage {
        app.use_storage_path(&storage).unwrap();
    }
    let service = tokio::task::spawn_local(app.start());
    let html = request(address, "GET", "/offline", "text/html").await;
    assert!(html.starts_with("HTTP/1.1 503 "), "{html}");
    assert!(html.contains("retry-after: 60"));
    assert!(html.contains("Early maintenance snapshot"));
    assert_access_log(directory.path(), &html, "/offline", 503);
    for path in [
        "/offline/",
        "/offline?from=deploy",
        "/fixture-bypass?from=deploy",
    ] {
        let redirect = request(address, "GET", path, "text/html").await;
        assert!(redirect.starts_with("HTTP/1.1 302 "), "{redirect}");
        assert!(redirect.contains("location: /offline"));
        let expected = match path {
            "/fixture-bypass?from=deploy" => "/[redacted]",
            "/offline/" => "/offline/",
            _ => "/offline",
        };
        assert_access_log(directory.path(), &redirect, expected, 302);
    }
    let head = request(address, "HEAD", "/offline", "text/html").await;
    assert!(head.starts_with("HTTP/1.1 503 "), "{head}");
    assert!(head.split_once("\r\n\r\n").unwrap().1.is_empty());
    assert_access_log(directory.path(), &head, "/offline", 503);
    let redirect = request(address, "GET", "/", "text/html").await;
    assert!(redirect.starts_with("HTTP/1.1 302 "), "{redirect}");
    assert!(redirect.contains("location: /offline"));
    let unrelated = request(address, "GET", other_health, "text/html").await;
    assert!(unrelated.starts_with("HTTP/1.1 302 "), "{unrelated}");
    let waiting = tokio::spawn(async move { request(address, "GET", health, "text/html").await });
    sleep(Duration::from_millis(50)).await;
    assert!(
        !waiting.is_finished(),
        "an excluded request must wait for the normal kernel"
    );

    release.notify_one();
    let passed = waiting.await.unwrap();
    if fail {
        assert!(passed.starts_with("HTTP/1.1 500 "), "{passed}");
        assert_access_log(directory.path(), &passed, health, 500);
        let html = request(address, "GET", "/offline", "text/html").await;
        assert!(html.starts_with("HTTP/1.1 503 "), "{html}");
        std::fs::remove_file(marker).unwrap();
        assert!(
            timeout(Duration::from_secs(3), service)
                .await
                .unwrap()
                .unwrap()
                .is_err()
        );
    } else {
        assert!(passed.starts_with("HTTP/1.1 200 "), "{passed}");
        assert!(passed.contains("Application up"), "{passed}");
        assert_access_log(directory.path(), &passed, health, 200);
        let bypass = request(address, "GET", "/fixture-bypass", "text/html").await;
        assert!(bypass.starts_with("HTTP/1.1 302 "), "{bypass}");
        assert_access_log(directory.path(), &bypass, "/[redacted]", 302);
        let json = request(address, "GET", health, "application/json").await;
        assert!(json.starts_with("HTTP/1.1 200 "), "{json}");
        assert!(json.ends_with(r#"{"status":"up"}"#), "{json}");
        let unrelated = request(address, "GET", other_health, "application/json").await;
        assert!(unrelated.starts_with("HTTP/1.1 503 "), "{unrelated}");
        for path in ["/offline/", "/offline?from=deploy"] {
            let html = request(address, "GET", path, "text/html").await;
            assert!(html.starts_with("HTTP/1.1 503 "), "{html}");
            assert!(html.contains("Early maintenance snapshot"));
        }
        std::fs::remove_file(marker).unwrap();
        let restored = request(address, "GET", "/offline", "text/html").await;
        assert!(restored.starts_with("HTTP/1.1 404 "), "{restored}");
        service.abort();
        let _ = service.await;
    }
}

#[tokio::test]
async fn prerender_serves_while_bootstrap_waits_and_hands_off_to_the_kernel() {
    tokio::task::LocalSet::new()
        .run_until(async {
            tokio::join!(
                verify_startup(false, "/up", "/status/ready", false),
                verify_startup(false, "/status/ready", "/up", true),
            );
        })
        .await;
}

#[tokio::test]
async fn prerender_stays_available_after_a_bootstrap_failure_until_up() {
    tokio::task::LocalSet::new()
        .run_until(verify_startup(true, "/up", "/status/ready", true))
        .await;
}
