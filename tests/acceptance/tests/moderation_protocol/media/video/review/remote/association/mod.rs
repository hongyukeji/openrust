//! 通过 HTTP 签名入口、独立 Worker 与调度器验证回调关联。用异步闸门控制查单响应的到达时点。
use super::super::ingress::Ingress;
use super::*;
use crate::callback::{CURRENT, JOB, OLD, OTHER, sign};
mod purge;
mod repeat;
const RECOVERY: &str = "moderation-recovery";

fn setup(app: &mut App<'_>) {
    let mount = app.root.join("credentials");
    for (name, key) in [
        ("sight-callback.r1.json", OLD),
        ("sight-callback.r2.json", CURRENT),
        ("other-callback.r1.json", OTHER),
    ] {
        secret_file(&mount.join(name), json!({"signing_secret":key}));
    }
    app.private.extend([OLD, CURRENT, OTHER]);
    app.env.extend([
        ("MODERATION_FIXTURE_QUERY_INTERVAL", "300".into()),
        ("MODERATION_FIXTURE_RECOVERY_QUEUE", "database".into()),
        ("MODERATION_CALLBACK_FIXTURE_ASSOCIATE", "1".into()),
    ]);
}
fn prepare(app: &App<'_>, version: &str) -> Value {
    app.cli(&mut app.cmd(), &["migrate", "--force"]);
    app.cli(&mut app.cmd(), &["config:cache"]);
    app.cli(&mut app.cmd(), &["route:cache"]);
    app.safe(&fs::read_to_string(app.root.join("config.json")).unwrap());
    app.stage_remote("early-callback", version)
}
fn sight(app: &App<'_>, proxy: &Ingress, status: &str, marker: &str, other: bool, fault: &str) {
    let mut data =
        json!({"media":{"id":TASK},"data":{"status":status},"marker":marker}).to_string();
    let signature = sign(&data, if other { OTHER } else { CURRENT }, 0);
    if fault == "changed" {
        data.push(' ');
    }
    let mut headers = vec![("Content-Type", "application/json")];
    if fault != "missing" {
        let header = ("Sightengine-Signature", signature.as_str());
        headers.push(header);
        if fault == "duplicate" {
            headers.push(header);
        }
    }
    let path = if other {
        "/api/drivers/moderation/callback-other"
    } else {
        "/api/drivers/moderation/callback"
    };
    let (code, result) = proxy.post(path, &headers, data.as_bytes());
    app.safe(&result);
    assert_eq!(code, if fault.is_empty() { 200 } else { 500 }, "{result}");
}
fn callback(app: &App<'_>, proxy: &Ingress, marker: &str) {
    sight(app, proxy, "finished", marker, false, "");
}
fn consume(app: &App<'_>, queue: &str) {
    app.cli(
        &mut app.cmd(),
        &[
            "queue:work",
            "database",
            &format!("--queue={queue}"),
            "--once",
        ],
    );
}
fn receipt(app: &App<'_>) -> String {
    let value = app.single("SELECT id FROM webhook_calls WHERE processed_at IS NULL");
    assert_eq!(value.len(), 36);
    value
}
fn submit(app: &App<'_>, remote: &Remote, r: &Value) {
    let sent = remote.call(Action::Submit(0), submission("accepted"), || {
        app.process("submit", r)
    });
    assert_eq!(sent["submission"]["task"], TASK);
}
fn cancel(app: &App<'_>, remote: &Remote, r: &Value, tenant: &str) -> Value {
    let result = remote.call(Action::Cancel(TASK), super::cancel::ack(), || {
        app.command("cancel", "app", tenant, r)
    });
    assert_eq!(result["state"], "Cancelled");
    assert_eq!(result["provider_cancellation"], "acknowledged");
    result
}
fn late(app: &App<'_>, remote: &Remote, r: &Value, proxy: &Ingress) {
    submit(app, remote, r);
    let cancelled = cancel(app, remote, r, "tenant");
    sight(
        app,
        proxy,
        "finished",
        "late-invalid-signature",
        false,
        "changed",
    );
    assert_eq!(
        app.single("SELECT COUNT(*) FROM moderation_late_notices"),
        "0"
    );
    callback(app, proxy, "late-first");
    let receipt = receipt(app);
    consume(app, JOB);
    let notices = app.process("late-notices", r);
    assert_eq!(notices.as_array().unwrap().len(), 1);
    assert_eq!(notices[0]["kind"], "signed_callback");
    assert_eq!(notices[0]["state"], "Cancelled");
    assert_eq!(notices[0]["receipt_id"], receipt);
    callback(app, proxy, "late-second");
    consume(app, JOB);
    assert_eq!(app.process("late-notices", r), notices);
    assert_eq!(app.command("late-notices", "App", "tenant", r), json!([]));
    assert_eq!(
        app.single("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL"),
        "2"
    );
    assert_eq!(
        app.single("SELECT COUNT(*) FROM moderation_late_notices"),
        "1"
    );
    assert_eq!(app.process("find", r), cancelled);
    app.cli(&mut app.cmd(), &["schedule:run"]);
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
}
fn during(app: &App<'_>, remote: &Remote, r: &Value, proxy: &Ingress) {
    submit(app, remote, r);
    app.due(r);
    let active = std::sync::atomic::AtomicBool::new(true);
    use std::sync::atomic::Ordering::SeqCst;
    let (_, receipt) = remote.paused(
        Action::Query,
        lookup("ongoing"),
        || {
            app.cli(&mut app.cmd(), &[CMD, "query", "app", "tenant", id(r)]);
            active.store(false, SeqCst);
        },
        || {
            callback(app, proxy, "during-query");
            let receipt = receipt(app);
            consume(app, JOB);
            let current = app.process("find", r);
            assert_eq!(current["callback_receipt"], receipt);
            assert_eq!(current["query_attempts"], 1);
            assert!(active.load(SeqCst));
            receipt
        },
    );
    let jobs = "SELECT COUNT(*) FROM jobs WHERE queue='moderation-recovery'";
    app.cli(&mut app.cmd(), &["schedule:run"]);
    assert_eq!(app.single(jobs), "1");
    remote.call(Action::Query, lookup("ongoing"), || consume(app, RECOVERY));
    let waiting = app.process("find", r);
    assert_eq!(waiting["state"], "Running");
    assert_eq!(waiting["query_attempts"], 2);
    assert_eq!(waiting["callback_receipt"], receipt);
    assert_eq!(waiting.get("query_failure"), Some(&Value::Null));
    callback(app, proxy, "already-consumed");
    consume(app, JOB);
    assert_eq!(
        app.process("find", r)["next_query_at"],
        waiting["next_query_at"]
    );
    app.cli(&mut app.cmd(), &["schedule:run"]);
    assert_eq!(app.single(jobs), "0");
    assert_eq!(app.single("SELECT COUNT(*) FROM failed_jobs"), "0");
    app.due(r);
    let snapshot = || {
        ["r.version","r.state","c.remote_task_id","c.query_lease_until"].map(|field|app.single(&format!("SELECT {field} FROM moderation_reviews r JOIN moderation_checks c ON r.id=c.review_id WHERE c.id='{}'",check_id(r))))
    };
    let (_, before) = remote.paused(
        Action::Query,
        lookup("ongoing"),
        || {
            app.run(
                &mut app.cmd(),
                &[CMD, "query", "app", "tenant", id(r)],
                false,
            )
        },
        || {
            app.update_check(r, "remote_task_id='replacement-task'");
            let before = snapshot();
            assert_eq!(before[2], "replacement-task");
            before
        },
    );
    assert_eq!(snapshot(), before);
}

