//! 两阶段使用不同应用根与进程，只通过独立数据库、Redis 和私有桶交接。
use super::*;
use sha2::Digest;
use std::{env, path::Path, thread, time::Instant};
use url::Url;
use uuid::Uuid;
const SECRET: &str = "route-private-key";
const SWEEP: &[&str] = &[
    "webhook-client:recover",
    "--scope=webhook-recovery-scope",
    "--limit=1",
];
fn attachment(id: &str) -> Vec<u8> {
    let mut bytes=format!("--disk\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\n{id}\r\n--disk\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"sample.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
    bytes.extend_from_slice(b"\x00\xffsample\r\n--disk--\r\n");
    bytes
}
fn endpoint(raw: &str) -> Url {
    let url = Url::parse(raw).expect("对象存储地址无效");
    assert!(
        url.has_host()
            && url.username().is_empty()
            && url.password().is_none()
            && url.path() == "/"
            && url.query().is_none()
            && url.fragment().is_none()
            && (url.scheme() == "https"
                || (url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))),
        "对象存储须为 HTTPS 服务根地址，本地回环夹具除外"
    );
    url
}
fn check_private(mut url: Url, identifier: &str, path_style: bool) {
    let bucket = env::var("AWS_BUCKET").unwrap();
    let scope = hex::encode(Sha256::digest(b"webhook-acceptance"));
    let key = format!(
        "webhook-client/{scope}/{}.multipart",
        Uuid::parse_str(identifier).unwrap()
    );
    if path_style {
        url.set_path(&format!("{bucket}/{key}"));
    } else {
        url.set_host(Some(&format!("{bucket}.{}", url.host_str().unwrap())))
            .unwrap();
        url.set_path(&key);
    }
    let out = Command::new("curl")
        .args([
            "-q",
            "-sS",
            "--max-time",
            "15",
            "-w",
            "%{http_code}",
            "-o",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
            url.as_str(),
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"403", "未明确拒绝匿名读取");
}
fn multipart_absent(dir: &Path) -> bool {
    fs::read_dir(dir).unwrap().all(|entry| {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            multipart_absent(&entry.path())
        } else {
            entry
                .path()
                .extension()
                .is_none_or(|ext| ext != "multipart")
        }
    })
}
fn produce(app: &App, body: &[u8], attachment: &[u8]) {
    app.cli(&["migrate", "--force"]);
    let mut server = http::Server::launch(
        app.cmd()
            .env("WEBHOOK_HTTP", "1")
            .env("FIXTURE_CRASH_AFTER_DURABLE_COMMIT", "1"),
    );
    let send = |route: &str, data: &[u8], mime: &str| {
        http::request_bytes(
            app.addr,
            "POST",
            &format!("/api/package/{route}"),
            "*/*",
            [
                ("Content-Type", mime),
                ("Signature", &signature(SECRET, data)),
            ],
            data,
            Duration::from_secs(30),
        )
    };
    assert_eq!(
        send(
            "attachment-disk",
            attachment,
            "multipart/form-data; boundary=disk"
        )
        .unwrap()
        .status(),
        200
    );
    assert!(
        matches!(send("recovery",body,"application/octet-stream"),Err(e) if matches!(e.kind(),std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset))
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = server.child.try_wait().unwrap() {
            assert_eq!(status.code(), Some(80));
            break;
        }
        assert!(Instant::now() < deadline, "已持久化但进程未按预期退出");
        thread::sleep(Duration::from_millis(20));
    }
}
fn takeover(app: &App, body: &[u8], attachment: &[u8], url: Url, path_style: bool) {
    assert!(app.cli(SWEEP).contains("已派发 1 条"));
    for (driver, queue, expected) in [
        ("database", "webhook-receipts", attachment),
        ("redis", "webhook-recovery", body),
    ] {
        let marker = app.root.path().join(format!("{driver}.json"));
        app.run(
            app.cmd().env("WEBHOOK_TEST_RECEIPT_OUTPUT", &marker),
            &[
                "queue:work",
                driver,
                &format!("--queue={queue}"),
                "--once",
                "--tries=1",
            ],
            true,
        );
        let record: Value = serde_json::from_slice(&fs::read(&marker).unwrap()).unwrap();
        assert_eq!(record["body"], json!(expected));
        if driver == "database" {
            assert_eq!(
                record["attachments"]["files"]["0"]["bytes"],
                json!(b"\x00\xffsample")
            );
            check_private(url.clone(), record["id"].as_str().unwrap(), path_style);
        }
    }
    let mut args = SWEEP.to_vec();
    args.push("--pretend");
    assert!(app.cli(&args).contains("可派发 0 条"));
    assert!(multipart_absent(app.root.path()));
}
fn phase(name: &str, run_id: &str) {
    assert_eq!(
        env::var("TEST_WEBHOOK_DISPOSABLE").as_deref(),
        Ok("1"),
        "需要独占且可销毁的验收环境"
    );
    let id = Uuid::parse_str(run_id).unwrap().to_string();
    for key in [
        "DB_URL",
        "DB_CONNECTION",
        "REDIS_URL",
        "APP_KEY",
        "AWS_ENDPOINT",
        "AWS_BUCKET",
        "AWS_DEFAULT_REGION",
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
    ] {
        assert!(env::var(key).is_ok_and(|v| !v.is_empty()), "缺少 {key}");
    }
    assert!(matches!(
        env::var("DB_CONNECTION").unwrap().as_str(),
        "mysql" | "pgsql"
    ));
    let url = endpoint(&env::var("AWS_ENDPOINT").unwrap());
    let prefix = format!("peer-{id}:");
    let path_style = env::var("AWS_USE_PATH_STYLE_ENDPOINT").unwrap_or_else(|_| "true".into());
    let mut app = App::new("peer", None);
    app.vars.extend([
        ("APP_KEY", env::var("APP_KEY").unwrap()),
        ("APP_URL", format!("http://{}", app.addr)),
        (
            "APP_ROUTES_CACHE",
            app.root.path().join("routes.json").to_str().unwrap().into(),
        ),
        ("CACHE_STORE", "redis".into()),
        ("CACHE_PREFIX", format!("{prefix}cache:")),
        ("REDIS_PREFIX", prefix),
        ("REDIS_CACHE_DB", "0".into()),
        ("QUEUE_CONNECTION", "redis".into()),
        ("FIXTURE_RECOVERY_QUEUE", "redis".into()),
        ("FIXTURE_SEND_QUEUE", "redis".into()),
        ("FIXTURE_SPATIE_SECRET", SECRET.into()),
        ("FIXTURE_ATTACHMENT_DISK", "s3".into()),
        (
            "FILESYSTEM_LOCAL_ROOT",
            app.root.path().join("private").to_str().unwrap().into(),
        ),
        ("AWS_USE_PATH_STYLE_ENDPOINT", path_style.clone()),
    ]);
    let file = attachment(&id);
    match name {
        "produce" => produce(&app, id.as_bytes(), &file),
        "takeover" => takeover(&app, id.as_bytes(), &file, url, path_style == "true"),
        _ => panic!("需要 produce 或 takeover"),
    }
}
fn exercise(driver: &'static str) {
    let root = Scratch::new("peer-backends");
    let db = db::Database::new(driver, root.path());
    let redis = redis_service::redis8(15);
    let id = Uuid::new_v4().to_string();
    storage::isolated(|bucket| {
        for name in ["produce", "takeover"] {
            let mut cmd = Command::new(env::current_exe().unwrap());
            cmd.args(["--exact", "peer::handoff", "--nocapture"]);
            db.configure(&mut cmd);
            bucket.configure(&mut cmd);
            cmd.env("WEBHOOK_PEER_PHASE", name)
                .env("WEBHOOK_PEER_ID", &id)
                .env(
                    "APP_KEY",
                    "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
                )
                .env("REDIS_URL", format!("redis://{}", redis.address(6379)))
                .env("TEST_WEBHOOK_DISPOSABLE", "1");
            let result = root.path().join(name);
            assert!(run(cmd.stdout(fs::File::create_new(&result).unwrap()), 300).success());
            assert!(
                fs::read_to_string(result)
                    .unwrap()
                    .contains("test result: ok. 1 passed; 0 failed; 0 ignored;")
            );
        }
    });
}
#[test]
fn handoff() {
    if let Ok(name) = env::var("WEBHOOK_PEER_PHASE") {
        phase(&name, &env::var("WEBHOOK_PEER_ID").unwrap());
    } else {
        db::isolated("peer::handoff", "mysql", || exercise("mysql"));
    }
}
#[test]
fn postgres() {
    db::isolated("peer::postgres", "postgres", || exercise("pgsql"));
}
#[test]
fn reject_unsafe_storage() {
    for raw in [
        "https://user:key@host",
        "https://host/path",
        "https://host/?key=value",
        "https://host/#fragment",
        "http://example.test",
        "http://127.0.0.2",
    ] {
        assert!(std::panic::catch_unwind(|| endpoint(raw)).is_err());
    }
}
