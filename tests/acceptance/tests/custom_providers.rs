//! 不同进程复用已缓存配置，但各自装配自定义驱动。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/http_fixture.rs"]
mod fixture;
#[path = "../../support/live_http.rs"]
pub mod http;

use acceptance::{Scratch, run};
use fixture::{Fixture, Reply};
use serde_json::{Value, json};
use std::{fs, net::TcpListener, process::Command};

#[test]
fn storage_and_sms_across_processes() {
    let records = artifacts::build(&[
        "test",
        "--no-run",
        "--features",
        "sms,redis",
        "--test",
        "driver_extensions_app",
    ]);
    let bin = artifacts::binary(&records, "driver_extensions_app");
    let root = Scratch::new("driver-consumer");
    let supplier = Fixture::new();
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap();
    let endpoint = format!("{}/send", supplier.url());
    let command = |cached: bool| {
        let mut command = Command::new(&bin);
        command
            .current_dir(root.path())
            .env("APP_BASE_PATH", root.path())
            .env("APP_ENV", "testing")
            .env("APP_DEBUG", "false")
            .env("APP_URL", format!("http://{port}"))
            .env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", port.port().to_string())
            .env("CACHE_STORE", "file")
            .env("SESSION_DRIVER", "array")
            .env("APP_DISABLED_RUNNERS", "queue,schedule")
            .env("APP_SUPPORTED_LOCALES", "")
            .env(
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            )
            .env("APP_CONFIG_CACHE", root.path().join("config.json"))
            .env(
                "SMS_EXAMPLE_ENDPOINT",
                if cached {
                    "http://127.0.0.1:1/unreachable"
                } else {
                    &endpoint
                },
            );
        command
    };
    let artisan = |name: &str, cached: bool| {
        let stdout = root.path().join("stdout");
        assert!(
            run(
                command(cached)
                    .args(["artisan", name])
                    .stdout(fs::File::create(&stdout).unwrap()),
                30
            )
            .success()
        );
        fs::read_to_string(stdout).unwrap()
    };
    let receipt = json!({"accepted":true,"id":"example-receipt"});
    for counter in 1..=4 {
        let cached = counter > 2;
        let (output, calls) = supplier.exchange(&[Reply::json(receipt.clone())], || {
            if counter % 2 == 1 {
                artisan("drivers:probe", cached)
            } else {
                let server = http::Server::launch(command(cached).env("DRIVER_HTTP", "1"));
                let reply = server.send("GET", "/drivers", "application/json", None);
                assert_eq!(reply.status(), 200, "{}", reply.body);
                reply.body
            }
        });
        let data: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(data["counter"], counter);
        assert_eq!(data["url"], "https://cdn.example/assets/counter");
        assert_eq!(data["sms"], receipt);
        let call = &calls[0];
        assert_eq!(call.method, "POST");
        assert_eq!(call.uri, "/send");
        assert_eq!(
            call.header("content-length")
                .unwrap()
                .parse::<usize>()
                .unwrap(),
            call.body.len()
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&call.body).unwrap(),
            json!({"to":"+12025550123","text":"probe"})
        );
        if counter % 2 == 0 {
            let action = if cached {
                "config:clear"
            } else {
                "config:cache"
            };
            supplier.exchange(&[], || artisan(action, cached));
            assert_eq!(root.path().join("config.json").exists(), !cached);
        }
    }
}
