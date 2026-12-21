use super::{Artisan, Host, Service, child, redacted, redis_payload, service};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    fs,
    process::Child,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

struct Worker(Child);
impl Drop for Worker {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn until(seconds: u64, mut ok: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    while !ok() {
        assert!(Instant::now() < deadline, "超时");
        thread::sleep(Duration::from_millis(20));
    }
}
const MOBILE: &str = "+8613800138000";
const KEY: &str = "shared-worker-secret";
impl Host {
    fn state(&self, id: &str) -> Value {
        serde_json::from_str(
            &self
                .queue("sms-state")
                .run(&["sms:test-state", &format!("sms:delivery:{id}")]),
        )
        .unwrap()
    }
    fn options(&self, queue: &str) -> Artisan<'_> {
        self.queue(queue).with(&[
            ("QUEUE_FAILED_DRIVER", "database-uuids"),
            ("SMS_DRIVER", "smsbao"),
            ("SMS_SMSBAO_ENDPOINT", &self.provider.endpoint),
            ("SMS_SMSBAO_USERNAME", "shared-user"),
            ("SMS_SMSBAO_API_KEY", KEY),
        ])
    }
    fn ticket(&self, q: &str) -> (Value, String) {
        let mut jobs = self.wire(q, &[]);
        assert_eq!(jobs.len(), 1);
        let job = jobs.pop().unwrap();
        let id = job["data"]["payload"]["ticket"]["id"]
            .as_str()
            .unwrap()
            .to_owned();
        (job, id)
    }
    fn assert_failed_ticket(&self, uuid: &str, id: &str) {
        let uuid = Uuid::parse_str(uuid).unwrap();
        let rows = self.db.column(&format!(
            "SELECT payload FROM failed_jobs WHERE uuid = '{uuid}'"
        ));
        assert_eq!(rows.len(), 1);
        assert_eq!(
            serde_json::from_str::<Value>(&rows[0]).unwrap()["data"]["payload"]["ticket"]["id"],
            id
        );
    }
    fn concurrent(&self, env: &Artisan<'_>, mut job: Value, id: &str) {
        let queue = format!("sms-concurrent-{}", self.backend);
        let uuid = Uuid::new_v4().to_string();
        job["uuid"] = json!(uuid);
        let wire = job.to_string().replace('\'', "''");
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        self.db.fixture_write(&format!("INSERT INTO jobs (queue, payload, attempts, available_at, created_at) VALUES ('{queue}', '{wire}', 0, {now}, {now})"));
        env.with(&[("DB_QUEUE", &queue)])
            .run(&["queue:work", "database", "--once", "--tries=3"]);
        self.assert_failed_ticket(&uuid, id);
        self.provider.empty();
    }
    pub fn missing(&self) {
        let q = format!("sms-missing-{}", self.backend);
        let env = self.queue(&q).with(&[
            ("QUEUE_FAILED_DRIVER", "database-uuids"),
            ("SMS_DRIVER", "primary"),
            ("SMS_ALPHA_TOKEN", "worker-alpha-secret"),
        ]);
        env.run(&["sms:demo", super::NUMBER, "missing-durable-delivery"]);
        let (job, id) = self.ticket(&q);
        let uuid = job["uuid"].as_str().unwrap();
        env.run(&["cache:forget", &format!("sms:delivery:{id}"), self.store]);
        env.work(3);
        env.run(&["queue:retry", uuid]);
        env.work(3);
        self.provider.empty();
        assert!(self.state(&id).is_null());
        self.assert_failed_ticket(uuid, &id);
    }
    pub fn unsupported(&self) {
        self.queue("sms-unsupported-cache")
            .with(&[
                ("SMS_DELIVERY_STORE", "array"),
                ("SMS_DRIVER", "primary"),
                ("SMS_ALPHA_TOKEN", "worker-alpha-secret"),
            ])
            .fail(
                &["sms:demo", super::NUMBER, "unsupported-cache"],
                "不支持所需的原子更新",
            );
        assert_eq!(
            self.db
                .column("SELECT COUNT(*) FROM jobs WHERE queue = 'sms-unsupported-cache'"),
            ["0"]
        );
        self.provider.empty();
    }
    pub fn hardened(&self) {
        let q = format!("sms-hardened-{}", self.backend);
        let env = self.options(&q).with(&[
            (
                "APP_KEY",
                &format!("base64:{}", STANDARD.encode([b'x'; 32])),
            ),
            ("SMS_TEST_ENCRYPT", "1"),
            ("LOG_CHANNEL", "single"),
            ("LOG_LEVEL", "info"),
        ]);
        let limited = format!("rate-limited-{}", self.backend);
        let msgs = [
            "delivered-private-content",
            "dropped-after-acceptance",
            &limited,
        ];
        let secrets = [MOBILE, msgs[0], msgs[1], msgs[2], KEY];
        env.run(&[
            "sms:demo",
            MOBILE,
            &json!({"message":msgs[0]}).to_string(),
            "--template",
            "security_notice",
            "--named-template",
        ]);
        for text in &msgs[1..] {
            env.run(&["sms:demo", MOBILE, text]);
        }
        let jobs = self.wire(&q, &secrets);
        assert_eq!(jobs.len(), 3);
        for job in jobs {
            assert!(
                !job["data"]["encrypted_delivery"]
                    .as_str()
                    .unwrap()
                    .is_empty()
            );
        }
        let path = self.root.path().join("storage/logs/app.log");
        let before = fs::metadata(&path).map_or(0, |m| m.len() as usize);
        env.with(&[("SMS_TEST_LISTENER_FAIL", "1")]).run(&[
            "queue:work",
            self.backend,
            "--stop-when-empty",
            "--tries=3",
        ]);
        let logs = fs::read_to_string(path).unwrap();
        let events: Vec<_> = logs[before..]
            .lines()
            .filter(|l| {
                l.contains("The SMS ")
                    && (l.contains("accepted the submission") || l.contains("listener failed"))
            })
            .collect();
        assert_eq!(
            events
                .iter()
                .map(|l| l.contains("accepted the submission"))
                .collect::<Vec<_>>(),
            [true, false]
        );
        redacted(&events.join("\n"), &secrets);
        for content in msgs {
            assert_eq!(self.provider.take().1["c"], content);
        }
        self.provider.empty();
        let failures = self
            .db
            .column(&format!(
                "SELECT payload FROM failed_jobs WHERE queue = '{q}'"
            ))
            .join("\n");
        assert_eq!(failures.matches("encrypted_delivery").count(), 2);
        redacted(&failures, &secrets);
    }
    pub fn crash(&self) {
        let p = &self.provider;
        for (point, status) in [
            ("before-request", "submitting"),
            ("before-receipt", "submitting"),
            ("after-receipt", "accepted"),
        ] {
            let q = format!("sms-crash-{point}-{}", self.backend);
            let content = format!("crash-{point}-{}", self.backend);
            let marker = self.root.path().join(&q);
            let path = marker.to_str().unwrap();
            let env = self.options(&q).with(&[
                ("DB_QUEUE_RETRY_AFTER", "2"),
                ("REDIS_QUEUE_RETRY_AFTER", "2"),
            ]);
            env.run(&["sms:demo", MOBILE, &content]);
            let (job, id) = self.ticket(&q);
            let uuid = job["uuid"].as_str().unwrap().to_owned();
            assert!(self.state(&uuid).is_null());
            assert_eq!(self.state(&id)["status"], "ready");
            let work = [
                "queue:work",
                self.backend,
                "--once",
                "--timeout=0",
                "--tries=3",
            ];
            let mut cmd = env.command(&work);
            match point {
                "before-request" => {
                    cmd.env("SMS_TEST_BEFORE_REQUEST", path);
                }
                "after-receipt" => {
                    cmd.env("SMS_TEST_CRASH_READY", path);
                }
                _ => {}
            }
            let mut process = Worker(cmd.spawn().unwrap());
            if point != "before-request" {
                assert_eq!(p.take().1["c"], content);
            }
            if point != "before-receipt" {
                until(12, || {
                    assert!(process.0.try_wait().unwrap().is_none());
                    marker.exists()
                });
            }
            let saved = self.state(&id);
            assert_eq!(saved["status"], status);
            redacted(&saved.to_string(), &[KEY, &content, "13800138000"]);
            if point == "after-receipt" {
                assert_eq!(saved["submission"]["provider"], "smsbao");
            }
            if point == "before-receipt" {
                self.concurrent(&env, job, &id);
            }
            process.0.kill().unwrap();
            let exit = child::wait(&mut process.0, 5);
            assert!(!exit.success());
            #[cfg(unix)]
            assert_eq!(
                std::os::unix::process::ExitStatusExt::signal(&exit),
                Some(9)
            );
            if point == "before-receipt" {
                p.release();
            }
            thread::sleep(Duration::from_secs(3));
            env.run(&work);
            p.empty();
            if point == "after-receipt" {
                assert!(self.failed(&q).is_empty());
            } else {
                assert_eq!(self.failed(&q), [uuid.as_str()]);
                env.run(&["queue:retry", &uuid]);
                env.run(&work);
                p.empty();
                assert_eq!(self.failed(&q).len(), 1);
            }
            assert_eq!(self.state(&id)["status"], status);
            assert!(self.state(&uuid).is_null());
            self.empty_queue(&q);
        }
    }
    pub fn promotion(&self) {
        assert_eq!(self.backend, "redis");
        assert_ne!(self.store, "redis");
        let master = self.redis.as_ref().unwrap();
        let ip = service::inspect(master.id(), "NetworkSettings.Networks.bridge.IPAddress");
        let ip = ip.as_str().unwrap();
        ip.parse::<std::net::Ipv4Addr>().unwrap();
        let replica = Service::start(
            "redis:8",
            &[6379],
            &["redis-server", "--replicaof", ip, "6379"],
        );
        let cli = |args: &[&str]| replica.cli("6379", args).trim().to_string();
        until(20, || {
            cli(&["INFO", "replication"]).contains("master_link_status:up")
        });
        let q = "sms-redis-promotion";
        let config = self.options(q);
        let work = ["queue:work", "redis", "--once", "--timeout=0"];
        let text = "crash-before-receipt-redis-promotion";
        config.run(&["sms:demo", MOBILE, text]);
        let (key, wire) = redis_payload(master, q).unwrap();
        let (job, ticket) = self.ticket(q);
        let uuid = job["uuid"].as_str().unwrap();
        until(10, || {
            redis_payload(&replica, q).is_some_and(|(k, rows)| rows == wire && k == key)
        });
        // 将副本固定在领取之前的队列快照，旧主上保留正在发送的进程。
        assert_eq!(cli(&["REPLICAOF", ip, "1"]), "OK");
        let mut old = Worker(config.command(&work).spawn().unwrap());
        assert_eq!(self.provider.take().1["c"], text);
        assert_eq!(self.state(&ticket)["status"], "submitting");
        assert_eq!(cli(&["REPLICAOF", "NO", "ONE"]), "OK");
        assert_eq!(redis_payload(&replica, q).unwrap().1, wire);
        let promoted = config.with(&[("REDIS_PORT", &replica.address(6379).port().to_string())]);
        promoted.run(&work);
        promoted.run(&["queue:retry", uuid]);
        promoted.run(&work);
        assert!(old.0.try_wait().unwrap().is_none());
        self.provider.empty();
        self.provider.release();
        assert!(child::wait(&mut old.0, 12).success());
        assert_eq!(self.state(&ticket)["status"], "accepted");
        promoted.run(&["queue:retry", uuid]);
        promoted.run(&work);
        self.provider.empty();
        // 仅清空本用例刚创建的独占副本，再恢复领取前导出的任务。
        assert_eq!(cli(&["FLUSHDB", "SYNC"]), "OK");
        assert_eq!(cli(&["DBSIZE"]), "0");
        assert_eq!(cli(&["RPUSH", &key, &wire[0]]), "1");
        promoted.run(&work);
        self.provider.empty();
        assert_eq!(cli(&["LLEN", &key]), "0");
    }
}
