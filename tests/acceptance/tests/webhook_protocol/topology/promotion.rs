use super::*;

struct Link<'a> {
    network: &'a service::Network,
    primary: &'a Service,
}
impl Drop for Link<'_> {
    fn drop(&mut self) {
        service::docker(&[
            "network",
            "disconnect",
            self.network.id(),
            self.primary.id(),
        ]);
    }
}
impl Site<'_> {
    pub(super) fn failover(&mut self, network: &service::Network) {
        self.router.reset();
        let body = b"partition-retry";
        let scope = format!("--scope={RECOVERY}");
        let sweep = ["webhook-client:recover", &scope];
        let gate = self.node_gate.as_ref().unwrap();
        gate.cut();
        assert_eq!(self.post("package/recovery", body, 500).0, 0);
        assert_eq!(self.post("package/recovery", body, 200).0, 1);
        let accepted = self.receipt("recovery", Some(body));
        self.artisan(1, &sweep);
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 1);
        gate.restore();
        assert_eq!(self.post("package/recovery", body, 200).0, 0);
        assert_eq!(self.receipt("recovery", Some(body)), accepted);
        let marker = self.root.path().join("partition.json");
        self.work(0, "webhook-recovery", self.queue, Some(&marker));
        assert_eq!(read_json(&marker)["id"], accepted);
        assert_eq!(
            self.sql("SELECT COUNT(*) FROM webhook_dispatch_intents"),
            "0"
        );

        // 单独切断复制链路，保留主库宿主端口模拟写入确认后丢失。
        let primary = self.redis.as_ref().unwrap();
        let image = service::docker(&["inspect", primary.id(), "--format", "{{.Image}}"]);
        service::docker(&[
            "network",
            "connect",
            "--alias",
            "primary",
            network.id(),
            primary.id(),
        ]);
        let link = Link { network, primary };
        // 与主节点共用 Redis 的临时盘和就绪检查，复制链路独立于宿主映射端口。
        let replica = Service::start(
            &image,
            &[6379],
            &["redis-server", "--save", "", "--appendonly", "no"],
        );
        redis_service::wait_redis8(&replica, 6379, 15);
        service::docker(&[
            "network",
            "connect",
            "--alias",
            "replica",
            network.id(),
            replica.id(),
        ]);
        assert_eq!(replica.cli("6379", &["REPLICAOF", "primary", "6379"]), "OK");
        let checkpoint = format!("{}replicated", self.prefix);
        assert_eq!(primary.cli("6379", &["SET", &checkpoint, "1"]), "OK");
        let deadline = Instant::now() + Duration::from_secs(25);
        while replica.cli("6379", &["GET", &checkpoint]) != "1" {
            assert!(Instant::now() < deadline, "Redis 副本未完成同步");
            thread::sleep(Duration::from_millis(200));
        }
        drop(link);
        replica.cli("6379", &["CLIENT", "KILL", "TYPE", "master"]);
        assert!(
            replica
                .cli("6379", &["INFO", "replication"])
                .contains("master_link_status:down")
        );
        let body = b"ack-before-failover";
        self.post("package/processing-recovery", body, 200);
        let id = self.receipt("processing-recovery", Some(body));
        self.artisan(0, &sweep);
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 1);
        let key = format!("{}queues:webhook-recovery", self.prefix);
        assert_eq!(replica.cli("6379", &["LLEN", &key]), "0");
        let intent = format!("webhook_dispatch_intents WHERE call_id='{id}'");
        let ready =
            format!("UPDATE webhook_dispatch_intents SET available_at=0 WHERE call_id='{id}'");
        let budget = format!("SELECT processing_requeues_left FROM {intent}");
        self.redis_gate.as_ref().unwrap().cut();
        self.write(&ready);
        assert!(self.failing(1, &sweep).contains("1 条待重试"));
        assert_eq!(self.sql(&budget), "2");
        assert_eq!(replica.cli("6379", &["REPLICAOF", "NO", "ONE"]), "OK");
        assert_eq!(
            replica.cli("6379", &["ROLE"]).lines().next(),
            Some("master")
        );
        let gate = self.redis_gate.as_mut().unwrap();
        gate.target = replica.address(6379);
        gate.restore();
        let primary = self.redis.replace(replica).unwrap();
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 0);
        self.write(&ready);
        self.parallel(|i| self.artisan(i, &sweep));
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 1);
        assert_eq!(self.sql(&budget), "1");
        let marker = self.root.path().join("promoted.json");
        self.work(1, "webhook-recovery", self.queue, Some(&marker));
        assert_eq!(read_json(&marker)["id"], id);
        let old = primary.cli("6379", &["LPOP", &key]);
        assert!(!old.is_empty());
        assert_eq!(
            self.redis
                .as_ref()
                .unwrap()
                .cli("6379", &["RPUSH", &key, &old]),
            "1"
        );
        let late = self.root.path().join("old-primary.json");
        self.work(0, "webhook-recovery", self.queue, Some(&late));
        assert!(!late.exists());
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 0);
        assert_eq!(
            self.sql(&format!(
                "SELECT COUNT(*) FROM webhook_processing_attempts WHERE call_id='{id}'"
            )),
            "1"
        );
        self.artisan(1, &sweep);
        assert_eq!(self.sql(&format!("SELECT COUNT(*) FROM {intent}")), "0");
    }
}
