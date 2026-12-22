//! 无签名提示只能提前认证查单，不得直接确认审核结果。每个场景使用独立数据库。
use super::super::ingress::{HOST, Ingress};
use super::*;
use protocol::PROJECT;
use sha2::{Digest, Sha256};
mod lookup;
mod race;
const CANARY: &str = "hint-body-confidential-canary";
const OTHER: &str = "8069a216-a581-43ab-8440-3b642a8f169d";
const PATH: &str = "/api/drivers/moderation/hive-video-hint";
const QUEUE: &str = "--queue=moderation-hive-fixture";
#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    Normal,
    Expire,
    Duplicate,
    Tombstone,
    Expiry,
    Version,
    Replacement,
    RetryExpiry,
    RetryBackoff,
    FailedWrite,
    LookupOverlap,
    LookupBackoff,
    LookupDuplicate,
    LookupForeign,
    LookupRetired,
}

fn payload(task: &str, project: u32, extra: &str) -> Value {
    json!({"id":task,"project_id":project,"status":[{"review":"Allow","transcript":format!("{CANARY}{extra}")}]})
}
fn notify(proxy: &Ingress, data: &Value, signature: Option<&str>, status: u16) {
    let mut headers = vec![("Content-Type", "application/json")];
    if let Some(signature) = signature {
        headers.push(("Signature", signature));
    }
    let (code, text) = proxy.post(PATH, &headers, &serde_json::to_vec(data).unwrap());
    assert!(!text.contains(CANARY));
    assert_eq!(code, status, "{text}");
    if status == 202 {
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            json!({"message":"accepted"})
        );
    }
}
fn hint(proxy: &Ingress) {
    notify(proxy, &payload(TASK, PROJECT, ""), None, 202);
}
fn submit(app: &App<'_>, hive: &Hive<'_>, tenant: &str, r: &Value) -> Value {
    let submitted = hive.submit(0, "accepted", || app.command("submit", "app", tenant, r));
    assert_eq!(
        submitted["submission"],
        json!({"state":"Submitted","task":TASK})
    );
    submitted
}
fn find(app: &App<'_>, r: &Value) -> Value {
    app.command("find", "app", "tenant", r)
}
fn unchanged(app: &App<'_>, submitted: &Value) {
    let after = find(app, submitted);
    assert_eq!(after.get("lookup_hint"), Some(&Value::Null));
    assert_eq!(after["query_attempts"], 0);
    assert_eq!(after["next_query_at"], submitted["next_query_at"]);
}
fn stage(app: &App<'_>, hive: &Hive<'_>, tenant: &str, key: &str) -> Value {
    run_json(
        app,
        &[CMD, "stage", "app", tenant, key, &hive.media.versions[0]],
    )
}
fn consume(app: &App<'_>) {
    app.cli(&mut app.cmd(), &["queue:work", "database", QUEUE, "--once"]);
}
fn invalidate(app: &App<'_>, hive: &Hive<'_>, proxy: &Ingress, r: &Value, scenario: Scenario) {
    hint(proxy);
    assert_eq!(app.single("SELECT status FROM webhook_hints"), "pending");
    let duplicate = if scenario == Scenario::Expire {
        app.db.fixture_write(&format!(
            "UPDATE moderation_reviews SET deadline_at=1 WHERE id='{}'",
            id(r)
        ));
        None
    } else {
        let dup = stage(app, hive, "tenant", "hint-duplicate");
        Some(submit(app, hive, "tenant", &dup))
    };
    consume(app);
    assert_eq!(app.single("SELECT status FROM webhook_hints"), "ignored");
    unchanged(app, r);
    if let Some(dup) = duplicate {
        unchanged(app, &dup);
    }
}
fn failed_write(app: &App<'_>, proxy: &Ingress, r: &Value) {
    const RETRY_AT: i64 = 4_102_444_800;
    app.db.fixture_write(&format!(
        "UPDATE moderation_checks SET available_at={RETRY_AT},provider_retry_at={RETRY_AT} WHERE id='{}'",
        check_id(r)
    ));
    let before = find(app, r);
    assert_eq!(before["next_query_at"], RETRY_AT);
    hint(proxy);
    assert_eq!(app.single("SELECT status FROM webhook_hints"), "pending");
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "1");
    app.db.fixture_write(
        "INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) \
         SELECT queue,payload,0,NULL,available_at,created_at FROM jobs",
    );
    let (reject, restore) = match app.db.driver {
        "sqlite" => (
            "CREATE TRIGGER reject_hive_hint BEFORE UPDATE OF lookup_hint_id ON moderation_checks \
             WHEN NEW.lookup_hint_id IS NOT NULL BEGIN SELECT RAISE(ABORT, 'fixture lookup write'); END",
            "DROP TRIGGER reject_hive_hint",
        ),
        "mysql" => (
            "ALTER TABLE moderation_checks ADD CONSTRAINT fixture_reject_hive_hint CHECK (lookup_hint_id IS NULL)",
            "ALTER TABLE moderation_checks DROP CHECK fixture_reject_hive_hint",
        ),
        "pgsql" => (
            "ALTER TABLE moderation_checks ADD CONSTRAINT fixture_reject_hive_hint CHECK (lookup_hint_id IS NULL)",
            "ALTER TABLE moderation_checks DROP CONSTRAINT fixture_reject_hive_hint",
        ),
        _ => unreachable!(),
    };
    app.db.fixture_schema(reject);
    consume(app);
    assert_eq!(app.single("SELECT status FROM webhook_hints"), "failed");
    assert_eq!(find(app, r), before);
    let error = app.single("SELECT exception FROM failed_jobs");
    app.safe(&error);
    assert!(error.contains("Webhook 无签名提示处理失败"));
    assert!(!error.contains("fixture lookup write") && !error.contains("fixture_reject_hive_hint"));
    let payload = app.single("SELECT payload FROM failed_jobs");
    app.safe(&payload);
    assert!(!payload.contains(TASK));

    app.db.fixture_schema(restore);
    consume(app);
    assert_eq!(app.single("SELECT status FROM webhook_hints"), "failed");
    assert_eq!(find(app, r), before);

    hint(proxy);
    consume(app);
    assert_eq!(
        app.db
            .column("SELECT status FROM webhook_hints ORDER BY status"),
        ["completed", "failed"]
    );
    let after = find(app, r);
    assert_eq!(
        after["lookup_hint"],
        app.single("SELECT id FROM webhook_hints WHERE status='completed'")
    );
    assert_eq!(after["next_query_at"], before["next_query_at"]);
    assert_eq!(after["query_attempts"], before["query_attempts"]);
    assert_eq!(after.get("decision"), Some(&Value::Null));
    assert_eq!(
        app.single(&format!(
            "SELECT provider_retry_at FROM moderation_checks WHERE id='{}'",
            check_id(r)
        )),
        RETRY_AT.to_string()
    );
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
}
fn insert_tombstone(app: &App<'_>, r: &Value) -> String {
    let scope = app.single(&format!(
        "SELECT scope_key FROM moderation_reviews WHERE id='{}'",
        id(r)
    ));
    let profile = &r["profile"];
    let identity = [
        scope.as_str(),
        profile["driver"].as_str().unwrap(),
        profile["account"].as_str().unwrap(),
        TASK,
    ]
    .join("\n");
    let digest = hex::encode(Sha256::digest(identity));
    app.db.fixture_write(&format!("INSERT INTO moderation_video_tombstones (id,scope_key,expires_at) VALUES ('{digest}','{scope}',4102444800)"));
    digest
}
fn tombstone(app: &App<'_>, r: &Value) {
    let digest = insert_tombstone(app, r);
    consume(app);
    assert_eq!(
        app.db
            .column("SELECT status FROM webhook_hints ORDER BY status"),
        ["ignored", "pending"]
    );
    unchanged(app, r);
    app.db.fixture_write(&format!(
        "UPDATE moderation_video_tombstones SET expires_at=1 WHERE id='{digest}'"
    ));
}
fn normal(app: &App<'_>, hive: &Hive<'_>, proxy: &Ingress, r: &Value, blocked: bool) {
    for data in [
        payload(TASK, PROJECT + 1, ""),
        payload(OTHER, PROJECT, ""),
        payload("wrong-shape", PROJECT, ""),
        json!([TASK, PROJECT]),
    ] {
        notify(proxy, &data, None, 202);
    }
    for sig in ["", "fake-signature"] {
        notify(proxy, &payload(TASK, PROJECT, ""), Some(sig), 500);
    }
    notify(proxy, &payload(TASK, PROJECT, &"x".repeat(4096)), None, 413);
    assert_eq!(app.single("SELECT COUNT(*) FROM webhook_hints"), "0");
    hint(proxy);
    hint(proxy);
    assert_eq!(app.single("SELECT COUNT(*) FROM webhook_hints"), "2");
    assert_eq!(app.single("SELECT COUNT(*) FROM webhook_calls"), "0");
    assert_eq!(
        app.single(&format!(
            "SELECT COUNT(*) FROM webhook_hints WHERE task_id='{}' AND status='pending'",
            id(r)
        )),
        "2"
    );
    let jobs = app.db.column("SELECT payload FROM jobs ORDER BY id");
    assert_eq!(jobs.len(), 2);
    for data in jobs {
        app.safe(&data);
        assert!(!data.contains(TASK));
    }
    assert_eq!(
        app.single(
            "SELECT COUNT(*) FROM webhook_verification_audits WHERE classification='verified'"
        ),
        "0"
    );
    if blocked {
        tombstone(app, r);
    } else {
        consume(app);
    }
    consume(app);
    let after = find(app, r);
    assert!(!after["lookup_hint"].as_str().unwrap().is_empty());
    assert_eq!(after.get("callback_receipt"), Some(&Value::Null));
    earlier(&after, r);
    assert_eq!(after["query_attempts"], 0);
    assert_eq!(after.get("decision"), Some(&Value::Null));
    assert_eq!(
        app.db
            .column("SELECT status FROM webhook_hints ORDER BY status"),
        ["completed", "ignored"]
    );
    hint(proxy);
    assert_eq!(app.single("SELECT COUNT(*) FROM webhook_hints"), "2");
    app.cli(&mut app.cmd(), &["schedule:run"]);
    hive.query("finished", || {
        app.cli(
            &mut app.cmd(),
            &[
                "queue:work",
                "database",
                "--queue=moderation-recovery",
                "--once",
            ],
        )
    });
    let result = find(app, r);
    assert_eq!(result["lookup_hint"], after["lookup_hint"]);
    assert_eq!(result.get("callback_receipt"), Some(&Value::Null));
    assert_eq!(result["query_attempts"], 1);
    assert_eq!(result["query_failure"], "incomplete_coverage");
    assert_eq!(result.get("decision"), Some(&Value::Null));
    hint(proxy);
    for _ in 0..6 {
        notify(proxy, &payload("other-shape", PROJECT, ""), None, 202);
    }
    notify(proxy, &payload(TASK, PROJECT, ""), None, 429);
    assert_eq!(app.single("SELECT COUNT(*) FROM webhook_calls"), "0");
    assert_eq!(app.single("SELECT COUNT(*) FROM webhook_hints"), "2");
}
fn earlier(after: &Value, submitted: &Value) {
    assert!(
        after["next_query_at"].as_i64().unwrap() < submitted["next_query_at"].as_i64().unwrap()
    );
}
fn check(driver: &'static str, scenario: Scenario) {
    use Scenario::*;
    objects::isolated(|bucket| {
        let scratch = Scratch::new("hive-hints");
        let root = scratch.path();
        let data = clips(root, ["purple", "white"]);
        let callback = if env::var_os("TEST_MODERATION_CALLBACK_NGINX").is_some() {
            format!("https://{HOST}{PATH}")
        } else {
            CALLBACK.into()
        };
        let hive = Hive {
            supplier: Fixture::new(),
            media: Media::new(bucket, None, VIDEO, [&data[0], &data[1]]),
            model: Model::Visual,
            callback,
            pages: Default::default(),
        };
        let mut app = application(driver, root, &hive);
        app.private.push(CANARY);
        app.env.extend([
            (
                "MODERATION_FIXTURE_HIVE_VIDEO_QUERY",
                "v1-task-summary".into(),
            ),
            ("MODERATION_CALLBACK_FIXTURE_HIVE", "1".into()),
            ("MODERATION_FIXTURE_RECOVERY_QUEUE", "database".into()),
        ]);
        if scenario == LookupOverlap {
            // 故意暂停供应商响应，让独立接收进程和 Worker 先完成提示写入。
            app.env
                .insert("MODERATION_FIXTURE_HIVE_VIDEO_TIMEOUT", "18000".into());
        }
        app.cli(&mut app.cmd(), &["migrate", "--force"]);
        app.cli(&mut app.cmd(), &["config:cache"]);
        app.cli(&mut app.cmd(), &["route:cache"]);
        app.safe(&fs::read_to_string(root.join("config.json")).unwrap());
        let intent = stage(&app, &hive, "tenant", "hint-original");
        let foreign = stage(&app, &hive, "other", "hint-foreign");
        submit(&app, &hive, "other", &foreign);
        app.env.insert(ENDPOINT, "http://127.0.0.1:1".into());
        serve(&app, "hint", || {
            let proxy = Ingress::new(&app);
            hint(&proxy);
            assert_eq!(app.single("SELECT COUNT(*) FROM webhook_hints"), "0");
            let r = submit(&app, &hive, "tenant", &intent);
            match scenario {
                Normal | Tombstone => normal(&app, &hive, &proxy, &r, scenario == Tombstone),
                Expire | Duplicate => invalidate(&app, &hive, &proxy, &r, scenario),
                FailedWrite => failed_write(&app, &proxy, &r),
                LookupOverlap => lookup::during_lookup(&app, &hive, &proxy, &r),
                LookupBackoff | LookupDuplicate | LookupForeign | LookupRetired => {
                    lookup::after_lookup(&app, &hive, &proxy, &r, scenario)
                }
                _ => race::before_write(&app, &proxy, &r, scenario),
            }
            assert_eq!(
                app.command("find", "app", "other", &foreign)
                    .get("lookup_hint"),
                Some(&Value::Null)
            );
            assert_eq!(
                app.single("SELECT COUNT(*) FROM failed_jobs"),
                usize::from(scenario == FailedWrite).to_string()
            );
            assert_eq!(
                hive.pages.get(),
                match scenario {
                    LookupOverlap => 2,
                    Normal | Tombstone | LookupBackoff | LookupDuplicate | LookupForeign
                    | LookupRetired => 1,
                    _ => 0,
                }
            );
            hive.quiet(|| ());
        });
    });
}
macro_rules! cases {
    ($module:ident,$case:ident) => {
        mod $module {
            use super::*;
            #[test]
            fn sqlite() {
                check("sqlite", Scenario::$case);
            }
            #[test]
            fn mysql() {
                db::isolated(
                    concat!(
                        "media::video::review::hive::hint::",
                        stringify!($module),
                        "::mysql"
                    ),
                    "mysql",
                    || check("mysql", Scenario::$case),
                );
            }
            #[test]
            fn postgres() {
                db::isolated(
                    concat!(
                        "media::video::review::hive::hint::",
                        stringify!($module),
                        "::postgres"
                    ),
                    "postgres",
                    || check("pgsql", Scenario::$case),
                );
            }
        }
    };
}
cases!(default_hint, Normal);
cases!(tombstone, Tombstone);
cases!(duplicate, Duplicate);
cases!(expire, Expire);
cases!(expiry, Expiry);
cases!(replacement, Replacement);
cases!(version, Version);
cases!(retry_expiry, RetryExpiry);
cases!(retry_backoff, RetryBackoff);
cases!(failed_write, FailedWrite);
cases!(lookup_overlap, LookupOverlap);
cases!(lookup_backoff, LookupBackoff);
cases!(lookup_duplicate, LookupDuplicate);
cases!(lookup_foreign, LookupForeign);
cases!(lookup_retired, LookupRetired);
