//! 停用扩展前，Redis 队列即使不是默认队列也必须消费完成。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run};
use rusqlite::{Connection, OpenFlags};
#[path = "../../support/redis_service.rs"]
mod cache;
use std::{env, fs, process::Command};

#[test]
fn pending_delayed_and_reserved_prevent_uninstall() {
    // Cargo 同时产出 main 与消费者，沿用 HTTP 验收的依赖和 profile。
    let records = artifacts::build(&[
        "test",
        "--no-run",
        "--test",
        "driver_extensions_app",
        "--features",
        "sms,redis",
    ]);
    let app = artifacts::binary(&records, "main");
    let server = cache::redis8(15);
    let port = server.address(6379).port();
    let redis = |args: &[&str]| server.cli("6379", args);
    let tmp = Scratch::new("extension-redis");
    let root = tmp.path();
    let manifest = root.join("Cargo.toml");
    let original =
        "[package]\nname=\"probe\"\nversion=\"0.1.0\"\n[features]\ndefault=[\"sms\"]\nsms=[]\n";
    fs::write(&manifest, original).unwrap();
    let settings = "APP_ENV=local\nAPP_KEY=01234567890123456789012345678901\n";
    fs::write(root.join(".env"), settings).unwrap();
    let db = root.join("extension.sqlite");
    Connection::open(&db)
        .unwrap()
        .execute_batch("CREATE TABLE preserved (data TEXT);INSERT INTO preserved VALUES ('keep');")
        .unwrap();
    let reject = |reason: &str| {
        let mut cmd = Command::new(&app);
        for (name, _) in env::vars_os() {
            if ["APP_", "DB_", "REDIS_", "QUEUE_", "CACHE_", "SESSION_"]
                .iter()
                .any(|prefix| name.to_string_lossy().starts_with(prefix))
            {
                cmd.env_remove(name);
            }
        }
        let errors = root.join("stderr");
        let status = run(
            cmd.current_dir(root)
                .args(["artisan", "uninstall:sms", "--offline", "--no-interaction"])
                .env_remove("DATABASE_URL")
                .env("APP_BASE_PATH", root)
                .env("DB_CONNECTION", "sqlite")
                .env("DB_DATABASE", &db)
                .env("QUEUE_CONNECTION", "redis")
                .env("REDIS_HOST", "127.0.0.1")
                .env("REDIS_PORT", port.to_string())
                .env("REDIS_PREFIX", "probe[scope]:")
                .env("REDIS_DB", "0")
                .env("CACHE_STORE", "array")
                .env("SESSION_DRIVER", "array")
                .env("CARGO", root.join("missing-cargo"))
                .stderr(fs::File::create(&errors).unwrap()),
            30,
        );
        let diagnostic = fs::read_to_string(errors).unwrap();
        assert_eq!(status.code(), Some(1), "{diagnostic}");
        assert!(diagnostic.contains(reason), "{diagnostic}");
        assert_eq!(fs::read_to_string(&manifest).unwrap(), original);
        assert_eq!(fs::read_to_string(root.join(".env")).unwrap(), settings);
        let conn = Connection::open_with_flags(&db, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        let rows = conn
            .prepare("SELECT data FROM preserved")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows, ["keep"]);
    };
    let prefix = "probe[scope]:queues:nondefault";
    let notify = format!("{prefix}:notify");
    assert_eq!(redis(&["RPUSH", &notify, "1"]), "1");
    for (suffix, score) in [
        ("", None),
        (":delayed", Some("9999999999999")),
        (":reserved", Some("1")),
    ] {
        let key = format!("{prefix}{suffix}");
        let inserted = match score {
            Some(score) => redis(&["ZADD", &key, score, "fixture"]),
            None => redis(&["RPUSH", &key, "fixture"]),
        };
        assert_eq!(inserted, "1");
        reject("仍有待消费、延迟或在途任务");
        assert_eq!(redis(&["EXISTS", &key]), "1");
        if let Some(score) = score {
            assert_eq!(redis(&["ZSCORE", &key, "fixture"]), score);
        } else {
            assert_eq!(redis(&["LRANGE", &key, "0", "-1"]), "fixture");
        }
        assert_eq!(redis(&["DEL", &key]), "1");
    }
    // 仅剩唤醒令牌。用不存在的 Cargo 验证预检已经到达隔离编译阶段。
    reject("无法核对隔离应用的依赖树");
    assert_eq!(redis(&["EXISTS", &notify]), "1");
    assert_eq!(redis(&["LRANGE", &notify, "0", "-1"]), "1");
}
