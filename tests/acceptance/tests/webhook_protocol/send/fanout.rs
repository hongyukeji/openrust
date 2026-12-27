use super::*;
const MAIN: &str = "/receiver";
const BACKUP: &str = "/receiver?endpoint=backup";
const TOPIC: &str = "invoice.paid";
const CONCURRENT: &str = "invoice.concurrent";
const COPY_MIGRATION: &str = "--path=vendor/openrust-webhook-server/database/migrations/2026_12_27_000001_add_webhook_publication_copy_audit.rs";
fn ids(receipt: &Value) -> Vec<&str> {
    array(&receipt["delivery_ids"]).iter().map(text).collect()
}
fn single(receipt: &Value) -> &str {
    let values = ids(receipt);
    assert_eq!(values.len(), 1);
    values[0]
}
impl Site {
    fn verify(
        &self,
        receipt: &Value,
        expected: &[&str],
        payload: &Value,
        schema: u64,
        topic: &str,
    ) {
        let message = text(&receipt["message_id"]);
        self.receiver.check(message, |hits| {
            let mut paths: Vec<_> = hits.iter().map(|r| r.uri.as_str()).collect();
            paths.sort_unstable();
            assert_eq!(paths, expected);
            for req in hits {
                assert_eq!(req.headers["webhook-id"], message);
                assert_eq!(req.headers["content-type"], "application/json");
                assert_eq!(
                    serde_json::from_slice::<Value>(&req.body).unwrap(),
                    json!({"schema_version":schema,"type":topic,"data":payload})
                );
                let key = if req.uri == BACKUP { ROTATED } else { SECRET };
                assert_eq!(req.headers["signature"], signature(key, &req.body));
                assert_eq!(req.body, hits[0].body);
            }
        });
    }
    fn shared(&self, id: &str, receipt: &Value) {
        let snapshot = json(&self.sql(&format!(
            "SELECT snapshot FROM webhook_deliveries WHERE id='{id}'"
        )));
        assert_eq!(snapshot["body"], "");
        assert_eq!(snapshot["message_ref"]["id"], receipt["message_id"]);
    }

    fn copy_request(
        &self,
        key: &str,
        source: &str,
        reason: &str,
        mode: &str,
        status: u16,
    ) -> Value {
        let body = serde_json::to_vec(&json!({"source":source,"reason":reason})).unwrap();
        json(&self.post(self.app.addr, key, mode, &body, status, true))
    }

