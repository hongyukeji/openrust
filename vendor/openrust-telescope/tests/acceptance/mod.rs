//! 通过真实 Artisan、浏览器和 SQLite 检查安装与诊断边界。
#[path = "../../../../tests/support/docker_service.rs"]
pub mod service;
mod worker;
use acceptance::{
    Scratch,
    example::{Server, artisan, binary},
    run, source,
};
use rusqlite::Connection;
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

const DASH: &str = "telescope-acceptance";
const SENSITIVE: &str = "telescope-sensitive";

fn configure<'a>(cmd: &'a mut Command, root: &Path) -> &'a mut Command {
    cmd.current_dir(source())
        .env("APP_BASE_PATH", root)
        .env("TMPDIR", root)
        .env("TMP", root)
        .env("TEMP", root)
        .env("LOG_CHANNEL", "null")
}
fn command(name: &str, root: &Path, args: &[&str]) -> Command {
    let mut cmd = artisan(name, root, args);
    configure(&mut cmd, root);
    cmd
}
#[test]
fn install_and_publish_preserve_overrides() {
    let app = Scratch::new("telescope-install");
    let root = app.path();
    for file in [
        "Cargo.toml",
        "config/mod.rs",
        "bootstrap/providers.rs",
        "app/providers/mod.rs",
    ] {
        let dst = root.join(file);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::copy(source().join(file), dst).unwrap();
    }
    let execute = |name: &str| {
        assert!(run(command(DASH, root, &[name]).env("APP_ENV", "testing"), 20).success())
    };
    let snapshot = || {
        [
            "config/telescope.rs",
            "config/mod.rs",
            "app/providers/telescope_service_provider.rs",
            "app/providers/mod.rs",
            "bootstrap/providers.rs",
        ]
        .map(|name| fs::read_to_string(root.join(name)).unwrap())
    };
    execute("telescope:install");
    let first = snapshot();
    assert!(first[1].contains("mod telescope;"));
    assert!(first[1].contains("values.insert(\"telescope\".to_owned(), telescope::load(env)?);"));
    assert_eq!(first[4].matches("Box::new(crate::app::providers::telescope_service_provider::TelescopeServiceProvider)").count(),1);
    execute("telescope:install");
    assert_eq!(first, snapshot());
    for name in [
        "config/telescope.rs",
        "app/providers/telescope_service_provider.rs",
    ] {
        writeln!(
            fs::OpenOptions::new()
                .append(true)
                .open(root.join(name))
                .unwrap(),
            "\n// 应用定制内容"
        )
        .unwrap();
    }
    let customized = snapshot();
    for name in ["telescope:install", "telescope:publish"] {
        execute(name);
        assert_eq!(customized, snapshot());
    }
}

fn logs() -> PathBuf {
    let dir = source()
        .join("target/tmp/telescope")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&dir).unwrap();
    dir
}
// curl 解码分块响应，不跟随重定向，测试负载只发往当前回环端口。
fn request(url: &str, headers: &[&str], body: Option<&str>, seconds: &str) -> (u16, String) {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-q",
        "--noproxy",
        "*",
        "--max-time",
        seconds,
        "-sS",
        "--write-out",
        "\n%{http_code}",
    ]);
    for header in headers {
        cmd.args(["-H", header]);
    }
    if let Some(data) = body {
        cmd.args(["--data-binary", data]);
    }
    let out = cmd.arg(url).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let result = String::from_utf8(out.stdout).unwrap();
    let (body, status) = result.rsplit_once('\n').unwrap();
    (status.parse().unwrap(), body.to_owned())
}
#[test]
fn dashboard_and_disabled_recording() {
    for disabled in ["0", "1"] {
        let app = Scratch::new("telescope-dashboard");
        let root = app.path();
        let db = root.join("database.sqlite");
        Connection::open(&db).unwrap().execute_batch("CREATE TABLE jobs (id INTEGER PRIMARY KEY AUTOINCREMENT, queue TEXT NOT NULL, payload TEXT NOT NULL, attempts INTEGER NOT NULL, reserved_at INTEGER, available_at INTEGER NOT NULL, created_at INTEGER NOT NULL)").unwrap();
        fs::create_dir(root.join("sessions")).unwrap();
        let build = |args: &[&str]| {
            let mut cmd = command(DASH, root, args);
            cmd.env("TELESCOPE_PROBE_DISABLED", disabled);
            cmd
        };
        assert!(run(&mut build(&["migrate", "--force"]), 30).success());
        let server = Server::launch(
            &mut build(&[]),
            &logs().join("dashboard.log"),
            Duration::from_secs(20),
        );
        let base = format!("http://{}", server.address);
        let get =
            |path: &str, headers: &[&str]| request(&format!("{base}{path}"), headers, None, "2").0;
        let operator = "x-test-operator: operator";
        let endpoint = "/diagnostics/telescope";
        assert_eq!(get(endpoint, &[]), 403);
        assert_eq!(get("/telescope", &[operator]), 404);
        assert_eq!(get(endpoint, &[operator, "Host: other.example"]), 404);
        assert_eq!(get("/api/probe", &[]), 200);
        if disabled == "1" {
            assert_eq!(
                Connection::open(db)
                    .unwrap()
                    .query_row("SELECT COUNT(*) FROM telescope_entries", [], |r| r
                        .get::<_, i64>(0))
                    .unwrap(),
                0
            );
        } else {
            assert!(
                run(
                    configure(&mut Command::new("node"), root)
                        .env("TELESCOPE_PROBE_DISABLED", disabled)
                        .arg(source().join("vendor/openrust-telescope/tests/dashboard_browser.mjs"))
                        .arg(format!("{base}{endpoint}"))
                        .arg(binary(DASH)),
                    75
                )
                .success()
            );
        }
    }
}

