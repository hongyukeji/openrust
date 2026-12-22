//! 同一签名回执先等任务关联，再因两次真实查单写回而延期，最终由第三次消费关联。
use super::*;
use crate::media::video::review::write_gate::WriteGate;

#[derive(Clone, Copy)]
pub(super) enum Conflict {
    Disappeared,
    Cancelled,
    Duplicate,
    Reassigned,
    Retired,
}

pub(super) fn check(app: &App<'_>, remote: &Remote<'_>, review: &Value, ingress: &Ingress) {
    callback(app, ingress, "repeated-deferral");
    let receipt = receipt(app);
    let fields = |predicate: &str| {
        app.single(&format!(
            "SELECT COUNT(*) FROM webhook_calls WHERE id='{receipt}' AND {predicate}"
        ))
    };
    let deferred = |count| {
        assert_eq!(
            fields(&format!(
                "processing_deferrals={count} AND processed_at IS NULL AND processing_stopped_at IS NULL AND processing_next_at=updated_at+10"
            )),
            "1"
        );
    };
    consume(app, JOB);
    deferred(1);
    submit(app, remote, review);
    thread::sleep(Duration::from_secs(10));

    let mut gate = WriteGate::start(
        app,
        "MODERATION_CONFIRM_WRITE_GATE",
        &format!("--queue={JOB}"),
        true,
    );
    let version = || {
        app.single(&format!(
            "SELECT version FROM moderation_reviews WHERE id='{}'",
            id(review)
        ))
        .parse::<i64>()
        .unwrap()
    };
    let mut previous = version();
    for index in 0..2 {
        gate.wait(index);
        app.due(review);
        let queried = remote.call(Action::Query, lookup("ongoing"), || {
            app.process("query", review)
        });
        assert_eq!(queried["query_attempts"], index + 1);
        assert_eq!(queried["callback_receipt"], Value::Null);
        assert!(version() > previous);
        previous = version();
        gate.release(index);
    }
    gate.finish(app, 2);
    deferred(2);
    let before = app.process("find", review);
    assert_eq!(before["state"], "Running");
    assert_eq!(before["callback_receipt"], Value::Null);
    assert_eq!(before["query_attempts"], 2);
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "1");

    thread::sleep(Duration::from_secs(10));
    consume(app, JOB);
    assert_eq!(
        fields(
            "processing_deferrals=2 AND processed_at IS NOT NULL AND processing_next_at IS NULL"
        ),
        "1"
    );
    let linked = app.process("find", review);
    assert_eq!(linked["callback_receipt"], receipt);
    assert_eq!(linked["query_attempts"], 2);
    assert_eq!(linked["decision"], Value::Null);
    assert!(linked["next_query_at"].as_i64() < before["next_query_at"].as_i64());
    assert_eq!(app.process("late-notices", review), json!([]));
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
    assert_eq!(app.single("SELECT COUNT(*) FROM failed_jobs"), "0");
}

pub(super) fn conflict(
    app: &App<'_>,
    remote: &Remote<'_>,
    review: &Value,
    ingress: &Ingress,
    kind: Conflict,
) {
    use Conflict::*;
    let replacement = matches!(kind, Duplicate | Reassigned)
        .then(|| app.stage_remote("competing-check", &remote.media.versions[0]));
    submit(app, remote, review);
    callback(app, ingress, "confirmation-conflict");
    let receipt = receipt(app);
    let mut worker = WriteGate::start(
        app,
        "MODERATION_CONFIRM_WRITE_GATE",
        &format!("--queue={JOB}"),
        false,
    );
    worker.wait(0);
    if matches!(kind, Disappeared | Reassigned) {
        app.update_check(review, "remote_task_id='not-the-original-task'");
    }
    if let Some(other) = &replacement {
        submit(app, remote, other);
    }
    if matches!(kind, Cancelled) {
        cancel(app, remote, review, "tenant");
    }
    if matches!(kind, Retired) {
        use sha2::{Digest, Sha256};
        let scope = app.single(&format!(
            "SELECT scope_key FROM moderation_reviews WHERE id='{}'",
            id(review)
        ));
        let account = review["profile"]["account"].as_str().unwrap();
        let key = hex::encode(Sha256::digest(format!(
            "{scope}\nsightengine\n{account}\n{TASK}"
        )));
        app.db.fixture_write(&format!("INSERT INTO moderation_video_tombstones (id,scope_key,expires_at) VALUES ('{key}','{scope}',4102444800)"));
    }
    let before = app.process("find", review);
    worker.release(0);
    worker.finish(app, 1);
    let permanent = matches!(kind, Duplicate | Reassigned);
    let outcome = if permanent {
        "processed_at IS NULL AND processing_stopped_at IS NOT NULL"
    } else {
        "processed_at IS NOT NULL AND processing_stopped_at IS NULL"
    };
    assert_eq!(app.single(&format!("SELECT COUNT(*) FROM webhook_calls WHERE id='{receipt}' AND {outcome} AND processing_deferrals=0 AND processing_next_at IS NULL")), "1");
    assert_eq!(app.process("find", review), before);
    if let Some(other) = &replacement {
        assert_eq!(app.process("find", other)["callback_receipt"], Value::Null);
    }
    let notices = app.process("late-notices", review);
    if matches!(kind, Cancelled) {
        assert_eq!(notices.as_array().unwrap().len(), 1);
        assert_eq!(notices[0]["kind"], "signed_callback");
        assert_eq!(notices[0]["state"], "Cancelled");
        assert_eq!(notices[0]["receipt_id"], receipt);
    } else {
        assert_eq!(notices, json!([]));
    }
    assert_eq!(
        app.single("SELECT COUNT(*) FROM failed_jobs"),
        usize::from(permanent).to_string()
    );
    assert_eq!(app.single("SELECT COUNT(*) FROM jobs"), "0");
}
