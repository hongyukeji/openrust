//! 真实队列和独立 Worker。MySQL 分支通过项目夹具重新进入同一个测试。
use super::{SENSITIVE, Server, command, logs, request};
use crate::service::{self, MAILPIT, Service};
use acceptance::{Scratch, run, source};
use serde_json::{Value, json};
use std::{
    env, fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[test]
fn database() {
    verify("database", false)
}
#[test]
fn redis() {
    verify("redis", false)
}
#[test]
fn mysql_database() {
    verify("database", true)
}
#[test]
fn mysql_redis() {
    verify("redis", true)
}

fn mysql_ready(queue: &str) -> bool {
    let test = format!("worker::mysql_{queue}");
    if env::var("TELESCOPE_ISOLATED_CASE").as_deref() != Ok(test.as_str()) {
        let mut cmd = if cfg!(windows) {
            let mut cmd = Command::new("py");
            cmd.arg("-3");
            cmd
        } else {
            Command::new("python3")
        };
        let result = cmd
            .args(["-B", "scripts/fixtures/mysql_acceptance.py", "--"])
            .arg(env::current_exe().unwrap())
            .args(["--exact", &test, "--nocapture"])
            .env("TELESCOPE_ISOLATED_CASE", test)
            .current_dir(source())
            .status()
            .unwrap();
        assert!(result.success());
        return false;
    }
    assert_eq!(env::var("REQUIRE_MYSQL").as_deref(), Ok("1"));
    let id = env::var("ACCEPTANCE_MYSQL_CONTAINER").unwrap();
    assert!(
        service::inspect(&id, "Config.Labels")["org.openrust.acceptance.run"]
            .as_str()
            .is_some_and(|s| !s.is_empty())
    );
    service::check_tmpfs(&id);
    let addr = service::address(&id, 3306);
    let url = env::var("TEST_MYSQL_URL").unwrap();
    assert!(
        url.starts_with("mysql://root:") && url.ends_with(&format!("@{addr}/acceptance_fixture"))
    );
    true
}

fn verify(queue: &str, mysql: bool) {
    source();
    if mysql && !mysql_ready(queue) {
        return;
    }
    let evidence = logs();
    let app = Scratch::new("telescope-queue");
    let root = app.path();
    fs::File::create_new(root.join("database.sqlite")).unwrap();
    let mail = Service::start(MAILPIT, &[1025, 8025], &[]);
    let smtp = mail.address(1025);
    let ui = mail.address(8025);
    let inbox = || {
        let (status, body) = request(&format!("http://{ui}/api/v1/messages"), &[], None, "5");
        assert_eq!(status, 200);
        serde_json::from_str::<Value>(&body).unwrap()["total"]
            .as_u64()
            .unwrap()
    };
    let deadline = Instant::now() + Duration::from_secs(20);
    while std::net::TcpStream::connect_timeout(&ui, Duration::from_secs(1)).is_err() {
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(100));
    }
    assert_eq!(inbox(), 0);
    let redis = (queue == "redis").then(|| {
        Service::start(
            "redis:8",
            &[6379],
            &["redis-server", "--save", "", "--appendonly", "no"],
        )
    });
    let url = redis
        .as_ref()
        .map(|s| format!("redis://{}/0", s.address(6379)));
    let mut connection = url.as_ref().map(|url| {
        let client = redis::Client::open(url.as_str()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Ok(mut conn) = client.get_connection_with_timeout(Duration::from_secs(1)) {
                conn.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
                if redis::cmd("PING")
                    .query::<String>(&mut conn)
                    .is_ok_and(|s| s == "PONG")
                {
                    let version: String =
                        redis::cmd("INFO").arg("server").query(&mut conn).unwrap();
                    assert!(version.lines().any(|s| s.starts_with("redis_version:8.")));
                    break conn;
                }
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(100));
        }
    });
    let db = if mysql { "mysql" } else { "sqlite" };
    let build = |args: &[&str]| {
        let mut cmd = command(SENSITIVE, root, args);
        cmd.env("USER_STARTER_DIAG_DATABASE", db)
            .env("USER_STARTER_DIAG_QUEUE", queue)
            .env("USER_STARTER_DIAG_SMTP_PORT", smtp.port().to_string())
            .env_remove("USER_STARTER_DIAG_REDIS_URL");
        if let Some(url) = &url {
            cmd.env("USER_STARTER_DIAG_REDIS_URL", url);
        }
        cmd
    };
    assert!(run(&mut build(&["migrate", "--force"]), 60).success());
    let server = Server::launch(
        &mut build(&[]),
        &evidence.join("server.log"),
        Duration::from_secs(20),
    );
    let get = |path: &str| request(&format!("http://{}{path}", server.address), &[], None, "10");
    assert_eq!(get("/missing").0, 404);
    let stats = || {
        let file = root.join("stats.json");
        assert!(
            run(
                build(&["probe:diagnostic-stats"])
                    .env("TELESCOPE_ENABLED", "false")
                    .stdout(fs::File::create(&file).unwrap()),
                30
            )
            .success()
        );
        let text = fs::read_to_string(file).unwrap();
        serde_json::from_str::<Value>(text.lines().find(|s| s.starts_with('{')).unwrap()).unwrap()
    };
    for kind in ["private", "failure", "control"] {
        let (status, body) = get(&format!("/api/queue/{kind}"));
        assert_eq!(status, 200, "{kind}");
        assert_eq!(
            serde_json::from_str::<Value>(&body).unwrap()["queued"],
            true
        );
    }
    let before = stats();
    assert_eq!(before["private_entries"], 0);
    let mut key = String::new();
    let payloads = if let Some(conn) = &mut connection {
        use redis::Commands;
        let keys = conn
            .scan_match::<_, String>("*queues:user-starter-diagnostics")
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(keys.len(), 1);
        key = keys[0].clone();
        let items: Vec<String> = conn.lrange(&key, 0, -1).unwrap();
        items
            .into_iter()
            .map(|s| {
                let envelope: Value = serde_json::from_str(&s).unwrap();
                serde_json::from_str::<Value>(envelope["payload"].as_str().unwrap()).unwrap()
            })
            .collect()
    } else {
        before["payloads"].as_array().unwrap().clone()
    };
    assert_eq!(payloads.len(), 3);
    let mut encrypted = 0;
    for payload in payloads {
        let secret = payload["data"].get("encrypted_delivery").is_some();
        assert_eq!(
            secret,
            payload["context"]["hidden"]["diagnostics.sensitive"] == true
        );
        if secret {
            assert!(!payload.to_string().contains("PRIVATE-"));
            encrypted += 1;
        }
    }
    assert_eq!(encrypted, 2);
    let output = fs::File::create_new(evidence.join("worker.log")).unwrap();
    assert!(
        run(
            build(&[
                "queue:work",
                queue,
                "--queue=user-starter-diagnostics",
                "--tries=1",
                "--sleep=0",
                "--max-jobs=3",
                "--stop-when-empty"
            ])
            .stdout(output.try_clone().unwrap())
            .stderr(output),
            90
        )
        .success(),
        "检查 {}",
        evidence.display()
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut after = stats();
    while after["control_mail"] == 0 && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(50));
        after = stats();
    }
    for (field, expected) in [
        ("private_entries", 0),
        ("control_mail", 1),
        ("mail_entries", 1),
        ("failed_jobs", 1),
        ("jobs", 0),
    ] {
        assert_eq!(after[field], expected, "{field}");
    }
    assert_eq!(inbox(), 2);
    if let Some(conn) = &mut connection {
        let count: usize = redis::cmd("LLEN").arg(&key).query(conn).unwrap();
        assert_eq!(count, 0);
    }
    let images = std::iter::once(&mail)
        .chain(redis.iter())
        .map(Service::evidence)
        .collect::<Vec<_>>();
    drop(server);
    drop(connection);
    drop(redis);
    drop(mail);
    after.as_object_mut().unwrap().remove("payloads");
    fs::write(evidence.join("result.json"),json!({"images":images,"backend":queue,"database":db,"encrypted":encrypted,"after":after,"worker_exit":0,"smtp_messages":2,"containers_removed":true}).to_string()).unwrap();
}
