use super::*;

fn wait_until(time: f64) {
    let delay = time - now();
    if delay > 0. {
        thread::sleep(Duration::from_secs_f64(delay + 0.25))
    }
}
impl Site<'_> {
    fn worker(&self, args: &[&str], extra: &[(&str, &Path)], marker: &Path) -> Process {
        let mut process = Process(
            self.command(0)
                .arg("artisan")
                .args(args)
                .envs(extra.iter().copied())
                .spawn()
                .unwrap(),
        );
        let limit = Instant::now() + Duration::from_secs(8);
        while !marker.exists() {
            assert!(
                process.0.try_wait().unwrap().is_none() && Instant::now() < limit,
                "{}",
                marker.display()
            );
            thread::sleep(Duration::from_millis(20));
        }
        assert!(process.0.try_wait().unwrap().is_none());
        process
    }
    pub(super) fn ownership(&self) {
        let first = self.root_at(0);
        let scope = format!("--scope={SCOPE}");
        let outgoing = [
            "queue:work",
            self.queue,
            "--queue=webhook-outgoing",
            "--once",
        ];
        let wake = self.identifier("scheduler-crash", "normal").1;
        let scheduled = || {
            let mut cmd = self.command(1);
            cmd.env("FIXTURE_SEND_SCHEDULER_SINGLE_ITEM", "1");
            self.nodes[1].run(&mut cmd, &["schedule:run"], true)
        };
        same_minute(9.);
        let status = run(
            self.command(0)
                .args(["artisan", "schedule:run"])
                .env("FIXTURE_SEND_SCHEDULER_SINGLE_ITEM", "1")
                .env("FIXTURE_CRASH_OUTBOUND_WAKE", "1")
                .env("FIXTURE_SEND_EVENTS", first.join("events.jsonl")),
            20,
        );
        assert_eq!(status.code(), Some(82));
        let wake_at = self
            .sql(&format!(
                "SELECT next_wake_at FROM webhook_deliveries WHERE id='{wake}'"
            ))
            .parse::<u64>()
            .unwrap() as f64;
        let delay = wake_at - now();
        assert!(delay > 0. && delay <= 61.);
        assert_eq!(self.state(&wake), "pending\t0");
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 0);
        assert!(!scheduled().contains("\"candidates\":"));
        assert!(
            self.artisan(1, &["webhook-server:recover", &scope, "--pretend"])
                .contains("\"candidates\":0")
        );
        self.artisan(
            1,
            &["webhooks:fixture-endpoint", "create", "cluster-permit"],
        );
        let enqueue = |node, key| {
            let id = self.identifier(key, "endpoint-cluster-permit").1;
            self.artisan(node, &["webhook-server:send", &id, &scope, "--queue"]);
            id
        };
        let id = enqueue(1, "endpoint-late-pause");
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 1);
        let marker = first.join("endpoint-policy-entered");
        let mut process = self.worker(
            &outgoing,
            &[("FIXTURE_ENDPOINT_WAIT_FOR_PERMISSION", Path::new("1"))],
            &marker,
        );
        assert_eq!(self.state(&id), "running\t1");
        assert!(
            self.artisan(
                1,
                &[
                    "webhooks:fixture-endpoint",
                    "replace",
                    "cluster-permit",
                    "--rotated"
                ]
            )
            .contains("revision 2")
        );
        fs::write(first.join("endpoint-policy-release"), []).unwrap();
        assert_eq!(process.wait(12), 0);
        assert_eq!(self.state(&id), "cancelled\t1");
        assert_eq!(self.receiver.count("endpoint-late-pause"), 0);
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 0);
        let key = "topology-current-endpoint";
        let id = enqueue(0, key);
        self.artisan(1, &outgoing);
        assert_eq!(self.state(&id), "succeeded\t1");
        self.receiver.signed(key, ROTATED);
        let key = "topology-missing-endpoint-credential";
        let id = enqueue(0, key);
        self.nodes[1].run(
            self.command(1).env("FIXTURE_REPLAY_REVOKE_CREDENTIAL", "1"),
            &outgoing,
            true,
        );
        assert_eq!(self.state(&id), "failed\t1");
        assert_eq!(self.receiver.count(key), 0);
        assert_eq!(
            self.sql(&format!(
                "SELECT number,outcome FROM webhook_delivery_attempts WHERE delivery_id='{id}'"
            )),
            "1\trejected"
        );
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 0);
        self.stale_owner();
        wait_until(wake_at);
        let output = scheduled();
        assert!(output.contains("\"candidates\":1,\"queued\":1"), "{output}");
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 1);
        self.artisan(1, &outgoing);
        assert_eq!(self.state(&wake), "succeeded\t1");
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 0);
        self.receiver.signed("scheduler-crash", SECRET);
    }
    fn stale_owner(&self) {
        self.post("package/leased", b"leased-stale", 200);
        let id = self.receipt("leased", None);
        self.write("INSERT INTO jobs (queue,payload,attempts,reserved_at,available_at,created_at) SELECT queue,payload,0,NULL,available_at,created_at FROM jobs WHERE queue='webhook-receipts'");
        let old = self.root_at(0).join("old-owner.json");
        let replacement = self.root_at(1).join("replacement-owner.json");
        let ready = self.root_at(0).join("old-owner-ready");
        let release = self.root_at(0).join("old-owner-release");
        let generations = || {
            self.sql(&format!("SELECT generation,outcome FROM webhook_processing_attempts WHERE call_id='{id}' ORDER BY generation"))
        };
        let mut process = self.worker(
            &[
                "queue:work",
                "database",
                "--queue=webhook-receipts",
                "--once",
            ],
            &[
                ("FIXTURE_OLD_ENTERED", &ready),
                ("FIXTURE_OLD_GATE", &release),
                ("WEBHOOK_TEST_RECEIPT_OUTPUT", &old),
            ],
            &ready,
        );
        assert_eq!(generations(), "1\trunning");
        self.write(&format!(
            "UPDATE webhook_calls SET processing_until=0 WHERE id='{id}'"
        ));
        self.work(1, "webhook-receipts", "database", Some(&replacement));
        assert!(process.0.try_wait().unwrap().is_none());
        let completed = "1\texpired\n2\tcompleted";
        assert_eq!(generations(), completed);
        fs::write(release, []).unwrap();
        assert_eq!(process.wait(10), 0);
        assert_eq!(generations(), completed);
        assert!(!old.exists());
        assert_eq!(read_json(&replacement)["id"], id);
        let record: Value =
            serde_json::from_str(&self.artisan(1, &["webhooks:record", &id, "webhook-acceptance"]))
                .unwrap();
        assert_eq!(record.get("exception"), Some(&Value::Null));
        let row = self.sql(
            "SELECT available_at,coalesce(reserved_at,0) FROM jobs WHERE queue='webhook-receipts'",
        );
        if !row.is_empty() {
            let (a, b) = row.split_once('\t').unwrap();
            let at = a.parse::<u64>().unwrap().max(b.parse::<u64>().unwrap() + 8) as f64;
            assert!(at - now() <= 9.);
            wait_until(at);
            let ack = self.root_at(1).join("duplicate-ack.json");
            self.work(1, "webhook-receipts", "database", Some(&ack));
            assert!(!ack.exists());
            assert_eq!(generations(), completed);
        }
        assert_eq!(self.jobs("database", "webhook-receipts"), 0);
    }
}
