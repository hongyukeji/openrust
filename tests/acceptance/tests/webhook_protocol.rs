//! 真实 Webhook Client 与 Server 包发现、缓存、原始签名和 Worker 消费者。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "webhook_protocol/primitive.rs"]
mod primitive;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
mod site;

#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run, source};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    path::PathBuf,
    process::Command,
    sync::LazyLock,
    time::Duration,
};
const SPATIE: &str = "fixture-private-key-should-not-appear";
const STANDARD: &str = "whsec_C2FVsBQIhrscChlQIMV+b5sSYspob7oD";
static BINARY: LazyLock<PathBuf> = LazyLock::new(|| {
    artifacts::binary(
        &artifacts::build(&[
            "test",
            "--no-run",
            "--test",
            "webhooks_app",
            "--features",
            "webhook-client,webhook-server,redis,s3",
        ]),
        "webhooks_app",
    )
});
const WEBHOOK_ADMIN: &str = "FIXTURE_WEBHOOK_ADMIN";
static ADMIN_BINARY: LazyLock<PathBuf> = LazyLock::new(|| {
    artifacts::binary(
        &artifacts::build(&[
            "test",
            "--no-run",
            "--test",
            "webhooks_app",
            "--features",
            "admin",
        ]),
        "webhooks_app",
    )
});
fn browser(server: &http::Server, mode: &str, id: &str) {
    let mut node = Command::new("node");
    node.current_dir(source())
        .arg("tests/admin/webhook_operations.mjs")
        .arg(format!("http://{}", server.address))
        .args([mode, id]);
    assert!(run(&mut node, 45).success());
}
fn digest(secret: &[u8], body: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).unwrap();
    mac.update(body);
    mac.finalize().into_bytes().to_vec()
}
fn signature(secret: &str, body: &[u8]) -> String {
    hex::encode(digest(secret.as_bytes(), body))
}
fn verify(headers: &Value, profile: &str, secret: &str, body: &[u8]) {
    match profile {
        "spatie" => assert_eq!(headers["signature"], signature(secret, body)),
        "standard" => {
            let key = B64.decode(&STANDARD[6..]).unwrap();
            let mut data = format!(
                "{}.{}.",
                headers["webhook-id"].as_str().unwrap(),
                headers["webhook-timestamp"].as_str().unwrap()
            )
            .into_bytes();
            data.extend(body);
            assert_eq!(
                headers["webhook-signature"],
                format!("v1,{}", B64.encode(digest(&key, &data)))
            );
        }
        _ => unreachable!(),
    }
}
struct App {
    root: Scratch,
    addr: SocketAddr,
    database: Option<std::sync::Arc<db::Database>>,
    vars: Vec<(&'static str, String)>,
}
impl App {
    fn new(name: &str, driver: Option<&'static str>) -> Self {
        let root = Scratch::new(name);
        let database = driver.map(|d| std::sync::Arc::new(db::Database::new(d, root.path())));
        Self {
            root,
            addr: TcpListener::bind(("127.0.0.1", 0))
                .unwrap()
                .local_addr()
                .unwrap(),
            database,
            vars: vec![],
        }
    }
    fn db(&self) -> &db::Database {
        self.database.as_ref().unwrap()
    }
    fn config(&self) -> PathBuf {
        self.root.path().join("configuration.json")
    }
    fn cmd(&self) -> Command {
        let admin = self.vars.iter().any(|(name, _)| *name == WEBHOOK_ADMIN);
        let mut cmd = if admin {
            site::command(&ADMIN_BINARY, self.root.path())
        } else {
            Command::new(&*BINARY)
        };
        cmd.env_remove("REDIS_USERNAME")
            .env_remove("REDIS_PASSWORD")
            .current_dir(source())
            .env("APP_BASE_PATH", self.root.path())
            .env("APP_CONFIG_CACHE", self.config())
            .env("APP_PORT", self.addr.port().to_string())
            .envs([
                ("APP_ENV", "testing"),
                ("APP_HOST", "127.0.0.1"),
                ("APP_DEBUG", "false"),
                ("APP_DISABLED_RUNNERS", "queue,schedule"),
                ("CACHE_STORE", "file"),
                ("SESSION_DRIVER", if admin { "file" } else { "array" }),
                (
                    "APP_KEY",
                    "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
                ),
                ("APP_SUPPORTED_LOCALES", ""),
                ("FIXTURE_SPATIE_SECRET", SPATIE),
                ("FIXTURE_STANDARD_SECRET", STANDARD),
            ])
            .envs(self.vars.iter().cloned());
        if let Some(db) = &self.database {
            db.configure(&mut cmd);
        }
        cmd
    }
    fn run(&self, cmd: &mut Command, args: &[&str], ok: bool) -> String {
        let temp = Scratch::new("webhook-cli");
        let out = temp.path().join("stdout");
        let err = temp.path().join("stderr");
        let status = run(
            cmd.arg("artisan")
                .args(args)
                .stdout(fs::File::create(&out).unwrap())
                .stderr(fs::File::create(&err).unwrap()),
            45,
        );
        let stdout = fs::read_to_string(out).unwrap();
        let stderr = fs::read_to_string(err).unwrap();
        assert_eq!(status.success(), ok, "{stdout} {stderr}");
        if ok { stdout } else { stdout + &stderr }
    }
    fn cli(&self, args: &[&str]) -> String {
        self.run(&mut self.cmd(), args, true)
    }
    fn json(&self, args: &[&str]) -> Value {
        serde_json::from_str(&self.cli(args)).unwrap()
    }
    fn server(&self) -> http::Server {
        http::Server::launch(self.cmd().env("WEBHOOK_HTTP", "1"))
    }
}
fn worker(driver: &'static str) {
    let mut app = App::new("webhook-worker", Some(driver));
    app.vars.extend([
        ("QUEUE_CONNECTION", "database".into()),
        ("DB_QUEUE", "webhook-primitives".into()),
        ("FIXTURE_SPATIE_SECRET", "worker-private-key".into()),
    ]);
    app.cli(&["migrate", "--force"]);
    app.cli(&["config:cache"]);
    let cached = fs::read_to_string(app.config()).unwrap();
    assert!(!cached.contains("worker-private-key") && !cached.contains(STANDARD));
    for profile in ["spatie", "standard"] {
        let marker = app.root.path().join(format!("{profile}-headers.json"));
        app.run(
            app.cmd()
                .env("FIXTURE_SPATIE_SECRET", "producer-private-key")
                .env("FIXTURE_STANDARD_SECRET", "producer-not-worker"),
            &["webhooks:enqueue", profile, "worker-body"],
            true,
        );
        let [payload]: [String; 1] = app
            .db()
            .column("SELECT payload FROM jobs")
            .try_into()
            .unwrap();
        for key in [
            "producer-private-key",
            "worker-private-key",
            "producer-not-worker",
            "FIXTURE_SPATIE_SECRET",
            "whsec_",
        ] {
            assert!(!payload.contains(key));
        }
        assert!(!marker.exists());
        app.run(
            app.cmd().env("WEBHOOK_TEST_OUTPUT", &marker),
            &[
                "queue:work",
                "database",
                "--queue=webhook-primitives",
                "--once",
                "--tries=1",
            ],
            true,
        );
        let result: Value = serde_json::from_slice(&fs::read(&marker).unwrap()).unwrap();
        verify(
            &result["headers"],
            profile,
            "worker-private-key",
            b"worker-body",
        );
    }
    for table in ["jobs", "failed_jobs"] {
        assert_eq!(
            app.db().column(&format!("SELECT COUNT(*) FROM {table}")),
            ["0"]
        );
    }
}
#[test]
fn worker_sqlite() {
    worker("sqlite");
}
#[test]
fn worker_mysql() {
    db::isolated("worker_mysql", "mysql", || worker("mysql"));
}
#[test]
fn worker_postgres() {
    db::isolated("worker_postgres", "postgres", || worker("pgsql"));
}

#[path = "webhook_protocol/receiver.rs"]
mod receiver;

#[path = "../../support/redis_service.rs"]
pub mod redis_service;
#[path = "webhook_protocol/verified.rs"]
mod verified;

#[path = "webhook_protocol/peer.rs"]
mod peer;
#[path = "../../support/object_storage.rs"]
pub mod storage;

#[path = "../../support/backend_gate.rs"]
mod backend_gate;
#[path = "../../support/http_request.rs"]
pub mod request;
#[path = "webhook_protocol/topology/mod.rs"]
mod topology;

#[path = "webhook_protocol/send/mod.rs"]
mod send;

#[path = "webhook_protocol/routes/mod.rs"]
mod routes;
