use super::*;
const KEEP: &str = "FIXTURE_REPLAY_KEEP_ORIGINAL";
const REVOKE: &str = "FIXTURE_SEND_REVOKED";
const DENY: &str = "FIXTURE_REPLAY_NO_ADMISSION";
const RESTORE: &str = "FIXTURE_REPLAY_RESTORE";
impl Site {
    pub(super) fn override_cli(&self, flag: &str, args: &[&str], ok: bool) -> String {
        self.app.run(self.app.cmd().env(flag, "1"), args, ok)
    }
    pub(super) fn paused_recovery(&self) {
        let recover = || parsed(&self.cli(&[RECOVER, "--scope", SCOPE, "--limit=1"]));
        self.admin(&["create", "paused"]);
        let waiting = self.submit("endpoint-paused-recovery", "endpoint-paused", BODY, 202);
        let expiring = self.submit("endpoint-paused-retirement", "endpoint-paused", BODY, 202);
        let ready = self.normal("endpoint-unrelated-recovery");
        let available = self.available(&ready) - 10;
        let future = available + 3600;
        self.update(&ready, &format!("available_at={available}"));
        self.update(&waiting, &format!("available_at={}", available - 1));
        self.update(&expiring, &format!("available_at={future}"));
        self.admin(&["pause", "paused"]);

        assert_eq!(
            recover(),
            json!({"candidates":1,"queued":0,"retired":0,"skipped":1,"failed":0})
        );
        // 将下次唤醒移到新的可用项之后、当前时钟之前，模拟下一轮调度。
        self.update(&waiting, &format!("next_wake_at={}", available + 1));
        assert_eq!(
            parsed(&self.cli(&[
                RECOVER,
                "--scope",
                SCOPE,
                "--limit=1",
                "--pretend",
                "--backlog"
            ])),
            json!({"candidates":1,"oldest_available_at":available-1,"has_more":true})
        );
        assert_eq!(
            recover(),
            json!({"candidates":1,"queued":1,"retired":0,"skipped":0,"failed":0})
        );
        self.work();
        assert_eq!(self.state(&ready), "succeeded\t1");
        self.captured("endpoint-unrelated-recovery", 1, &[]);
        assert_eq!(self.state(&waiting), "pending\t0");
        self.captured("endpoint-paused-recovery", 0, &[]);

        self.update(&expiring, &format!("deadline=0,next_wake_at={future}"));
        assert_eq!(recover()["retired"], 1);
        assert_eq!(self.state(&expiring), "expired\t0");
        self.captured("endpoint-paused-retirement", 0, &[]);
        self.admin(&["resume", "paused"]);
        assert_eq!(recover()["queued"], 1);
        self.work();
        assert_eq!(self.state(&waiting), "succeeded\t1");
        self.captured("endpoint-paused-recovery", 1, &[]);
    }
    pub(super) fn endpoints(&self) {
        self.admin(&["create", "paused"]);
        self.fail(&[ADMIN, "create", "paused"]);
        let waiting = self.submit("endpoint-paused-worker", "endpoint-paused", BODY, 202);
        let expiring = self.submit("endpoint-pause-expiry", "endpoint-paused", BODY, 202);
        self.enqueue(&waiting);
        self.admin(&["pause", "paused"]);
        self.work();
        self.deferred(&waiting);
        self.expect_send(&waiting, "unavailable");
        let report = parsed(&self.cli(&[RECOVER, "--scope", SCOPE]));
        assert!(number(&report["skipped"]) >= 1);
        self.captured("endpoint-paused-worker", 0, &[]);
        self.update(&expiring, "deadline=0");
        self.send(&[&expiring]);
        assert_eq!(self.state(&expiring), "expired\t0");
        self.admin(&["resume", "paused"]);
        self.expect_send(&waiting, "succeeded");
        assert_eq!(self.state(&waiting), "succeeded\t1");
        self.captured("endpoint-paused-worker", 1, &[]);
        self.expect_send(&expiring, "unavailable");
        self.captured("endpoint-pause-expiry", 0, &[]);
        self.admin(&["create", "rotate"]);
        let stale = self.submit("endpoint-old-revision", "endpoint-rotate", BODY, 202);
        assert!(
            self.admin(&["replace", "rotate", "--rotated"])
                .contains("revision 2")
        );
        self.fail(&[ADMIN, "pause", "rotate"]);
        self.expect_send(&stale, "cancelled");
        assert_eq!(self.state(&stale), "cancelled\t1");
        self.captured("endpoint-old-revision", 0, &[]);
        let fresh = self.submit("endpoint-new-revision", "endpoint-rotate", BODY, 202);
        self.expect_send(&fresh, "succeeded");
        self.captured("endpoint-new-revision", 1, &[0]);
        self.admin(&["create", "cross-scope", "--scope=other-endpoint-scope"]);
        self.submit("endpoint-scope-denied", "endpoint-cross-scope", BODY, 409);
        self.admin(&["create", "override"]);
        self.submit("endpoint-reference-denied", "endpoint-override", BODY, 409);
        self.captured("endpoint-reference-denied", 0, &[]);
        self.admin(&["create", "race"]);
        let late = self.submit("endpoint-late-pause", "endpoint-race", BODY, 202);
        let mut proc = Child::spawn(
            self.app
                .cmd()
                .env("FIXTURE_ENDPOINT_WAIT_FOR_PERMISSION", "1"),
            &[SEND, &late, "--scope", SCOPE],
        );
        proc.marker(self.path("endpoint-policy-entered"), 8);
        assert_eq!(self.state(&late), "running\t1");
        self.admin(&["pause", "race"]);
        fs::write(self.path("endpoint-policy-release"), []).unwrap();
        assert!(proc.wait(12, true).contains(r#""pending""#));
        self.deferred(&late);
        self.captured("endpoint-late-pause", 0, &[]);
        self.admin(&["resume", "race"]);
        self.expect_send(&late, "succeeded");
        self.captured("endpoint-late-pause", 1, &[]);
        let key = "endpoint-inflight";
        let id = self.submit(key, "endpoint-race", BODY, 202);
        let mut proc = self.spawn(&[SEND, &id, "--scope", SCOPE]);
        self.receiver.wait(key, 8);
        assert_eq!(self.state(&id), "running\t1");
        self.admin(&["delete", "race"]);
        self.receiver.release(key);
        assert!(proc.wait(12, true).contains(r#""cancelled""#));
        assert_eq!(self.state(&id), "cancelled\t1");
        assert_eq!(self.attempts(&id), "1\tsucceeded\t204");
        self.captured(key, 1, &[]);
        for op in ["resume", "create"] {
            self.fail(&[ADMIN, op, "race"]);
        }
        self.expect_send(&id, "unavailable");
        self.captured(key, 1, &[]);
        self.admin(&["create", "replay"]);
        let source = self.submit("endpoint-replay-source", "endpoint-replay", BODY, 202);
        self.expect_send(&source, "failed");
        let replay = |keep, ok| {
            let mut cmd = self.app.cmd();
            if keep {
                cmd.env(KEEP, "1");
            }
            self.app.run(
                &mut cmd,
                &[
                    REPLAY,
                    &source,
                    "--scope",
                    SCOPE,
                    "--actor=fixture-operator",
                    "--reason=test-endpoint",
                ],
                ok,
            )
        };
        self.admin(&["pause", "replay"]);
        replay(true, false);
        self.admin(&["resume", "replay"]);
        let saved = parsed(&replay(true, true));
        let child = text(&saved["delivery_id"]);
        self.enqueue(child);
        self.admin(&["pause", "replay"]);
        self.override_cli(KEEP, &self.worker(), true);
        assert_eq!(self.state(child), "pending\t0");
        self.admin(&["resume", "replay"]);
        assert!(
            self.override_cli(KEEP, &[SEND, child, "--scope", SCOPE], true)
                .contains(r#""succeeded""#)
        );
        self.captured("endpoint-replay-source", 2, &[]);

        // 策略允许使用新凭据，端点仍须明确登记同一目的地和该凭据。
        replay(false, false);
        self.admin(&["replace", "replay", "--rotated", "--backup"]);
        replay(false, false);
        self.admin(&["replace", "replay", "--rotated", "--revision=2"]);
        replay(true, false);
        self.admin(&["pause", "replay", "--revision=3"]);
        replay(false, false);
        self.admin(&["resume", "replay", "--revision=3"]);
        let rotated = parsed(&replay(false, true));
        assert_eq!(rotated["generation"], 2);
        let delivery = text(&rotated["delivery_id"]);
        self.enqueue(delivery);
        self.work();
        assert_eq!(self.state(delivery), "succeeded\t1");
        assert_eq!(self.state(&source), "failed\t1");
        assert_eq!(self.attempts(&source), "1\thttp_failure\t503");
        self.captured("endpoint-replay-source", 3, &[2]);
        self.admin(&["delete", "replay", "--revision=3"]);
        replay(false, false);
        self.fail(&["migrate:rollback","--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000000_create_webhook_endpoints_table.rs","--force"]);
    }
    pub(super) fn replay(&self) {
        let failed = |key: &str| {
            let id = self.submit(key, "fail-once", BODY, 202);
            self.expect_send(&id, "failed");
            assert_eq!(self.attempts(&id), "1\thttp_failure\t503");
            self.captured(key, 1, &[]);
            id
        };
        let actor = "fixture-operator";
        let supervisor = "fixture-supervisor";
        let replay =
            |id: &str, scope: &str, who: &str, include: bool, flag: Option<&str>, ok: bool| {
                let mut args = vec![
                    REPLAY,
                    id,
                    "--scope",
                    scope,
                    "--actor",
                    who,
                    "--reason",
                    "test-replay",
                ];
                if include {
                    args.push("--include-succeeded");
                }
                let mut cmd = self.app.cmd();
                if let Some(flag) = flag {
                    cmd.env(flag, "1");
                }
                let result = self.app.run(&mut cmd, &args, ok);
                if ok { parsed(&result) } else { Value::Null }
            };
        let regular = |id: &str, ok: bool| replay(id, SCOPE, actor, false, None, ok);
        let key = "replay-failed-main";
        let source = failed(key);
        replay(&source, "wrong-scope", actor, false, None, false);
        replay(&source, SCOPE, "untrusted", false, None, false);
        for flag in ["FIXTURE_REPLAY_UNREGISTERED", REVOKE, DENY] {
            replay(&source, SCOPE, actor, false, Some(flag), false);
        }
        let count = "SELECT COUNT(*) FROM webhook_delivery_replays";
        assert_eq!(self.sql(count), "0");
        let results = parallel(2, |_| {
            self.invoke(
                &[
                    REPLAY,
                    &source,
                    &format!("--scope={SCOPE}"),
                    "--actor=fixture-operator",
                    "--reason=test-concurrent",
                ],
                20,
            )
        });
        assert_eq!(results.iter().filter(|v| v.0).count(), 1);
        let first = parsed(&results.iter().find(|v| v.0).unwrap().1);
        assert_eq!(first["original_delivery_id"], source);
        assert_eq!(first["generation"], 1);
        let one = text(&first["delivery_id"]);
        assert_ne!(one, source);
        assert_eq!(self.state(one), "pending\t0");
        assert_eq!(self.sql("SELECT actor,reason,original_credential,replay_credential FROM webhook_delivery_replays"),"fixture-operator\ttest-concurrent\tfixture-outbound-ref\tfixture-rotated-ref");
        regular(&source, false);
        regular(one, false);
        assert_eq!(self.attempts(&source), "1\thttp_failure\t503");
        self.captured(key, 1, &[]);
        self.cli(&[RECOVER, "--scope", SCOPE]);
        self.override_cli(DENY, &self.worker(), true);
        assert_eq!(self.state(one), "succeeded\t1");
        assert_eq!(self.state(&source), "failed\t1");
        self.captured(key, 2, &[1]);
        let second = regular(&source, true);
        assert_eq!(second["generation"], 2);
        assert_ne!(second["delivery_id"], one);
        let rejected = |id: &str, flag: &str| {
            assert!(
                self.override_cli(flag, &[SEND, id, "--scope", SCOPE], true)
                    .contains(r#""failed""#)
            );
            assert_eq!(self.attempts(id), "1\trejected\t0");
        };
        rejected(text(&second["delivery_id"]), "FIXTURE_REPLAY_FORBIDDEN");
        regular(&source, false);
        self.captured(key, 2, &[1]);
        for (key, flag) in [
            (
                "replay-failed-credential",
                "FIXTURE_REPLAY_REVOKE_CREDENTIAL",
            ),
            ("replay-failed-policy-change", KEEP),
        ] {
            let view = regular(&failed(key), true);
            rejected(text(&view["delivery_id"]), flag);
            self.captured(key, 1, &[]);
        }
        let expired = regular(&failed("replay-failed-expiry"), true);
        let id = text(&expired["delivery_id"]);
        assert_eq!(self.sql(&format!("SELECT maximum_tries, deadline - available_at FROM webhook_deliveries WHERE id='{id}'")),"1\t60");
        self.update(id, "deadline=0");
        self.send(&[id]);
        assert_eq!(self.state(id), "expired\t0");
        self.captured("replay-failed-expiry", 1, &[]);
        let success = self.normal("replay-success");
        replay(&success, SCOPE, supervisor, true, None, false);
        self.expect_send(&success, "succeeded");
        replay(&success, SCOPE, supervisor, false, None, false);
        replay(&success, SCOPE, actor, true, None, false);
        let elevated = replay(&success, SCOPE, supervisor, true, None, true);
        self.expect_send(text(&elevated["delivery_id"]), "succeeded");
        assert_eq!(self.state(&success), "succeeded\t1");
        self.captured("replay-success", 2, &[1]);
        let missing = failed("replay-failed-cleared");
        self.update(&missing, "snapshot='{}'");
        regular(&missing, false);
        self.captured("replay-failed-cleared", 1, &[]);
        self.fail(&["migrate:rollback","--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000002_create_webhook_delivery_replays_table.rs","--force"]);
        assert_eq!(self.sql(count), "6");
    }

    fn restore(&self) {
        let restore = |id: &str, scope: &str, actor: &str, enable: bool, ok: bool| {
            let args = [
                REPLAY,
                id,
                "--scope",
                scope,
                "--actor",
                actor,
                "--reason=test-restore",
                "--restore",
            ];
            let out = if enable {
                self.override_cli(RESTORE, &args, ok)
            } else {
                self.app.run(&mut self.app.cmd(), &args, ok)
            };
            if ok { parsed(&out) } else { Value::Null }
        };
        let supervisor = "fixture-supervisor";
        let admit = |id: &str, ok| restore(id, SCOPE, supervisor, true, ok);
        let count = "SELECT COUNT(*) FROM webhook_delivery_replays";
        let key = "restore-expired";
        let source = self.normal(key);
        admit(&source, false);
        self.update(&source, "deadline=0");
        let expired = parsed(&self.cli(&[RECOVER, "--scope", SCOPE]));
        assert_eq!(expired["retired"], 1);
        assert_eq!(self.state(&source), "expired\t0");
        let ordinary = [
            REPLAY,
            &source,
            "--scope",
            SCOPE,
            "--actor",
            supervisor,
            "--reason=test-restore",
        ];
        self.fail(&ordinary);
        self.fail(&[&ordinary[..], &["--restore", "--include-succeeded"]].concat());
        restore(&source, "wrong-scope", supervisor, true, false);
        restore(&source, SCOPE, "fixture-operator", true, false);
        restore(&source, SCOPE, supervisor, false, false);
        assert_eq!(self.sql(count), "0");

        let first = admit(&source, true);
        let first_id = text(&first["delivery_id"]);
        assert_eq!(first["original_delivery_id"], source);
        assert_eq!(first["generation"], 1);
        assert_ne!(first_id, source);
        assert_eq!(self.state(first_id), "pending\t0");
        admit(&source, false);
        self.cli(&[RECOVER, "--scope", SCOPE]);
        self.work();
        assert_eq!(self.state(first_id), "failed\t1");
        assert_eq!(self.attempts(first_id), "1\trejected\t0");
        self.captured(key, 0, &[]);

        let second = admit(&source, true);
        let second_id = text(&second["delivery_id"]);
        assert_eq!(second["generation"], 2);
        assert_ne!(second_id, first_id);
        self.cli(&[RECOVER, "--scope", SCOPE]);
        self.override_cli(RESTORE, &self.worker(), true);
        assert_eq!(self.state(second_id), "succeeded\t1");
        assert_eq!(self.state(&source), "expired\t0");
        assert!(self.attempts(&source).is_empty());
        self.captured(key, 1, &[]);
        admit(&source, false);
        admit(second_id, false);

        self.admin(&["create", "restore-target"]);
        let key = "restore-cancelled";
        let source = self.submit(key, "endpoint-restore-target", BODY, 202);
        self.admin(&["replace", "restore-target", "--rotated", "--backup"]);
        self.expect_send(&source, "cancelled");
        let original_attempts = self.attempts(&source);
        assert_eq!(self.state(&source), "cancelled\t1");
        self.captured(key, 0, &[]);
        admit(&source, false);
        self.admin(&["replace", "restore-target", "--revision=2", "--rotated"]);
        self.admin(&["pause", "restore-target", "--revision=3"]);
        admit(&source, false);
        self.admin(&["resume", "restore-target", "--revision=3"]);

        let restored = admit(&source, true);
        let id = text(&restored["delivery_id"]);
        assert_eq!(restored["original_delivery_id"], source);
        assert_eq!(restored["generation"], 1);
        self.cli(&[RECOVER, "--scope", SCOPE]);
        self.override_cli(RESTORE, &self.worker(), true);
        assert_eq!(self.state(id), "succeeded\t1");
        assert_eq!(self.state(&source), "cancelled\t1");
        assert_eq!(self.attempts(&source), original_attempts);
        self.captured(key, 1, &[0]);
        assert_eq!(
            self.sql(&format!(
                "SELECT source_state,actor,reason FROM webhook_delivery_replays WHERE delivery_id='{id}'"
            )),
            "cancelled\tfixture-supervisor\ttest-restore"
        );
        self.admin(&["delete", "restore-target", "--revision=3"]);
        admit(&source, false);
        assert_eq!(self.sql(count), "3");
    }
}

#[test]
fn restore_sqlite() {
    Site::scenario("sqlite", "FIXTURE_SEND_ENDPOINTS", false, Site::restore);
}

#[test]
fn restore_mysql() {
    db::isolated("send::endpoints::restore_mysql", "mysql", || {
        Site::scenario("mysql", "FIXTURE_SEND_ENDPOINTS", false, Site::restore);
    });
}

#[test]
fn restore_postgres() {
    db::isolated("send::endpoints::restore_postgres", "postgres", || {
        Site::scenario("pgsql", "FIXTURE_SEND_ENDPOINTS", false, Site::restore);
    });
}
