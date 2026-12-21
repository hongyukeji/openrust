use super::*;
impl Site<'_> {
    pub(super) fn limits(&self) {
        let deliver = |node: usize, id: &str, scope: &str| {
            self.nodes[node].run(
                self.command(node).env("FIXTURE_SEND_LIMITS", "1"),
                &["webhook-server:send", id, &format!("--scope={scope}")],
                true,
            )
        };
        let keys = [0, 1, 2].map(|i| format!("topology-limit-{i}"));
        let ids = keys.each_ref().map(|k| self.identifier(k, "normal").1);
        self.parallel(|i| {
            for id in ids.iter().skip(i).step_by(self.count) {
                deliver(i, id, SCOPE);
            }
        });
        let mut states = ids.each_ref().map(|id| self.state(id));
        for (state, key) in states.iter().zip(keys) {
            assert_eq!(
                self.receiver.count(&key),
                state.split_once('\t').unwrap().1.parse::<usize>().unwrap()
            );
        }
        states.sort();
        assert_eq!(states, ["pending\t0", "succeeded\t1", "succeeded\t1"]);
        let id = self
            .identifier("topology-other-scope", "limit-other-scope")
            .1;
        assert!(
            deliver(self.count - 1, &id, "webhook-outbound-limit-alternate")
                .contains("\"succeeded\"")
        );
        assert_eq!(self.receiver.count("topology-other-scope"), 1);
        assert!(
            self.receiver
                .received
                .lock()
                .unwrap()
                .iter()
                .all(|r| r.method == "POST")
        );
    }
    pub(super) fn leased(&self) {
        self.post("package/leased", b"leased-crash", 200);
        let id = self.receipt("leased", Some(b"leased-crash"));
        assert_eq!(self.jobs("database", "webhook-receipts"), 1);
        let status = run(
            self.command(0)
                .args([
                    "artisan",
                    "queue:work",
                    "database",
                    "--queue=webhook-receipts",
                    "--once",
                ])
                .env("FIXTURE_LEASE_CRASH", "1"),
            20,
        );
        assert_eq!(status.code(), Some(79));
        let attempts = || {
            self.sql(&format!("SELECT generation,outcome FROM webhook_processing_attempts WHERE call_id='{id}' ORDER BY generation"))
        };
        assert_eq!(attempts(), "1\trunning");
        thread::sleep(Duration::from_millis(8200));
        let marker = self.root_at(self.count - 1).join("lease-recovery.json");
        self.work(
            self.count - 1,
            "webhook-receipts",
            "database",
            Some(&marker),
        );
        assert_eq!(attempts(), "1\texpired\n2\tcompleted");
        assert_eq!(read_json(&marker)["id"], id);
        assert_eq!(self.jobs("database", "webhook-receipts"), 0);
        self.router.reset();
        self.sync_send("cached", &[0, self.count - 1]);
    }
    pub(super) fn scaling(&mut self) {
        let event = "topology-scale-event";
        let body = br#"{"source":"topology-scaling"}"#;
        let time = (now() as u64).to_string();
        let secret = B64.decode(&STANDARD[6..]).unwrap();
        let data = [format!("{event}.{time}.").as_bytes(), body.as_slice()].concat();
        let sig = format!("v1,{}", B64.encode(super::super::digest(&secret, &data)));
        let headers = [
            ("webhook-id", event),
            ("webhook-timestamp", time.as_str()),
            ("webhook-signature", sig.as_str()),
        ];
        let post = |site: &Self| {
            site.send(
                "package/event-dedup",
                body,
                200,
                "application/json",
                &headers,
            )
            .0
        };
        assert!(post(self) < 2);
        let id = self.receipt("event-dedup", Some(body));
        let key = "topology-scale-outbound";
        let outgoing = self.identifier(key, "normal").1;
        self.artisan(
            0,
            &[
                "webhook-server:send",
                &outgoing,
                &format!("--scope={SCOPE}"),
                "--queue",
            ],
        );
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 1);
        self.artisan(2, &["config:cache"]);
        self.artisan(2, &["route:cache"]);
        self.start(2, &[]);
        self.router.set(&[0, 1, 2]);
        let mut nodes = concurrent(3, |_| post(self));
        nodes.sort_unstable();
        assert_eq!(nodes, [0, 1, 2]);
        assert_eq!(self.receipt("event-dedup", Some(body)), id);
        assert_eq!(self.jobs("database", "webhook-receipts"), 1);
        self.router.set(&[2]);
        self.stop(0);
        self.stop(1);
        assert_eq!(post(self), 2);
        let marker = self.root_at(2).join("scale-receipt.json");
        self.work(2, "webhook-receipts", "database", Some(&marker));
        let record = read_json(&marker);
        assert_eq!(record["id"], id);
        assert_eq!(record["body"], json!(body));
        self.work(2, "webhook-outgoing", self.queue, None);
        assert_eq!(self.state(&outgoing), "succeeded\t1");
        self.receiver.signed(key, SECRET);
        assert_eq!(self.jobs("database", "webhook-receipts"), 0);
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 0);
    }
}
