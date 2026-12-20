//! 真实命令生成的监听器、缓存恢复和 Worker 断连策略。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/child.rs"]
mod child;
use acceptance::{Scratch, run, target_dir};
use artifacts::{binary, build};
use rusqlite::Connection;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

// 两个测试会以不同 feature 生成同名 main，持锁直到各自的消费者退出。
static APP: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn cmd(file: &Path, root: &Path, args: &[&str]) -> Command {
    let mut cmd = Command::new(file);
    for (key, _) in env::vars_os() {
        if [
            "APP_",
            "CACHE_",
            "DB_",
            "LOG_",
            "NEW_RELIC_",
            "OTEL_",
            "QUEUE_",
            "REDIS_",
            "REVERB_",
        ]
        .iter()
        .any(|s| key.to_string_lossy().starts_with(s))
        {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(root)
        .env("APP_BASE_PATH", root)
        .env("APP_ENV", "testing")
        .arg("artisan")
        .args(args);
    cmd
}

#[test]
fn listener_consumer() {
    let _lock = APP.lock().unwrap();
    let artifacts = build(&["build", "--bin", "main"]);
    let artisan = binary(&artifacts, "main");
    let temp = Scratch::new("listener");
    let root = temp.path();
    let mut dirs = BTreeSet::new();
    let mut libs = Vec::new();
    for item in &artifacts {
        let name = item["target"]["name"].as_str().unwrap();
        for f in item["filenames"].as_array().unwrap() {
            let file = Path::new(f.as_str().unwrap());
            let extension = file.extension().and_then(|e| e.to_str());
            if matches!(extension, Some("rlib" | "dylib" | "so" | "dll")) {
                dirs.insert(file.parent().unwrap());
            }
            // 构建脚本与框架的 profile 可能完全相同，框架清单还要求 derive 和 rc。
            let runtime_serde = name == "serde"
                && ["derive", "rc"].iter().all(|need| {
                    item["features"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|f| f == need)
                });
            if extension == Some("rlib") && (name == "openrust" || runtime_serde) {
                libs.push((name, file, &item["profile"]));
            }
        }
    }
    let mut framework = libs.iter().filter(|l| l.0 == "openrust");
    let (_, lib, profile) = *framework.next().unwrap();
    assert!(framework.next().is_none());
    let mut serde = libs.iter().filter(|l| l.0 == "serde" && l.2 == profile);
    let serde_lib = serde.next().unwrap().1;
    assert!(serde.next().is_none());
    for args in [
        &["make:event", "OrderPlaced"][..],
        &["make:listener", "QueueOrder", "--queued"],
        &[
            "make:listener",
            "NotifyOrder",
            "--queued",
            "--event=crate::app::events::order_placed::OrderPlaced",
        ],
    ] {
        assert!(run(&mut cmd(&artisan, root, args), 60).success());
    }
    fs::write(root.join("check.rs"), include_str!("queue/listeners.rs")).unwrap();
    fs::write(
        root.join("deps.args"),
        dirs.iter()
            .map(|d| format!("-Ldependency={}\n", d.display()))
            .collect::<String>(),
    )
    .unwrap();
    let bin = root.join(format!("check{}", env::consts::EXE_SUFFIX));
    assert!(
        run(
            Command::new("rustc")
                .current_dir(root)
                .args(["--edition=2024", "-Dwarnings", "check.rs", "-o"])
                .arg(&bin)
                .args([
                    "@deps.args",
                    "--extern",
                    &format!("openrust={}", lib.display()),
                    "--extern",
                    &format!("serde={}", serde_lib.display())
                ]),
            120
        )
        .success()
    );
    assert!(run(Command::new(bin).current_dir(root), 30).success());
}

#[test]
fn debounce_recovery() {
    let app = binary(
        &build(&[
            "build",
            "--features",
            "new-relic",
            "--test",
            "new_relic_app",
        ]),
        "new_relic_app",
    );
    for operation in ["replace", "isolated-replace"] {
        let temp = Scratch::new("debounce");
        let root = temp.path();
        let db = root.join("db.sqlite");
        fs::File::create_new(&db).unwrap();
        let output = root.join("output");
        let artisan = |args: &[&str]| {
            let mut cmd = cmd(&app, root, args);
            cmd.env("APP_DISABLED_RUNNERS", "queue,schedule")
                .env("DB_CONNECTION", "sqlite")
                .env("DB_DATABASE", &db)
                .env("SESSION_DRIVER", "array")
                .env("CACHE_STORE", "file")
                .env("QUEUE_CONNECTION", "database")
                .env("QUEUE_DEBOUNCE_FAIL_CLOSED", "true")
                .env("NEW_RELIC_ENABLED", "false")
                .stdout(fs::File::create(&output).unwrap());
            assert!(run(&mut cmd, 25).success());
            fs::read_to_string(&output).unwrap()
        };
        artisan(&["migrate", "--force"]);
        artisan(&["telemetry:lifecycle", operation]);
        let worker = || {
            let text = artisan(&[
                "queue:work",
                "database",
                "--queue=telemetry",
                "--once",
                "--tries=3",
                "--json",
            ]);
            serde_json::from_str::<Value>(text.lines().last().unwrap()).unwrap()["status"].clone()
        };
        let cache = root.join("storage/framework/cache/data");
        fs::rename(&cache, root.join("saved")).unwrap();
        for _ in 0..2 {
            assert_eq!(worker(), "released_after_exception");
        }
        if cache.try_exists().unwrap() {
            fs::rename(&cache, root.join("empty")).unwrap();
        }
        fs::rename(root.join("saved"), cache).unwrap();
        let count = |table: &str| {
            Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
                .unwrap()
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| {
                    r.get::<_, i64>(0)
                })
                .unwrap()
        };
        assert_eq!(count("jobs"), 2);
        for expected in ["debounced", "deleted"] {
            assert_eq!(worker(), expected);
        }
        assert_eq!(count("jobs"), 0);
        assert_eq!(count("failed_jobs"), 0);
    }
}

struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        if self.0.try_wait().is_ok_and(|s| s.is_none()) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
#[test]
fn worker_disconnect() {
    let name = "worker_disconnect";
    if env::var("QUEUE_TEST_CHILD").as_deref() != Ok(name) {
        let _lock = APP.lock().unwrap();
        let binary = binary(
            &build(&["build", "--features", "redis", "--bin", "main"]),
            "main",
        );
        let status = Command::new(env!("CARGO_BIN_EXE_horizon-redis"))
            .arg("--")
            .arg(env::current_exe().unwrap())
            .args(["--exact", name, "--nocapture"])
            .env("QUEUE_TEST_CHILD", name)
            .env("QUEUE_TEST_BINARY", binary)
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    let file = PathBuf::from(env::var_os("QUEUE_TEST_BINARY").unwrap());
    assert!(file.canonicalize().unwrap().starts_with(target_dir()));
    let url = env::var("HORIZON_TEST_REDIS_URL").unwrap();
    let id = env::var("HORIZON_ACCEPTANCE_REDIS_ID").unwrap();
    let label = Command::new("docker")
        .args([
            "inspect",
            "--format",
            r#"{{index .Config.Labels "org.openrust.horizon.acceptance.run"}}"#,
            &id,
        ])
        .output()
        .unwrap();
    assert!(label.status.success());
    let label = String::from_utf8(label.stdout).unwrap();
    assert!(!label.trim().is_empty());
    assert_eq!(
        env::var("HORIZON_ACCEPTANCE_REDIS_CONTAINER").unwrap(),
        format!("openrust-horizon-{}", label.trim())
    );
    let port = Command::new("docker")
        .args(["port", &id, "6379/tcp"])
        .output()
        .unwrap();
    assert!(port.status.success());
    let addr = String::from_utf8(port.stdout)
        .unwrap()
        .trim()
        .parse::<std::net::SocketAddr>()
        .unwrap();
    assert!(addr.ip().is_loopback() && url.ends_with(&format!("@{addr}/0")));
    for stop in [true, false] {
        let tmp = Scratch::new("disconnect");
        let root = tmp.path();
        let artisan = |args: &[&str]| {
            let mut cmd = cmd(&file, root, args);
            cmd.env("APP_ENV", "local")
                .env("APP_LOCALE", "en")
                .env("APP_FALLBACK_LOCALE", "en")
                .env("CACHE_STORE", "redis")
                .env("LOG_CHANNEL", "stderr")
                .env("REDIS_URL", &url)
                .env("QUEUE_WORKER_STOP_ON_LOST_CONNECTION", stop.to_string());
            cmd
        };
        assert!(run(&mut artisan(&["queue:pause", "redis:disconnect"]), 20).success());
        let log = root.join("worker.log");
        let output = fs::File::create_new(&log).unwrap();
        let mut worker = Worker(
            artisan(&[
                "queue:work",
                "redis",
                "--queue=disconnect",
                "--json",
                "--sleep=1",
            ])
            .stdout(output.try_clone().unwrap())
            .stderr(output)
            .spawn()
            .unwrap(),
        );
        let until = Instant::now() + Duration::from_secs(20);
        let mut wait = |message: &str| {
            while !String::from_utf8_lossy(&fs::read(&log).unwrap()).contains(message) {
                assert!(
                    worker.0.try_wait().unwrap().is_none() && Instant::now() < until,
                    "等待 {message} 失败"
                );
                thread::sleep(Duration::from_millis(50));
            }
        };
        wait(r#""status":"paused""#);
        let mut conn = redis::Client::open(url.as_str())
            .unwrap()
            .get_connection_with_timeout(Duration::from_secs(5))
            .unwrap();
        conn.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        // GET 会在断线时重试一次。先把独占容器的监听移到未发布端口，
        // 再中断其他连接，使下一次读取和重试都能观测到真实断连。
        let bind = |conn: &mut redis::Connection, port: u16| {
            redis::cmd("CONFIG")
                .arg("SET")
                .arg("port")
                .arg(port)
                .query::<()>(conn)
                .unwrap();
        };
        bind(&mut conn, 6380);
        let killed: u32 = redis::cmd("CLIENT")
            .arg(&["KILL", "TYPE", "normal", "SKIPME", "yes"])
            .query(&mut conn)
            .unwrap();
        assert!(killed >= 1);
        if !stop {
            wait("queue storage operation failed");
            bind(&mut conn, 6379);
            assert!(run(&mut artisan(&["queue:restart"]), 20).success());
        }
        assert!(child::wait(&mut worker.0, 20).success());
        if stop {
            bind(&mut conn, 6379);
        }
        let rows = fs::read_to_string(log).unwrap();
        assert!(rows.contains("queue storage operation failed"));
        let mut stopped = rows
            .lines()
            .filter(|s| s.starts_with('{'))
            .map(|s| serde_json::from_str::<Value>(s).unwrap())
            .filter(|v| v["status"] == "stopped");
        let event = stopped.next().unwrap();
        assert!(stopped.next().is_none());
        assert_eq!(event["jobs_processed"], 0);
        assert_eq!(
            event["reason"],
            if stop {
                "lost_connection"
            } else {
                "restart_signal"
            }
        );
    }
}