fn replaced_terminal(app: &App<'_>, remote: &Remote, r: &Value, proxy: &Ingress) {
    submit(app, remote, r);
    app.due(r);
    let check = check_id(r);
    let snapshot = || {
        let fields = [
            "r.version",
            "r.state",
            "c.remote_task_id",
            "c.query_lease_until",
            "CASE WHEN c.assessment IS NULL THEN 1 ELSE 0 END",
        ];
        fields.map(|field| {
            app.single(&format!("SELECT {field} FROM moderation_reviews r JOIN moderation_checks c ON r.id=c.review_id WHERE c.id='{check}'"))
        })
    };
    let leases = || {
        app.single(&format!(
            "SELECT COUNT(*) FROM moderation_remote_leases WHERE check_id='{check}'"
        ))
    };
    let (_, before) = remote.paused(
        Action::Query,
        lookup("finished"),
        || {
            app.run(
                &mut app.cmd(),
                &[CMD, "query", "app", "tenant", id(r)],
                false,
            )
        },
        || {
            assert_eq!(leases(), "1");
            app.update_check(r, "remote_task_id='replacement-task'");
            let current = snapshot();
            assert_eq!(current[1], "Running");
            assert_eq!(current[2], "replacement-task");
            assert_eq!(current[4], "1");
            current
        },
    );
    assert_eq!(snapshot(), before);
    assert_eq!(leases(), "1");
    assert_eq!(app.process("late-notices", r), json!([]));

    callback(app, proxy, "replaced-task-terminal-notice");
    let receipt = receipt(app);
    consume(app, JOB);
    assert_eq!(
        app.single(&format!(
            "SELECT processing_deferrals FROM webhook_calls WHERE id='{receipt}' AND processed_at IS NULL"
        )),
        "1"
    );
    assert_eq!(snapshot(), before);
    assert_eq!(leases(), "1");
    assert_eq!(app.process("late-notices", r), json!([]));
    assert_eq!(app.single("SELECT COUNT(*) FROM failed_jobs"), "0");
}

