//! 模拟调度后消息丢失、过期租约竞争与重复消费，使用真实 Scheduler 和独立 Worker。
use super::{Node, binary, cache, db, http, service::Service};
use acceptance::{Scratch, run};
use serde_json::{Value, json};
use std::{fs, process::Command, thread, time::Duration};

const QUEUE: &str = "moderation-recovery";
const REVIEW: &str = "drivers:moderation-review";
struct Recovery<'a> {
    node: Node<'a>,
    redis: Option<&'a Service>,
}
impl Recovery<'_> {
    fn backend(&self) -> &'static str {
        if self.redis.is_some() {
            "redis"
        } else {
            "database"
        }
    }
    fn command(&self) -> Command {
        let mut cmd = self.node.command();
        cmd.env("QUEUE_CONNECTION", self.backend())
            .env(
                "MODERATION_CREDENTIAL_DIRECTORY",
                self.node.dir.join("unused-credentials"),
            )
            .env("MODERATION_FIXTURE_SIGHTENGINE_VIDEO", "http://127.0.0.1:1")
            .env("MODERATION_FIXTURE_PIN_ENDPOINT", "http://127.0.0.1:1")
            .env("MODERATION_FIXTURE_QUERY_EXTERNAL", "1")
            .env("MODERATION_FIXTURE_RECOVERY_QUEUE", self.backend())
            .env("MODERATION_FIXTURE_QUERY_INTERVAL", "20");
        if let Some(redis) = self.redis {
            cmd.env("REDIS_URL", format!("redis://{}", redis.address(6379)))
                .env_remove("REDIS_PASSWORD")
                .env_remove("REDIS_USERNAME");
        }
        cmd
    }
    fn cli(&self, words: &[&str], success: bool) -> String {
        // 补派时两个独立 Artisan 同时运行，输出和错误流必须分开记录。
        let tmp = Scratch::new("moderation-artisan");
        let out = tmp.path().join("stdout");
        let err = tmp.path().join("stderr");
        let status = run(
            self.command()
                .arg("artisan")
                .args(words)
                .stdout(fs::File::create(&out).unwrap())
                .stderr(fs::File::create(&err).unwrap()),
            35,
        );
        let result = fs::read_to_string(out).unwrap();
        assert_eq!(
            status.success(),
            success,
            "{words:?} {result} {}",
            fs::read_to_string(err).unwrap()
        );
        result
    }
    fn json(&self, words: &[&str]) -> Value {
        serde_json::from_str(&self.cli(words, true)).unwrap()
    }
    fn find(&self, r: &Value, tenant: &str) -> Value {
        self.json(&[REVIEW, "find", "app", tenant, id(&r["id"])])
    }
    fn consume(&self) {
        self.cli(
            &[
                "queue:work",
                self.backend(),
                &format!("--queue={QUEUE}"),
                "--once",
            ],
            true,
        );
    }
    fn recover(&self) -> u64 {
        self.json(&[
            "moderation:recover",
            "app",
            "tenant",
            &format!("--database={}", self.node.db.driver),
            &format!("--connection={}", self.backend()),
            &format!("--queue={QUEUE}"),
            "--limit=1",
        ])["dispatched"]
            .as_u64()
            .unwrap()
    }
    fn request(&self, intent: &str) -> Value {
        let r = http::request(
            self.node.addr,
            "POST",
            "/api/drivers/moderation/sightengine-video",
            "application/json",
            [
                ("X-Fixture-Review-Intent", intent),
                ("X-Fixture-Version", "revision-2"),
            ],
            "",
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(r.status(), 200, "{}", r.body);
        serde_json::from_str(&r.body).unwrap()
    }
    fn key(redis: &Service) -> Option<String> {
        let keys = redis.cli(
            "6379",
            &["--scan", "--pattern", &format!("*queues:{QUEUE}")],
        );
        assert!(keys.lines().count() <= 1);
        keys.lines().next().map(String::from)
    }
    fn raw(&self) -> Vec<String> {
        if let Some(redis) = self.redis {
            Self::key(redis)
                .map(|key| {
                    redis
                        .cli("6379", &["LRANGE", &key, "0", "-1"])
                        .lines()
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default()
        } else {
            self.node.db.column(&format!(
                "SELECT payload FROM jobs WHERE queue = '{QUEUE}' ORDER BY id"
            ))
        }
    }
    fn only_job(&self) -> Value {
        let raw = self.raw();
        assert_eq!(raw.len(), 1);
        let job: Value = serde_json::from_str(&raw[0]).unwrap();
        if self.redis.is_some() {
            serde_json::from_str(job["payload"].as_str().unwrap()).unwrap()
        } else {
            job
        }
    }
    fn lose_message(&self) {
        if let Some(redis) = self.redis {
            assert_eq!(redis.cli("6379", &["DEL", &Self::key(redis).unwrap()]), "1");
        } else {
            self.node
                .db
                .fixture_write(&format!("DELETE FROM jobs WHERE queue = '{QUEUE}'"))
        }
    }
    fn duplicate(&self) {
        if let Some(redis) = self.redis {
            assert_eq!(
                redis.cli(
                    "6379",
                    &["RPUSH", &Self::key(redis).unwrap(), &self.raw()[0]]
                ),
                "2"
            );
        } else {
            self.node.db.fixture_write(&format!("INSERT INTO jobs(queue, payload, attempts, reserved_at, available_at, created_at) SELECT queue, payload, 0, NULL, available_at, created_at FROM jobs WHERE queue = '{QUEUE}'"));
        }
        assert_eq!(self.raw().len(), 2);
    }
    fn verify(&self) {
        for args in [
            &["migrate", "--force"][..],
            &["config:cache"],
            &["route:cache"],
        ] {
            self.cli(args, true);
        }
        self.cli(&["moderation:recover", "app", "tenant", "--limit=0"], false);
        let (review, deferred) = {
            let _server = http::Server::launch(self.command().env("WEBHOOK_HTTP", "1"));
            (self.request("recover-first"), self.request("recover-later"))
        };
        let other = self.json(&[
            REVIEW,
            "stage",
            "app",
            "other",
            "recover-first",
            "revision-2",
        ]);
        let deadline = review["deadline_at"].as_i64().unwrap();
        let check = id(&review["check_id"]);
        let db = self.node.db;
        db.fixture_write(&format!(
            "UPDATE moderation_reviews SET deadline_at = {} WHERE id = '{}'",
            deadline + 30,
            id(&deferred["id"])
        ));
        assert!(self.raw().is_empty());
        self.cli(&["schedule:run"], true);
        let first = self.only_job();
        assert_eq!(first["name"], "moderation.video.recover");
        assert_eq!(
            first["data"],
            json!({"application":"app","tenant":"tenant","database":db.driver,"review":review["id"],"version":1})
        );
        assert!(!first.to_string().contains("revision-2"));
        assert_eq!(self.find(&deferred, "tenant")["state"], "Pending");
        db.fixture_write(&format!(
            "UPDATE moderation_checks SET available_at = {} WHERE id = '{}'",
            deadline + 60,
            id(&deferred["check_id"])
        ));
        self.lose_message();
        assert!(self.raw().is_empty());
        assert_eq!(self.recover(), 0);
        db.fixture_write(&format!(
            "UPDATE moderation_checks SET dispatch_lease_until = 1 WHERE id = '{check}'"
        ));
        let mut counts = thread::scope(|s| {
            let one = s.spawn(|| self.recover());
            let two = s.spawn(|| self.recover());
            [one.join().unwrap(), two.join().unwrap()]
        });
        counts.sort();
        assert_eq!(counts, [0, 1]);
        let again = self.only_job();
        assert_ne!(
            first["uuid"].as_str().unwrap(),
            again["uuid"].as_str().unwrap()
        );
        assert_eq!(first["data"], again["data"]);
        self.duplicate();
        self.consume();
        let submitted = self.find(&review, "tenant");
        assert_eq!(submitted["version"], 3);
        assert_eq!(
            submitted["submission"],
            json!({"state":"Submitted","task":"original:revision-2"})
        );
        self.consume();
        assert_eq!(self.find(&review, "tenant"), submitted);
        assert!(self.raw().is_empty());
        assert_eq!(self.recover(), 0);
        db.fixture_write(&format!(
            "UPDATE moderation_checks SET available_at = 1 WHERE id = '{check}'"
        ));
        self.cli(&["schedule:run"], true);
        assert_eq!(self.only_job()["data"]["version"], 3);
        self.consume();
        let checked = self.find(&review, "tenant");
        assert_eq!(checked["state"], "Succeeded");
        assert_eq!(checked["decision"], "allow");
        assert_eq!(checked["query_attempts"], 1);
        assert_eq!(checked["version"], 5);
        assert!(self.raw().is_empty());
        assert_eq!(self.recover(), 0);
        assert_eq!(self.find(&other, "other")["state"], "Pending");
        assert_eq!(self.find(&other, "tenant"), Value::Null);
        assert_eq!(db.column("SELECT COUNT(*) FROM failed_jobs"), ["0"]);
    }
}
fn id(v: &Value) -> &str {
    let value = v.as_str().unwrap();
    assert!(
        !value.is_empty()
            && value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    );
    value
}
fn check(driver: &'static str, with_redis: bool) {
    let binary = binary();
    let tmp = Scratch::new("moderation-recovery");
    let db = db::Database::new(driver, tmp.path());
    let node = Node::new(&binary, &db, tmp.path().join("app"));
    let redis = with_redis.then(|| cache::redis8(15));
    Recovery {
        node,
        redis: redis.as_ref(),
    }
    .verify()
}
#[test]
fn sqlite() {
    check("sqlite", false)
}
#[test]
fn sqlite_redis() {
    check("sqlite", true)
}
#[test]
fn mysql() {
    db::isolated("recovery::mysql", "mysql", || check("mysql", false))
}
#[test]
fn mysql_redis() {
    db::isolated("recovery::mysql_redis", "mysql", || check("mysql", true))
}
#[test]
fn postgres() {
    db::isolated("recovery::postgres", "postgres", || check("pgsql", false))
}
#[test]
fn postgres_redis() {
    db::isolated("recovery::postgres_redis", "postgres", || {
        check("pgsql", true)
    })
}
