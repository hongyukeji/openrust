//! 外部驱动的配置缓存、真实 HTTP 请求与跨节点 Worker。所有请求只到回环地址。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/docker_service.rs"]
pub mod service;
use acceptance::{Scratch, run, source};
use std::{
    fs,
    net::{SocketAddr, TcpListener},
    path::{Path, PathBuf},
    process::Command,
};

#[path = "../../support/redis_service.rs"]
mod cache;
#[path = "external_drivers/moderation.rs"]
mod moderation;
#[path = "external_drivers/pay.rs"]
mod pay;
#[path = "external_drivers/recovery.rs"]
mod recovery;
#[path = "external_drivers/reviews.rs"]
mod reviews;

fn binary() -> PathBuf {
    let records = artifacts::build(&[
        "test",
        "--no-run",
        "--test",
        "driver_extensions_app",
        "--features",
        "sms,pay,content-moderation,webhook-client,redis",
    ]);
    artifacts::binary(&records, "driver_extensions_app")
}
const ORIGINAL: &str = "merchant-original";
const CHANGED: &str = "unavailable-from-cache";
struct Node<'a> {
    binary: &'a Path,
    db: &'a db::Database,
    dir: PathBuf,
    addr: SocketAddr,
    cached: bool,
}
impl<'a> Node<'a> {
    fn new(binary: &'a Path, db: &'a db::Database, dir: PathBuf) -> Self {
        fs::create_dir(&dir).unwrap();
        let addr = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        Self {
            binary,
            db,
            dir,
            addr,
            cached: false,
        }
    }
    fn command(&self) -> Command {
        let mut c = Command::new(self.binary);
        self.db.configure(&mut c);
        c.current_dir(source())
            .env("APP_BASE_PATH", &self.dir)
            .env("APP_ENV", "testing")
            .env("APP_DEBUG", "false")
            .env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", self.addr.port().to_string())
            .env("APP_URL", format!("http://{}", self.addr))
            .env("APP_SUPPORTED_LOCALES", "")
            .env("APP_DISABLED_RUNNERS", "queue,schedule")
            .env(
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            )
            .env("CACHE_STORE", "file")
            .env("SESSION_DRIVER", "array")
            .env("QUEUE_CONNECTION", "database")
            .env("DRIVER_HTTP", "1")
            .env(
                "PAY_FIXTURE_MERCHANT",
                if self.cached { CHANGED } else { ORIGINAL },
            )
            .env(
                "MODERATION_FIXTURE_REGION",
                if self.cached { CHANGED } else { "original" },
            )
            .env("PAY_FIXTURE_BARRIER", &self.dir)
            .env("APP_CONFIG_CACHE", self.dir.join("config.json"))
            .env("APP_ROUTES_CACHE", self.dir.join("routes.json"));
        c
    }
    fn artisan(&self, args: &[&str]) -> String {
        self.run_cli(self.command(), args)
    }
    fn run_cli(&self, mut cmd: Command, args: &[&str]) -> String {
        let out = self.dir.join("stdout");
        assert!(
            run(
                cmd.arg("artisan")
                    .args(args)
                    .stdout(fs::File::create(&out).unwrap()),
                45
            )
            .success(),
            "{args:?}"
        );
        fs::read_to_string(out).unwrap()
    }
    fn freeze(&mut self) {
        self.artisan(&["config:cache"]);
        self.artisan(&["route:cache"]);
        for f in ["config.json", "routes.json"] {
            assert!(fs::metadata(self.dir.join(f)).unwrap().len() > 0);
        }
        self.cached = true;
    }
    fn serve(&self) -> http::Server {
        let mut cmd = self.command();
        let log = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.dir.join("http.log"))
            .unwrap();
        http::Server::launch(cmd.env("WEBHOOK_HTTP", "1").stderr(log))
    }
}
