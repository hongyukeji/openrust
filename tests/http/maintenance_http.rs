#[path = "../support/live_http.rs"]
mod live_http;
use live_http::{Reply, Server};
use openrust::testing::TestApp;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn command(root: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_main"));
    command
        .env("APP_BASE_PATH", root)
        .env("APP_DEBUG", "false")
        .env("APP_LOCALE", "en")
        .env("APP_KEY", "01234567890123456789012345678901")
        .env("SESSION_DRIVER", "array");
    command
}

fn artisan(root: &Path, args: &[&str]) -> Output {
    command(root).arg("artisan").args(args).output().unwrap()
}

fn success(root: &Path, args: &[&str]) -> String {
    let output = artisan(root, args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

impl Server {
    fn start(root: &Path, config: &[(&str, &str)]) -> Self {
        Self::launch(
            command(root)
                .env("APP_DISABLED_RUNNERS", "queue,schedule")
                .envs(config.iter().copied()),
        )
    }
    fn request(&self, method: &str, path: &str, accept: &str, cookie: Option<&str>) -> Reply {
        self.send(method, path, accept, cookie.map(|value| ("Cookie", value)))
    }
}

#[test]
fn artisan_maintenance_changes_live_http_and_isolates_application_roots() {
    let first = TestApp::create(|app| app).unwrap();
    let second = TestApp::create(|app| app).unwrap();
    let root = first.root();
    let views = root.join("resources/views");
    fs::create_dir_all(&views).unwrap();
    fs::write(views.join("welcome.blade.html"), "<p>Maintenance test</p>").unwrap();
    fs::create_dir_all(second.root().join("resources/views")).unwrap();
    fs::write(
        second.root().join("resources/views/welcome.blade.html"),
        "<p>Second application</p>",
    )
    .unwrap();
    let view = views.join("offline.blade.html");
    fs::write(
        &view,
        "<p>Scheduled maintenance, retry {{ $retryAfter }}</p>",
    )
    .unwrap();

    let file = [("APP_MAINTENANCE_DRIVER", "file")];
    let live = Server::start(root, &file);
    let other = Server::start(second.root(), &file);
    let get = |path, accept, cookie| live.request("GET", path, accept, cookie);
    assert_eq!(get("/up", "text/html", None).status(), 200);
    assert!(success(root, &["up"]).contains("already up"));
    assert!(success(root, &["down"]).contains("now in maintenance"));
    let marker: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("storage/framework/down")).unwrap()).unwrap();
    assert_eq!(marker["except"], serde_json::json!(["up"]));
    assert_eq!(get("/up", "text/html", None).status(), 200);
    assert_eq!(get("/", "text/html", None).status(), 503);
    assert_eq!(other.request("GET", "/", "text/html", None).status(), 200);

    let failed = artisan(root, &["down", "--render=missing-view"]);
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("Failed to enter maintenance mode"));
    assert_eq!(get("/up", "text/html", None).status(), 200);
    assert_eq!(get("/", "text/html", None).status(), 503);

    assert!(
        success(
            root,
            &[
                "down",
                "--render=offline",
                "--redirect=unavailable",
                "--retry=60",
                "--refresh=15",
                "--status=502",
                "--secret=maintenance-test-bypass",
            ]
        )
        .contains("options updated")
    );
    let probe = get("/up", "application/json", None);
    assert_eq!(probe.status(), 200);
    assert_eq!(probe.body, r#"{"status":"up"}"#);
    assert_eq!(probe.header("retry-after"), None);
    let head = live.request("HEAD", "/up", "text/html", None);
    assert_eq!(head.status(), 200);
    assert!(head.body.is_empty());
    let redirect = get("/", "text/html", None);
    assert_eq!(redirect.status(), 302);
    assert!(
        redirect
            .header("location")
            .unwrap()
            .ends_with("/unavailable")
    );
    fs::write(&view, "Changed source").unwrap();
    let html = get("/unavailable/?from=deploy", "text/html", None);
    assert_eq!(html.status(), 502);
    assert!(
        html.body.contains("Scheduled maintenance, retry 60"),
        "{}",
        html.body
    );
    assert_eq!(html.header("retry-after"), Some("60"));
    assert_eq!(html.header("refresh"), Some("15"));
    let json = get("/", "application/json", None);
    assert_eq!(json.status(), 502);
    assert_eq!(json.header("content-type"), Some("application/json"));
    assert_eq!(json.header("retry-after"), Some("60"));
    let payload: serde_json::Value = serde_json::from_str(&json.body).unwrap();
    assert_eq!(payload["message"], "Service Unavailable");
    assert!(
        live.request("HEAD", "/unavailable", "text/html", None)
            .body
            .is_empty()
    );

    let bypass = get("/maintenance-test-bypass/?from=deploy", "text/html", None);
    assert_eq!(bypass.status(), 302);
    assert_eq!(
        bypass.header("location").unwrap().trim_end_matches('/'),
        format!("http://{}", live.address)
    );
    let cookie = bypass.header("set-cookie").unwrap();
    assert!(cookie.to_ascii_lowercase().contains("httponly"));
    assert_eq!(bypass.header("cache-control"), Some("no-store, private"));
    let cookie = cookie.split(';').next().unwrap();
    assert!(cookie.starts_with("maintenance_bypass="));
    assert_eq!(get("/", "application/json", Some(cookie)).status(), 200);
    assert_eq!(
        get("/", "application/json", Some("maintenance_bypass=invalid")).status(),
        502
    );

    success(
        root,
        &["down", "--with-secret", "--retry=2028-06-05T14:30:00Z"],
    );
    let state: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join("storage/framework/down")).unwrap()).unwrap();
    let generated = state["secret"].as_str().unwrap();
    assert_eq!(generated.len(), 32);
    assert_ne!(generated, "maintenance-test-bypass");
    let rejected = get("/", "application/json", Some(cookie));
    assert_eq!(rejected.status(), 503);
    assert_eq!(
        rejected.header("retry-after"),
        Some("Mon, 05 Jun 2028 14:30:00 GMT")
    );
    assert!(success(root, &["up"]).contains("now live"));
    assert_eq!(get("/", "text/html", None).status(), 200);
    assert!(success(root, &["up"]).contains("already up"));
}

