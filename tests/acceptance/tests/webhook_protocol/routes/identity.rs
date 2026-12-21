use super::*;
const RECEIPTS: &str = "SELECT call_id FROM webhook_event_receipts";
const LABEL: &str = "label";
const BODY: &[u8] = br#"{"source":"acceptance"}"#;
const CUSTOM: &[u8] = br#"{"event":"signed-body-id"}"#;
const PATH: &str = "/api/package/event-dedup";
fn verified(
    addr: SocketAddr,
    path: &str,
    event: &str,
    body: &[u8],
    time: u64,
    code: u16,
    extra: bool,
) {
    let timestamp = time.to_string();
    let signed = standard(event, &timestamp, body);
    let raw = signature(SECRET, body);
    let mut headers = vec![
        ("Content-Type", JSON),
        ("webhook-id", event),
        ("webhook-timestamp", &timestamp),
        ("webhook-signature", &signed),
    ];
    if extra {
        headers.push(("Signature", &raw));
    }
    let reply = http::request_bytes(
        addr,
        "POST",
        path,
        JSON,
        headers,
        body,
        Duration::from_secs(15),
    )
    .unwrap();
    assert_eq!(reply.status(), code, "{path}");
    if code == 200 {
        assert_eq!(json(&reply.body), json!({"message":"ok"}));
    }
    assert!(!reply.body.contains(event) && !reply.body.contains(STANDARD));
}
impl Host {
    fn counts(&self, calls: usize, keys: usize, jobs: usize) {
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_calls"),
            calls.to_string()
        );
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_event_receipts"),
            keys.to_string()
        );
        self.jobs(jobs);
    }
    fn receipt(&self, prefix: &str, i: usize) -> Value {
        let marker = self.path(&format!("{prefix}-worker-{i}.json"));
        self.app
            .run(self.app.cmd().env(OUTPUT, &marker), &WORK[..4], true);
        read(&marker)
    }
    pub(super) fn identity(&self) {
        let time = now();
        let base = self.ids().len();
        let observations = self.path("receipt-observation.jsonl");
        let command = || {
            let mut cmd = self.app.cmd();
            cmd.env("FIXTURE_RECEIPT_OBSERVATION", &observations);
            cmd
        };
        {
            let missing = self.launch(
                "identity-refuse-enqueue",
                command().env("DB_QUEUE_TABLE", "identity_missing_jobs"),
            );
            verified(missing.address, PATH, "stable", BODY, time, 500, false);
        }
        self.counts(base, 0, 0);
        let held = self.path("identity-held");
        {
            let first = self.launch(
                "identity-first",
                command()
                    .env("FIXTURE_ATOMIC_CRASH", "hold-after-enqueue")
                    .env("FIXTURE_ATOMIC_HELD", &held),
            );
            let peer = self.launch(
                "identity-peer",
                command()
                    .env("APP_PORT", "0")
                    .env("FIXTURE_RECEIPT_OBSERVATION_FAIL", "1")
                    .env("LOG_LEVEL", "warning"),
            );
            let addr = peer.address;
            thread::scope(|s| {
                let a = s.spawn(|| verified(first.address, PATH, "stable", BODY, time, 200, false));
                let start = Instant::now();
                while !held.exists() {
                    assert!(!a.is_finished() && start.elapsed() < Duration::from_secs(5));
                    pause(25);
                }
                assert!(!a.is_finished());
                verified(addr, PATH, "stable", BODY, time + 1, 200, false);
                a.join().unwrap();
            });
            self.counts(base + 1, 1, 1);
            verified(addr, PATH, "stable", BODY, time, 200, false);
            verified(
                addr,
                PATH,
                "stable",
                br#"{"source":"different"}"#,
                time,
                409,
                false,
            );
            verified(
                addr,
                &format!("{PATH}?changed=1"),
                "stable",
                BODY,
                time,
                409,
                false,
            );
            verified(addr, PATH, "disallowed.id", BODY, time, 500, false);
            verified(
                addr,
                "/api/package/event-unsigned",
                "unsigned",
                BODY,
                time,
                500,
                true,
            );
            self.counts(base + 1, 1, 1);
            verified(addr, PATH, "STABLE", BODY, time, 200, false);
            verified(
                addr,
                "/api/package/event-other",
                "stable",
                BODY,
                time,
                200,
                false,
            );
            for name in ["first-unsigned-header", "changed-unsigned-header"] {
                verified(
                    addr,
                    "/api/package/event-custom",
                    name,
                    CUSTOM,
                    time,
                    200,
                    true,
                );
            }
            self.counts(base + 4, 4, 4);
            let saved = self.app.db().text_rows(RECEIPTS);
            for id in &saved {
                let record = self.record(id, SCOPE);
                let name = text(&record["name"]);
                assert!(matches!(
                    name,
                    "event-dedup" | "event-other" | "event-custom"
                ));
                let expected = if name == "event-custom" { CUSTOM } else { BODY };
                assert_eq!(record["body"], json!(expected));
            }
            for i in 0..4 {
                let receipt = self.receipt("identity", i);
                assert!([json!(BODY), json!(CUSTOM)].contains(&receipt["body"]));
            }
            verified(addr, PATH, "stable", BODY, time, 200, false);
            self.counts(base + 4, 4, 0);
            for id in saved {
                valid_id(&id);
                self.write(&format!("DELETE FROM webhook_calls WHERE id='{id}'"));
            }
            self.counts(base, 0, 0);
        }
        let all = lines(&observations);
        let measurements = array(&all);
        assert_eq!(measurements.len(), 13);
        for m in measurements {
            assert_eq!(m.as_object().unwrap().len(), 2);
            assert!(m["elapsed"]["nanos"].is_u64());
        }
        for (key, n) in [
            ("accepted", 4),
            ("duplicate", 4),
            ("conflict", 2),
            ("rejected", 2),
            ("failed", 1),
        ] {
            assert_eq!(
                measurements.iter().filter(|m| m["outcome"] == key).count(),
                n
            );
        }
        assert!(
            !fs::read_to_string(self.path("identity-peer.log"))
                .unwrap()
                .contains("private-observation-error-fixture")
        );
    }
    pub(super) fn deduplicate(&self) {
        let path = "/api/package/digest-window";
        let body = br#"{"value":1}"#;
        let base = self.ids().len();
        let server = self.launch("digest-window", &mut self.app.cmd());
        let send = |target: &str,
                    data: &[u8],
                    method: &str,
                    media: &str,
                    event: &str,
                    valid: bool,
                    status: u16| {
            let sign = if valid {
                signature(SECRET, data)
            } else {
                "0".repeat(64)
            };
            let r = http::request_bytes(
                server.address,
                method,
                target,
                JSON,
                [
                    ("Content-Type", media),
                    ("Signature", &sign),
                    ("Webhook-Id", event),
                ],
                data,
                Duration::from_secs(10),
            )
            .unwrap();
            assert_eq!(r.status(), status);
            if status == 200 {
                assert_eq!(json(&r.body), json!({"message":"ok"}));
            }
        };
        let one = &format!("{path}?q=one");
        send(
            "/api/package/digest-invalid",
            body,
            "POST",
            JSON,
            LABEL,
            true,
            500,
        );
        send(one, body, "POST", JSON, LABEL, false, 500);
        self.counts(base, 0, 0);
        let concurrent = |second: &str| {
            thread::scope(|s| {
                s.spawn(|| send(one, body, "POST", JSON, LABEL, true, 200));
                send(one, body, "POST", JSON, second, true, 200);
            })
        };
        concurrent("different-unsigned-header");
        let original = self.sql(RECEIPTS);
        assert_eq!(
            self.sql("SELECT COUNT(expires_at) FROM webhook_event_receipts"),
            "1"
        );
        self.counts(base + 1, 1, 1);
        send(
            &format!("{path}?q=two"),
            body,
            "POST",
            JSON,
            LABEL,
            true,
            200,
        );
        send(one, body, "POST", BINARY, LABEL, true, 200);
        for method in ["GET", "POST"] {
            send(path, b"", method, BINARY, LABEL, true, 200);
        }
        self.counts(base + 5, 5, 5);
        pause(5200);
        concurrent(LABEL);
        self.counts(base + 6, 5, 6);
        assert!(!self.app.db().text_rows(RECEIPTS).contains(&original));
        assert!(self.ids().contains(&original));
        for i in 0..6 {
            assert_eq!(self.receipt("digest", i)["name"], "digest-window");
        }
        self.counts(base + 6, 5, 0);
    }
}
