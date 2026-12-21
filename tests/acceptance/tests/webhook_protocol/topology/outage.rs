use super::*;
impl Site<'_> {
    fn check_pair(&self, task: impl Fn(usize) -> usize + Sync) {
        let mut nodes = self.parallel(task);
        nodes.sort_unstable();
        assert_eq!(nodes, [0, 1]);
    }
    pub(super) fn failing(&self, index: usize, args: &[&str]) -> String {
        self.nodes[index].run(&mut self.command(index), args, false)
    }
    fn delivered(&self, id: &str, key: &str) {
        assert_eq!(self.state(id), "succeeded\t1");
        self.receiver.signed(key, SECRET);
        self.receiver.check(key, |req| {
            assert_eq!(req.header("webhook-id").unwrap(), key)
        });
    }
    pub(super) fn outage(&self) {
        let gate = self.db_gate.as_ref().unwrap();
        let key = "topology-db-outage";
        let id = self.identifier(key, "normal").1;
        let counts = || {
            ["webhook_calls", "webhook_deliveries"]
                .map(|t| self.sql(&format!("SELECT COUNT(*) FROM {t}")))
        };
        let original = counts();
        let scope = format!("--scope={SCOPE}");
        let send = ["webhook-server:send", &id, &scope];
        gate.cut();
        self.check_pair(|_| self.post("package/default", b"database unavailable", 500).0);
        self.post("outbound/normal/topology-outage-new", WIRE, 500);
        self.failing(1, &send);
        assert_eq!(counts(), original);
        assert_eq!(self.jobs("database", "webhook-receipts"), 0);
        assert_eq!(self.state(&id), "pending\t0");
        assert_eq!(self.receiver.count(key), 0);
        gate.restore();
        self.check_pair(|i| {
            self.post("package/default", format!("restored-{i}").as_bytes(), 200)
                .0
        });
        assert_eq!(self.jobs("database", "webhook-receipts"), 2);
        let mut bodies = vec![];
        for i in 0..2 {
            let marker = self.root_at(i).join(format!("database-restored-{i}.json"));
            self.work(i, "webhook-receipts", "database", Some(&marker));
            bodies.push(
                serde_json::from_value::<Vec<u8>>(read_json(&marker)["body"].take()).unwrap(),
            );
        }
        bodies.sort();
        assert_eq!(bodies, [b"restored-0", b"restored-1"]);
        assert_eq!(self.jobs("database", "webhook-receipts"), 0);
        self.artisan(0, &send);
        self.delivered(&id, key);
        let Some(redis) = &self.redis_gate else {
            return;
        };
        let key = "topology-redis-outage";
        let id = self.identifier(key, "normal").1;
        let recovery = format!("--scope={RECOVERY}");
        let receive = ["webhook-client:recover", &recovery, "--limit=1"];
        let send = ["webhook-server:recover", &scope, "--limit=1"];
        let total = || {
            self.sql("SELECT COUNT(*) FROM webhook_calls WHERE name='recovery'")
                .parse::<u64>()
                .unwrap()
        };
        let before = total();
        redis.cut();
        self.check_pair(|_| self.post("package/recovery", b"redis unavailable", 200).0);
        assert_eq!(total(), before + 1);
        let receipt = self.sql("SELECT call_id FROM webhook_dispatch_intents");
        assert_eq!(Uuid::parse_str(&receipt).unwrap().to_string(), receipt);
        self.failing(0, &["schedule:run"]);
        assert!(self.failing(1, &receive).contains("1 条待重试"));
        let report = self.failing(0, &send);
        assert!(
            report.contains("\"queued\":0") && report.contains("\"failed\":1"),
            "{report}"
        );
        let jobs = |connection| {
            ["webhook-recovery", "webhook-outgoing"].map(|name| self.jobs(connection, name))
        };
        assert_eq!(jobs("redis"), [0, 0]);
        assert_eq!(jobs("database"), [0, 0]);
        assert_eq!(self.state(&id), "pending\t0");
        assert_eq!(self.receiver.count(key), 0);
        redis.restore();
        let ready = self
            .sql("SELECT available_at FROM webhook_dispatch_intents")
            .parse::<u64>()
            .unwrap();
        let next = self
            .sql(&format!(
                "SELECT coalesce(next_wake_at,0) FROM webhook_deliveries WHERE id='{id}'"
            ))
            .parse::<u64>()
            .unwrap();
        let delay = ready.max(next) as f64 - now();
        assert!(delay <= 61.);
        if delay > 0. {
            thread::sleep(Duration::from_secs_f64(delay + 0.15))
        }
        self.parallel(|i| self.artisan(i, &receive));
        self.parallel(|i| self.artisan(i, &send));
        assert_eq!(jobs("redis"), [1, 1]);
        let marker = self.root_at(1).join("redis-restored.json");
        self.work(0, "webhook-recovery", "redis", Some(&marker));
        let record = read_json(&marker);
        assert_eq!(record["id"], receipt);
        assert_eq!(record["body"], json!(b"redis unavailable"));
        self.work(1, "webhook-outgoing", "redis", None);
        self.delivered(&id, key);
        assert_eq!(jobs("redis"), [0, 0]);
    }
}
