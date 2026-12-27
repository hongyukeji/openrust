use super::*;
const ATTEMPTS: &str = "--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000001_create_webhook_delivery_attempts_table.rs";
const FAILED: &str = "1\thttp_failure\t503";
const RETRIED: &str = "1\thttp_failure\t503\n2\tsucceeded\t204";
fn empty() -> Value {
    json!({"transfer_time_micros":null,"transport_failure":null})
}
impl Site {
    pub(super) fn delivery(&self) {
        let rolled = self.submit("rolled-back", "rollback", BODY, 202);
        assert!(self.state(&rolled).is_empty());
        self.expect_send(&rolled, "unavailable");
        self.submit("inline", "inline", BODY, 422);
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_deliveries"), "0");
        let jobs = parallel(2, |_| self.normal("concurrent"));
        assert_eq!(jobs[0], jobs[1]);
        let id = &jobs[0];
        self.submit("concurrent", "normal", b"different", 409);
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_deliveries"), "1");
        self.fail(&["migrate:rollback", ATTEMPTS, "--step=1000", "--force"]);
        assert!(self.attempts(id).is_empty());
        assert!(
            self.cli(&[SEND, id, "--scope", "wrong-scope"])
                .contains(r#""unavailable""#)
        );
        self.captured("concurrent", 0, &[]);
        self.fail(&[
            SEND,
            id,
            "--queue",
            "--database=fixture-foreign",
            "--scope",
            SCOPE,
        ]);
        assert_eq!(self.sql("SELECT COUNT(*) FROM jobs"), "0");
        self.enqueue(id);
        self.enqueue(id);
        let wire = json(&self.sql("SELECT payload FROM jobs ORDER BY id LIMIT 1"));
        assert_eq!(wire["data"], *id);
        assert_eq!(wire["options"]["max_tries"], 0);
        assert!(
            !self
                .sql("SELECT snapshot FROM webhook_deliveries")
                .contains(SECRET)
        );
        let mut task = self.spawn(&self.worker());
        self.receiver.wait("concurrent", 10);
        assert_eq!(self.state(id), "running\t1");
        self.work();
        self.captured("concurrent", 1, &[]);
        self.receiver.release("concurrent");
        task.wait(12, true);
        assert_eq!(self.state(id), "succeeded\t1");
        assert_eq!(self.attempts(id), "1\tsucceeded\t204");
        assert_eq!(self.sql("SELECT COUNT(*) FROM jobs"), "0");
        self.expect_send(id, "unavailable");
        self.captured("concurrent", 1, &[]);
        self.retries();
        self.failures();
        self.leases();
        self.builder();
    }
    fn timing(&self, id: &str, n: usize) -> Value {
        self.inspect(id, &[&format!("--transport={n}")])
    }
    fn retries(&self) {
        let delay = |id: &str| {
            self.sql(&format!("SELECT d.available_at - a.finished_at FROM webhook_deliveries d JOIN webhook_delivery_attempts a ON a.delivery_id=d.id WHERE d.id='{id}' AND a.number=1")).parse::<u64>().unwrap()
        };
        let retry = self.normal("retry");
        self.expect_send(&retry, "pending");
        assert_eq!(self.state(&retry), "pending\t1");
        assert!(delay(&retry) >= 15);
        self.expect_send(&retry, "unavailable");
        self.ready(&retry);
        assert!(
            self.send(&["--limit=1"])
                .contains(&format!("{retry} \"succeeded\""))
        );
        assert_eq!(self.attempts(&retry), RETRIED);
        for n in [1, 2] {
            let timing = self.timing(&retry, n);
            assert!(number(&timing["transfer_time_micros"]) > 0);
            assert_eq!(timing.get("transport_failure"), Some(&Value::Null));
        }
        self.captured("retry", 2, &[]);
        let at = now() + 30;
        *self.receiver.retry_at.lock().unwrap() = Some(UNIX_EPOCH + Duration::from_secs(at));
        let date = self.normal("retry-date");
        self.expect_send(&date, "pending");
        assert_eq!(self.available(&date), at);
        self.captured("retry-date", 1, &[]);
        for key in ["retry-malformed", "retry-duplicate"] {
            let invalid = self.normal(key);
            self.expect_send(&invalid, "pending");
            assert_eq!(delay(&invalid), 0, "{key}");
            self.expect_send(&invalid, "succeeded");
            assert_eq!(self.attempts(&invalid), RETRIED);
            self.captured(key, 2, &[]);
        }
        let late = self.normal("retry-after-deadline");
        self.update(&late, &format!("deadline={}", now() + 120));
        self.expect_send(&late, "failed");
        assert_eq!(self.state(&late), "failed\t1");
        assert_eq!(self.attempts(&late), FAILED);
        self.expect_send(&late, "unavailable");
        self.captured("retry-after-deadline", 1, &[]);
        let excluded = self.submit("excluded", "exclude-503", BODY, 202);
        self.expect_send(&excluded, "failed");
        assert_eq!(self.attempts(&excluded), FAILED);
        self.captured("excluded", 1, &[]);
        let exhausted = self.normal("exhausted");
        for state in ["pending", "failed", "unavailable"] {
            self.expect_send(&exhausted, state);
        }
        assert_eq!(
            self.attempts(&exhausted),
            "1\thttp_failure\t503\n2\thttp_failure\t503"
        );
        self.captured("exhausted", 2, &[]);
    }
    fn failures(&self) {
        let revoked = self.normal("revoked");
        assert!(
            self.override_cli(
                "FIXTURE_SEND_REVOKED",
                &[SEND, &revoked, "--scope", SCOPE],
                true
            )
            .contains(r#""failed""#)
        );
        assert_eq!(self.attempts(&revoked), "1\trejected\t0");
        assert_eq!(self.timing(&revoked, 1), empty());
        self.captured("revoked", 0, &[]);
        let expired = self.submit("expired", "expired", BODY, 202);
        self.update(&expired, "deadline=0");
        self.send(&[&expired]);
        assert_eq!(self.state(&expired), "expired\t0");
        assert!(self.attempts(&expired).is_empty());
        self.captured("expired", 0, &[]);
        let redirect = self.normal("redirect");
        self.expect_send(&redirect, "pending");
        assert_eq!(self.attempts(&redirect), "1\thttp_failure\t302");
        self.receiver.clean();
        self.captured("redirect", 1, &[]);
        let timeout = self.submit("timeout", "timeout", BODY, 202);
        self.expect_send(&timeout, "pending");
        assert_eq!(self.attempts(&timeout), "1\tunknown\t0");
        self.captured("timeout", 1, &[]);
        self.receiver.release("timeout");
        assert!(matches!(
            text(&self.timing(&timeout, 1)["transport_failure"]),
            "deadline_exceeded" | "timeout"
        ));
        let ids = ["transport-disconnected", "transport-large-response"].map(|key| {
            let id = if key == "transport-disconnected" {
                self.submit(key, "builder-custom-async", BODY, 202)
            } else {
                let id = self.normal(key);
                self.enqueue(&id);
                id
            };
            self.work();
            assert_eq!(self.attempts(&id), "1\tunknown\t0");
            self.captured(key, 1, &[]);
            id
        });
        let disconnected = &ids[0];
        for (id, failure) in ids.iter().zip(["connection", "response_too_large"]) {
            assert_eq!(
                self.timing(id, 1),
                json!({"transfer_time_micros":null,"transport_failure":failure})
            );
        }
        assert!(self.timing(disconnected, 2).is_null());
        assert!(
            self.app
                .json(&[
                    INSPECT,
                    disconnected,
                    "--scope",
                    "different-scope",
                    "--transport=1"
                ])
                .is_null()
        );
        self.fail(&[INSPECT, disconnected, "--scope", SCOPE, "--transport=0"]);
        self.fail(&[
            INSPECT,
            disconnected,
            "--scope",
            SCOPE,
            "--transport=1",
            "--attempts",
        ]);
        self.fail(&["migrate:rollback", ATTEMPTS, "--step=1000", "--force"]);
        for id in &ids {
            if self.state(id).starts_with("pending") {
                self.update(id, "deadline=0");
                self.write(&format!(
                    "UPDATE jobs SET available_at=0 WHERE payload LIKE '%{id}%'"
                ));
                self.work();
                assert_eq!(self.state(id), "expired\t1");
            }
        }
        for (scope, auth, status) in [
            (SCOPE, true, 200),
            (SCOPE, false, 403),
            ("other-scope", true, 403),
        ] {
            let r = http::request(
                self.app.addr,
                "GET",
                &format!("/api/outbound-inspect/{scope}/transport/{disconnected}"),
                "application/json",
                auth.then_some(("x-fixture-inspector", "fixture-operator")),
                "",
                Duration::from_secs(20),
            )
            .unwrap();
            assert_eq!(r.status(), status);
            assert_eq!(
                json(&r.body),
                if status == 200 {
                    self.timing(disconnected, 1)
                } else {
                    json!({})
                }
            );
        }
    }
    fn leases(&self) {
        let id = self.normal("owner-case");
        let mut old = self.spawn(&[SEND, &id, "--scope", SCOPE]);
        self.receiver.wait("owner-case", 10);
        self.update(&id, "owner=upper(owner)");
        self.receiver.release("owner-case");
        old.wait(10, false);
        assert_eq!(self.state(&id), "running\t1");
        assert_eq!(self.attempts(&id), "1\trunning\t0");
        self.update(&id, "lease_until=0");
        self.expect_send(&id, "succeeded");
        assert_eq!(self.attempts(&id), RECOVERED);
        let stale = self.normal("stale");
        let mut task = self.spawn(&[SEND, &stale, "--scope", SCOPE]);
        self.receiver.wait("stale", 10);
        self.update(&stale, "lease_until=0");
        self.expect_send(&stale, "succeeded");
        self.receiver.release("stale");
        task.wait(10, false);
        assert_eq!(self.attempts(&stale), RECOVERED);
        self.unknown(&stale, true);
        assert_eq!(self.timing(&stale, 1), empty());
        assert!(number(&self.timing(&stale, 2)["transfer_time_micros"]) > 0);
        self.captured("stale", 2, &[]);
        let crash = self.normal("crash");
        self.enqueue(&crash);
        let mut task = self.spawn(&self.worker());
        self.receiver.wait("crash", 10);
        assert_eq!(self.attempts(&crash), "1\trunning\t0");
        task.kill();
        self.expect_send(&crash, "unavailable");
        self.update(&crash, "lease_until=0");
        self.expect_send(&crash, "succeeded");
        assert_eq!(self.attempts(&crash), RECOVERED);
        self.unknown(&crash, true);
        self.captured("crash", 2, &[]);
        self.receiver.release("crash");
    }
}
