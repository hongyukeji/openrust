use super::{
    CMD, Duration, MIGRATIONS, Reviews, Value, concurrent, db, exercise, id, json, thread,
};
const BOTH: &str = "group-visual,group-speech";
const REV: &str = "content-v1";
const ACTOR: &str = "moderator-withdraw";
const REASON: &str = "Verified editorial exception";
fn checks(group: &Value) -> &[Value] {
    group["checks"].as_array().unwrap()
}
fn states(group: &Value) -> Vec<&str> {
    checks(group)
        .iter()
        .map(|v| v["state"].as_str().unwrap())
        .collect()
}
fn undecided(group: &Value) {
    assert_eq!(group.get("decision"), Some(&Value::Null));
}
impl Reviews<'_> {
    fn stage(
        &self,
        intent: &str,
        profiles: &str,
        version: &str,
        expected: u16,
        revision: Option<&str>,
    ) -> Value {
        let mut headers = vec![
            ("X-Fixture-Tenant", "tenant"),
            ("X-Fixture-Review-Intent", intent),
            ("X-Fixture-Profiles", profiles),
            ("X-Fixture-Version", version),
        ];
        if let Some(rev) = revision {
            headers.push(("X-Fixture-Content-Revision", rev));
        }
        self.post(&headers, &[expected])
    }
    fn create(&self, intent: &str, profiles: &str) -> Value {
        self.stage(intent, profiles, "revision-2", 200, None)
    }
    fn target(
        &self,
        target: &Value,
        operation: &str,
        tenant: &str,
        other: &[(&str, &str)],
        status: &[u16],
    ) -> Value {
        let mut headers = vec![
            ("X-Fixture-Tenant", tenant),
            ("X-Fixture-Group-Id", id(target)),
        ];
        if !operation.is_empty() {
            headers.push(("X-Fixture-Operation", operation));
        }
        headers.extend_from_slice(other);
        self.post(&headers, status)
    }
    fn read(&self, target: &Value) -> Value {
        self.target(target, "", "tenant", &[], &[200])
    }
    fn cancel(&self, target: &Value) -> Value {
        self.target(target, "cancel", "tenant", &[], &[200])
    }
    fn decision(&self, target: &Value, revision: &str, single: bool) -> Value {
        let mut fields = vec![("X-Fixture-Content-Revision", revision)];
        if single {
            fields.push(("X-Fixture-Review-Unit", "single"));
        }
        self.target(target, "decision", "tenant", &fields, &[200])
    }
    fn ruling(&self, target: &Value) -> Value {
        self.decision(target, REV, false)
    }
    fn record(
        &self,
        target: &Value,
        previous: u64,
        value: &str,
        options: &[(&str, &str)],
        statuses: &[u16],
    ) -> Value {
        let rev = previous.to_string();
        let mut fields = vec![
            ("X-Fixture-Decision-Revision", rev.as_str()),
            ("X-Fixture-Decision", value),
            ("X-Fixture-Reason", REASON),
        ];
        for (k, v) in [
            ("X-Fixture-Actor", "moderator-A"),
            ("X-Fixture-Content-Revision", REV),
        ] {
            if !options.iter().any(|(key, _)| *key == k) {
                fields.push((k, v));
            }
        }
        fields.extend_from_slice(options);
        self.target(target, "record", "tenant", &fields, statuses)
    }
    fn conflict(&self, target: &Value, rev: u64) {
        assert_eq!(
            self.record(target, rev, "allow", &[], &[409])["error"],
            "ReviewConflict"
        );
    }
    fn permit(&self, target: &Value, revision: &str, version: &str, expected: bool) {
        let reply = self.target(
            target,
            "publish",
            "tenant",
            &[
                ("X-Fixture-Content-Revision", revision),
                ("X-Fixture-Decision-Revision", version),
            ],
            &[if expected { 200 } else { 403 }],
        );
        assert_eq!(reply["permitted"], expected);
    }
    fn withdraw(&self, t: &Value, tenant: &str, actor: &str, status: u16) -> Value {
        self.target(
            t,
            "withdraw",
            tenant,
            &[
                ("X-Fixture-Actor", actor),
                ("X-Fixture-Content-Revision", REV),
            ],
            &[status],
        )
    }
    fn purge(&self, t: &Value, status: u16) -> Value {
        self.target(
            t,
            "purge",
            "tenant",
            &[("X-Fixture-Actor", ACTOR)],
            &[status],
        )
    }
    fn work(&self, action: &str, check: &Value) -> Value {
        if action == "query" {
            thread::sleep(Duration::from_millis(1050));
        }
        assert_eq!(
            self.json(&[CMD, &format!("queue-{action}"), "app", "tenant", id(check)]),
            json!({"queued":true})
        );
        self.queue(id(check));
        self.worker()
    }
    fn create_first(&self) -> Value {
        let groups = concurrent(|_| self.create("complete", BOTH));
        let g = &groups[0];
        assert!(groups.iter().all(|item| item == g));
        assert_eq!(g["state"], "Pending");
        undecided(g);
        assert!(self.ruling(g).is_null());
        self.conflict(g, 0);
        assert_eq!(
            checks(g)
                .iter()
                .map(|c| c["profile"]["name"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["group-visual", "group-speech"]
        );
        assert_eq!(
            checks(g)[0]["deadline_at"].as_i64().unwrap(),
            checks(g)[1]["deadline_at"].as_i64().unwrap()
        );
        assert_eq!(self.count("moderation_review_groups"), 1);
        assert_eq!(self.count("moderation_checks"), 2);
        for (profiles, version) in [
            ("group-speech,group-visual", "revision-2"),
            (BOTH, "other-version"),
        ] {
            assert_eq!(
                self.stage("complete", profiles, version, 409, None)["error"],
                "ReviewConflict"
            );
        }
        assert_eq!(
            self.target(g, "", "Tenant", &[], &[404])["error"],
            "ReviewNotFound"
        );
        for (intent, profiles) in [
            ("one", "group-visual"),
            ("duplicate", "group-visual,group-visual"),
        ] {
            assert!(
                self.stage(intent, profiles, "revision-2", 400, None)["error"]
                    .as_str()
                    .unwrap()
                    .starts_with("InvalidInput")
            );
        }
        assert_eq!(
            self.json(&[
                CMD,
                "stage-group",
                "app",
                "tenant",
                "complete",
                "revision-2",
                BOTH
            ]),
            *g
        );
        self.fail(&[CMD, "find-group", "App", "tenant", id(g)]);
        groups.into_iter().next().unwrap()
    }
    fn settle(&self, g: &Value, state: &str, decision: Value) {
        let [a, b] = checks(g) else {
            panic!("需要两个检查")
        };
        if state == "Failed" {
            self.work("submit", b);
            assert_eq!(self.work("query", b)["state"], "Failed");
            let failed = self.read(g);
            assert_eq!(failed["state"], "Failed");
            undecided(&failed);
            assert_eq!(checks(&failed)[0]["state"], "Pending");
            assert!(self.ruling(g).is_null());
            self.conflict(g, 0);
        }
        assert_eq!(self.work("submit", a)["state"], "Running");
        assert_eq!(self.work("query", a)["decision"], "allow");
        if state != "Failed" {
            let interim = self.read(g);
            assert_eq!(interim["state"], "Running");
            undecided(&interim);
            assert_eq!(checks(&interim)[1]["state"], "Pending");
            self.work("submit", b);
            self.work("query", b);
        }
        let result = self.read(g);
        assert_eq!(result["state"], state);
        assert_eq!(result.get("decision"), Some(&decision));
        assert_eq!(
            self.json(&[CMD, "find-group", "app", "tenant", id(g)]),
            result
        );
        assert_eq!(self.read(g), result);
        assert_eq!(self.cancel(g), result);
    }
    fn decisions(&self, first: &Value, manual: &Value) -> Value {
        assert_eq!(
            self.ruling(manual),
            json!({"decision":"review","revision":0})
        );
        assert_eq!(
            self.record(manual, 0, "allow", &[("X-Fixture-Actor", "viewer")], &[401])["error"],
            "Unauthorized"
        );
        assert_eq!(
            self.record(
                manual,
                0,
                "allow",
                &[("X-Fixture-Content-Revision", "content-v2")],
                &[409]
            )["error"],
            "ReviewConflict"
        );
        let attempts = concurrent(|i| {
            self.target(
                manual,
                "record",
                "tenant",
                &[
                    ("X-Fixture-Decision-Revision", "0"),
                    ("X-Fixture-Decision", "allow"),
                    ("X-Fixture-Actor", &format!("moderator-{i}")),
                ],
                &[200, 409],
            )
        });
        let accepted = attempts
            .iter()
            .filter(|v| v["revision"] == 1)
            .collect::<Vec<_>>();
        assert_eq!(accepted.len(), 1);
        assert_eq!(
            attempts
                .iter()
                .filter(|v| v["error"] == "ReviewConflict")
                .count(),
            7
        );
        let allow = accepted[0];
        assert_eq!(allow["decision"], "allow");
        assert!(allow["decided_at"].as_i64().unwrap() > 0);
        assert_eq!(self.ruling(manual), *allow);
        self.permit(manual, REV, "1", true);
        self.permit(manual, "content-v2", "1", false);
        assert!(
            self.target(
                manual,
                "decision",
                "tenant",
                &[
                    ("X-Fixture-Content-Revision", REV),
                    ("X-Fixture-Content-Id", "another-content")
                ],
                &[200]
            )
            .is_null()
        );
        assert_eq!(
            self.target(
                manual,
                "decision",
                "Tenant",
                &[("X-Fixture-Content-Revision", REV)],
                &[404]
            )["error"],
            "ReviewNotFound"
        );
        assert!(self.decision(manual, "content-v2", false).is_null());
        assert_eq!(
            self.json(&[CMD, "group-decision", "app", "tenant", id(manual), REV]),
            *allow
        );
        self.conflict(manual, 0);
        let block = self.record(manual, 1, "block", &[], &[200]);
        assert_eq!(block["revision"], 2);
        assert_eq!(block["decision"], "block");
        assert_eq!(block["reason"], REASON);
        self.permit(manual, REV, "1", false);
        assert_eq!(self.ruling(manual), block);
        assert_eq!(self.read(manual)["decision"], "review");
        let child = &checks(first)[0];
        let original = json!({"decision":"allow","revision":0});
        assert_eq!(self.decision(child, REV, true), original);
        let single = self.record(
            child,
            0,
            "review",
            &[("X-Fixture-Review-Unit", "single")],
            &[200],
        );
        assert_eq!(single["revision"], 1);
        assert_eq!(single["decision"], "review");
        assert_eq!(
            self.json(&[CMD, "review-decision", "app", "tenant", id(child), REV]),
            single
        );
        assert_eq!(self.ruling(first), original);
        let current = self.stage(
            "new-content-revision",
            BOTH,
            "revision-3",
            200,
            Some("content-v2"),
        );
        assert!(self.decision(&current, "content-v2", false).is_null());
        self.permit(&current, "content-v2", "0", false);
        assert_eq!(self.work("query", &checks(manual)[1])["decision"], "review");
        assert_eq!(self.ruling(manual), block);
        assert!(self.decision(&current, "content-v2", false).is_null());
        assert_eq!(self.count("moderation_review_decisions"), 3);
        current
    }
    fn cancellation(&self) {
        let stopping = self.create("stopping", "group-visual,group-speech,group-manual");
        let [done, running, pending] = checks(&stopping) else {
            panic!("应包含三个检查")
        };
        self.work("submit", done);
        assert_eq!(self.work("query", done)["state"], "Succeeded");
        self.work("submit", running);
        let latest = self.read(&stopping);
        assert_eq!(states(&latest), ["Succeeded", "Running", "Pending"]);
        let key = id(pending);
        let remove=self.gate("reject_group_freeze","moderation_reviews",
 &format!("BEFORE UPDATE ON moderation_reviews WHEN NEW.id = '{key}' AND NEW.state = 'Cancelled'"),
 &format!("id <> '{key}' OR state <> 'Cancelled'"));
        assert_eq!(
            self.target(&stopping, "cancel", "tenant", &[], &[502])["error"],
            "ReviewStorage"
        );
        assert_eq!(self.read(&stopping), latest);
        self.node.db.fixture_schema(&remove);
        for (action, check) in [("queue-query", running), ("queue-submit", pending)] {
            self.artisan(&[CMD, action, "app", "tenant", id(check)]);
        }
        for v in concurrent(|_| self.cancel(&stopping)) {
            assert_eq!(v["state"], "Cancelled");
        }
        let frozen = self.read(&stopping);
        assert_eq!(states(&frozen), ["Succeeded", "Cancelled", "Cancelled"]);
        assert_eq!(
            checks(&frozen)
                .iter()
                .map(|c| c.get("provider_cancellation").unwrap().clone())
                .collect::<Vec<_>>(),
            [Value::Null, json!("unsupported"), json!("no_task")]
        );
        assert_eq!(checks(&frozen)[0], checks(&latest)[0]);
        undecided(&frozen);
        for _ in 0..2 {
            self.artisan(&["queue:work", "database", "--once"]);
        }
        assert_eq!(
            self.json(&[CMD, "cancel-group", "app", "tenant", id(&stopping)]),
            frozen
        );
        assert_eq!(self.read(&stopping), frozen);

        let failed = self.create("stop-after-failure", "group-visual,group-partial");
        let [running, partial] = checks(&failed) else {
            panic!("应包含两个检查")
        };
        assert_eq!(self.work("submit", running)["state"], "Running");
        self.work("submit", partial);
        assert_eq!(self.work("query", partial)["state"], "Failed");
        let before = self.read(&failed);
        assert_eq!(before["state"], "Failed");
        self.artisan(&[CMD, "queue-query", "app", "tenant", id(running)]);
        let after = self.cancel(&failed);
        assert_eq!(after["state"], "Failed");
        undecided(&after);
        assert_eq!(checks(&after)[0]["state"], "Cancelled");
        assert_eq!(checks(&after)[0]["provider_cancellation"], "unsupported");
        assert_eq!(checks(&after)[1], checks(&before)[1]);
        self.artisan(&["queue:work", "database", "--once"]);
        assert_eq!(self.read(&failed), after);
        assert_eq!(
            self.json(&[CMD, "cancel-group", "app", "tenant", id(&failed)]),
            after
        );
    }
    fn withdrawals(&self, first: &Value, manual: &Value, current: &Value) {
        let old = self.create("withdrawal-inflight", BOTH);
        let [visual, speech] = checks(&old) else {
            panic!("应包含两个检查")
        };
        assert_eq!(self.work("submit", visual)["state"], "Running");
        let published = self.read(first);
        self.permit(first, REV, "0", true);
        assert_eq!(
            self.withdraw(first, "tenant", "viewer", 401)["error"],
            "Unauthorized"
        );
        self.withdraw(first, "Tenant", ACTOR, 200);
        self.permit(first, REV, "0", true);
        let (written, withdrawals) = thread::scope(|s| {
            let race = s.spawn(|| self.record(first, 0, "allow", &[], &[200, 409]));
            let withdrawals = concurrent(|_| self.withdraw(first, "tenant", ACTOR, 200));
            (race.join().unwrap(), withdrawals)
        });
        let result = &withdrawals[0];
        assert!(withdrawals.iter().all(|v| v == result));
        assert!(result["withdrawn_at"].as_i64().unwrap() > 0);
        assert_eq!(
            self.json(&[CMD, "withdraw-revision", "app", "tenant", "影片/1", REV]),
            *result
        );
        let revision = u64::from(written["revision"] == 1);
        assert!(revision == 1 || written["error"] == "ReviewConflict");
        self.conflict(first, revision);
        assert!(self.ruling(first).is_null() && self.ruling(manual).is_null());
        assert!(self.decision(&checks(first)[0], REV, true).is_null());
        assert_eq!(self.read(first), published);
        for version in ["0", "1"] {
            self.permit(first, REV, version, false);
        }
        let inflight = self.read(&old);
        assert_eq!(states(&inflight), ["Running", "Pending"]);
        let before = self.count("moderation_video_tombstones");
        assert_eq!(self.purge(&old, 409)["error"], "ReviewConflict");
        assert_eq!(self.read(&old), inflight);
        assert_eq!(self.count("moderation_video_tombstones"), before);
        assert_eq!(self.work("query", visual)["decision"], "allow");
        self.work("submit", speech);
        assert_eq!(self.work("query", speech)["decision"], "allow");
        assert_eq!(self.read(&old)["decision"], "allow");
        assert!(self.ruling(&old).is_null());
        self.permit(&old, REV, "0", false);
        for check in checks(current) {
            self.work("submit", check);
            assert_eq!(self.work("query", check)["decision"], "allow");
        }
        assert_eq!(
            self.decision(current, "content-v2", false),
            json!({"decision":"allow","revision":0})
        );
        self.permit(current, "content-v2", "0", true);
        assert_eq!(self.purge(current, 409)["error"], "ReviewConflict");
        assert_eq!(
            self.target(
                first,
                "purge",
                "tenant",
                &[("X-Fixture-Actor", "viewer")],
                &[401]
            )["error"],
            "Unauthorized"
        );
        assert_eq!(
            self.target(
                &checks(first)[0],
                "purge",
                "tenant",
                &[
                    ("X-Fixture-Actor", ACTOR),
                    ("X-Fixture-Review-Unit", "single")
                ],
                &[409]
            )["error"],
            "ReviewConflict"
        );
        assert_eq!(
            self.target(
                first,
                "purge",
                "Tenant",
                &[("X-Fixture-Actor", ACTOR)],
                &[200]
            ),
            json!({"deleted":0})
        );
        self.rejected_purge(first, &published, 3 + revision);

        let mut purges = concurrent(|_| self.purge(first, 200))
            .into_iter()
            .map(|item| item["deleted"].as_u64().unwrap())
            .collect::<Vec<_>>();
        purges.sort();
        assert_eq!(purges, [0, 0, 0, 0, 0, 0, 0, 2]);
        assert_eq!(
            self.target(first, "", "tenant", &[], &[404])["error"],
            "ReviewNotFound"
        );
        assert_eq!(
            self.json(&[CMD, "purge-group", "app", "tenant", id(first)]),
            json!({"deleted":0})
        );
        for child in checks(first) {
            assert!(
                self.json(&[CMD, "find", "app", "tenant", id(child)])
                    .is_null()
            );
        }
        assert_eq!(
            self.stage("complete", BOTH, "revision-2", 409, None)["error"],
            "ReviewConflict"
        );
        assert_eq!(
            self.count("moderation_revision_controls WHERE withdrawn_at IS NOT NULL"),
            2
        );
        assert_eq!(self.count("moderation_review_groups"), 7);
        assert_eq!(self.count("moderation_checks"), 15);
        for table in ["jobs", "failed_jobs"] {
            assert_eq!(self.count(table), 0);
        }
    }
    fn rejected_purge(&self, first: &Value, published: &Value, recorded: u64) {
        let second = id(&checks(first)[1]);
        let db = self.node.db;
        let remove = if db.driver == "sqlite" {
            db.fixture_schema(&format!("CREATE TRIGGER reject_group_purge BEFORE DELETE ON moderation_reviews WHEN OLD.id = '{second}' BEGIN SELECT RAISE(ABORT, 'purge rollback'); END"));
            "DROP TRIGGER reject_group_purge"
        } else {
            let encoding = if db.driver == "mysql" {
                let setting = |col: &str| {
                    let rows=db.column(&format!("SELECT {col} FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = 'moderation_reviews' AND COLUMN_NAME = 'id'"));
                    assert_eq!(rows.len(), 1);
                    let v = rows.into_iter().next().unwrap();
                    assert!(
                        !v.is_empty() && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    );
                    v
                };
                format!(
                    " CHARACTER SET {} COLLATE {}",
                    setting("CHARACTER_SET_NAME"),
                    setting("COLLATION_NAME")
                )
            } else {
                String::new()
            };
            db.fixture_schema(&format!("CREATE TABLE moderation_purge_fixture (id VARCHAR(36){encoding} PRIMARY KEY, FOREIGN KEY (id) REFERENCES moderation_reviews(id))"));
            db.fixture_write(&format!(
                "INSERT INTO moderation_purge_fixture VALUES ('{second}')"
            ));
            "DROP TABLE moderation_purge_fixture"
        };
        let result = std::panic::catch_unwind(|| {
            assert_eq!(self.purge(first, 502)["error"], "ReviewStorage");
            assert_eq!(*published, self.read(first));
            assert_eq!(self.count("moderation_review_decisions"), recorded);
            assert_eq!(self.count("moderation_video_tombstones"), 0);
        });
        db.fixture_schema(remove);
        if let Err(e) = result {
            std::panic::resume_unwind(e)
        }
    }
    pub(super) fn groups(&self) {
        let drop = self.gate(
            "reject_group_check",
            "moderation_checks",
            "BEFORE INSERT ON moderation_checks WHEN NEW.modalities LIKE '%speech%'",
            "modalities NOT LIKE '%speech%'",
        );
        self.fail(&[
            CMD,
            "stage-group",
            "app",
            "tenant",
            "rollback",
            "revision-2",
            BOTH,
        ]);
        for table in [
            "moderation_review_groups",
            "moderation_reviews",
            "moderation_checks",
        ] {
            assert_eq!(self.count(table), 0);
        }
        self.node.db.fixture_schema(&drop);
        {
            let _server = self.serve();
            let first = self.create_first();
            let partial = self.create("partial", "group-visual,group-partial");
            let blocked = self.create("blocked", "group-visual,group-blocked");
            let manual = self.create("manual", "group-visual,group-manual");
            self.settle(&first, "Succeeded", json!("allow"));
            self.settle(&partial, "Failed", Value::Null);
            self.settle(&blocked, "Succeeded", json!("block"));
            self.settle(&manual, "Succeeded", json!("review"));
            assert!(self.ruling(&partial).is_null());
            self.conflict(&partial, 0);
            let current = self.decisions(&first, &manual);
            self.cancellation();
            self.withdrawals(&first, &manual, &current);
        }
        for file in [
            "000010_create_moderation_review_decisions",
            "000008_create_moderation_review_groups",
            "000017_create_moderation_revision_controls",
        ] {
            self.fail(&[
                "migrate:rollback",
                "--force",
                &format!("--path={MIGRATIONS}/2026_11_26_{file}_table.rs"),
            ]);
        }
        assert_eq!(self.count("moderation_review_groups"), 7);
        assert_eq!(self.count("moderation_review_decisions"), 2);
    }
}
#[test]
fn sqlite() {
    exercise("sqlite", true)
}
#[test]
fn mysql() {
    db::isolated("reviews::group::mysql", "mysql", || exercise("mysql", true))
}
#[test]
fn postgres() {
    db::isolated("reviews::group::postgres", "postgres", || {
        exercise("pgsql", true)
    })
}