#[test]
fn artisan_maintenance_cache_is_shared_by_http_instances() {
    let Ok(port) = std::env::var("TEST_REDIS_PORT") else {
        return;
    };
    let first = TestApp::create(|app| app).unwrap();
    let second = TestApp::create(|app| app).unwrap();
    let prefix = format!(
        "maintenance_http_{}",
        first.root().file_name().unwrap().to_string_lossy()
    );
    let settings = [
        ("APP_MAINTENANCE_DRIVER", "cache"),
        ("APP_MAINTENANCE_STORE", "redis"),
        ("CACHE_PREFIX", prefix.as_str()),
        ("REDIS_HOST", "127.0.0.1"),
        ("REDIS_PORT", port.as_str()),
    ];
    let first_server = Server::start(first.root(), &settings);
    let second_server = Server::start(second.root(), &settings);
    let run = |root: &Path, action| {
        let output = command(root)
            .args(["artisan", action])
            .envs(settings)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    };
    run(first.root(), "down");
    let before = [&first_server, &second_server].map(|server| {
        assert_eq!(
            server
                .request("GET", "/up", "application/json", None)
                .status(),
            200
        );
        server
            .request(
                "GET",
                "/maintenance-probe-missing",
                "application/json",
                None,
            )
            .status()
    });
    run(second.root(), "up");
    assert_eq!(before, [503, 503]);
    for server in [&first_server, &second_server] {
        assert_eq!(
            server
                .request(
                    "GET",
                    "/maintenance-probe-missing",
                    "application/json",
                    None
                )
                .status(),
            404
        );
    }
    assert!(!first.root().join("storage/framework/down").exists());
    assert!(!second.root().join("storage/framework/down").exists());
}

#[test]
fn artisan_prerenders_references_standard_maintenance_error_view() {
    let fixture = TestApp::create(|app| app).unwrap();
    let root = fixture.root();
    let live = Server::start(root, &[("APP_MAINTENANCE_DRIVER", "file")]);
    success(root, &["down", "--render=errors::503"]);
    let default = live.request("GET", "/", "text/html", None);
    assert_eq!(default.status(), 503);
    assert!(default.body.contains("Service Unavailable"));

    let custom = root.join("resources/views/errors");
    fs::create_dir_all(&custom).unwrap();
    fs::write(
        custom.join("503.blade.html"),
        "<p>Back after {{ $retryAfter }}</p>",
    )
    .unwrap();
    success(root, &["down", "--render=errors::503", "--retry=120"]);
    let custom = live.request("GET", "/", "text/html", None);
    assert_eq!(custom.status(), 503);
    assert!(custom.body.contains("Back after 120"));
    success(root, &["up"]);
}
