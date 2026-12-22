//! 两个真实进程分别推进 Hive 查单与提示写回，检验任一写入顺序。
use super::*;
use crate::media::video::review::write_gate::WriteGate;

const RECOVERY_JOBS: &str = "SELECT COUNT(*) FROM jobs WHERE queue='moderation-recovery'";

pub(super) fn during_lookup(app: &App<'_>, hive: &Hive<'_>, proxy: &Ingress, review: &Value) {
    app.due(review);
    let queued = || app.cli(&mut app.cmd(), &["schedule:run"]);
    let lookup = || {
        app.cli(
            &mut app.cmd(),
            &[
                "queue:work",
                "database",
                "--queue=moderation-recovery",
                "--once",
            ],
        )
    };
    queued();
    assert_eq!(app.single(RECOVERY_JOBS), "1");
    hive.query_with_hint(lookup, || {
        hint(proxy);
        hint(proxy);
        consume(app);
        consume(app);
        assert_eq!(
            app.db
                .column("SELECT status FROM webhook_hints ORDER BY status"),
            ["completed", "ignored"]
        );
        assert_eq!(find(app, review)["query_attempts"], 1);
    });
    let result = find(app, review);
    let receipt = app.single("SELECT id FROM webhook_hints WHERE status='completed'");
    assert_eq!(result["lookup_hint"], receipt);
    assert_eq!(result["decision"], Value::Null);
    earlier(&result, review);
    queued();
    queued();
    assert_eq!(app.single(RECOVERY_JOBS), "1");
    hive.query("pending", lookup);
    let continued = find(app, review);
    assert_eq!(continued["lookup_hint"], receipt);
    assert_eq!(continued["query_attempts"], 2);
    assert_eq!(continued["query_failure"], Value::Null);
    assert_eq!(continued["decision"], Value::Null);
    assert!(continued["next_query_at"].as_i64() > result["next_query_at"].as_i64());
    hint(proxy);
    queued();
    assert_eq!(app.single("SELECT COUNT(*) FROM webhook_hints"), "2");
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
}

pub(super) fn after_lookup(
    app: &App<'_>,
    hive: &Hive<'_>,
    proxy: &Ingress,
    review: &Value,
    scenario: Scenario,
) {
    use Scenario::*;
    let other = matches!(scenario, LookupDuplicate | LookupForeign)
        .then(|| stage(app, hive, "tenant", "hint-racing-duplicate"));
    hint(proxy);
    let mut worker = WriteGate::start(app, "MODERATION_HINT_WRITE_GATE", QUEUE, true);
    worker.wait(0);
    assert_eq!(app.single("SELECT status FROM webhook_hints"), "running");
    let retry_at = || {
        app.single(&format!(
            "SELECT provider_retry_at FROM moderation_checks WHERE id='{}'",
            check_id(review)
        ))
        .parse::<i64>()
        .unwrap()
    };
    app.due(review);
    app.cli(&mut app.cmd(), &["schedule:run"]);
    assert_eq!(app.single(RECOVERY_JOBS), "1");
    hive.query("retry-rate", || {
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
    let throttled = find(app, review);
    assert_eq!(throttled["query_failure"], "throttled");
    assert_eq!(throttled["query_attempts"], 1);
    assert_eq!(throttled["lookup_hint"], Value::Null);
    let provider_retry_at = retry_at();
    let earliest = throttled["created_at"].as_i64().unwrap() + protocol::RETRY_SECONDS;
    assert!((earliest..throttled["deadline_at"].as_i64().unwrap()).contains(&provider_retry_at));
    assert_eq!(throttled["next_query_at"], throttled["deadline_at"]);
    worker.release(0);
    worker.wait(1);
    assert_eq!(find(app, review), throttled);
    let other = other
        .as_ref()
        .map(|other| submit(app, hive, "tenant", other));
    if scenario == LookupForeign {
        let other = other.as_ref().unwrap();
        let mut profile = other["profile"].clone();
        profile["account"] = json!("separate-hive-account");
        let encoded = profile.to_string().replace('\'', "''");
        app.db.fixture_write(&format!(
            "UPDATE moderation_reviews SET profile_revision='{encoded}' WHERE id='{}'",
            id(other)
        ));
    }
    if scenario == LookupRetired {
        insert_tombstone(app, review);
    }
    worker.release(1);
    worker.finish(app, 2);
    let linked = find(app, review);
    let mut expected = throttled;
    if matches!(scenario, LookupDuplicate | LookupRetired) {
        assert_eq!(app.single("SELECT status FROM webhook_hints"), "ignored");
    } else {
        assert_eq!(app.single("SELECT status FROM webhook_hints"), "completed");
        expected["lookup_hint"] = json!(app.single("SELECT id FROM webhook_hints"));
    }
    if let Some(other) = &other {
        unchanged(app, other);
    }
    assert_eq!(linked, expected);
    assert_eq!(retry_at(), provider_retry_at);
    app.cli(&mut app.cmd(), &["schedule:run"]);
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
}
