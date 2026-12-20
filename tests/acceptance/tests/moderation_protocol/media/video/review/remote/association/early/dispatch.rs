//! 断开单独的 Redis 队列并核对恢复派发。数据库队列场景不启动 Redis。
use super::*;
use crate::gate::Endpoint;
use std::process::Child;
pub(super) const SCOPE: &str = "moderation-callback-scope";
pub(super) struct Dispatch {
    gate: Endpoint,
    origin: SocketAddr,
}
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
pub(super) fn isolated(redis: bool, body: impl FnOnce(Option<&Dispatch>)) {
    if !redis {
        return body(None);
    }
    let run = |origin| {
        body(Some(&Dispatch {
            gate: Endpoint::new(origin),
            origin,
        }))
    };
    if let Some(path) = env::var_os("TEST_MODERATION_REDIS_SERVER") {
        let path = PathBuf::from(path).canonicalize().unwrap();
        let version = Command::new(&path).arg("--version").output().unwrap();
        assert!(
            version.status.success() && String::from_utf8(version.stdout).unwrap().contains("v=8.")
        );
        let tmp = Scratch::new("moderation-redis");
        let addr = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let out = fs::File::create_new(tmp.path().join("redis.log")).unwrap();
        let mut server = Server(
            Command::new(path)
                .current_dir(tmp.path())
                .args([
                    "--bind",
                    "127.0.0.1",
                    "--port",
                    &addr.port().to_string(),
                    "--save",
                    "",
                    "--appendonly",
                    "no",
                    "--dir",
                ])
                .arg(tmp.path())
                .stderr(out.try_clone().unwrap())
                .stdout(out)
                .spawn()
                .unwrap(),
        );
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        let client = redis::Client::open(format!("redis://{addr}")).unwrap();
        loop {
            if let Ok(mut conn) = client.get_connection_with_timeout(Duration::from_secs(1)) {
                conn.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
                if redis::cmd("PING")
                    .query::<String>(&mut conn)
                    .is_ok_and(|s| s == "PONG")
                {
                    break;
                }
            }
            assert!(server.0.try_wait().unwrap().is_none() && std::time::Instant::now() < deadline);
            thread::sleep(Duration::from_millis(100));
        }
        run(addr);
    } else {
        let service = crate::redis_service::redis8(15);
        run(service.address(6379));
    }
}
impl Dispatch {
    pub fn configure(&self, app: &mut App<'_>) {
        app.env
            .insert("REDIS_URL", format!("redis://{}", self.gate.address));
        app.env
            .insert("MODERATION_CALLBACK_FIXTURE_QUEUE_RECOVERY", "1".into());
    }
    pub fn set(&self, up: bool) {
        self.gate.change(up.then_some(self.origin));
    }
    pub fn retained(&self, app: &App<'_>, receipt: &str) {
        let route = app.single(&format!(
            "SELECT route FROM webhook_dispatch_intents WHERE call_id='{receipt}'"
        ));
        let route: Value = serde_json::from_str(&route).unwrap();
        assert_eq!(route["connection"], "redis");
        assert_eq!(route["queue"], JOB);
        assert_eq!(route["job"], JOB);
    }
    pub fn resume(&self, app: &App<'_>, receipt: &str) {
        self.set(true);
        app.db.fixture_write(&format!(
            "UPDATE webhook_dispatch_intents SET available_at=0 WHERE call_id='{receipt}'"
        ));
        assert!(recover(app, false, true).contains("已派发 1 条"));
    }
    pub fn retry(&self, app: &App<'_>, receipt: &str, pretend: bool, fragment: bool) {
        self.retained(app, receipt);
        if pretend {
            assert!(recover(app, true, true).contains("可派发 1 条"));
        }
        let failed = recover(app, false, false);
        assert!(failed.contains("1 条待重试"));
        if fragment {
            assert!(failed.contains("重放授权 0，路由解码 0，队列派发 1"));
        }
        self.retained(app, receipt);
    }
}
pub fn recover(app: &App<'_>, pretend: bool, ok: bool) -> String {
    let scope = format!("--scope={SCOPE}");
    let mut args = vec!["webhook-client:recover", &scope];
    if pretend {
        args.push("--pretend");
    }
    app.run(&mut app.cmd(), &args, ok)
}
