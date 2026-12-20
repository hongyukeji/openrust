//! 对同一个公开短信工厂，检查派发端与独立 Worker 分别解析配置。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/redis_service.rs"]
mod cache;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/http_fixture.rs"]
mod fixture;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run};
use fixture::{Fixture, Reply, Request};
use serde_json::{Value, json};
use service::Service;
use std::{collections::HashSet, env, fs, path::PathBuf, process::Command};
use uuid::Uuid;

const NUMBER: &str = "+12025550123";
const ALPHA: &str = "worker-alpha-secret";
const BETA: &str = "worker-beta-secret";
const DISPATCH: &str = "dispatcher-only-secret";
const CASES: [(&str, &str, &str); 4] = [
    ("primary", "default-primary", "primary"),
    ("backup", "default-changed-to-backup", "backup"),
    ("primary", "explicit-backup", "backup"),
    ("backup", "explicit-primary", "primary"),
];

struct App {
    dir: Scratch,
    binary: PathBuf,
    db: db::Database,
    redis: Service,
    server: Fixture,
}
impl App {
    fn new(driver: &'static str) -> Self {
        let dir = Scratch::new("sms-queue");
        let records = artifacts::build(&[
            "test",
            "--no-run",
            "--features",
            "sms,redis",
            "--test",
            "sms_worker_app",
        ]);
        let binary = artifacts::binary(&records, "sms_worker_app");
        let db = db::Database::new(driver, dir.path());
        Self {
            dir,
            binary,
            db,
            redis: cache::redis8(20),
            server: Fixture::new(),
        }
    }
    fn artisan(
        &self,
        backend: &str,
        driver: &str,
        args: &[&str],
        expected: Option<(&str, &str)>,
    ) -> String {
        let dispatch = expected.is_none() && args[0] == "sms:demo";
        let out = self.dir.path().join("stdout");
        let cache = match self.db.driver {
            "sqlite" => "file",
            "pgsql" => "database",
            "mysql" => "redis",
            _ => unreachable!(),
        };
        let mut cmd = Command::new(&self.binary);
        for (name, _) in env::vars_os() {
            if [
                "APP_", "SMS_", "QUEUE_", "CACHE_", "DB_", "REDIS_", "SESSION_",
            ]
            .iter()
            .any(|s| name.to_string_lossy().starts_with(s))
            {
                cmd.env_remove(name);
            }
        }
        self.db.configure(&mut cmd);
        let url = if dispatch {
            "http://127.0.0.1:1".to_owned()
        } else {
            self.server.url()
        };
        let queue = format!("sms-demo-{backend}");
        cmd.current_dir(self.dir.path())
            .arg("artisan")
            .args(args)
            .env("APP_BASE_PATH", self.dir.path())
            .env("APP_ENV", "testing")
            .env(
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            )
            .env("CACHE_STORE", cache)
            .env("SESSION_DRIVER", "array")
            .env("REDIS_HOST", "127.0.0.1")
            .env("REDIS_PORT", self.redis.address(6379).port().to_string())
            .env("REDIS_DB", "0")
            .env("DB_QUEUE", &queue)
            .env("REDIS_QUEUE", &queue)
            .env("QUEUE_CONNECTION", backend)
            .env("SMS_ALPHA_URL", format!("{url}/alpha"))
            .env("SMS_BETA_URL", format!("{url}/beta"))
            .env("SMS_ALPHA_TOKEN", if dispatch { DISPATCH } else { ALPHA })
            .env("SMS_BETA_TOKEN", if dispatch { DISPATCH } else { BETA })
            .env("SMS_DRIVER", driver)
            .stdout(fs::File::create(&out).unwrap());
        if let Some((message, profile)) = expected {
            let (_, calls) = self
                .server
                .exchange(&[Reply::json(json!({"accepted":true}))], || {
                    assert!(run(&mut cmd, 45).success())
                });
            verify(&calls[0], message, profile);
        } else {
            self.server
                .exchange(&[], || assert!(run(&mut cmd, 45).success()));
        }
        fs::read_to_string(out).unwrap()
    }
    fn payloads(&self, backend: &str) -> Vec<Value> {
        let queue = format!("sms-demo-{backend}");
        let lines = if backend == "database" {
            self.db.column(&format!(
                "SELECT payload FROM jobs WHERE queue = '{queue}' ORDER BY id"
            ))
        } else {
            let keys = self.redis.cli(
                "6379",
                &["--scan", "--pattern", &format!("*queues:{queue}")],
            );
            assert_eq!(keys.lines().count(), 1);
            self.redis
                .cli("6379", &["LRANGE", &keys, "0", "-1"])
                .lines()
                .map(str::to_owned)
                .collect()
        };
        lines
            .into_iter()
            .map(|line| {
                for secret in [ALPHA, BETA, DISPATCH, "/alpha", "/beta"] {
                    assert!(!line.contains(secret));
                }
                let mut job: Value = serde_json::from_str(&line).unwrap();
                if backend == "redis" {
                    job = serde_json::from_str(job["payload"].as_str().unwrap()).unwrap();
                }
                job["data"]["payload"]["message"].clone()
            })
            .collect()
    }
    fn check(&self, backend: &str) {
        if backend == "database" {
            self.artisan(backend, "primary", &["migrate", "--force"], None);
            let sql = if self.db.driver == "sqlite" {
                "SELECT COUNT(*) FROM sqlite_master WHERE name='sms_deliveries'"
            } else {
                "SELECT COUNT(*) FROM information_schema.tables WHERE table_name='sms_deliveries'"
            };
            assert_eq!(self.db.column(sql), ["0"]);
        }
        self.artisan(
            backend,
            "backup",
            &["sms:demo", NUMBER, "direct-default", "--now"],
            Some(("direct-default", "backup")),
        );
        self.artisan(
            backend,
            "backup",
            &[
                "sms:demo",
                NUMBER,
                "direct-explicit",
                "--profile",
                "primary",
                "--now",
            ],
            Some(("direct-explicit", "primary")),
        );
        for (default, message, profile) in CASES {
            let mut args = vec!["sms:demo", NUMBER, message];
            if profile != default {
                args.extend(["--profile", profile]);
            }
            let stdout = self.artisan(backend, default, &args, None);
            assert!(stdout.contains("Demo SMS dispatched."), "{stdout}");
        }
        let jobs = self.payloads(backend);
        assert_eq!(jobs.len(), CASES.len());
        let mut ids = HashSet::new();
        for (job, (_, message, profile)) in jobs.iter().zip(CASES) {
            let id = job["message"]["id"].as_str().unwrap();
            let uuid = Uuid::parse_str(id).unwrap();
            assert_eq!(uuid.get_version_num(), 7);
            assert_eq!(uuid.get_variant(), uuid::Variant::RFC4122);
            assert!(ids.insert(uuid));
            assert_eq!(
                *job,
                json!({"profile":profile,"message":{"id":id,"to":NUMBER,"content":message}})
            );
        }
        for (_, message, profile) in CASES {
            let other = if profile == "primary" {
                "backup"
            } else {
                "primary"
            };
            self.artisan(
                backend,
                other,
                &["queue:work", backend, "--once", "--tries=1"],
                Some((message, profile)),
            );
        }
        if backend == "database" {
            for table in ["jobs", "failed_jobs"] {
                assert_eq!(
                    self.db.column(&format!("SELECT COUNT(*) FROM {table}")),
                    ["0"]
                );
            }
        } else {
            assert!(
                self.redis
                    .cli("6379", &["--scan", "--pattern", "*queues:sms-demo-redis*"])
                    .is_empty()
            );
        }
    }
}

fn verify(req: &Request, message: &str, profile: &str) {
    assert_eq!(req.method, "POST");
    assert!((1..=16384).contains(&req.body.len()));
    let (path, auth, data) = match profile {
        "primary" => (
            "/alpha",
            "Bearer worker-alpha-secret",
            json!({"to":NUMBER,"text":message}),
        ),
        "backup" => (
            "/beta",
            "Basic ZGVtbzp3b3JrZXItYmV0YS1zZWNyZXQ=",
            json!({"recipient":NUMBER,"message":message}),
        ),
        _ => unreachable!(),
    };
    assert_eq!(req.uri, path);
    assert_eq!(req.header("authorization"), Some(auth));
    assert_eq!(serde_json::from_slice::<Value>(&req.body).unwrap(), data);
}
fn exercise(driver: &'static str) {
    let app = App::new(driver);
    for backend in ["database", "redis"] {
        app.check(backend);
    }
}
#[test]
fn sqlite() {
    exercise("sqlite");
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || exercise("mysql"));
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || exercise("pgsql"));
}
