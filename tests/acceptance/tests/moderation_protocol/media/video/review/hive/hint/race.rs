//! 用真实 Worker 的写入闸门推进版本、到期秒和供应商退避。
use super::*;
use std::{process::Child, thread, time::Instant};
struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub(super) fn before_write(app: &App<'_>, proxy: &Ingress, r: &Value, scenario: Scenario) {
    use Scenario::*;
    hint(proxy);
    let dir = app.root.join("hint-gate");
    fs::create_dir(&dir).unwrap();
    let clock = match app.db.driver {
        "sqlite" => "unixepoch()",
        "pgsql" => "floor(extract(epoch from statement_timestamp()))::bigint",
        "mysql" => "unix_timestamp()",
        _ => unreachable!(),
    };
    let retry = matches!(scenario, RetryBackoff | RetryExpiry);
    let touch = |name: &str| {
        fs::File::create_new(dir.join(name)).unwrap();
    };
    if retry {
        touch("pause-retry");
    }
    if matches!(scenario, Expiry | RetryExpiry) {
        app.db
            .fixture_write(&format!("UPDATE webhook_hints SET expires_at={clock}+5"));
    }
    let log = app.root.join("hint-worker.log");
    let out = fs::File::create_new(&log).unwrap();
    let mut worker = Worker(
        app.cmd()
            .env("MODERATION_HINT_WRITE_GATE", &dir)
            .args(["artisan", "queue:work", "database", QUEUE, "--once"])
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .spawn()
            .unwrap(),
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut wait = |name: &str| {
        while !dir.join(name).exists() {
            assert!(
                worker.0.try_wait().unwrap().is_none() && Instant::now() < deadline,
                "未进入 {name}"
            );
            thread::sleep(Duration::from_millis(20));
        }
    };
    wait("write-0");
    assert_eq!(app.single("SELECT status FROM webhook_hints"), "running");
    let bump = || {
        app.db.fixture_write(&format!(
            "UPDATE moderation_reviews SET version=version+1 WHERE id='{}'",
            id(r)
        ))
    };
    if retry {
        bump();
        touch("resume-0");
        wait("write-1");
    }
    let mut backoff = None;
    match scenario {
        RetryExpiry | Expiry => loop {
            let remaining = app
                .single(&format!("SELECT expires_at - {clock} FROM webhook_hints"))
                .parse::<i64>()
                .unwrap();
            if remaining <= 0 {
                assert_eq!(remaining, 0);
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(100));
        },
        RetryBackoff => {
            let due = app
                .single(&format!("SELECT {clock}"))
                .parse::<i64>()
                .unwrap()
                + 180;
            app.db.fixture_write(&format!("UPDATE moderation_checks SET available_at={due},provider_retry_at={due} WHERE review_id='{}'",id(r)));
            backoff = Some(due);
        }
        Version => bump(),
        Replacement => app.db.fixture_write(&format!(
            "UPDATE moderation_checks SET remote_task_id='{OTHER}' WHERE review_id='{}'",
            id(r)
        )),
        _ => unreachable!(),
    }
    touch(if retry { "resume-1" } else { "resume-0" });
    let end = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(code) = worker.0.try_wait().unwrap() {
            assert!(code.success());
            break;
        }
        assert!(Instant::now() < end);
        thread::sleep(Duration::from_millis(20));
    }
    app.safe(&fs::read_to_string(log).unwrap());
    let after = find(app, r);
    let applied = matches!(scenario, Version | RetryBackoff);
    let writes = fs::read_dir(dir)
        .unwrap()
        .filter(|p| {
            p.as_ref()
                .unwrap()
                .file_name()
                .to_str()
                .unwrap()
                .starts_with("write-")
        })
        .count();
    assert_eq!(writes, if retry || applied { 2 } else { 1 });
    assert_eq!(
        app.single("SELECT status FROM webhook_hints"),
        if applied { "completed" } else { "ignored" }
    );
    if applied {
        assert_eq!(
            after["lookup_hint"],
            app.single("SELECT id FROM webhook_hints")
        );
        if let Some(due) = backoff {
            assert_eq!(after["next_query_at"], due);
        } else {
            earlier(&after, r);
        }
    } else {
        assert_eq!(after.get("lookup_hint"), Some(&Value::Null));
        assert_eq!(after["next_query_at"], r["next_query_at"]);
    }
    assert_eq!(after["query_attempts"], 0);
}
