//! 提交租约、独立进程中断、查单预算和配置替换。
use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn snapshot(app: &App, r: &Value) -> Vec<String> {
    // 分列读取并显式编码 NULL，使各数据库不会把 NULL 与空串混为一谈。
    let cast = if app.db.driver == "mysql" {
        "CHAR"
    } else {
        "TEXT"
    };
    let fields = [
        "r.version",
        "r.state",
        "c.submission",
        "c.remote_task_id",
        "c.submit_lease_until",
        "c.query_lease_until",
        "c.query_attempts",
        "c.query_failure",
        "c.available_at",
        "c.assessment",
    ];
    fields
        .map(|field| {
            let sql = format!(
                "SELECT COALESCE(CAST({field} AS {cast}),'<NULL>') \
             FROM moderation_reviews r JOIN moderation_checks c ON c.review_id = r.id \
             WHERE r.id = '{}'",
                id(r)
            );
            app.single(&sql)
        })
        .into()
}
fn replacement(app: &App, remote: &Remote) {
    for operation in ["submit", "query"] {
        let r = app.stage_remote(
            &format!("replace-profile-{operation}"),
            &remote.media.versions[0],
        );
        let (op, response) = if operation == "query" {
            let review = remote.call(Action::Submit(0), submission("accepted"), || {
                app.process("submit", &r)
            });
            assert_eq!(review["submission"], accepted());
            app.due(&r);
            (Action::Query, lookup("finished"))
        } else {
            (Action::Submit(0), submission("accepted"))
        };
        let (result, before) = remote.paused(
            op,
            response,
            || app.process(operation, &r),
            || {
                let clause = format!("WHERE id='{}'", id(&r));
                let mut profile: Value = serde_json::from_str(&app.single(&format!(
                    "SELECT profile_revision FROM moderation_reviews {clause}"
                )))
                .unwrap();
                profile["account"] = json!("replacement-account");
                app.db.fixture_write(&format!(
                    "UPDATE moderation_reviews SET profile_revision='{}' {clause}",
                    profile.to_string().replace('\'', "''")
                ));
                snapshot(app, &r)
            },
        );
        assert_eq!(result.get("decision"), Some(&Value::Null));
        assert_eq!(result.get("assessment"), Some(&Value::Null));
        assert_eq!(snapshot(app, &r), before);
        assert_eq!(
            app.single(&format!(
                "SELECT COUNT(*) FROM moderation_remote_leases WHERE check_id='{}'",
                check_id(&r)
            )),
            "1"
        );
        assert_eq!(
            app.single("SELECT COUNT(*) FROM moderation_late_notices"),
            "0"
        );
    }
}
fn killed(app: &App, remote: &Remote, r: &Value, query: bool) {
    let (op, cmd, key, mut response) = if query {
        (
            Action::Query,
            "query",
            "query_lease_until",
            lookup("ongoing"),
        )
    } else {
        (
            Action::Submit(0),
            "submit",
            "submit_lease_until",
            submission("accepted"),
        )
    };
    // 进程在上游已经收到请求后退出，回写时可能发现对端已断开。
    response.disconnected = true;
    let mut child = app
        .cmd()
        .args(["artisan", CMD, cmd, "app", "tenant", id(r)])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let (reached, wait) = mpsc::channel();
        let (release, receiver) = mpsc::channel();
        let receiver = std::sync::Mutex::new(receiver);
        let (_, requests) = remote.supplier.respond(
            1,
            |_, _| {
                reached.send(()).unwrap();
                receiver
                    .lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(20))
                    .unwrap();
                response.clone()
            },
            || {
                wait.recv_timeout(Duration::from_secs(8)).unwrap();
                child.kill().unwrap();
                assert!(!child.wait().unwrap().success());
                app.update_check(r, &format!("{key} = 1"));
                if !query {
                    let recovered = app.process("submit", r);
                    assert_eq!(recovered["submission"], json!({"state":"Unknown"}));
                    assert_eq!(recovered["version"], 3);
                }
                release.send(()).unwrap();
            },
        );
        remote.verify(op, &requests[0]);
    }));
    if let Err(e) = outcome {
        let _ = child.kill();
        let _ = child.wait();
        std::panic::resume_unwind(e);
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
fn date(ts: u64) -> String {
    let utc = time::OffsetDateTime::from_unix_timestamp(ts as i64).unwrap();
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} GMT",
        &utc.weekday().to_string()[..3],
        utc.day(),
        &utc.month().to_string()[..3],
        utc.year(),
        utc.hour(),
        utc.minute(),
        utc.second()
    )
}
fn retry_after(app: &App, remote: &Remote) {
    let retry_date = now() + 160;
    let date = date(retry_date);
    for (name, status, values, failure_kind) in [
        ("seconds", 429, vec!["90"], "throttled"),
        ("date", 503, vec![date.as_str()], "service_unavailable"),
        ("malformed", 429, vec!["-20"], "throttled"),
        ("duplicates", 429, vec!["900", "910"], "throttled"),
        ("after-deadline", 429, vec!["900"], "throttled"),
    ] {
        let r = app.stage_remote(&format!("retry-after-{name}"), &remote.media.versions[0]);
        let submitted = remote.call(Action::Submit(0), submission("accepted"), || {
            app.process("submit", &r)
        });
        app.due(&r);
        let mut response = failure(status);
        response.retry_after = values.into_iter().map(str::to_owned).collect();
        let before = now();
        let held = remote.call(Action::Query, response, || app.post("Query", &r, 200));
        let after = now();
        assert_eq!(held["query_failure"], failure_kind);
        assert_eq!(held["query_attempts"], 1);
        assert_eq!(held["state"], "Running");
        assert_eq!(held.get("decision"), Some(&Value::Null));
        let hold = app
            .single(&format!(
                "SELECT COALESCE(provider_retry_at, 0) FROM moderation_checks WHERE id = '{}'",
                check_id(&r)
            ))
            .parse::<u64>()
            .unwrap();
        let next = held["next_query_at"].as_u64().unwrap();
        match name {
            "seconds" => {
                assert!((before + 90..=after + 90).contains(&hold));
                assert_eq!(next, hold);
            }
            "date" => {
                assert_eq!(next, hold);
                assert_eq!(hold, retry_date);
            }
            "after-deadline" => {
                assert_eq!(next, hold);
                assert_eq!(submitted["deadline_at"], hold);
            }
            _ => {
                assert_eq!(hold, 0);
                assert!((before + 40..=after + 44).contains(&next));
            }
        }
        remote.quiet(||{
        assert_eq!(app.process("query",&r),held);
        assert_eq!(app.worker("query",&r,"tenant"),held);
        if name=="after-deadline"{
            app.expire(&r);
            assert_eq!(app.process("query",&r)["state"],"Expired");
            assert_eq!(app.single(&format!("SELECT COUNT(*) FROM moderation_checks WHERE id = '{}' AND provider_retry_at IS NULL",check_id(&r))),"1");
        }
    });
    }
}

