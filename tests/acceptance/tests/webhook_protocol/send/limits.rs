use super::*;
impl Site {
    pub(super) fn deferred(&self, id: &str) {
        assert_eq!(self.state(id), "pending\t0");
        assert!(self.attempts(id).is_empty());
    }
    pub(super) fn limits(&self) {
        let scope = keys::hash(SCOPE);
        let buckets = |kind: &str| {
            self.sql(&format!("SELECT used FROM webhook_rate_buckets WHERE kind='{kind}' AND scope_key='{scope}' ORDER BY used"))
        };
        let reset = |kinds: &str| {
            self.write(&format!(
                "UPDATE webhook_rate_buckets SET reset_at=0 WHERE kind IN ({kinds})"
            ))
        };
        self.pair();
        let keys = ["limit-concurrent-one", "limit-concurrent-two"];
        let ids = keys.map(|key| self.submit(key, "endpoint-one", BODY, 202));
        let peer = self.node("limits-peer", false);
        let calls = parallel(2, |i| {
            [&self.app, &peer][i].cli(&[SEND, &ids[i], "--scope", SCOPE])
        });
        for state in [r#""succeeded""#, r#""pending""#] {
            assert_eq!(calls.iter().filter(|out| out.contains(state)).count(), 1);
        }
        let i = calls
            .iter()
            .position(|out| out.contains(r#""pending""#))
            .unwrap();
        let waiting = &ids[i];
        self.deferred(waiting);
        assert_eq!(buckets("scope"), "1");
        assert_eq!(buckets("endpoint"), "1");
        assert_eq!(
            self.available(waiting),
            self.sql("SELECT reset_at FROM webhook_rate_buckets WHERE kind='endpoint'")
                .parse::<u64>()
                .unwrap()
        );
        self.captured(keys[i], 0, &[]);
        self.captured(keys[1 - i], 1, &[]);
        let direct = self.normal("limit-direct");
        self.expect_send(&direct, "succeeded");
        assert_eq!(buckets("scope"), "2");
        let isolated = self.submit("limit-isolated", "limit-other-scope", BODY, 202);
        assert!(
            self.cli(&[SEND, &isolated, "--scope", ALTERNATE])
                .contains(r#""succeeded""#)
        );
        self.captured("limit-isolated", 1, &[]);
        assert_eq!(buckets("scope"), "2");
        let blocked = self.submit("limit-second-endpoint", "endpoint-two", BODY, 202);
        self.expect_send(&blocked, "pending");
        self.deferred(&blocked);
        assert_eq!(buckets("endpoint"), "1");
        self.captured("limit-second-endpoint", 0, &[]);
        assert_eq!(
            parsed(&self.cli(&[RECOVER, "--scope", SCOPE, "--pretend"]))["candidates"],
            0
        );
        let short = self.normal("limit-short-deadline");
        let closes=self.sql(&format!("SELECT reset_at FROM webhook_rate_buckets WHERE kind='scope' AND scope_key='{scope}'")).parse::<u64>().unwrap()-15;
        self.update(&short, &format!("deadline={closes}"));
        self.expect_send(&short, "pending");
        assert_eq!(self.available(&short), closes);
        self.update(&short, "deadline=0");
        self.send(&[&short]);
        assert_eq!(self.state(&short), "expired\t0");
        assert!(self.attempts(&short).is_empty());
        self.captured("limit-short-deadline", 0, &[]);
        reset("'scope','endpoint'");
        for id in [waiting, &blocked] {
            self.ready(id);
        }
        self.cli(&[RECOVER, "--scope", SCOPE]);
        self.work();
        self.work();
        for id in [waiting, &blocked] {
            assert_eq!(self.state(id), "succeeded\t1");
        }
        assert_eq!(buckets("scope"), "2");
        assert_eq!(buckets("endpoint"), "1\n1");
        for key in [keys[i], "limit-second-endpoint"] {
            self.captured(key, 1, &[]);
        }
        reset("'scope'");
        self.admin(&["replace", "one", "--rotated"]);
        let version = self.submit("limit-version-replacement", "endpoint-one", BODY, 202);
        self.expect_send(&version, "pending");
        self.deferred(&version);
        assert_eq!(buckets("scope"), "2");
        self.captured("limit-version-replacement", 0, &[]);
        reset("'endpoint'");
        self.ready(&version);
        self.expect_send(&version, "succeeded");
        assert_eq!(buckets("scope"), "1");
        self.captured("limit-version-replacement", 1, &[0]);
        reset("'scope'");
        let retry = self.normal("retry");
        self.expect_send(&retry, "pending");
        assert_eq!(self.state(&retry), "pending\t1");
        self.expect_send(&self.normal("limit-retry-filler"), "succeeded");
        self.ready(&retry);
        self.expect_send(&retry, "pending");
        assert_eq!(self.state(&retry), "pending\t1");
        assert_eq!(self.attempts(&retry), "1\thttp_failure\t503");
        self.captured("retry", 1, &[]);
        reset("'scope'");
        self.ready(&retry);
        self.expect_send(&retry, "succeeded");
        assert_eq!(
            self.attempts(&retry),
            "1\thttp_failure\t503\n2\tsucceeded\t204"
        );
        self.captured("retry", 2, &[]);
        reset("'scope'");
        let keys = ["replay-failed-limit-one", "replay-failed-limit-two"];
        let originals = keys.map(|key| self.submit(key, "fail-once", BODY, 202));
        for id in &originals {
            self.expect_send(id, "failed");
        }
        let count = || {
            self.sql("SELECT COUNT(*) FROM webhook_deliveries")
                .parse::<usize>()
                .unwrap()
        };
        let total = count();
        let results = parallel(2, |i| {
            self.invoke(
                &[
                    REPLAY,
                    "--scope",
                    SCOPE,
                    "--actor=fixture-operator",
                    "--reason=test-limits",
                    &originals[i],
                ],
                20,
            )
        });
        assert_eq!(results.iter().filter(|o| o.0).count(), 1);
        let (_, out, err) = results.iter().find(|o| !o.0).unwrap();
        assert!(out.contains("限额") || err.contains("限额"));
        let admitted = parsed(&results.iter().find(|o| o.0).unwrap().1);
        assert_eq!(count(), total + 1);
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_delivery_replays"),
            "1"
        );
        assert_eq!(buckets("replay"), "1");
        let child = text(&admitted["delivery_id"]);
        let parent = text(&admitted["original_delivery_id"]);
        let key = keys[originals.iter().position(|id| id == parent).unwrap()];
        self.expect_send(child, "pending");
        self.deferred(child);
        self.captured(key, 1, &[]);
        reset("'scope'");
        self.ready(child);
        self.finish(child);
        self.captured(key, 2, &[1]);
        assert_eq!(buckets("scope"), "1");
        assert_eq!(self.state(parent), "failed\t1");
    }
}
