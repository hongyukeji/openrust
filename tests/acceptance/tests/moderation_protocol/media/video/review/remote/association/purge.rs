//! 审核销毁后的回调必须受范围、墓碑与到期时间约束。
use super::*;
fn output(app: &App<'_>, args: &[&str]) -> Value {
    serde_json::from_str(&app.cli(&mut app.cmd(), args)).unwrap()
}
pub(super) fn check(app: &App<'_>, remote: &Remote, r: &Value, proxy: &Ingress) {
    let version = &remote.media.versions[0];
    let purge = [CMD, "purge-review", "app", "tenant", id(r)];
    app.run(&mut app.cmd(), &purge, false);
    submit(app, remote, r);
    let withdraw = |tenant: &str| {
        app.cli(
            &mut app.cmd(),
            &[
                CMD,
                "withdraw-revision",
                "app",
                tenant,
                "影片/1",
                "content-v1",
            ],
        );
    };
    withdraw("tenant");
    app.run(&mut app.cmd(), &purge, false);
    app.due(r);
    assert_eq!(
        output(
            app,
            &[
                "moderation:recover",
                "app",
                "tenant",
                "--queue=moderation-recovery",
                "--limit=1"
            ]
        ),
        json!({"dispatched":1})
    );
    cancel(app, remote, r, "tenant");
    callback(app, proxy, "before-purge");
    consume(app, JOB);
    assert_eq!(
        app.single("SELECT COUNT(*) FROM moderation_late_notices"),
        "1"
    );
    assert_eq!(
        app.command("purge-review", "app", "Tenant", r),
        json!({"deleted":0})
    );
    assert_eq!(output(app, &purge), json!({"deleted":1}));
    assert_eq!(output(app, &purge), json!({"deleted":0}));
    assert_eq!(app.process("find", r), Value::Null);
    app.run(
        &mut app.cmd(),
        &[CMD, "stage", "app", "tenant", "early-callback", version],
        false,
    );
    for table in [
        "moderation_late_notices",
        "moderation_checks",
        "moderation_reviews",
    ] {
        assert_eq!(app.single(&format!("SELECT COUNT(*) FROM {table}")), "0");
    }
    let digest = app.single("SELECT id FROM moderation_video_tombstones");
    let scope = app.single("SELECT scope_key FROM moderation_video_tombstones");
    assert!(digest.len() == 64 && scope.len() == 64 && !digest.contains(TASK));
    app.run(&mut app.cmd(),&["migrate:rollback","--force","--path=vendor/openrust-content-moderation/database/migrations/2026_11_26_000018_create_moderation_video_tombstones_table.rs"],false);
    consume(app, RECOVERY);
    for marker in ["after-purge-first", "after-purge-again"] {
        callback(app, proxy, marker);
        consume(app, JOB);
    }
    assert_eq!(
        app.single("SELECT COUNT(*) FROM webhook_calls WHERE processed_at IS NOT NULL"),
        "3"
    );
    assert_eq!(app.single("SELECT COUNT(*) FROM moderation_reviews"), "0");
    let other = output(
        app,
        &[CMD, "stage", "app", "Tenant", "other-scope", version],
    );
    remote.call(Action::Submit(0), submission("accepted"), || {
        app.cli(
            &mut app.cmd(),
            &[CMD, "submit", "app", "Tenant", id(&other)],
        )
    });
    withdraw("Tenant");
    cancel(app, remote, &other, "Tenant");
    assert_eq!(
        app.command("purge-review", "app", "Tenant", &other),
        json!({"deleted":1})
    );
    assert_eq!(
        app.single("SELECT COUNT(*) FROM moderation_video_tombstones"),
        "2"
    );
    let prune = "moderation:prune-tombstones";
    app.run(
        &mut app.cmd(),
        &[prune, "app", "tenant", "--limit=0"],
        false,
    );
    assert_eq!(output(app, &[prune, "app", "tenant"]), json!({"deleted":0}));
    app.db.fixture_write(&format!(
        "UPDATE moderation_video_tombstones SET expires_at=1 WHERE scope_key='{scope}'"
    ));
    app.db.fixture_write(&format!("INSERT INTO moderation_video_tombstones (id,scope_key,expires_at) VALUES ('{}','{scope}',2)","f".repeat(64)));
    assert_eq!(
        output(app, &[prune, "app", "tenant", "--limit=1"]),
        json!({"deleted":1})
    );
    assert_eq!(output(app, &[prune, "app", "tenant"]), json!({"deleted":1}));
    assert_eq!(
        app.single("SELECT COUNT(*) FROM moderation_video_tombstones"),
        "1"
    );
    callback(app, proxy, "after-prune");
    consume(app, JOB);
    assert_eq!(
        app.single("SELECT COUNT(*) FROM webhook_calls WHERE processing_next_at IS NOT NULL"),
        "1"
    );
    assert_eq!(app.single("SELECT COUNT(*) FROM moderation_reviews"), "0");
    assert_eq!(app.single("SELECT COUNT(*) FROM failed_jobs"), "0");
    app.run(
        &mut app.cmd(),
        &[
            CMD,
            "stage",
            "app",
            "tenant",
            "unrelated-new-intent",
            version,
        ],
        false,
    );
}
