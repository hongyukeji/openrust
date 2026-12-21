use super::*;
use sha2::{Digest, Sha256};
pub(super) fn hash(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}
impl Site {
    pub(super) fn bindings(&self) {
        let scope = hash(SCOPE);
        self.subscribe("fixture-endpoint");
        let (deliveries, receipts) = thread::scope(|scope| {
            let submit: Vec<_> = (0..3)
                .map(|_| scope.spawn(|| self.normal("same-submission")))
                .collect();
            let publish: Vec<_> = (0..3)
                .map(|_| scope.spawn(|| self.message("same-message")))
                .collect();
            (
                submit
                    .into_iter()
                    .map(|t| t.join().unwrap())
                    .collect::<Vec<_>>(),
                publish
                    .into_iter()
                    .map(|t| t.join().unwrap())
                    .collect::<Vec<_>>(),
            )
        });
        assert_eq!(deliveries, vec![deliveries[0].clone(); 3]);
        assert_eq!(receipts, vec![receipts[0].clone(); 3]);
        assert_eq!(
            self.sql("SELECT count(*) FROM webhook_idempotency_keys"),
            "2"
        );
        self.submit("same-submission", "normal", b"changed", 409);
        self.publish("same-message", json!({"different":true}), "publish", 409);
        for id in std::iter::once(deliveries[0].as_str())
            .chain(array(&receipts[0]["delivery_ids"]).iter().map(text))
        {
            self.finish(id);
        }
        let rollback: [_; 2] =
            std::array::from_fn(|_| self.submit("identity-rollback", "rollback", BODY, 202));
        assert_ne!(rollback[0], rollback[1]);
        assert!(rollback.iter().all(|id| self.state(id).is_empty()));
        assert_eq!(
            self.sql(&format!(
                "SELECT count(*) FROM webhook_idempotency_keys WHERE record_id IN ('{}','{}')",
                rollback[0], rollback[1]
            )),
            "0"
        );
        let ids = parallel(6, |_| self.normal("new-submission"));
        assert!(ids.iter().all(|id| id == &ids[0]));
        let id = &ids[0];
        assert_ne!(*id, hash(&format!("{scope}:new-submission")));
        assert!(!rollback.contains(id));
        assert_eq!(
            self.sql(&format!(
                "SELECT count(*) FROM webhook_idempotency_keys WHERE record_id='{id}'"
            )),
            "1"
        );
        let renewed = self.message("new-message");
        assert_ne!(
            renewed["message_id"],
            hash(&format!("webhook-publication:{scope}:new-message"))
        );
        assert_eq!(renewed, self.message("new-message"));
        assert_ne!(renewed["delivery_ids"], receipts[0]["delivery_ids"]);
        assert!(
            array(&renewed["delivery_ids"])
                .iter()
                .all(|id| !self.state(text(id)).is_empty())
        );
        self.fail(&["migrate:rollback","--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000000_create_webhook_idempotency_keys_table.rs","--step=1000","--force"]);
    }
}
impl Site {
    pub(super) fn expiry(&self) {
        let pending = self.normal("expiry-pending");
        let old = self.normal("expiry-direct");
        self.enqueue(&old);
        self.stale_job();
        self.work();
        assert_eq!(self.state(&old), "succeeded\t1");
        self.update(&old, "deadline=1");
        let delivery = ["--days=0", "--idempotency=delivery"];
        let publication = ["--days=1", "--idempotency=publication"];
        let messages = ["--days=0", "--messages"];
        assert_eq!(self.prune(&delivery)["candidates"], 0);
        assert_eq!(self.prune(&["--days=0"])["pruned"], 1);
        assert_eq!(self.prune(&["--days=1", delivery[1]])["candidates"], 0);
        self.update(&old, "payload_pruned_at=1");
        assert_eq!(
            self.prune(&[delivery[0], delivery[1], "--pretend", "--limit=1"]),
            json!({"kind":"delivery","candidates":1,"expired":0,"pretend":true})
        );
        assert_eq!(
            self.app
                .json(&[PRUNE, "--scope", "other-scope", delivery[0], delivery[1]])["candidates"],
            0
        );
        self.fail(&[
            PRUNE,
            "--scope",
            SCOPE,
            delivery[0],
            delivery[1],
            "--messages",
        ]);
        assert_eq!(self.normal("expiry-direct"), old);
        self.hold(&old, &[]);
        assert_eq!(self.prune(&delivery)["expired"], 0);
        assert_eq!(self.normal("expiry-direct"), old);
        self.hold(&old, &["--release"]);
        assert_eq!(
            parallel(2, |_| number(&self.prune(&delivery)["expired"]))
                .iter()
                .sum::<u64>(),
            1
        );
        let ids = parallel(3, |_| {
            self.submit("expiry-direct", "normal", b"new body", 202)
        });
        let new = &ids[0];
        assert_eq!(ids, vec![new.clone(); 3]);
        assert_ne!(*new, old);
        assert_ne!(*new, pending);
        self.cli(&[
            "queue:work",
            "database",
            "--queue=webhook-stale",
            "--once",
            "--tries=7",
        ]);
        assert_eq!(self.state(&old), "succeeded\t1");
        assert_eq!(self.state(new), "pending\t0");
        assert_eq!(
            self.sql("SELECT count(*) FROM jobs WHERE queue='webhook-stale'"),
            "0"
        );
        self.captured("expiry-direct", 1, &[]);
        let finish = |id: &str| {
            self.finish(id);
            self.update(id, "deadline=1");
        };
        finish(new);
        self.receiver.check("expiry-direct", |hits| {
            assert_eq!(
                hits.iter()
                    .map(|req| req.body.as_slice())
                    .collect::<Vec<_>>(),
                [BODY, b"new body"]
            )
        });
        let view = self.inspect(&old, &[]);
        assert!(number(&view["idempotency_expired_at"]) > 0);
        assert_eq!(view["attempts"], 1);
        let first = self.message("expiry-publish");
        assert_eq!(first["delivery_ids"], json!([]));
        let msg = text(&first["message_id"]);
        let age = |id: &str, field: &str| {
            self.write(&format!(
                "UPDATE webhook_messages SET {field}=1 WHERE id='{id}'"
            ))
        };
        age(msg, "created_at");
        assert_eq!(self.prune(&messages)["pruned"], 1);
        assert_eq!(self.prune(&publication)["expired"], 0);
        age(msg, "body_pruned_at");
        self.prune(&["--days=0", publication[1]]);
        let next = self.message("expiry-publish");
        assert_ne!(next["message_id"], msg);
        assert_eq!(self.message("expiry-publish"), next);
        let view = self.inspect(msg, &["--message"]);
        assert!(number(&view["idempotency_expired_at"]) > 0 && number(&view["body_pruned_at"]) > 0);
        self.subscribe("primary");
        let receipt = self.message("expiry-fanout");
        finish(text(&receipt["delivery_ids"][0]));
        assert!(number(&self.prune(&["--days=0"])["pruned"]) >= 1);
        let id = text(&receipt["message_id"]);
        age(id, "created_at");
        assert!(number(&self.prune(&messages)["pruned"]) >= 1);
        age(id, "body_pruned_at");
        self.hold(id, &["--message"]);
        assert_eq!(self.prune(&publication)["expired"], 0);
        assert_eq!(self.message("expiry-fanout"), receipt);
        self.hold(id, &["--message", "--release"]);
        assert_eq!(self.prune(&publication)["expired"], 1);
        let replacement = self.publish("expiry-fanout", json!({"new":true}), "publish", 202);
        assert_ne!(replacement["message_id"], id);
        assert_ne!(replacement["delivery_ids"][0], receipt["delivery_ids"][0]);
        finish(text(&replacement["delivery_ids"][0]));
        self.fail(&["migrate:rollback","--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000000_create_webhook_deliveries_table.rs","--step=1000","--force"]);
    }
}
