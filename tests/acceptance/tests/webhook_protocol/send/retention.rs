use super::*;
const ZERO: &str = "--days=0";
const DAYS: &str = "--days=1";
const LIMIT: &str = "--limit=1";
const PRETEND: &str = "--pretend";
const ATTEMPTS: &str = "--attempts";
const MESSAGES: &str = "--messages";
const RELEASE: &str = "--release";
const MESSAGE: &str = "--message";
const OTHER: &str = "different-scope";
const HOLD_DELIVERY: &str = "--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000000_create_webhook_deliveries_table.rs";
const HOLD_MESSAGE: &str = "--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000000_create_webhook_messages_table.rs";
const M: [&str; 2] = [ZERO, MESSAGES];
fn replay(id: &str) -> [&str; 6] {
    [
        REPLAY,
        id,
        "--scope",
        SCOPE,
        "--actor=fixture-operator",
        "--reason=test-retention",
    ]
}
impl Site {
    fn change(&self, id: &str, options: &[&str]) -> bool {
        self.app
            .json(&[&[HOLD, id, "--scope", SCOPE][..], options].concat())["changed"]
            .as_bool()
            .unwrap()
    }
    fn age(&self, id: &str) {
        self.update(id, "deadline=1");
        self.write(&format!(
            "UPDATE webhook_delivery_attempts SET finished_at=2 WHERE delivery_id='{id}'"
        ));
    }
    fn rollback_blocked(&self, path: &str) {
        self.fail(&["migrate:rollback", path, "--step=1000", "--force"]);
    }
    pub(super) fn retention(&self) {
        let rejected = |key: &str| {
            let id = self.submit(key, "fail-once", BODY, 202);
            self.enqueue(&id);
            self.work();
            assert_eq!(self.state(&id), "failed\t1");
            id
        };
        let wins = "replay-failed-retention-wins";
        let loses = "replay-failed-retention-loses";
        let winner = rejected(wins);
        let loser = rejected(loses);
        let pending = self.normal("retry");
        self.enqueue(&pending);
        self.work();
        assert_eq!(self.state(&pending), "pending\t1");
        for id in [&winner, &loser, &pending] {
            self.age(id);
        }
        assert_eq!(
            self.app.json(&[HOLD, &winner, "--scope", OTHER])["changed"],
            false
        );
        self.fail(&[HOLD, "invalid", "--scope", SCOPE]);
        assert_eq!(
            parallel(2, |_| self.change(&winner, &[]))
                .into_iter()
                .filter(|x| *x)
                .count(),
            1
        );
        assert!(number(&self.inspect(&winner, &[])["retention_hold_at"]) > 0);
        assert_eq!(self.prune(&[ZERO, ATTEMPTS, PRETEND])["candidates"], 1);
        assert!(self.change(&loser, &[]));
        assert_eq!(self.prune(&[ZERO, ATTEMPTS])["pruned"], 0);
        assert_eq!(self.prune(&[ZERO])["pruned"], 0);
        assert!(self.change(&loser, &[RELEASE]));
        self.hold_while_pruning(&loser, ZERO, ATTEMPTS, "pruned");
        assert!(!self.attempts(&loser).is_empty());
        assert!(self.change(&loser, &[RELEASE]));
        self.rollback_blocked(HOLD_DELIVERY);
        assert!(self.change(&winner, &[RELEASE]) && !self.change(&winner, &[RELEASE]));
        assert_eq!(
            self.prune(&[ZERO, LIMIT, PRETEND]),
            json!({"artifact":"payloads","pretend":true,"candidates":1,"pruned":0})
        );
        assert_eq!(
            self.app.json(&[PRUNE, "--scope", OTHER, ZERO])["candidates"],
            0
        );
        self.fail(&[PRUNE, "--scope", SCOPE, "--days=36501"]);
        self.fail(&[PRUNE, "--scope", SCOPE, ZERO, "--limit=501"]);
        self.rollback_blocked(HOLD_DELIVERY);
        let saved = parsed(&self.cli(&replay(&winner)));
        let child = text(&saved["delivery_id"]);
        let err = self.path("replay.err");
        let mut task = Child::spawn(
            self.app
                .cmd()
                .env("FIXTURE_REPLAY_WAIT_FOR_PRUNE", "1")
                .stderr(fs::File::create(&err).unwrap()),
            &replay(&loser),
        );
        task.marker(self.path("retention-replay-ready"), 6);
        assert_eq!(self.prune(&[ZERO])["pruned"], 2);
        fs::write(self.path("retention-replay-release"), []).unwrap();
        task.wait(10, false);
        assert!(fs::read_to_string(err).unwrap().contains("暂不能重放"));
        assert_eq!(
            self.sql(&format!(
                "SELECT count(*) FROM webhook_delivery_replays WHERE original_id='{loser}'"
            )),
            "0"
        );
        assert_eq!(self.sql(&format!("SELECT count(*) FROM webhook_deliveries WHERE id IN ('{winner}','{loser}') AND snapshot='' AND payload_pruned_at IS NOT NULL")),"2");
        assert_eq!(self.sql(&format!("SELECT count(*) FROM webhook_deliveries WHERE id='{pending}' AND payload_pruned_at IS NULL")),"1");
        assert_eq!(self.submit(loses, "fail-once", BODY, 202), loser);
        self.submit(loses, "fail-once", b"changed", 409);
        assert_eq!(self.prune(&[ZERO])["candidates"], 0);
        self.fail(&replay(&loser));
        self.finish(child);
        self.captured(wins, 2, &[1]);
        let tomb = self.inspect(&loser, &[]);
        assert!(number(&tomb["payload_pruned_at"]) > 0);
        assert_eq!(tomb["attempts"], 1);
        assert_eq!(self.prune(&[DAYS, ATTEMPTS, PRETEND])["candidates"], 2);
        assert_eq!(self.prune(&[DAYS, ATTEMPTS, LIMIT])["pruned"], 1);
        assert_eq!(self.prune(&[DAYS, ATTEMPTS])["pruned"], 1);
        for id in [child, &pending] {
            assert!(!self.attempts(id).is_empty())
        }
        for id in [&winner, &loser] {
            assert!(self.attempts(id).is_empty())
        }
        assert_eq!(self.prune(&[DAYS, ATTEMPTS])["pruned"], 0);
        self.message_retention();
    }
    fn message_retention(&self) {
        let empty = self.message("retention-empty");
        assert_eq!(empty["delivery_ids"], json!([]));
        let empty_id = text(&empty["message_id"]);
        self.subscribe("primary");
        let key = "retention-fanout";
        let receipt = self.message(key);
        let msg = text(&receipt["message_id"]);
        let id = text(&receipt["delivery_ids"][0]);
        self.rollback_blocked(HOLD_MESSAGE);
        for m in [empty_id, msg] {
            self.write(&format!(
                "UPDATE webhook_messages SET created_at=1 WHERE id='{m}'"
            ));
        }
        assert_eq!(
            self.app.json(&[PRUNE, "--scope", OTHER, ZERO, MESSAGES])["scanned"],
            0
        );
        self.fail(&[PRUNE, "--scope", SCOPE, ZERO, MESSAGES, "--after=bad"]);
        self.fail(&[PRUNE, "--scope", SCOPE, ZERO, &format!("--after={msg}")]);
        let first = self.prune(&[ZERO, MESSAGES, LIMIT, PRETEND]);
        let cursor = text(&first["next_after"]);
        let second = self.prune(&[ZERO, MESSAGES, LIMIT, PRETEND, &format!("--after={cursor}")]);
        assert_eq!(cursor, empty_id.min(msg));
        assert_eq!(second.get("next_after"), Some(&Value::Null));
        for page in [&first, &second] {
            assert_eq!(page["scanned"], 1);
            assert_eq!(page["pruned"], 0);
        }
        assert_eq!(
            number(&first["candidates"]) + number(&second["candidates"]),
            1
        );
        assert!(self.change(empty_id, &[MESSAGE]));
        self.rollback_blocked(HOLD_MESSAGE);
        assert_eq!(self.prune(&M)["pruned"], 0);
        assert!(number(&self.inspect(empty_id, &[MESSAGE])["retention_hold_at"]) > 0);
        assert!(self.change(empty_id, &[MESSAGE, RELEASE]));
        assert_eq!(self.prune(&M)["pruned"], 1);
        assert_eq!(self.message("retention-empty"), empty);
        assert_eq!(
            self.sql(&format!(
                "SELECT count(*) FROM webhook_messages WHERE id='{msg}' AND body<>''"
            )),
            "1"
        );
        self.finish(id);
        assert_eq!(self.prune(&M)["candidates"], 0);
        let args = [
            REPLAY,
            id,
            "--scope",
            SCOPE,
            "--actor=fixture-supervisor",
            "--reason=test-retention-fanout",
            "--include-succeeded",
        ];
        let keep = |args: &[&str]| {
            self.app.run(
                self.app.cmd().env("FIXTURE_REPLAY_KEEP_ORIGINAL", "1"),
                args,
                true,
            )
        };
        let saved = parsed(&keep(&args));
        let next = text(&saved["delivery_id"]);
        self.age(id);
        assert_eq!(self.prune(&[ZERO])["pruned"], 1);
        assert_eq!(self.prune(&M)["candidates"], 0);
        self.enqueue(next);
        keep(&self.worker());
        assert_eq!(self.state(next), "succeeded\t1");
        self.receiver.check(msg, |hits| {
            assert_eq!(hits.len(), 2);
            assert_eq!(hits[0].body, hits[1].body);
            assert_eq!(
                hits[1].headers["signature"],
                signature(SECRET, &hits[0].body)
            );
        });
        assert_eq!(self.prune(&M)["candidates"], 0);
        self.age(next);
        assert!(self.change(next, &[]));
        let report = self.prune(&[ZERO]);
        assert_eq!(report["candidates"], 0);
        assert_eq!(report["pruned"], 0);
        assert_eq!(self.prune(&M)["candidates"], 0);
        assert!(self.change(next, &[RELEASE]));
        assert_eq!(self.prune(&[ZERO])["pruned"], 1);
        assert!(self.change(msg, &[MESSAGE]));
        assert_eq!(self.prune(&M)["pruned"], 0);
        assert!(self.change(msg, &[MESSAGE, RELEASE]));
        thread::scope(|s| {
            let tasks: [_; 2] = std::array::from_fn(|_| s.spawn(|| self.prune(&M)));
            let reply = s.spawn(|| self.message(key));
            assert_eq!(
                tasks
                    .into_iter()
                    .map(|job| number(&job.join().unwrap()["pruned"]))
                    .sum::<u64>(),
                1
            );
            assert_eq!(reply.join().unwrap(), receipt);
        });
        assert_eq!(self.sql(&format!("SELECT count(*) FROM webhook_messages WHERE id='{msg}' AND body='' AND body_pruned_at IS NOT NULL")),"1");
        assert_eq!(self.message(key), receipt);
        self.publish(key, json!({"different":true}), "publish", 409);
        let view = self.inspect(msg, &[MESSAGE]);
        assert!(number(&view["body_pruned_at"]) > 0);
        assert_eq!(view["delivery_ids"], json!([id]));
        self.fail(&args);
        self.rollback_blocked(HOLD_DELIVERY);
        self.rollback_blocked(HOLD_MESSAGE);
        assert_eq!(self.prune(&[ZERO])["pruned"], 0);
        assert_eq!(self.prune(&M)["scanned"], 0);
    }
}
