//! 真实 Artisan 与独立短信 Worker。所有出站地址均为本机协议夹具。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/redis_service.rs"]
mod cache;
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "sms_delivery/local.rs"]
mod local;
#[path = "sms_delivery/markets.rs"]
mod markets;
#[path = "sms_delivery/provider.rs"]
mod provider;
#[path = "sms_delivery/recovery.rs"]
mod recovery;
#[path = "../../support/http_request.rs"]
pub mod request;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run};
use provider::Provider;
use serde_json::{Value, json};
use service::Service;
use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    path::PathBuf,
    process::Command,
};
use uuid::Uuid;
const NUMBER: &str = "+12025550123";
struct Host {
    root: Scratch,
    binary: PathBuf,
    db: db::Database,
    redis: Option<Service>,
    provider: Provider,
    backend: &'static str,
    store: &'static str,
}
#[derive(Clone)]
struct Artisan<'a> {
    host: &'a Host,
    vars: BTreeMap<String, String>,
}
impl Artisan<'_> {
    fn with(&self, settings: &[(&str, &str)]) -> Self {
        let mut next = self.clone();
        for &(k, v) in settings {
            next.vars.insert(k.to_owned(), v.to_owned());
        }
        next
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.host.binary);
        for (key, _) in env::vars_os() {
            if [
                "APP_", "CACHE_", "DB_", "REDIS_", "QUEUE_", "SMS_", "LOG_", "SESSION_",
            ]
            .iter()
            .any(|prefix| key.to_string_lossy().starts_with(prefix))
            {
                cmd.env_remove(key);
            }
        }
        let root = self.host.root.path();
        self.host.db.configure(&mut cmd);
        cmd.current_dir(root)
            .arg("artisan")
            .args(args)
            .env("APP_BASE_PATH", root)
            .env("APP_STORAGE_PATH", root.join("storage"))
            .env("APP_ENV", "local")
            .env(
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            )
            .env("SESSION_DRIVER", "array")
            .env("CACHE_STORE", self.host.store)
            .env("REDIS_HOST", "127.0.0.1")
            .env(
                "REDIS_PORT",
                self.host
                    .redis
                    .as_ref()
                    .map_or(1, |r| r.address(6379).port())
                    .to_string(),
            )
            .env("REDIS_DB", "0")
            .env(
                "SMS_ALPHA_URL",
                format!("{}/alpha", self.host.provider.endpoint),
            )
            .env(
                "SMS_BETA_URL",
                format!("{}/beta", self.host.provider.endpoint),
            )
            .envs(&self.vars);
        cmd
    }
    fn invoke(&self, args: &[&str], expected: Option<&str>) -> String {
        let mut cmd = self.command(args);
        let out = self.host.root.path().join("out");
        let err = self.host.root.path().join("err");
        cmd.stdout(fs::File::create(&out).unwrap())
            .stderr(fs::File::create(&err).unwrap());
        let status = run(&mut cmd, 45);
        let error = fs::read_to_string(err).unwrap();
        match expected {
            Some(reason) => assert!(
                !status.success() && error.contains(reason),
                "{args:?}: {status} {error}"
            ),
            None => assert!(status.success(), "{args:?}: {status} {error}"),
        }
        fs::read_to_string(out).unwrap()
    }
    fn run(&self, args: &[&str]) -> String {
        self.invoke(args, None)
    }
    fn fail(&self, args: &[&str], reason: &str) {
        self.invoke(args, Some(reason));
    }
    fn work(&self, tries: u8) {
        self.run(&[
            "queue:work",
            self.host.backend,
            "--once",
            &format!("--tries={tries}"),
        ]);
    }
}
fn redis_payload(r: &Service, queue: &str) -> Option<(String, Vec<String>)> {
    let keys = r.cli(
        "6379",
        &["--scan", "--pattern", &format!("*queues:{queue}")],
    );
    let mut lines = keys.lines();
    let key = lines.next()?;
    assert!(lines.next().is_none());
    let rows = r
        .cli("6379", &["LRANGE", key, "0", "-1"])
        .lines()
        .map(String::from)
        .collect();
    Some((key.into(), rows))
}
fn redacted(text: &str, secrets: &[&str]) {
    for s in secrets {
        assert!(!text.contains(s), "不应泄露测试凭据或正文");
    }
}
impl Host {
    fn queue(&self, queue: &str) -> Artisan<'_> {
        Artisan {
            host: self,
            vars: BTreeMap::new(),
        }
        .with(&[
            ("QUEUE_CONNECTION", self.backend),
            ("DB_QUEUE", queue),
            ("REDIS_QUEUE", queue),
        ])
    }
    fn wire(&self, queue: &str, secrets: &[&str]) -> Vec<Value> {
        let rows = if self.backend == "database" {
            self.db.column(&format!(
                "SELECT payload FROM jobs WHERE queue = '{queue}' ORDER BY id"
            ))
        } else {
            redis_payload(self.redis.as_ref().unwrap(), queue)
                .unwrap()
                .1
        };
        rows.into_iter()
            .map(|row| {
                redacted(&row, secrets);
                let envelope: Value = serde_json::from_str(&row).unwrap();
                if self.backend == "redis" {
                    serde_json::from_str(envelope["payload"].as_str().unwrap()).unwrap()
                } else {
                    envelope
                }
            })
            .collect()
    }
    fn payloads(&self, queue: &str, secrets: &[&str]) -> Vec<Value> {
        let mut ids = HashSet::new();
        self.wire(queue, secrets)
            .into_iter()
            .map(|mut job| {
                let mut payload = job["data"]["payload"]["message"].take();
                let value = payload["message"]
                    .as_object_mut()
                    .unwrap()
                    .remove("id")
                    .unwrap();
                let id = Uuid::parse_str(value.as_str().unwrap()).unwrap();
                assert_eq!(id.get_version_num(), 7);
                assert_eq!(id.get_variant(), uuid::Variant::RFC4122);
                assert_eq!(id.to_string(), value);
                assert!(ids.insert(id));
                payload
            })
            .collect()
    }
    fn failed(&self, queue: &str) -> Vec<String> {
        self.db.column(&format!(
            "SELECT uuid FROM failed_jobs WHERE queue = '{queue}'"
        ))
    }
    fn empty_queue(&self, q: &str) {
        if self.backend == "database" {
            assert_eq!(
                self.db
                    .column(&format!("SELECT COUNT(*) FROM jobs WHERE queue = '{q}'")),
                ["0"]
            );
        } else {
            assert!(
                self.redis
                    .as_ref()
                    .unwrap()
                    .cli("6379", &["--scan", "--pattern", &format!("*queues:{q}*")])
                    .trim()
                    .is_empty()
            );
        }
    }
    fn clear_queue(&self, q: &str) {
        self.empty_queue(q);
        if self.backend == "database" {
            for table in ["jobs", "failed_jobs"] {
                assert_eq!(
                    self.db.column(&format!("SELECT COUNT(*) FROM {table}")),
                    ["0"]
                );
            }
        }
    }
    fn primary(&self) {
        let p = &self.provider;
        let queue = format!("sms-demo-{}", self.backend);
        let alpha = "worker-alpha-secret";
        let beta = "worker-beta-secret";
        let dispatcher = "dispatcher-only-secret";
        let worker = self
            .queue(&queue)
            .with(&[("SMS_ALPHA_TOKEN", alpha), ("SMS_BETA_TOKEN", beta)]);
        let backup = worker.with(&[("SMS_DRIVER", "backup")]);
        let expect = |profile: &str, text: &str| {
            if profile == "primary" {
                p.expect("primary", json!({"to":NUMBER,"text":text}));
            } else {
                p.expect("backup", json!({"recipient":NUMBER,"message":text}));
            }
        };
        backup.run(&["sms:demo", NUMBER, "direct-default", "--now"]);
        expect("backup", "direct-default");
        backup.run(&[
            "sms:demo",
            NUMBER,
            "direct-explicit",
            "--profile",
            "primary",
            "--now",
        ]);
        expect("primary", "direct-explicit");
        let producer = worker.with(&[
            ("SMS_ALPHA_URL", "http://127.0.0.1:1/alpha"),
            ("SMS_BETA_URL", "http://127.0.0.1:1/beta"),
            ("SMS_ALPHA_TOKEN", dispatcher),
            ("SMS_BETA_TOKEN", dispatcher),
        ]);
        let cases = [
            ("primary", "default-primary", "primary"),
            ("backup", "default-changed-to-backup", "backup"),
            ("primary", "explicit-backup", "backup"),
            ("backup", "explicit-primary", "primary"),
        ];
        for (default, text, profile) in cases {
            let mut args = vec!["sms:demo", NUMBER, text];
            if profile != default {
                args.extend(["--profile", profile]);
            }
            assert!(
                producer
                    .with(&[("SMS_DRIVER", default)])
                    .run(&args)
                    .contains("Demo SMS dispatched.")
            );
        }
        p.empty();
        let deliveries = self.payloads(&queue, &[alpha, beta, dispatcher, "/alpha", "/beta"]);
        assert_eq!(deliveries.len(), cases.len());
        for (payload, (_, text, profile)) in deliveries.iter().zip(cases) {
            assert_eq!(
                *payload,
                json!({"profile":profile,"message":{"to":NUMBER,"content":text}})
            );
        }
        for (_, text, profile) in cases {
            worker
                .with(&[(
                    "SMS_DRIVER",
                    if profile == "primary" {
                        "backup"
                    } else {
                        "primary"
                    },
                )])
                .work(1);
            expect(profile, text);
        }
        p.empty();
        self.clear_queue(&queue);
    }
}
fn exercise(driver: &'static str, store: &'static str, only_db: bool) {
    let root = Scratch::new("delivery");
    let records = artifacts::build(&[
        "test",
        "--no-run",
        "--features",
        "sms,redis",
        "--test",
        "sms_worker_app",
    ]);
    let binary = artifacts::binary(&records, "sms_worker_app");
    let db = db::Database::new(driver, root.path());
    let redis = (!only_db).then(|| cache::redis8(20));
    let mut host = Host {
        root,
        binary,
        db,
        redis,
        provider: Provider::start(),
        backend: "database",
        store,
    };
    host.queue("sms-migrate").run(&["migrate", "--force"]);
    let sql = if driver == "sqlite" {
        "SELECT COUNT(*) FROM sqlite_master WHERE name = 'sms_deliveries'"
    } else {
        "SELECT COUNT(*) FROM information_schema.tables WHERE table_name = 'sms_deliveries'"
    };
    assert_eq!(host.db.column(sql), ["0"]);
    host.primary();
    host.unsupported();
    if !only_db {
        host.backend = "redis";
        host.primary();
        for b in ["database", "redis"] {
            host.backend = b;
            host.aliyun();
            host.local();
            host.named();
            host.log();
        }
    }
    for b in ["database", "redis"] {
        if only_db && b == "redis" {
            continue;
        }
        host.backend = b;
        host.hardened();
        host.crash();
        host.vonage();
        host.missing();
    }
    if !only_db && store != "redis" {
        host.promotion();
    }
    assert!(
        !host
            .root
            .path()
            .join("storage/framework/sms-deliveries")
            .exists()
    );
    if driver == "sqlite" {
        use std::io::Read;
        let mut buf = [0; 100];
        fs::File::open(host.root.path().join("db.sqlite"))
            .unwrap()
            .read_exact(&mut buf)
            .unwrap();
        let v = u32::from_be_bytes(buf[96..100].try_into().unwrap());
        assert!(v >= 3_054_001, "{v}");
    }
}
#[test]
fn sqlite() {
    exercise("sqlite", "file", false);
}
#[test]
fn no_redis() {
    exercise("sqlite", "file", true);
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || exercise("mysql", "redis", false));
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || {
        exercise("pgsql", "database", false)
    });
}