    fn copy_publication(&self) {
        self.cli(&["migrate:rollback", COPY_MIGRATION, "--force"]);
        let payload = json!({"status":"example","details":["原文",123]});
        let empty = self.publish("source-without-target", payload.clone(), "publish", 202);
        let empty_id = text(&empty["message_id"]);
        assert!(ids(&empty).is_empty());
        self.cli(&["migrate", COPY_MIGRATION, "--force"]);
        self.subscribe("primary");
        let original = self.publish("source-publication", payload.clone(), "publish", 202);
        let original_id = text(&original["message_id"]);
        let original_delivery = single(&original);
        self.expect_send(original_delivery, "succeeded");
        self.verify(&original, &[MAIN], &payload, 1, TOPIC);
        self.admin(&["unsubscribe", "primary"]);
        self.admin(&["create", "backup", "--backup", "--rotated"]);
        self.admin(&["subscribe", "backup"]);
        for action in ["create", "subscribe"] {
            self.admin(&[action, "other", "--scope=wrong-scope"]);
        }

        let reason = "重新通知已更新的订阅";
        let copy = |key, source, mode, status| self.copy_request(key, source, reason, mode, status);
        let counts = || {
            [
                "webhook_messages",
                "webhook_deliveries",
                "webhook_idempotency_keys",
            ]
            .map(|table| self.sql(&format!("SELECT COUNT(*) FROM {table}")))
        };
        let before = counts();
        copy("copy-publication", original_id, "copy-denied", 403);
        copy(
            "copy-publication",
            original_id,
            "copy-send-other-scope",
            404,
        );
        copy("source-publication", original_id, "copy-send", 409);
        self.copy_request("copy-publication", original_id, "", "copy-send", 422);
        assert_eq!(counts(), before);

        let copies = parallel(2, |_| {
            copy("copy-publication", original_id, "copy-send", 202)
        });
        assert_eq!(copies[0], copies[1]);
        let receipt = &copies[0];
        let new_id = text(&receipt["message_id"]);
        assert!(valid(new_id));
        assert_ne!(new_id, original_id);
        let delivery = single(receipt);
        assert!(valid(delivery));
        assert_ne!(delivery, original_delivery);
        self.shared(delivery, receipt);
        assert_eq!(
            self.sql(&format!(
                "SELECT body,body_digest FROM webhook_messages WHERE id='{original_id}'"
            )),
            self.sql(&format!(
                "SELECT body,body_digest FROM webhook_messages WHERE id='{new_id}'"
            ))
        );
        let audit =
            json!({"source_message_id":original_id,"actor":"fixture-operator","reason":reason});
        assert_eq!(copy(new_id, original_id, "copy-audit", 200), audit);
        assert_eq!(
            copy(new_id, original_id, "copy-audit-other-scope", 200),
            Value::Null
        );
        assert_eq!(
            copy(original_id, original_id, "copy-audit", 200),
            Value::Null
        );
        copy("copy-publication", original_id, "copy-denied", 403);
        copy("copy-publication", empty_id, "copy-send", 409);
        copy("copy-publication", original_id, "copy-new-options", 409);
        self.copy_request(
            "copy-publication",
            original_id,
            "另一原因",
            "copy-send",
            409,
        );
        self.publish("copy-publication", payload.clone(), "publish", 409);
        assert_eq!(counts(), ["3", "2", "3"]);

        assert_eq!(self.state(delivery), "pending\t0");
        self.cli(&["webhook-server:recover", "--scope", SCOPE]);
        self.work();
        assert_eq!(self.state(delivery), "succeeded\t1");
        assert_eq!(self.state(original_delivery), "succeeded\t1");
        self.verify(receipt, &[BACKUP], &payload, 1, TOPIC);
        self.verify(&original, &[MAIN], &payload, 1, TOPIC);

        let from_empty = copy("copy-empty-source", empty_id, "copy-send", 202);
        self.write(&format!(
            "UPDATE webhook_messages SET created_at=1 WHERE id='{empty_id}'"
        ));
        let pruned = self.app.json(&[
            "webhook-server:prune",
            "--scope",
            SCOPE,
            "--messages",
            "--days=1",
        ]);
        assert_eq!(pruned["pruned"], 1);
        let before = counts();
        copy("copy-pruned", empty_id, "copy-send", 404);
        assert_eq!(
            copy("copy-empty-source", empty_id, "copy-send", 202),
            from_empty
        );
        assert_eq!(counts(), before);
        self.expect_send(single(&from_empty), "succeeded");
        self.verify(&from_empty, &[BACKUP], &payload, 1, TOPIC);
        assert!(
            self.fail(&["migrate:rollback", COPY_MIGRATION, "--force"])
                .contains("Webhook 消息复制审计仍存在")
        );
        assert_eq!(copy(new_id, original_id, "copy-audit", 200), audit);
    }

