use super::*;

const BATCH: &str = "webhook-server:replay-batch";
const FIRST_FAILURE: &str = "replay-failed-batch-one";
const SECOND_FAILURE: &str = "replay-failed-batch-two";

fn exercise(site: &Site) {
    let failed = |key| {
        let id = site.submit(key, "fail-once", BODY, 202);
        site.expect_send(&id, "failed");
        id
    };
    let first = failed(FIRST_FAILURE);
    let second = failed(SECOND_FAILURE);
    let pending = site.normal("batch-pending");
    let successful = site.normal("batch-successful");
    site.expect_send(&successful, "succeeded");
    site.update(&pending, &format!("available_at={}", now() + 3600));
    let missing = "a".repeat(64);
    let with_args = |ids: &[&str], extra: &[&str]| {
        let mut args = vec![
            BATCH,
            "--scope",
            SCOPE,
            "--actor=fixture-operator",
            "--reason=test-batch",
        ];
        args.extend_from_slice(ids);
        args.extend_from_slice(extra);
        site.fail(&args)
    };
    assert!(with_args(&[&first, &first], &[]).contains("replay.batch_ids"));
    assert!(with_args(&[&first, "invalid"], &[]).contains("replay.batch_ids"));
    with_args(&[&first], &["--include-succeeded", "--restore"]);
    let too_many: Vec<_> = (0..101).map(|index| format!("{index:064x}")).collect();
    with_args(
        &too_many.iter().map(String::as_str).collect::<Vec<_>>(),
        &[],
    );
    let audit_count = "SELECT COUNT(*) FROM webhook_delivery_replays";
    assert_eq!(site.sql(audit_count), "0");

    let ids = [&first[..], &pending, &second, &successful, &missing];
    let report = parsed(&with_args(&ids, &["--include-succeeded"]));
    assert_eq!(report["registered"], 2);
    let results = array(&report["results"]);
    assert_eq!(results.len(), ids.len());
    for (index, (id, status)) in ids
        .into_iter()
        .zip([
            "registered",
            "unavailable",
            "registered",
            "denied",
            "unavailable",
        ])
        .enumerate()
    {
        assert_eq!(results[index]["original_delivery_id"], id);
        assert_eq!(results[index]["status"], status);
    }
    let children = [0, 2].map(|index| {
        assert_eq!(results[index]["generation"], 1);
        let id = text(&results[index]["delivery_id"]);
        assert!(valid(id));
        assert_eq!(site.state(id), "pending\t0");
        id
    });
    assert_ne!(children[0], children[1]);
    assert_eq!(site.sql(audit_count), "2");
    assert_eq!(parsed(&site.cli(&[RECOVER, "--scope", SCOPE]))["queued"], 2);
    site.work();
    site.work();
    for child in children {
        assert_eq!(site.state(child), "succeeded\t1");
    }
    for (source, key) in [(&first, FIRST_FAILURE), (&second, SECOND_FAILURE)] {
        assert_eq!(site.state(source), "failed\t1");
        assert_eq!(site.attempts(source), "1\thttp_failure\t503");
        site.captured(key, 2, &[1]);
    }
    assert_eq!(site.state(&pending), "pending\t0");
    assert_eq!(site.state(&successful), "succeeded\t1");
    let elevated = parsed(&site.cli(&[
        BATCH,
        &successful,
        "--include-succeeded",
        "--scope",
        SCOPE,
        "--actor=fixture-supervisor",
        "--reason=test-batch",
    ]));
    assert_eq!(elevated["registered"], 1);
    assert_eq!(elevated["results"][0]["original_delivery_id"], successful);
    assert_eq!(elevated["results"][0]["status"], "registered");
    let child = text(&elevated["results"][0]["delivery_id"]);
    assert_eq!(parsed(&site.cli(&[RECOVER, "--scope", SCOPE]))["queued"], 1);
    site.work();
    assert_eq!(site.state(child), "succeeded\t1");
    site.captured("batch-successful", 2, &[1]);
    assert_eq!(site.state(&successful), "succeeded\t1");
    assert_eq!(site.sql(audit_count), "3");

    site.update(&pending, "deadline=0");
    assert_eq!(
        parsed(&site.cli(&[RECOVER, "--scope", SCOPE]))["retired"],
        1
    );
    let restore = [
        BATCH,
        &pending,
        "--restore",
        "--scope",
        SCOPE,
        "--actor=fixture-supervisor",
        "--reason=test-restore-batch",
    ];
    let denied = parsed(&site.fail(&restore));
    assert_eq!(denied["results"][0]["status"], "denied");
    let policy = "FIXTURE_REPLAY_RESTORE";
    let restored = parsed(&site.override_cli(policy, &restore, true));
    assert_eq!(restored["registered"], 1);
    let child = text(&restored["results"][0]["delivery_id"]);
    assert_eq!(parsed(&site.cli(&[RECOVER, "--scope", SCOPE]))["queued"], 1);
    site.override_cli(policy, &site.worker(), true);
    assert_eq!(site.state(child), "succeeded\t1");
    assert_eq!(site.state(&pending), "expired\t0");
    site.captured("batch-pending", 1, &[]);
    assert_eq!(site.sql(audit_count), "4");
}

#[test]
fn sqlite() {
    Site::scenario("sqlite", "FIXTURE_SEND_REPLAY", false, exercise);
}

#[test]
fn mysql() {
    db::isolated("send::replay_batch::mysql", "mysql", || {
        Site::scenario("mysql", "FIXTURE_SEND_REPLAY", false, exercise);
    });
}

#[test]
fn postgres() {
    db::isolated("send::replay_batch::postgres", "postgres", || {
        Site::scenario("pgsql", "FIXTURE_SEND_REPLAY", false, exercise);
    });
}
