//! 比较库中取消状态、同步响应、迟到结果与供应商确认。
use super::*;
mod slots;
const LEASE: &str = "--path=vendor/openrust-content-moderation/database/migrations/2026_11_26_000013_create_moderation_remote_leases_table.rs";
pub(super) fn ack() -> Reply {
    Reply::json(json!({"status":"success","request":{"id":"se-stop-reference"}}))
}
fn cancelled(v: &Value, state: &str) {
    assert_eq!(v["state"], "Cancelled");
    assert_eq!(v["provider_cancellation"], state);
    assert_eq!(v.get("decision"), Some(&Value::Null));
}
impl App<'_> {
    fn cancellation(&self, r: &Value, notices: bool, tenant: &str, status: u16) -> Value {
        let (uri, key) = if notices {
            ("sightengine-video", "X-Fixture-Late-Notices")
        } else {
            ("cancel", "X-Fixture-Review-Id")
        };
        let result = http::request(
            self.addr,
            "POST",
            &format!("/api/drivers/moderation/{uri}"),
            "application/json",
            [(key, id(r)), ("X-Fixture-Tenant", tenant)],
            "",
            Duration::from_secs(12),
        )
        .unwrap();
        assert_eq!(result.status(), status);
        self.safe(&result.body);
        if notices {
            assert!(!result.body.contains(PRIVATE) && !result.body.contains(TASK));
        }
        serde_json::from_str(&result.body).unwrap()
    }
    fn cancel(&self, r: &Value) -> Value {
        self.cancellation(r, false, "tenant", 200)
    }
    fn notice(&self, r: &Value, kind: &str) {
        let rows = self.cancellation(r, true, "tenant", 200);
        assert_eq!(rows.as_array().unwrap().len(), 1);
        let record = &rows[0];
        assert_eq!(record["kind"], kind);
        assert_eq!(record["state"], "Cancelled");
        assert!(record["observed_at"].as_u64().unwrap() >= r["created_at"].as_u64().unwrap());
        assert_eq!(record.get("receipt_id"), Some(&Value::Null));
        assert_eq!(self.cancellation(r, true, "Tenant", 200), json!([]));
        assert_eq!(self.process("late-notices", r), rows);
    }
}
fn race(app: &App, remote: &Remote, r: &Value) {
    let (tx, rx) = mpsc::channel();
    let (_, reqs) = remote.supplier.respond(
        2,
        |index, _| {
            if index == 0 {
                let (release, wait) = mpsc::channel();
                tx.send(release).unwrap();
                wait.recv_timeout(Duration::from_secs(20)).unwrap();
                lookup("finished")
            } else {
                ack()
            }
        },
        || {
            thread::scope(|s| {
                let querying = s.spawn(|| app.worker("query", r, "tenant"));
                let release = rx.recv_timeout(Duration::from_secs(8)).unwrap();
                let requests: Vec<_> = (0..7).map(|_| s.spawn(|| app.cancel(r))).collect();
                for handle in requests {
                    assert_eq!(handle.join().unwrap()["state"], "Cancelled");
                }
                let saved = app.process("find", r);
                cancelled(&saved, "acknowledged");
                release.send(()).unwrap();
                assert_eq!(querying.join().unwrap(), saved);
                assert_eq!(saved.get("assessment"), Some(&Value::Null));
                assert_eq!(saved["query_attempts"], 1);
            })
        },
    );
    remote.verify(Action::Query, &reqs[0]);
    remote.verify(Action::Cancel(TASK), &reqs[1]);
    app.notice(r, "lookup");
}
fn lifecycle(app: &App, remote: &Remote) {
    let stage = |intent: &str| app.stage_remote(intent, &remote.media.versions[0]);
    let submit = |intent: &str| {
        let r = stage(intent);
        remote.call(Action::Submit(0), submission("accepted"), || {
            app.process("submit", &r)
        });
        r
    };
    remote.quiet(|| {
        let pending = stage("cancel-pending");
        app.cancellation(&pending, false, "Tenant", 404);
        let saved = app.cancel(&pending);
        cancelled(&saved, "no_task");
        assert_eq!(app.worker("submit", &pending, "tenant"), saved);
    });
    let racing = stage("cancel-while-query");
    let v = remote.call(Action::Submit(0), submission("accepted"), || {
        app.worker("submit", &racing, "tenant")
    });
    assert_eq!(v["submission"]["task"], TASK);
    thread::sleep(Duration::from_millis(1050));
    race(app, remote, &racing);
    let running = stage("cancel-while-submitting");
    let (sending, saved) = remote.paused(
        Action::Submit(0),
        submission("accepted"),
        || app.worker("submit", &running, "tenant"),
        || app.cancel(&running),
    );
    cancelled(&saved, "task_unknown");
    assert_eq!(sending, saved);
    app.notice(&running, "submission");
    let rejected = submit("remote-rejection");
    let stored = remote.call(Action::Cancel(TASK), failure(403), || {
        app.process("cancel", &rejected)
    });
    cancelled(&stored, "rejected");
    remote.quiet(|| assert_eq!(app.cancel(&rejected), stored));
    let interrupted = submit("remote-interrupted");
    interrupt(
        app,
        remote,
        &interrupted,
        "cancel",
        Action::Cancel(TASK),
        ack(),
        || {
            let saved = app.process("find", &interrupted);
            cancelled(&saved, "unconfirmed");
            assert_eq!(app.cancel(&interrupted), saved);
        },
    );
    remote.quiet(|| {
        let expired = stage("already-expired");
        app.expire(&expired);
        let late = app.cancel(&expired);
        assert_eq!(late["state"], "Expired");
        assert_eq!(late.get("provider_cancellation"), Some(&Value::Null));
        assert_eq!(app.process("cancel", &expired), late);
        let group: Value = serde_json::from_str(&app.cli(
            &mut app.cmd(),
            &[
                CMD,
                "stage-group",
                "app",
                "tenant",
                "unsupported-group",
                "revision-2",
                "group-visual,group-speech",
            ],
        ))
        .unwrap();
        let checks = group["checks"].as_array().unwrap();
        assert_eq!(checks.len(), 2);
        app.process("submit", &checks[0]);
        cancelled(&app.cancel(&checks[0]), "unsupported");
        cancelled(&app.cancel(&checks[1]), "no_task");
    });
    let unavailable = submit("missing-cancellation-profile");
    let unavailable: Value = serde_json::from_str(
        &app.cli(
            app.cmd()
                .env("APP_CONFIG_CACHE", app.root.join("cache-unavailable.json"))
                .env("MODERATION_FIXTURE_PIN_CHANGE", "missing"),
            &[CMD, "cancel", "app", "tenant", id(&unavailable)],
        ),
    )
    .unwrap();
    cancelled(&unavailable, "unavailable");
    app.cli(&mut app.cmd(), &["schedule:run"]);
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
    let replaced = submit("changed-profile-during-cancellation");
    let (v, ()) = remote.paused(
        Action::Cancel(TASK),
        ack(),
        || app.cancel(&replaced),
        || replace_account(app, &replaced),
    );
    cancelled(&v, "unconfirmed");
    assert_eq!(
        app.single(&format!(
            "SELECT provider_cancellation FROM moderation_checks WHERE review_id='{}'",
            id(&replaced)
        )),
        "unconfirmed"
    );
}
fn rollback(app: &App) {
    let reject = |suffix| {
        let root = "vendor/openrust-content-moderation/database/migrations";
        let path = format!("--path={root}/2026_11_26_{suffix}");
        app.run(
            &mut app.cmd(),
            &["migrate:rollback", "--force", &path],
            false,
        );
    };
    reject("000002_create_moderation_checks_table.rs");
    let mut outcomes = BTreeMap::new();
    for value in app.db.column("SELECT provider_cancellation FROM moderation_checks WHERE provider_cancellation IS NOT NULL"){*outcomes.entry(value).or_insert(0)+=1;}
    assert_eq!(
        outcomes,
        BTreeMap::from([
            ("no_task".into(), 2),
            ("acknowledged".into(), 1),
            ("task_unknown".into(), 1),
            ("rejected".into(), 1),
            ("unconfirmed".into(), 2),
            ("unsupported".into(), 1),
            ("unavailable".into(), 1)
        ])
    );
    reject("000015_create_moderation_late_notices_table.rs");
    assert_eq!(
        app.single("SELECT COUNT(*) FROM moderation_late_notices"),
        "2"
    );
}
fn exercise(driver: &'static str, slots: bool) {
    objects::isolated(|bucket| {
        let scratch = Scratch::new("cancel");
        let root = scratch.path();
        let clips = clips(root, ["purple", "white"]);
        let media = Media::new(bucket, None, VIDEO, [&clips[0], &clips[1]]);
        let remote = Remote {
            supplier: Fixture::new(),
            media,
        };
        let mut app = App::new(root, driver, bucket, &remote.supplier);
        app.env.extend([
            ("MODERATION_FIXTURE_QUERY_INTERVAL", "1".into()),
            ("MODERATION_FIXTURE_RECOVERY_QUEUE", "database".into()),
            ("MODERATION_FIXTURE_GROUP", "1".into()),
        ]);
        if slots {
            app.env.insert(
                "MODERATION_FIXTURE_IN_FLIGHT",
                json!({"sightengine":{"original-account":2}}).to_string(),
            );
        }
        app.cli(&mut app.cmd(), &["migrate", "--force"]);
        if slots {
            slots::migration(&app, &remote);
        }
        app.cli(&mut app.cmd(), &["config:cache"]);
        app.cli(&mut app.cmd(), &["route:cache"]);
        let log = root.join("http.log");
        let out = fs::File::create_new(&log).unwrap();
        let server = http::Server::launch_with_output(
            app.cmd()
                .env("MODERATION_FIXTURE_PIN_ENDPOINT", "http://127.0.0.1:1")
                .stderr(out.try_clone().unwrap()),
            out.into(),
        );
        if slots {
            slots::check(&app, &remote);
        } else {
            lifecycle(&app, &remote);
        }
        drop(server);
        app.safe(&fs::read_to_string(log).unwrap());
        if !slots {
            rollback(&app);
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
        "media::video::review::remote::cancel::mysql",
        "mysql",
        || exercise("mysql", false),
    );
}
#[test]
fn postgres() {
    db::isolated(
        "media::video::review::remote::cancel::postgres",
        "postgres",
        || exercise("pgsql", false),
    );
}
#[test]
fn slots_sqlite() {
    exercise("sqlite", true);
}
#[test]
fn slots_mysql() {
    db::isolated(
        "media::video::review::remote::cancel::slots_mysql",
        "mysql",
        || exercise("mysql", true),
    );
}
#[test]
fn slots_postgres() {
    db::isolated(
        "media::video::review::remote::cancel::slots_postgres",
        "postgres",
        || exercise("pgsql", true),
    );
}