fn lifecycle(app: &App, remote: &Remote) {
    let [original, changed] = &remote.media.versions;
    let stage = |name: &str| app.stage_remote(name, original);
    let submit = |r: &Value| app.process("submit", r);
    let query = |r: &Value| app.process("query", r);
    let send = |r: &Value| remote.call(Action::Submit(0), submission("accepted"), || submit(r));
    let first = stage("coordinated");
    let mut worker = Value::Null;
    let mut sent = Value::Null;
    app.serve("http.log", || {
        let unknown = json!({"id":"00000000-0000-4000-8000-000000000000"});
        assert_eq!(
            app.post("Submit", &unknown, 404),
            json!({"error":"ReviewNotFound"})
        );
        (sent, worker) = remote.paused(
            Action::Submit(0),
            submission("accepted"),
            || app.post("Submit", &first, 200),
            || {
                let pending = submit(&first);
                assert_eq!(pending["version"], 2);
                assert_eq!(pending["submission"], json!({"state":"Submitting"}));
                app.stage_remote("worker-pinned", changed)
            },
        );
        assert_eq!(sent["version"], 3);
        assert_eq!(sent["state"], "Running");
        assert_eq!(sent["submission"], accepted());
        remote.quiet(|| assert_eq!(submit(&first), sent));
        let late = stage("late-worker");
        let (response, recovered) = remote.paused(
            Action::Submit(0),
            submission("accepted"),
            || app.post("Submit", &late, 200),
            || {
                app.update_check(&late, "submit_lease_until = 1");
                let result = submit(&late);
                assert_eq!(result["version"], 3);
                assert_eq!(result["submission"], json!({"state":"Unknown"}));
                result
            },
        );
        assert_eq!(response, recovered);
        let notices = app.process("late-notices", &late);
        assert_eq!(notices.as_array().unwrap().len(), 1);
        assert_eq!(notices[0]["kind"], "submission");
        assert_eq!(notices[0]["state"], "Running");
        assert_eq!(notices[0].get("receipt_id"), Some(&Value::Null));
    });
    assert_eq!(app.process("queue-submit", &worker), json!({"queued":true}));
    let payload = app.single("SELECT payload FROM jobs");
    assert!(payload.contains(id(&worker)));
    for secret in [app.endpoint.as_str(), SECRET, changed, &VIDEO[1..]] {
        assert!(!payload.contains(secret));
    }
    remote.call(Action::Submit(1), submission("accepted"), || {
        app.cli(&mut app.cmd(), &["queue:work", "database", "--once"])
    });
    let file = app.root.join("worker.json");
    let result: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
    fs::remove_file(file).unwrap();
    assert_eq!(result["submission"], accepted());
    assert_eq!(result["object_version"], *changed);
    let empty = || {
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(app.single(&format!("SELECT COUNT(*) FROM {table}")), "0");
        }
    };
    empty();
    app.expire(&worker);
    let expired = submit(&worker);
    assert_eq!(expired["state"], "Expired");
    assert_eq!(expired["submission"], accepted());
    killed(app, remote, &stage("crashed-process"), false);
    let stale = stage("past-deadline");
    app.expire(&stale);
    let expired = submit(&stale);
    assert_eq!(expired["state"], "Expired");
    assert_eq!(expired["submission"], json!({"state":"Expired"}));
    let limited = stage("quota");
    let rejected = remote.call(Action::Submit(0), submission("quota"), || submit(&limited));
    assert_eq!(rejected["state"], "Failed");
    assert_eq!(
        rejected["submission"],
        json!({"state":"Failed","reason":"throttled"})
    );
    remote.quiet(|| assert_eq!(submit(&limited), rejected));
    let ambiguous = stage("response-unknown");
    let result = remote.call(Action::Submit(0), submission("lost-id"), || {
        submit(&ambiguous)
    });
    assert_eq!(result["state"], "Running");
    assert_eq!(result["submission"], json!({"state":"Unknown"}));
    remote.quiet(|| {
        assert_eq!(submit(&ambiguous), result);
        let missing = stage("missing-old-revision");
        app.recache(Some(("MODERATION_FIXTURE_PIN_CHANGE", "missing")));
        let v: Value = serde_json::from_str(&app.cli(
            app.cmd().env("MODERATION_FIXTURE_PIN_CHANGE", "missing"),
            &[CMD, "submit", "app", "tenant", id(&missing)],
        ))
        .unwrap();
        assert_eq!(v["state"], "Failed");
        assert_eq!(
            v["submission"],
            json!({"state":"Failed","reason":"revision_unavailable"})
        );
        assert!(
            !app.db
                .column(
                    "SELECT remote_task_id FROM moderation_checks WHERE remote_task_id IS NOT NULL"
                )
                .join("\n")
                .contains("sightengine")
        );
        app.recache(None);
        assert_eq!(query(&ambiguous)["query_attempts"], 0);
        assert!(sent["next_query_at"].as_u64().unwrap() > sent["created_at"].as_u64().unwrap());
        app.update_check(&first, &format!("available_at = {}", sent["deadline_at"]));
        assert_eq!(query(&first)["query_attempts"], 0);
        app.due(&first);
    });
    app.serve("query-http.log", || {
        let (waiting, ()) = remote.paused(
            Action::Query,
            lookup("ongoing"),
            || app.post("Query", &first, 200),
            || {
                let v = query(&first);
                assert_eq!(v["query_attempts"], 1);
                assert_eq!(v["state"], "Running");
            },
        );
        assert_eq!(waiting["state"], "Running");
        assert_eq!(waiting["query_attempts"], 1);
        remote.quiet(|| assert_eq!(query(&first), waiting));
    });
    app.due(&first);
    let partial = remote.call(Action::Query, lookup("finished"), || {
        app.worker("query", &first, "tenant")
    });
    assert_eq!(partial["state"], "Failed");
    assert_eq!(partial["query_failure"], "incomplete_coverage");
    assert_eq!(partial["query_attempts"], 2);
    assert_eq!(partial.get("decision"), Some(&Value::Null));
    assert_eq!(
        partial["assessment"]["coverage"],
        json!({"Ocr":"Partial","Speech":"Unavailable","Visual":"Partial"})
    );
    let label = partial["assessment"]["labels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["provider"] == "violence/prob")
        .unwrap();
    assert_eq!(label["span_ms"], json!([1125, 1125]));
    assert_eq!(label["confidence"], json!({"value":0.96,"maximum":1.0}));
    assert!(
        !app.db
            .column("SELECT assessment FROM moderation_checks WHERE assessment IS NOT NULL")
            .join("\n")
            .contains(PRIVATE)
    );
    remote.quiet(|| assert_eq!(query(&first), partial));

    let rate = stage("query-throttled");
    send(&rate);
    app.due(&rate);
    let defer = remote.call(Action::Query, failure(429), || query(&rate));
    assert_eq!(defer["state"], "Running");
    assert_eq!(defer["query_failure"], "throttled");
    assert_eq!(defer["query_attempts"], 1);
    remote.quiet(|| assert_eq!(query(&rate), defer));
    app.due(&rate);
    let exhausted = remote.call(Action::Query, failure(429), || query(&rate));
    assert_eq!(exhausted["state"], "Failed");
    assert_eq!(exhausted["query_failure"], "budget_exhausted");
    assert_eq!(exhausted["query_attempts"], 2);
    remote.quiet(|| assert_eq!(query(&rate), exhausted));
    app.serve("retry-after-http.log", || retry_after(app, remote));
    let crash = stage("crashed-query");
    send(&crash);
    app.due(&crash);
    killed(app, remote, &crash, true);
    let recovered = remote.call(Action::Query, lookup("ongoing"), || query(&crash));
    assert_eq!(recovered["query_attempts"], 2);
    assert_eq!(recovered["query_failure"], "budget_exhausted");
    let late = stage("late-query");
    send(&late);
    app.due(&late);
    let (result, expired) = remote.paused(
        Action::Query,
        lookup("finished"),
        || query(&late),
        || {
            app.expire(&late);
            let result = query(&late);
            assert_eq!(result["state"], "Expired");
            assert_eq!(result.get("decision"), Some(&Value::Null));
            result
        },
    );
    assert_eq!(result, expired);
    remote.quiet(|| {
        app.recache(Some(("MODERATION_FIXTURE_QUERY_EXTERNAL", "1")));
        let external = |args: &[&str]| -> Value {
            serde_json::from_str(&app.cli(
                app.cmd().env("MODERATION_FIXTURE_QUERY_EXTERNAL", "1"),
                args,
            ))
            .unwrap()
        };
        let r = external(&[
            CMD,
            "stage",
            "app",
            "tenant",
            "external-complete-visual",
            "revision-2",
        ]);
        external(&[CMD, "submit", "app", "tenant", id(&r)]);
        app.due(&r);
        let complete = external(&[CMD, "query", "app", "tenant", id(&r)]);
        assert_eq!(complete["state"], "Succeeded");
        assert_eq!(complete["decision"], "allow");
        assert_eq!(complete["assessment"]["coverage"]["Visual"], "Complete");
        empty();
    });
}
fn exercise(driver: &'static str, replace: bool) {
    objects::isolated(|bucket| {
        let scratch = Scratch::new("submission");
        let root = scratch.path();
        let clips = clips(root, ["purple", "white"]);
        let media = Media::new(bucket, None, VIDEO, [&clips[0], &clips[1]]);
        let remote = Remote {
            supplier: Fixture::new(),
            media,
        };
        let mut app = App::new(root, driver, bucket, &remote.supplier);
        app.env.extend([
            ("MODERATION_FIXTURE_QUERY_INTERVAL", "20".into()),
            ("MODERATION_FIXTURE_QUERY_ATTEMPTS", "2".into()),
        ]);
        for args in [
            &["migrate", "--force"][..],
            &["config:cache"],
            &["route:cache"],
        ] {
            app.cli(&mut app.cmd(), args);
        }
        if replace {
            replacement(&app, &remote);
        } else {
            lifecycle(&app, &remote);
        }
    });
}
#[test]
fn sqlite() {
    exercise("sqlite", false);
}
#[test]
fn mysql() {
    db::isolated(
        "media::video::review::remote::submit::mysql",
        "mysql",
        || exercise("mysql", false),
    );
}
#[test]
fn postgres() {
    db::isolated(
        "media::video::review::remote::submit::postgres",
        "postgres",
        || exercise("pgsql", false),
    );
}
#[test]
fn replace_sqlite() {
    exercise("sqlite", true);
}
#[test]
fn replace_mysql() {
    db::isolated(
        "media::video::review::remote::submit::replace_mysql",
        "mysql",
        || exercise("mysql", true),
    );
}
#[test]
fn replace_postgres() {
    db::isolated(
        "media::video::review::remote::submit::replace_postgres",
        "postgres",
        || exercise("pgsql", true),
    );
}
