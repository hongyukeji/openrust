//! 两个不同进程共用一个缓存后端，杀死占用者，等待真实过期时间。
use super::*;
use sha2::{Digest, Sha256};

// 数据库缓存清理器在同一张表中持有独立租约，不能把它算作发送槽。
fn slots() -> String {
    let prune = hex::encode(Sha256::digest(b"cache:prune:cache"));
    format!("cache_locks WHERE cache_locks.key <> '{prune}'")
}
const MIGRATION: &str = "--path=vendor/openrust-webhook-server/database/migrations/2026_11_25_000001_create_webhook_delivery_attempts_table.rs";
fn send(node: &App, id: &str) -> String {
    node.cli(&[SEND, id, "--scope", SCOPE])
}
impl Site {
    fn on(&self, addr: SocketAddr, key: &str, mode: &str) -> String {
        let result = json(&self.post(addr, key, mode, BODY, 202, false));
        let id = text(&result["id"]);
        assert!(valid(id));
        id.into()
    }
    fn occupy(&self, node: &App, key: &str, mode: &str) -> (String, Child, Instant) {
        let id = self.on(node.addr, key, mode);
        self.enqueue(&id);
        let process = Child::spawn(&mut node.cmd(), &self.worker());
        self.receiver.wait(key, 8);
        assert_eq!(self.state(&id), "running\t1");
        if self.redis.is_none() {
            assert!(
                self.sql(&format!("SELECT COUNT(*) FROM {}", slots()))
                    .parse::<u64>()
                    .unwrap()
                    >= 2
            )
        }
        (id, process, Instant::now())
    }
    pub(super) fn concurrency(&self) {
        let scope = keys::hash(SCOPE);
        let charged = |n: &str| {
            assert_eq!(self.sql(&format!("SELECT used FROM webhook_rate_buckets WHERE kind='scope' AND scope_key='{scope}'")),n)
        };
        self.pair();
        let peer = self.node("concurrency-peer", true);
        let _server = peer.server();
        let post = |key: &str, mode: &str| self.on(peer.addr, key, mode);
        let reject = |id: &str, key: &str| {
            assert!(send(&peer, id).contains(r#""pending""#));
            assert_eq!(self.state(id), "pending\t0");
            assert!(self.attempts(id).is_empty());
            assert!(self.available(id) > 0);
            self.captured(key, 0, &[]);
        };
        let first_key = "slot-hold-one";
        let second_key = "slot-hold-two";
        let (first, mut one, _) = self.occupy(&self.app, first_key, "endpoint-one");
        let same = post("slot-same-endpoint", "endpoint-one");
        reject(&same, "slot-same-endpoint");
        charged("1");
        let (second, mut two, started) = self.occupy(&peer, second_key, "endpoint-two");
        let waiting = post("slot-same-scope", "normal");
        reject(&waiting, "slot-same-scope");
        charged("2");
        let isolated = post("slot-other-scope", "limit-other-scope");
        assert!(
            peer.cli(&[SEND, &isolated, "--scope", ALTERNATE])
                .contains(r#""succeeded""#)
        );
        self.captured("slot-other-scope", 1, &[]);
        charged("2");
        self.fail(&["migrate:rollback", MIGRATION, "--step=1000", "--force"]);
        self.receiver.release(first_key);
        one.wait(8, true);
        assert_eq!(self.state(&first), "succeeded\t1");
        self.update(&same, "available_at=0");
        self.enqueue(&same);
        peer.cli(&self.worker());
        assert_eq!(self.state(&same), "succeeded\t1");
        charged("3");
        self.captured("slot-same-endpoint", 1, &[]);
        two.kill();
        self.receiver.release(second_key);
        let after = post("slot-after-crash", "endpoint-two");
        reject(&after, "slot-after-crash");
        charged("3");
        self.update(&second, "lease_until=0");
        let wait = if self.redis.is_none() {
            assert_eq!(self.sql(&format!("SELECT COUNT(*) FROM {}", slots())), "2");
            let expiry = self
                .sql(&format!("SELECT MAX(expiration) FROM {}", slots()))
                .parse::<u64>()
                .unwrap();
            let remaining = (UNIX_EPOCH + Duration::from_millis(expiry))
                .duration_since(SystemTime::now())
                .expect("强杀后两把发送锁应尚未到期");
            assert!(remaining < Duration::from_secs(60));
            remaining
        } else {
            let snapshot = json(&self.sql(&format!(
                "SELECT snapshot FROM webhook_deliveries WHERE id='{second}'"
            )));
            Duration::from_secs(number(&snapshot["timeout"]) + 5).saturating_sub(started.elapsed())
        };
        thread::sleep(wait + Duration::from_millis(1050));
        self.update(&after, "available_at=0");
        assert!(send(&peer, &after).contains(r#""succeeded""#));
        charged("4");
        self.captured("slot-after-crash", 1, &[]);
        assert!(send(&peer, &second).contains(r#""succeeded""#));
        assert_eq!(self.attempts(&second), "1\tunknown\t0\n2\tsucceeded\t204");
        self.captured(second_key, 2, &[]);
        self.update(&waiting, "available_at=0");
        assert!(send(&peer, &waiting).contains(r#""succeeded""#));
        self.captured("slot-same-scope", 1, &[]);
        if self.redis.is_none() {
            assert_eq!(
                self.sql(&format!(
                    "SELECT COUNT(*) FROM {} AND expiration>{}",
                    slots(),
                    SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_millis()
                )),
                "0"
            );
        }
        self.race(&peer);
    }
    fn race(&self, peer: &App) {
        let keys = ["slot-hold-race-one", "slot-hold-race-two"];
        let nodes = [&self.app, peer];
        let ids: [_; 2] = std::array::from_fn(|i| self.on(nodes[i].addr, keys[i], "endpoint-one"));
        let mut jobs: [_; 2] = std::array::from_fn(|i| {
            Child::spawn(&mut nodes[i].cmd(), &[SEND, &ids[i], "--scope", SCOPE])
        });
        let start = Instant::now();
        let declined = loop {
            let state = jobs.each_mut().map(Child::running);
            assert!(start.elapsed() < Duration::from_secs(7));
            match state {
                [true, true] => thread::sleep(Duration::from_millis(10)),
                [false, true] => break 0,
                [true, false] => break 1,
                _ => panic!("两个进程都已退出"),
            }
        };
        let winner = 1 - declined;
        assert!(jobs[declined].wait(1, true).contains(r#""pending""#));
        self.receiver.wait(keys[winner], 4);
        assert_eq!(self.receiver.count(keys[declined]), 0);
        let id = &ids[declined];
        assert_eq!(self.state(id), "pending\t0");
        assert!(self.attempts(id).is_empty());
        for key in keys {
            self.receiver.release(key);
        }
        assert!(jobs[winner].wait(12, true).contains(r#""succeeded""#));
        self.captured(keys[winner], 1, &[]);
        self.captured(keys[declined], 0, &[]);
        self.update(id, "available_at=0");
        assert!(send(nodes[declined], id).contains(r#""succeeded""#));
        self.captured(keys[declined], 1, &[]);
    }
}