    pub(super) fn fanout(&self) {
        self.admin(&["create", "primary"]);
        self.admin(&["create", "backup", "--backup", "--rotated"]);
        for op in ["create", "subscribe"] {
            self.admin(&[op, "elsewhere", "--scope=wrong-scope"]);
        }
        for name in ["primary", "primary", "backup"] {
            self.admin(&["subscribe", name]);
        }
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_subscriptions"), "3");
        let same = parallel(2, |_| self.message("same-message"));
        assert_eq!(same[0], same[1]);
        let first = &same[0];
        let pair = ids(first);
        assert_eq!(pair.len(), 2);
        assert_ne!(pair[0], pair[1]);
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_messages"), "1");
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_deliveries"), "2");
        for id in &pair {
            assert_eq!(self.state(id), "pending\t0");
            self.shared(id, first);
        }
        self.publish("same-message", json!({"status":"changed"}), "publish", 409);
        self.admin(&["unsubscribe", "primary"]);
        assert_eq!(&self.message("same-message"), first);
        let retry = json!({"status":"retry"});
        self.verify(first, &[], &retry, 1, TOPIC);
        self.cli(&["webhook-server:recover", "--scope", SCOPE]);
        self.work();
        self.work();
        let find = |state: &str| {
            let matching: Vec<_> = pair
                .iter()
                .copied()
                .filter(|id| self.state(id) == state)
                .collect();
            assert_eq!(matching.len(), 1);
            matching[0]
        };
        let pending = find("pending\t1");
        let succeeded = find("succeeded\t1");
        self.verify(first, &[MAIN, BACKUP], &retry, 1, TOPIC);
        self.update(pending, "available_at=0");
        self.expect_send(pending, "succeeded");
        assert_eq!(self.attempts(succeeded), "1\tsucceeded\t204");
        assert_eq!(
            self.attempts(pending),
            "1\thttp_failure\t503\n2\tsucceeded\t204"
        );
        self.verify(first, &[MAIN, BACKUP, BACKUP], &retry, 1, TOPIC);
        let paid = json!({"status":"paid"});
        let later = self.publish("new-message", paid.clone(), "publish", 202);
        self.expect_send(single(&later), "succeeded");
        self.verify(&later, &[BACKUP], &paid, 1, TOPIC);
        let version = "publish-schema-two";
        let empty = self.publish("version-two", retry.clone(), version, 202);
        assert!(ids(&empty).is_empty());
        self.admin(&["subscribe", "primary", "--schema=2"]);
        assert_eq!(
            self.publish("version-two", retry.clone(), version, 202),
            empty
        );
        let current = self.publish("new-version-two", paid.clone(), version, 202);
        self.expect_send(single(&current), "succeeded");
        self.verify(&current, &[MAIN], &paid, 2, TOPIC);
        let failed = json!({"status":"fail-original"});
        let original = self.publish("replay-source-message", failed.clone(), "publish", 202);
        let id = single(&original);
        for state in ["pending", "pending", "failed"] {
            self.update(id, "available_at=0");
            self.expect_send(id, state);
        }
        let receipt = parsed(&self.cli(&[
            REPLAY,
            id,
            "--scope",
            SCOPE,
            "--actor=fixture-operator",
            "--reason=test-fanout",
        ]));
        let replay = text(&receipt["delivery_id"]);
        self.shared(replay, &original);
        self.expect_send(replay, "succeeded");
        assert_eq!(self.state(id), "failed\t3");
        self.verify(&original, &[BACKUP; 4], &failed, 1, TOPIC);
        self.concurrent_publication(&paid);
        let total = self.sql("SELECT COUNT(*) FROM webhook_deliveries");
        let rollback = self.publish("outer-rollback", retry.clone(), "publish-rollback", 202);
        assert!(ids(&rollback).iter().all(|id| self.state(id).is_empty()));
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_deliveries"), total);
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(*) FROM webhook_messages WHERE id='{}'",
                text(&rollback["message_id"])
            )),
            "0"
        );
        let scope = keys::hash(SCOPE);
        let mut targets = ["savepoint-first", "savepoint-second"];
        targets.sort_by_key(|name| keys::hash(&format!("webhook-endpoint:{scope}:{name}")));
        self.admin(&["create", targets[0]]);
        self.admin(&["create", targets[1], "--untrusted"]);
        for name in targets {
            self.admin(&["subscribe", name, "--topic=invoice.savepoint"]);
        }
        self.publish("partial-savepoint", retry.clone(), "publish-savepoint", 422);
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_messages WHERE topic='invoice.savepoint'"),
            "0"
        );
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_deliveries"), total);
        let before = self.sql("SELECT COUNT(*) FROM webhook_messages");
        self.publish(
            "oversized-envelope",
            json!({"value":"x".repeat(1024*1024)}),
            "publish",
            422,
        );
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_messages"), before);
        self.admin(&["bulk", "bound", "--topic=invoice.overflow"]);
        self.publish("overflow", retry, "publish-overflow", 422);
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_messages WHERE topic='invoice.overflow'"),
            "0"
        );
        assert_eq!(self.sql("SELECT COUNT(*) FROM webhook_deliveries"), total);
        let damaged = self.publish("damaged-message", paid.clone(), "publish", 202);
        let id = single(&damaged);
        self.write(&format!(
            "UPDATE webhook_messages SET body='invalid' WHERE id='{}'",
            text(&damaged["message_id"])
        ));
        self.fail(&[SEND, id, "--scope", SCOPE]);
        assert_eq!(self.state(id), "pending\t0");
        assert!(self.attempts(id).is_empty());
        self.verify(&damaged, &[], &paid, 1, TOPIC);
    }
    fn concurrent_publication(&self, paid: &Value) {
        for endpoint in ["primary", "backup"] {
            self.admin(&["subscribe", endpoint, "--topic=invoice.concurrent"]);
        }
        let ready = self.path("publication-ready");
        let held = thread::scope(|s| {
            let pending = s.spawn(|| self.publish("holding", paid.clone(), "publish-hold", 202));
            let start = Instant::now();
            while !ready.exists() {
                assert!(!pending.is_finished() && start.elapsed() < Duration::from_secs(8));
                thread::sleep(Duration::from_millis(20));
            }
            let id = fs::read_to_string(ready).unwrap();
            assert!(valid(&id));
            assert_eq!(
                self.sql(&format!(
                    "SELECT COUNT(*) FROM webhook_messages WHERE id='{id}'"
                )),
                "0"
            );
            let mutation =
                s.spawn(|| self.admin(&["unsubscribe", "primary", "--topic=invoice.concurrent"]));
            thread::sleep(Duration::from_millis(100));
            fs::write(self.path("publication-release"), []).unwrap();
            let receipt = pending.join().unwrap();
            mutation.join().unwrap();
            assert_eq!(receipt["message_id"], id);
            receipt
        });
        assert_eq!(ids(&held).len(), 2);
        assert_eq!(
            self.publish("holding", paid.clone(), "publish-concurrent", 202),
            held
        );
        let second = self.publish("after-unsubscribe", paid.clone(), "publish-concurrent", 202);
        assert_eq!(ids(&second).len(), 1);
        for id in ids(&held).into_iter().chain(ids(&second)) {
            self.expect_send(id, "succeeded");
        }
        self.verify(&held, &[MAIN, BACKUP], paid, 1, CONCURRENT);
        self.verify(&second, &[BACKUP], paid, 1, CONCURRENT);
    }
}

#[test]
fn copy_publication_sqlite() {
    Site::scenario(
        "sqlite",
        "FIXTURE_SEND_FANOUT",
        false,
        Site::copy_publication,
    );
}

#[test]
fn copy_publication_mysql() {
    db::isolated("send::fanout::copy_publication_mysql", "mysql", || {
        Site::scenario(
            "mysql",
            "FIXTURE_SEND_FANOUT",
            false,
            Site::copy_publication,
        );
    });
}

#[test]
fn copy_publication_postgres() {
    db::isolated(
        "send::fanout::copy_publication_postgres",
        "postgres",
        || {
            Site::scenario(
                "pgsql",
                "FIXTURE_SEND_FANOUT",
                false,
                Site::copy_publication,
            );
        },
    );
}
