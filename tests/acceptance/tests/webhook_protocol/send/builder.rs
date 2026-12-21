use super::*;
const CUSTOM: &str = "builder-custom-async";
const HIDDEN: &str = "FIXTURE_HIDE_JOB_HOOK";
const QUEUED: &str = "DispatchingWebhookCallEvent";
const SUCCESS: &str = "WebhookCallSucceededEvent";
const FAILED: &str = "WebhookCallFailedEvent";
const FINAL: &str = "FinalWebhookCallFailedEvent";
const PRIVATE: &str = "fixture-sensitive-listener-sentinel";
fn headers(list: &Value) {
    let mut keys = array(list).iter().map(text).collect::<Vec<_>>();
    keys.sort_unstable();
    assert_eq!(keys, ["content-type", "webhook-id"]);
}
fn common(v: &Value, url: &str) {
    assert_eq!(v["scope"], SCOPE);
    assert!(!text(&v["id"]).is_empty());
    assert_eq!(v["url"], url);
    assert_eq!(v["meta"], json!({"trace":"fixture"}));
    assert_eq!(v["tags"], json!(["audit"]));
}
fn null(v: &Value, key: &str) {
    assert_eq!(v.get(key), Some(&Value::Null));
}
fn timed(v: &Value) {
    assert!(v["transfer_seconds"].as_f64().unwrap() > 0.0);
    null(v, "transport_failure");
}
impl Site {
    pub(super) fn builder(&self) {
        let count = "SELECT COUNT(*) FROM webhook_deliveries";
        let jobs =
            "SELECT COUNT(*) FROM jobs WHERE queue='webhook-outgoing' AND reserved_at IS NULL";
        let before = self.sql(count);
        let modes = ["async-if", "async-unless", "sync-if", "sync-unless"];
        for mode in modes {
            let key = format!("skip-{mode}");
            self.submit(&key, &format!("builder-{mode}-skip"), BODY, 200);
            self.captured(&key, 0, &[]);
        }
        for mode in [
            "builder-async-missing",
            "builder-async-unbound",
            "builder-sync-missing",
            "store-unbound-job",
        ] {
            self.submit(mode, mode, BODY, 422);
            self.captured(mode, 0, &[]);
        }
        assert_eq!(self.sql(count), before);
        assert_eq!(self.sql(jobs), "0");
        for mode in modes {
            let key = format!("supported-{mode}");
            let id = self.submit(&key, &format!("builder-{mode}"), BODY, 202);
            if mode.starts_with("async") {
                assert_eq!(self.state(&id), "pending\t0");
                self.captured(&key, 0, &[]);
                self.work();
            }
            assert_eq!(self.state(&id), "succeeded\t1");
            self.captured(&key, 1, &[]);
        }
        let sync = self.submit("sync-throws", "builder-sync-throw", BODY, 502);
        assert_eq!(self.state(&sync), "failed\t1");
        self.captured("sync-throws", 1, &[]);
        let native = self.submit("worker-throws", "builder-async-throw", BODY, 202);
        self.work();
        assert_eq!(self.state(&native), "failed\t1");
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM failed_jobs WHERE queue='webhook-outgoing'"),
            "1"
        );
        self.captured("worker-throws", 1, &[]);
        let dispatch = self.submit("dispatch-listener-error", "builder-async-if", BODY, 503);
        assert_eq!(self.state(&dispatch), "pending\t0");
        assert_eq!(self.sql(jobs), "0");
        self.captured("dispatch-listener-error", 0, &[]);
        self.expect_send(&dispatch, "succeeded");
        self.captured("dispatch-listener-error", 1, &[]);
        let id = self.submit("attempt-listener-error", "builder-sync-unless", BODY, 202);
        assert_eq!(self.state(&id), "succeeded\t1");
        self.expect_send(&id, "unavailable");
        self.captured("attempt-listener-error", 1, &[]);
        let sync = self.submit("custom-stop-sync", "builder-custom-sync", BODY, 502);
        assert_eq!(self.state(&sync), "failed\t1");
        self.captured("custom-stop-sync", 1, &[]);
        let custom = |key: &str| self.submit(key, CUSTOM, BODY, 202);
        let stop = custom("custom-stop-worker");
        assert!(
            self.sql(&format!(
                "SELECT snapshot FROM webhook_deliveries WHERE id='{stop}'"
            ))
            .contains(r#""custom_job":true"#)
        );
        self.work();
        assert_eq!(self.state(&stop), "failed\t1");
        self.expect_send(&stop, "unavailable");
        self.captured("custom-stop-worker", 1, &[]);
        let next = custom("custom-continue");
        self.work();
        assert_eq!(self.state(&next), "pending\t1");
        self.work();
        assert_eq!(self.state(&next), "succeeded\t2");
        self.captured("custom-continue", 2, &[]);
        let missing = custom("custom-missing");
        self.override_cli(HIDDEN, &self.worker(), true);
        self.deferred(&missing);
        self.override_cli(HIDDEN, &[SEND, &missing, "--scope", SCOPE], false);
        self.deferred(&missing);
        self.captured("custom-missing", 0, &[]);
        self.expect_send(&missing, "succeeded");
        self.captured("custom-missing", 1, &[]);
        let revoked = custom("custom-revoked");
        self.override_cli("FIXTURE_SEND_REVOKED", &self.worker(), true);
        assert_eq!(self.attempts(&revoked), "1\trejected\t0");
        self.captured("custom-revoked", 0, &[]);
        let wrong = custom("custom-wrong-worker");
        self.write(&format!("UPDATE jobs SET payload=replace(payload, '.fixture-custom', '.default') WHERE queue='webhook-outgoing' AND payload LIKE '%{wrong}%'"));
        self.work();
        self.deferred(&wrong);
        self.captured("custom-wrong-worker", 0, &[]);
        self.expect_send(&wrong, "succeeded");
        self.captured("custom-wrong-worker", 1, &[]);
        let url = format!("http://{}/receiver", self.host);
        self.hooks(&url);
        self.observations(&url);
        self.logs();
    }
    fn hooks(&self, url: &str) {
        let hooks = events(self.path("job-hooks.jsonl"));
        assert_eq!(
            hooks
                .iter()
                .map(|item| (text(&item["message"]), text(&item["kind"])))
                .collect::<Vec<_>>(),
            [
                ("transport-disconnected", "should_remove"),
                ("transport-disconnected", "failed"),
                ("custom-stop-sync", "should_remove"),
                ("custom-stop-sync", "failed"),
                ("custom-stop-worker", "should_remove"),
                ("custom-stop-worker", "failed"),
                ("custom-continue", "should_remove"),
                ("custom-revoked", "failed")
            ]
        );
        for hook in hooks {
            common(&hook, url);
            assert_eq!(hook["number"], 1);
            assert_eq!(hook["request_matches"], true);
            let settings = &hook["options"];
            let protected = hook["message"] == "custom-stop-worker";
            assert_eq!(
                *settings,
                json!({
                  "http_verb":"POST","proxy":null,"maximum_tries":2,"retryable":protected.then_some([503]),
                  "respect_retry_after":true,"retry_with_jitter":protected,"timeout":if protected{5}else{4},
                  "backoff":"fixture-rapid","signer":"default","signature_header":"Signature","timestamp_header":"timestamp",
                  "verify_ssl":true,"throws":hook["message"]=="custom-stop-sync","queue":"webhook-outgoing","connection":"database",
                  "headers":settings["headers"]
                })
            );
            headers(&settings["headers"]);
            match text(&hook["message"]) {
                "transport-disconnected" => {
                    assert_eq!(hook["outcome"], "unknown");
                    assert_eq!(hook["transport_failure"], "Connection");
                    null(&hook, "status");
                    assert_eq!(hook["response_matches"], false);
                }
                "custom-revoked" => {
                    assert_eq!(hook["outcome"], "rejected");
                    null(&hook, "status");
                    null(&hook, "transport_failure");
                    assert_eq!(hook["response_matches"], false);
                }
                _ => {
                    assert_eq!(hook["outcome"], "http_failure");
                    assert_eq!(hook["status"], 503);
                    assert_eq!(hook["response_matches"], true);
                    null(&hook, "transport_failure");
                }
            }
        }
    }
    fn observations(&self, url: &str) {
        let recorded = fs::read_to_string(self.path("delivery-events.jsonl")).unwrap();
        for private in [
            SECRET,
            PRIVATE,
            "fixture-private-response",
            "fixture-remote-response",
        ] {
            assert!(!recorded.contains(private));
        }
        let events: Vec<_> = recorded.lines().map(json).collect();
        let activity = |key: &str| {
            events
                .iter()
                .filter(|v| v["message_id"] == key)
                .collect::<Vec<_>>()
        };
        let check = |key: &str, kinds: &[&str]| {
            let events = activity(key);
            assert_eq!(
                events.iter().map(|e| text(&e["kind"])).collect::<Vec<_>>(),
                kinds
            );
            events
        };
        let q = check("supported-async-if", &[QUEUED, SUCCESS]);
        assert_eq!(q[0]["state"], "pending");
        assert_eq!(q[0]["jobs"], 0);
        null(q[0], "attempt");
        assert_eq!(q[1]["state"], "succeeded");
        assert_eq!(
            q[1]["attempt"],
            json!({"number":1,"status":204,"outcome":"succeeded","progress":"succeeded"})
        );
        null(q[0], "transfer_seconds");
        null(q[0], "transport_failure");
        timed(q[1]);
        for v in q {
            common(v, url);
            assert_eq!(v["method"], "POST");
            assert_eq!(v["body_length"], BODY.len());
            headers(&v["headers"]);
        }
        check("supported-sync-if", &[SUCCESS]);
        check("worker-throws", &[QUEUED, FAILED, FINAL]);
        for (i, v) in check("retry", &[FAILED, SUCCESS]).iter().enumerate() {
            assert_eq!(v["attempt"]["number"], i + 1);
            assert_eq!(v["state"], ["pending", "succeeded"][i]);
            timed(v);
        }
        null(activity("revoked")[0], "transport_failure");
        for (key, failures, kinds) in [
            (
                "timeout",
                &["DeadlineExceeded", "Timeout"][..],
                &[FAILED][..],
            ),
            (
                "transport-disconnected",
                &["Connection"],
                &[QUEUED, FAILED, FINAL],
            ),
            (
                "transport-large-response",
                &["ResponseTooLarge"],
                &[QUEUED, FAILED],
            ),
        ] {
            for v in check(key, kinds) {
                null(v, "transfer_seconds");
                if v["attempt"].is_null() {
                    null(v, "attempt");
                    null(v, "transport_failure");
                } else {
                    assert!(failures.contains(&text(&v["transport_failure"])));
                    assert_eq!(v["attempt"]["number"], 1);
                    null(&v["attempt"], "status");
                }
            }
        }
        check("stale", &[SUCCESS]);
        assert!(!events.iter().any(|e| {
            e["message_id"]
                .as_str()
                .is_some_and(|s| s.starts_with("skip-"))
        }));
    }
    fn logs(&self) {
        let mut paths = vec![self.path("processes.log")];
        let storage = self.path("storage/logs");
        if storage.exists() {
            paths.extend(
                fs::read_dir(storage)
                    .unwrap()
                    .map(|entry| entry.unwrap().path())
                    .filter(|p| p.extension().is_some_and(|ext| ext == "log")),
            );
        }
        for path in paths {
            let output = fs::read(path).unwrap();
            for item in [
                SECRET,
                PRIVATE,
                "fixture-custom-hook-sensitive",
                "fixture-private-response",
            ] {
                assert!(!output.windows(item.len()).any(|w| w == item.as_bytes()));
            }
        }
    }
}
