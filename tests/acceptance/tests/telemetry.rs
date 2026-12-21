//! 使用真实服务、独立 Artisan 和 Worker，按 OTLP 线协议验证链路、指标、日志和隐私。
#[path = "telemetry/admin.rs"]
mod admin;
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/redis_service.rs"]
mod cache;
#[path = "../../support/child.rs"]
mod child;
#[path = "telemetry/collector.rs"]
mod collector;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "telemetry/jobs.rs"]
mod jobs;
#[path = "telemetry/process.rs"]
mod process;
#[path = "telemetry/records.rs"]
mod records;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
mod site;
#[path = "telemetry/web.rs"]
mod web;
#[path = "../../support/http_request.rs"]
mod wire;

use acceptance::{Scratch, run};
use collector::Collector;
use service::Service;
use std::{
    env, fs,
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

struct Bean(Child);
impl Drop for Bean {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
struct App {
    root: Scratch,
    binary: PathBuf,
    db: db::Database,
    queue: &'static str,
    collector: Collector,
    other: Collector,
    vars: Vec<(&'static str, String)>,
}
impl App {
    fn command(&self, enabled: bool) -> Command {
        let mut cmd = Command::new(&self.binary);
        for (key, _) in env::vars_os() {
            if [
                "NEW_RELIC_",
                "OTEL_",
                "DB_",
                "APP_",
                "QUEUE_",
                "AWS_",
                "SQS_",
                "REDIS_",
                "BEANSTALKD_",
                "TRACEPARENT",
                "TRACESTATE",
            ]
            .iter()
            .any(|prefix| key.to_string_lossy().starts_with(prefix))
            {
                cmd.env_remove(key);
            }
        }
        self.db.configure(&mut cmd);
        let root = self.root.path();
        let origin = &self.collector.origin;
        cmd.current_dir(root)
            .env("TMPDIR", root)
            .env("APP_BASE_PATH", root)
            .env("APP_CONFIG_CACHE", root.join("configuration.json"))
            .envs([
                ("APP_ENV", "testing"),
                ("APP_DEBUG", "false"),
                ("APP_DISABLED_RUNNERS", "queue,schedule"),
                ("CACHE_STORE", "file"),
                ("SESSION_DRIVER", "array"),
                ("QUEUE_CONNECTION", self.queue),
                ("NEW_RELIC_TEST_QUEUE", self.queue),
                ("APP_NAME", "acceptance-app"),
                ("NEW_RELIC_LICENSE_KEY", "private-license"),
                (
                    "OTEL_EXPORTER_OTLP_HEADERS",
                    "x-private=private-otel-header,api-key=private-otel-header",
                ),
            ])
            .env(
                "NEW_RELIC_TEST_ALLOWED_UPSTREAM",
                format!("{origin}/private-url-id?token=private-query"),
            )
            .env(
                "NEW_RELIC_TEST_OTHER_UPSTREAM",
                format!("{}/private-url-id", self.other.origin),
            )
            .env(
                "NEW_RELIC_TEST_REDIRECT_UPSTREAM",
                format!("{origin}/redirect"),
            )
            .env("NEW_RELIC_TEST_BODY_UPSTREAM", &self.other.origin)
            .env("NEW_RELIC_PROPAGATE_ORIGINS", origin)
            .env("NEW_RELIC_COLLECTOR_ENDPOINT", origin);
        for (k, v) in &self.vars {
            cmd.env(k, v);
        }
        if enabled {
            cmd.envs([
                ("NEW_RELIC_ENABLED", "true"),
                ("NEW_RELIC_LOGS_ENABLED", "true"),
                ("NEW_RELIC_EXCEPTION_STACKTRACE", "true"),
            ]);
        }
        cmd
    }
    fn invoke(&self, cmd: &mut Command, args: &[&str], code: i32) -> (String, String) {
        let temp = Scratch::new("otlp-cli");
        let stdout = temp.path().join("out");
        let stderr = temp.path().join("err");
        cmd.arg("artisan")
            .args(args)
            .stdout(fs::File::create_new(&stdout).unwrap())
            .stderr(fs::File::create_new(&stderr).unwrap());
        let result = run(cmd, 25);
        let out = fs::read_to_string(stdout).unwrap();
        let err = fs::read_to_string(stderr).unwrap();
        assert!(!out.contains("private-license") && !err.contains("private-license"));
        assert_eq!(result.code(), Some(code), "{args:?} {out} {err}");
        (out, err)
    }
    fn cli(&self, enabled: bool, vars: &[(&str, &str)], args: &[&str], code: i32) -> String {
        self.invoke(self.command(enabled).envs(vars.iter().copied()), args, code)
            .0
    }
    fn check(&self) {
        self.cli(false, &[], &["telemetry:probe"], 0);
        assert_eq!(self.collector.len(), 0);
        for args in [
            &["migrate", "--force"][..],
            &["telemetry:enqueue"],
            &["telemetry:enqueue", "--fail"],
        ] {
            self.cli(false, &[], args, 0);
        }
        let lifecycle = self.db.driver == "sqlite" && self.queue == "database";
        web::web(self);
        jobs::scheduled(self);
        process::artisan(self);
        if lifecycle {
            process::overload(self);
        }
        process::worker(self);
        if lifecycle {
            jobs::outcomes(self);
            process::lifecycle(self);
        }
        process::configuration(self);
    }
}
fn exercise(driver: &'static str, queue: &'static str, vars: Vec<(&'static str, String)>) {
    let root = Scratch::new("telemetry");
    let db = db::Database::new(driver, root.path());
    let records = artifacts::build(&[
        "test",
        "--features",
        "new-relic,redis,sqs",
        "--no-run",
        "--test",
        "new_relic_app",
    ]);
    let binary = artifacts::binary(&records, "new_relic_app");
    let collector = Collector::new();
    let other = Collector::new();
    collector.state().redirect = Some(format!("{}/redirected", other.origin));
    App {
        root,
        db,
        binary,
        queue,
        collector,
        other,
        vars,
    }
    .check();
}
#[test]
fn sqlite() {
    exercise("sqlite", "database", vec![]);
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || exercise("mysql", "database", vec![]));
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || {
        exercise("pgsql", "database", vec![])
    });
}
#[test]
fn redis() {
    let redis = cache::redis8(20);
    exercise(
        "sqlite",
        "redis",
        vec![
            ("REDIS_HOST", "127.0.0.1".into()),
            ("REDIS_PORT", redis.address(6379).port().to_string()),
            ("REDIS_DB", "0".into()),
        ],
    );
}
#[test]
fn beanstalkd() {
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let port = addr.port().to_string();
    let mut bean = Bean(
        Command::new(env::var_os("TEST_BEANSTALKD").unwrap_or_else(|| "beanstalkd".into()))
            .args(["-l", "127.0.0.1", "-p", &port])
            .spawn()
            .unwrap(),
    );
    let until = Instant::now() + Duration::from_secs(10);
    while TcpStream::connect_timeout(&addr, Duration::from_millis(100)).is_err() {
        assert!(bean.0.try_wait().unwrap().is_none() && Instant::now() < until);
        thread::sleep(Duration::from_millis(50));
    }
    exercise(
        "sqlite",
        "beanstalkd",
        vec![
            ("BEANSTALKD_QUEUE_HOST", "127.0.0.1".into()),
            ("BEANSTALKD_QUEUE_PORT", port),
        ],
    );
}
#[test]
fn sqs() {
    let temp = Scratch::new("elasticmq");
    let cfg = temp.path().join("elasticmq.conf");
    fs::write(
        &cfg,
        "include classpath(\"application.conf\")\nqueues.telemetry {}\n",
    )
    .unwrap();
    let sqs = Service::elasticmq(&cfg);
    let url = format!("http://{}", sqs.address(9324));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let r = Command::new("curl")
            .args([
                "-fs",
                "--noproxy",
                "*",
                "--max-time",
                "3",
                &format!("{url}/?Action=ListQueues"),
            ])
            .output()
            .unwrap();
        if r.status.success() && String::from_utf8_lossy(&r.stdout).contains("telemetry") {
            break;
        }
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(100));
    }
    exercise(
        "sqlite",
        "sqs",
        vec![
            ("AWS_ACCESS_KEY_ID", "fixture".into()),
            ("AWS_SECRET_ACCESS_KEY", "fixture".into()),
            ("AWS_DEFAULT_REGION", "us-east-1".into()),
            ("AWS_EC2_METADATA_DISABLED", "true".into()),
            ("SQS_PREFIX", format!("{url}/000000000000")),
            ("SQS_ENDPOINT", url),
        ],
    );
}

#[cfg(feature = "telemetry-tls")]
#[path = "telemetry/tls.rs"]
mod tls;
#[cfg(feature = "telemetry-tls")]
#[test]
fn isolated_tls() {
    assert_eq!(
        env::var("TEST_OTLP_ISOLATED").as_deref(),
        Ok("loopback-only")
    );
    let root = Scratch::new("otlp-tls");
    let db = db::Database::new("sqlite", root.path());
    let records = artifacts::build(&[
        "test",
        "--features",
        "new-relic",
        "--no-run",
        "--test",
        "new_relic_app",
    ]);
    let binary = artifacts::binary(&records, "new_relic_app");
    let app = App {
        root,
        binary,
        db,
        queue: "database",
        collector: Collector::new(),
        other: Collector::new(),
        vars: vec![],
    };
    tls::check(&app);
}
