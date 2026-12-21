use super::*;
impl Site {
    pub(super) fn hold_while_pruning(&self, id: &str, days: &str, kind: &str, field: &str) {
        let mut holder = self.spawn(&[ADMIN, "hold-before-prune", id]);
        holder.marker(self.path("prune-hold-ready"), 6);
        let mut cleaner = self.spawn(&[PRUNE, "--scope", SCOPE, days, kind]);
        thread::sleep(Duration::from_millis(200));
        assert!(cleaner.running());
        fs::write(self.path("prune-hold-release"), []).unwrap();
        holder.wait(10, true);
        assert_eq!(json(&cleaner.wait(10, true))[field], 0);
    }

    pub(super) fn history(&self) {
        let direct = self.normal("history-direct");
        let retained = self.normal("history-hold");
        let original = self.submit("replay-failed-history", "fail-once", BODY, 202);
        self.enqueue(&direct);
        self.stale_job();
        self.work();
        for id in [&retained, &original] {
            self.enqueue(id);
            self.work();
        }
        let actor = "--actor=fixture-operator";
        let replay = parsed(&self.cli(&[
            REPLAY,
            &original,
            "--scope",
            SCOPE,
            actor,
            "--reason=test-history",
        ]));
        let replayed = text(&replay["delivery_id"]);
        let audit = "--replay-audit";
        let days = "--days=1";
        let history = "--history=delivery";
        let entries = [days, history];
        let audits = [days, audit];
        let messages = [days, "--history=publication"];
        assert_eq!(self.prune(&["--days=0", audit])["candidates"], 0);
        self.finish(replayed);
        self.subscribe("primary");
        let receipt = self.message("history-fanout");
        let fanout = text(&receipt["delivery_ids"][0]);
        let message = text(&receipt["message_id"]);
        self.finish(fanout);
        let ids = [direct.as_str(), &retained, &original, replayed, fanout];
        for id in ids {
            self.update(id, "deadline=1");
        }
        assert_eq!(self.prune(&["--days=0"])["pruned"], 5);
        for id in ids {
            self.update(id, "payload_pruned_at=1");
        }
        assert_eq!(self.prune(&[days, "--idempotency=delivery"])["expired"], 5);
        for opts in [audits, entries] {
            assert_eq!(self.prune(&opts)["candidates"], 0);
        }
        for id in ids {
            self.update(id, "idempotency_expired_at=1");
            self.write(&format!(
                "UPDATE webhook_delivery_attempts SET finished_at=1 WHERE delivery_id='{id}'"
            ));
        }
        assert_eq!(self.prune(&["--days=0", history])["scanned"], 0);
        self.hold(&retained, &[]);
        assert_eq!(self.prune(&[days, "--attempts"])["pruned"], 4);
        assert_eq!(
            self.app
                .json(&[PRUNE, "--scope", "other-tenant", days, history])["scanned"],
            0
        );
        self.fail(&[PRUNE, "--scope", SCOPE, days, history, "--after=bad"]);
        let first = self.prune(&[days, history, "--limit=1", "--pretend"]);
        assert_eq!(first["scanned"], 1);
        assert_eq!(first["next_after"], direct.as_str().min(fanout));
        let after = format!("--after={}", text(&first["next_after"]));
        let second = self.prune(&[days, history, "--limit=1", "--pretend", &after]);
        assert_eq!(second["scanned"], 1);
        assert_eq!(second.get("next_after"), Some(&Value::Null));
        assert_eq!(
            number(&first["candidates"]) + number(&second["candidates"]),
            1
        );
        assert_eq!(self.state(&direct), "succeeded\t1");
        let concurrent = |args: &[&str]| {
            assert_eq!(
                parallel(2, |_| number(&self.prune(args)["deleted"]))
                    .into_iter()
                    .sum::<u64>(),
                1
            )
        };
        concurrent(&entries);
        assert!(self.inspect(&direct, &[]).is_null());
        assert!(number(&self.inspect(&retained, &[])["retention_hold_at"]) > 0);
        for id in [&original, replayed, fanout] {
            assert!(!self.state(id).is_empty());
        }
        let associations =
            format!("SELECT count(*) FROM webhook_delivery_replays WHERE original_id='{original}'");
        assert_eq!(self.sql(&associations), "1");
        let renewed = self.normal("history-direct");
        assert_ne!(renewed, direct);
        self.cli(&[
            "queue:work",
            "database",
            "--queue=webhook-stale",
            "--once",
            "--tries=7",
        ]);
        assert_eq!(self.state(&renewed), "pending\t0");
        self.captured("history-direct", 1, &[]);
        let deleted =
            |opts: &[&str], expected: u64| assert_eq!(self.prune(opts)["deleted"], expected);
        let age = |field: &str| {
            self.write(&format!(
                "UPDATE webhook_messages SET {field}=1 WHERE id='{message}'"
            ))
        };
        deleted(&messages, 0);
        age("created_at");
        assert_eq!(self.prune(&[days, "--messages"])["pruned"], 1);
        deleted(&entries, 1);
        assert!(self.inspect(fanout, &[]).is_null());
        assert_eq!(
            self.inspect(message, &["--message"])["delivery_ids"],
            json!([fanout])
        );
        age("body_pruned_at");
        assert_eq!(
            self.prune(&[days, "--idempotency=publication"])["expired"],
            1
        );
        age("idempotency_expired_at");
        self.hold(message, &["--message"]);
        deleted(&messages, 0);
        self.hold(message, &["--message", "--release"]);
        deleted(&messages, 1);
        assert!(self.inspect(message, &["--message"]).is_null());
        assert_ne!(self.message("history-fanout")["message_id"], message);
        self.hold(&retained, &["--release"]);
        assert_eq!(self.prune(&[days, "--attempts"])["pruned"], 1);
        self.hold(&retained, &[]);
        deleted(&entries, 0);
        self.hold(&retained, &["--release"]);
        deleted(&entries, 1);
        assert_eq!(self.prune(&entries)["scanned"], 0);
        assert_eq!(
            self.app
                .json(&[PRUNE, "--scope", "unknown-scope", days, audit])["candidates"],
            0
        );
        for extra in [history, &format!("--after={replayed}")] {
            self.fail(&[PRUNE, "--scope", SCOPE, days, audit, extra]);
        }
        assert_eq!(
            self.prune(&[days, audit, "--limit=1", "--pretend"]),
            json!({"candidates":1,"deleted":0,"pretend":true})
        );
        for id in [&original, replayed] {
            self.hold(id, &[]);
            deleted(&audits, 0);
            deleted(&entries, 0);
            self.hold(id, &["--release"]);
        }
        self.hold_while_pruning(&original, days, audit, "deleted");
        assert_eq!(self.sql(&associations), "1");
        self.hold(&original, &["--release"]);
        concurrent(&audits);
        for id in [&original, replayed] {
            assert!(self.inspect(id, &[]).is_object());
        }
        assert_eq!(self.prune(&audits)["candidates"], 0);
        self.fail(&[
            REPLAY,
            &original,
            "--scope",
            SCOPE,
            actor,
            "--reason=test-history-after-audit-pruned",
        ]);
        deleted(&entries, 2);
        for id in [&original, replayed] {
            assert!(self.inspect(id, &[]).is_null());
        }
    }
}