fn wait_entries(db: &Connection, after: i64, count: usize) -> Vec<(String, String)> {
    let start = Instant::now();
    let mut query = db
        .prepare("SELECT type, content FROM telescope_entries WHERE rowid > ? ORDER BY rowid")
        .unwrap();
    loop {
        let entries = query
            .query_map([after], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        if entries.iter().filter(|(kind, _)| kind == "request").count() >= count {
            return entries;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "未收到预期记录");
        thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn redact_sensitive_requests_only() {
    let app = Scratch::new("telescope-sensitive");
    let root = app.path();
    let db = Connection::open(root.join("database.sqlite")).unwrap();
    let build = |args: &[&str]| {
        let mut cmd = command(SENSITIVE, root, args);
        cmd.env("USER_STARTER_DIAG_DATABASE", "sqlite")
            .env("USER_STARTER_DIAG_QUEUE", "database")
            .env_remove("USER_STARTER_DIAG_SMTP_PORT")
            .env_remove("USER_STARTER_DIAG_REDIS_URL");
        cmd
    };
    assert!(run(&mut build(&["migrate", "--force"]), 60).success());
    let server = Server::launch(
        &mut build(&[]),
        &logs().join("sensitive.log"),
        Duration::from_secs(20),
    );
    let send = |path: &str, sensitive: bool| {
        request(
            &format!("http://{}{path}", server.address),
            &[
                "Content-Type: application/json",
                "Authorization: Bearer PRIVATE-BEARER",
                "Cookie: session=PRIVATE-SESSION",
                "X-Auth-Confirmation: PRIVATE-PROOF",
            ],
            sensitive.then_some(r#"{"password":"PRIVATE-PASSWORD","code":"PRIVATE-BODY"}"#),
            "5",
        )
    };
    let sequence = || {
        db.query_row(
            "SELECT COALESCE(MAX(rowid),0) FROM telescope_entries",
            [],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    };
    assert_eq!(send("/missing", false).0, 404);
    wait_entries(&db, 0, 1);
    let before = sequence();
    let (status, body) = send("/api/reset/PRIVATE-PATH?code=PRIVATE-QUERY", true);
    assert_eq!(status, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&body).unwrap()["token"],
        "PRIVATE-TOKEN"
    );
    assert_eq!(send("/api/reset/fail?code=PRIVATE-QUERY", true).0, 403);
    let entries = wait_entries(&db, before, 2);
    assert_eq!(entries.len(), 2);
    for (kind, content) in entries {
        assert_eq!(kind, "request");
        assert!(!content.contains("PRIVATE"));
        let value: Value = serde_json::from_str(&content).unwrap();
        assert_eq!(value["sensitive"], true);
        assert_eq!(value["uri"], "/api/reset/{token}");
        for key in ["payload", "response"] {
            assert_eq!(value[key], "[redacted]");
        }
    }
    let before = sequence();
    assert_eq!(send("/api/ordinary", false).0, 200);
    let entries = wait_entries(&db, before, 1);
    for kind in ["request", "query", "mail"] {
        assert!(entries.iter().any(|r| r.0 == kind));
    }
    assert!(
        entries
            .iter()
            .any(|r| r.0 == "mail" && r.1.contains("PRIVATE-MAIL"))
    );
    // 缺失模板应在入队前失败，不能产生待处理或失败任务。
    assert_eq!(send("/api/queue/missing", false).0, 500);
    for table in ["jobs", "failed_jobs"] {
        let count: i64 = db
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
    }
}