#[derive(Clone, Copy)]
enum Case {
    Late,
    Purge,
    During,
    ReplacedTerminal,
    RepeatedDeferral,
    ConfirmationRace(repeat::Conflict),
}
fn exercise(driver: &'static str, case: Case) {
    objects::isolated(|bucket| {
        let tmp = Scratch::new("callback-review");
        let root = tmp.path();
        let data = clips(root, ["purple", "white"]);
        let remote = Remote {
            supplier: Fixture::new(),
            media: Media::new(bucket, None, VIDEO, [&data[0], &data[1]]),
        };
        let mut app = App::new(root, driver, bucket, &remote.supplier);
        setup(&mut app);
        if matches!(case, Case::During | Case::RepeatedDeferral) {
            app.env
                .insert("MODERATION_FIXTURE_QUERY_ATTEMPTS", "4".into());
        }
        if matches!(case, Case::RepeatedDeferral | Case::ConfirmationRace(_)) {
            app.env.insert("MODERATION_CONFIRM_RACE", "1".into());
        }
        let review = prepare(&app, &remote.media.versions[0]);
        app.serve("callback.log", || {
            let ingress = Ingress::new(&app);
            match case {
                Case::Late => late(&app, &remote, &review, &ingress),
                Case::Purge => purge::check(&app, &remote, &review, &ingress),
                Case::During => during(&app, &remote, &review, &ingress),
                Case::ReplacedTerminal => replaced_terminal(&app, &remote, &review, &ingress),
                Case::RepeatedDeferral => repeat::check(&app, &remote, &review, &ingress),
                Case::ConfirmationRace(conflict) => {
                    repeat::conflict(&app, &remote, &review, &ingress, conflict)
                }
            }
            remote.quiet(|| ());
        });
    });
}
macro_rules! cases {
    ($name:ident,$case:expr) => {
        mod $name {
            use super::*;
            #[test]
            fn sqlite() {
                exercise("sqlite", $case);
            }
            #[test]
            fn mysql() {
                db::isolated(
                    concat!(
                        "media::video::review::remote::association::",
                        stringify!($name),
                        "::mysql"
                    ),
                    "mysql",
                    || exercise("mysql", $case),
                );
            }
            #[test]
            fn postgres() {
                db::isolated(
                    concat!(
                        "media::video::review::remote::association::",
                        stringify!($name),
                        "::postgres"
                    ),
                    "postgres",
                    || exercise("pgsql", $case),
                );
            }
        }
    };
}
cases!(late_notice, Case::Late);
cases!(purged, Case::Purge);
cases!(during_query, Case::During);
cases!(replaced_terminal, Case::ReplacedTerminal);
cases!(repeated_deferral, Case::RepeatedDeferral);
cases!(
    confirm_disappeared,
    Case::ConfirmationRace(repeat::Conflict::Disappeared)
);
cases!(
    confirm_cancelled,
    Case::ConfirmationRace(repeat::Conflict::Cancelled)
);
cases!(
    confirm_duplicate,
    Case::ConfirmationRace(repeat::Conflict::Duplicate)
);
cases!(
    confirm_reassigned,
    Case::ConfirmationRace(repeat::Conflict::Reassigned)
);
cases!(
    confirm_retired,
    Case::ConfirmationRace(repeat::Conflict::Retired)
);
mod early;
