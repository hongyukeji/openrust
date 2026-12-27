//! 出站请求、独立 Worker、投递记录与本地接收端的交叉验证。
use super::{
    App, db, http, redis_service, request::Request, service::Service, signature, topology::Listener,
};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    net::SocketAddr,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
mod admin;
mod builder;
mod concurrency;
mod delivery;
mod diagnostics;
mod endpoints;
mod fanout;
mod history;
mod limits;
mod peer;
mod replay_batch;
mod retention;
mod schedule;
#[cfg(feature = "webhook-tls")]
mod tls;
#[cfg(feature = "webhook-tls")]
mod transport;
use peer::Receiver;
const SCOPE: &str = "webhook-outbound-test";
const SECRET: &str = "outbound-isolated-test-key";
const ROTATED: &str = "outbound-isolated-rotated-key";
const BODY: &[u8] = b"\x00sealed\x80\xff";
const QUEUE: &str = "--queue=webhook-outgoing";
const SEND: &str = "webhook-server:send";
const ADMIN: &str = "webhooks:fixture-endpoint";
const INSPECT: &str = "webhook-server:inspect";
fn valid(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}
fn array(v: &Value) -> &[Value] {
    v.as_array().unwrap()
}
fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
struct Site {
    app: App,
    driver: &'static str,
    queue: &'static str,
    receiver: Arc<Receiver>,
    host: String,
    redis: Option<Service>,
}
impl Site {
    fn path(&self, name: &str) -> PathBuf {
        self.app.root.path().join(name)
    }
    fn sql(&self, query: &str) -> String {
        self.app.db().text_rows(query).join("\n")
    }
    fn write(&self, query: &str) {
        self.app.db().fixture_write(query)
    }
    fn state(&self, id: &str) -> String {
        self.sql(&format!(
            "SELECT state,attempts FROM webhook_deliveries WHERE id='{id}'"
        ))
    }
    fn attempts(&self, id: &str) -> String {
        self.sql(&format!("SELECT number,outcome,coalesce(http_status,0) FROM webhook_delivery_attempts WHERE delivery_id='{id}' ORDER BY number"))
    }
    fn update(&self, id: &str, fields: &str) {
        self.write(&format!(
            "UPDATE webhook_deliveries SET {fields} WHERE id='{id}'"
        ))
    }
    fn cli(&self, args: &[&str]) -> String {
        self.app.cli(args)
    }
    fn fail(&self, args: &[&str]) -> String {
        self.app.run(&mut self.app.cmd(), args, false)
    }
    fn send(&self, args: &[&str]) -> String {
        self.cli(&[&[SEND][..], args, &["--scope", SCOPE]].concat())
    }
    fn enqueue(&self, id: &str) {
        self.send(&[id, "--queue"]);
    }
    fn admin(&self, args: &[&str]) -> String {
        self.cli(&[&[ADMIN][..], args].concat())
    }
    fn worker(&self) -> [&str; 5] {
        ["queue:work", self.queue, QUEUE, "--once", "--tries=7"]
    }
    fn work(&self) {
        self.cli(&self.worker());
    }
    fn post(
        &self,
        addr: SocketAddr,
        key: &str,
        mode: &str,
        body: &[u8],
        status: u16,
        publish: bool,
    ) -> String {
        let response = http::request_bytes(
            addr,
            "POST",
            &format!("/api/outbound/{mode}/{key}"),
            "application/json",
            publish.then_some(("Content-Type", "application/json")),
            body,
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(response.status(), status, "{mode} {key}");
        response.body
    }
    fn submit(&self, key: &str, mode: &str, body: &[u8], status: u16) -> String {
        let reply = self.post(self.app.addr, key, mode, body, status, false);
        match status {
            202 | 502 | 503 => {
                let v = json(&reply);
                let id = text(&v["id"]);
                assert!(valid(id));
                id.into()
            }
            200 => {
                assert_eq!(json(&reply), json!({"skipped":true}));
                String::new()
            }
            _ => String::new(),
        }
    }
    fn normal(&self, key: &str) -> String {
        self.submit(key, "normal", BODY, 202)
    }
    fn publish(&self, key: &str, payload: Value, mode: &str, status: u16) -> Value {
        let result = json(&self.post(
            self.app.addr,
            key,
            mode,
            &serde_json::to_vec(&payload).unwrap(),
            status,
            true,
        ));
        if status == 202 {
            assert!(valid(text(&result["message_id"])));
            assert!(
                array(&result["delivery_ids"])
                    .iter()
                    .all(|id| valid(text(id)))
            );
        }
        result
    }
    fn captured(&self, key: &str, n: usize, rotated: &[usize]) {
        self.receiver.check(key, |hits| {
            assert_eq!(hits.len(), n, "{key}");
            for (index, req) in hits.iter().enumerate() {
                assert_eq!(req.uri, "/receiver");
                assert_eq!(req.header("host"), Some(self.host.as_str()));
                assert_eq!(req.header("webhook-id"), Some(key));
                assert!(req.header("proxy-authorization").is_none());
                assert!(req.headers["timestamp"].parse::<u64>().unwrap() > 0);
                assert_eq!(req.body, BODY);
                assert_eq!(
                    req.headers["signature"],
                    signature(
                        if rotated.contains(&index) {
                            ROTATED
                        } else {
                            SECRET
                        },
                        BODY
                    )
                );
            }
        });
    }
}
impl Site {
    fn prepare(
        mut app: App,
        driver: &'static str,
        receiver: Arc<Receiver>,
        address: SocketAddr,
        host: String,
        scheme: &str,
    ) -> Self {
        let path = |file: &str| app.root.path().join(file).display().to_string();
        app.vars.extend([
            ("APP_HOST", "127.0.0.1".into()),
            ("APP_URL", format!("http://{}", app.addr)),
            ("QUEUE_CONNECTION", "database".into()),
            ("APP_ROUTES_CACHE", path("routes.json")),
            ("FIXTURE_SEND_TARGET", format!("{scheme}://{host}/receiver")),
            ("FIXTURE_SEND_ADDRESS", address.to_string()),
            ("FIXTURE_SEND_EVENTS", path("delivery-events.jsonl")),
            ("FIXTURE_JOB_HOOK_LOG", path("job-hooks.jsonl")),
            ("HTTP_PROXY", "http://127.0.0.1:1".into()),
            ("HTTPS_PROXY", "http://127.0.0.1:1".into()),
            ("NO_PROXY", String::new()),
        ]);
        Self {
            app,
            driver,
            queue: "database",
            receiver,
            host,
            redis: None,
        }
    }
    fn run(&self, test: impl FnOnce(&Site)) {
        // SQLite 每个场景新建文件。另两种驱动复用经 Database::new 核验的独占 tmpfs 容器。
        if self.driver != "sqlite" {
            self.cli(&["db:wipe", "--force"]);
        }
        self.cli(&["migrate", "--force"]);
        self.cli(&["config:cache"]);
        self.cli(&["route:cache"]);
        let log = fs::File::create(self.path("processes.log")).unwrap();
        let _server = http::Server::launch_with_output(
            self.app
                .cmd()
                .env("WEBHOOK_HTTP", "1")
                .stderr(log.try_clone().unwrap()),
            log.into(),
        );
        test(self);
    }
    fn scenario(driver: &'static str, flag: &'static str, redis: bool, test: impl FnOnce(&Site)) {
        let receiver = Arc::new(Receiver::default());
        let listener = Listener::start({
            let receiver = receiver.clone();
            move |mut stream| {
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                receiver.handle(&mut stream);
            }
        });
        let address = listener.addr;
        let mut s = Self::prepare(
            App::new("webhook-send", Some(driver)),
            driver,
            receiver,
            address,
            format!("outgoing-fixture.invalid:{}", address.port()),
            "http",
        );
        if !flag.is_empty() {
            s.app.vars.push((flag, "1".into()))
        }
        if flag == super::WEBHOOK_ADMIN {
            s.app.vars.push(("FIXTURE_SEND_ENDPOINTS", "1".into()));
            s.app
                .vars
                .push(("FIXTURE_REPLAY_KEEP_ORIGINAL", "1".into()));
        }
        if flag == "FIXTURE_SEND_CONCURRENCY" {
            let storage = s.path("shared-storage");
            s.app.vars.extend([
                ("APP_STORAGE_PATH", storage.display().to_string()),
                (
                    "WEBHOOK_SERVER_CONCURRENCY_CACHE",
                    if redis { "redis" } else { "database" }.into(),
                ),
            ]);
        }
        if redis {
            assert!(matches!(
                flag,
                "FIXTURE_SEND_CONCURRENCY" | "FIXTURE_SEND_SCHEDULE"
            ));
            let service = redis_service::redis8(15);
            let prefix = format!(
                "{}:",
                s.app.root.path().file_name().unwrap().to_str().unwrap()
            );
            s.app.vars.extend([
                ("REDIS_URL", format!("redis://{}", service.address(6379))),
                ("REDIS_PREFIX", prefix),
            ]);
            if flag == "FIXTURE_SEND_SCHEDULE" {
                s.queue = "redis";
                s.app.vars.push(("FIXTURE_SEND_QUEUE", "redis".into()));
            }
            s.redis = Some(service);
        }
        s.run(test);
        s.receiver.clean();
        eprintln!("{driver} {flag} redis={redis} 已验证");
    }
}
fn exercise(driver: &'static str) {
    let group = std::env::var("TEST_WEBHOOK_SEND").unwrap_or_else(|_| "all".to_owned());
    let mut count = 0;
    type Scenario = (&'static str, &'static str, fn(&Site));
    let cases: &[Scenario] = &[
        ("core", "", Site::delivery),
        ("history", "FIXTURE_SEND_HISTORY", Site::history),
        ("key_expiry", "FIXTURE_SEND_KEY_EXPIRY", Site::expiry),
        ("key_bindings", "FIXTURE_SEND_KEY_BINDINGS", Site::bindings),
        ("retention", "FIXTURE_SEND_RETENTION", Site::retention),
        ("diagnostics", "FIXTURE_SEND_DIAGNOSTICS", Site::diagnostics),
        ("fanout", "FIXTURE_SEND_FANOUT", Site::fanout),
        ("concurrency", "FIXTURE_SEND_CONCURRENCY", Site::concurrency),
        ("limits", "FIXTURE_SEND_LIMITS", Site::limits),
        ("endpoints", "FIXTURE_SEND_ENDPOINTS", Site::endpoints),
        (
            "paused_recovery",
            "FIXTURE_SEND_ENDPOINTS",
            Site::paused_recovery,
        ),
        ("replay", "FIXTURE_SEND_REPLAY", Site::replay),
        ("schedule", "FIXTURE_SEND_SCHEDULE", Site::schedule),
    ];
    for &(key, flag, test) in cases {
        if group == "all" || group == key {
            Site::scenario(driver, flag, false, test);
            count += 1;
        }
        if matches!(key, "schedule" | "concurrency")
            && (group == "all" || group == format!("{key}_redis"))
        {
            Site::scenario(driver, flag, true, test);
            count += 1;
        }
    }
    #[cfg(feature = "webhook-tls")]
    for profile in [
        "server",
        "mutual",
        "wrong-host",
        "expired",
        "proxy",
        "proxy-ip",
        "proxy-clear",
        "proxy-mutual",
        "proxy-wrong-host",
    ] {
        if group != "all" && group != "tls" && group != profile {
            continue;
        }
        if profile.starts_with("proxy") {
            for protocol in ["socks5", "connect", "connect-tls"] {
                for ipv6 in [false, true] {
                    tls::exercise(driver, profile, protocol, ipv6);
                    count += 1;
                }
            }
        } else {
            tls::exercise(driver, profile, "direct", false);
            count += 1;
        }
    }
    assert!(count > 0, "未选中出站场景 {group}");
}
#[test]
fn sqlite() {
    exercise("sqlite")
}
#[test]
fn mysql() {
    db::isolated_with_timeout("send::mysql", "mysql", 3600, || exercise("mysql"))
}
#[test]
fn postgres() {
    db::isolated_with_timeout("send::postgres", "postgres", 3600, || exercise("pgsql"))
}
mod keys;
fn parallel<T: Send>(count: usize, action: impl Fn(usize) -> T + Sync) -> Vec<T> {
    thread::scope(|s| {
        let action = &action;
        let tasks: Vec<_> = (0..count).map(|i| s.spawn(move || action(i))).collect();
        tasks.into_iter().map(|task| task.join().unwrap()).collect()
    })
}
impl Site {
    fn subscribe(&self, name: &str) {
        self.admin(&["create", name]);
        self.admin(&["subscribe", name, "--topic=invoice.paid", "--schema=1"]);
    }
    fn message(&self, key: &str) -> Value {
        self.publish(key, json!({"status":"retry"}), "publish", 202)
    }
    fn finish(&self, id: &str) {
        self.enqueue(id);
        self.work();
        assert_eq!(self.state(id), "succeeded\t1");
    }
}
const PRUNE: &str = "webhook-server:prune";
const HOLD: &str = "webhook-server:hold";
fn number(v: &Value) -> u64 {
    v.as_u64().unwrap()
}
impl Site {
    fn hold(&self, id: &str, args: &[&str]) {
        self.cli(&[&[HOLD, id, "--scope", SCOPE][..], args].concat());
    }
    fn prune(&self, args: &[&str]) -> Value {
        self.app
            .json(&[&[PRUNE, "--scope", SCOPE][..], args].concat())
    }
    fn inspect(&self, id: &str, args: &[&str]) -> Value {
        self.app
            .json(&[&[INSPECT, id, "--scope", SCOPE][..], args].concat())
    }
}
const REPLAY: &str = "webhook-server:replay";
fn parsed(s: &str) -> Value {
    let line = s
        .lines()
        .find(|line| line.contains('{') && line.contains('}'))
        .unwrap();
    json(&line[line.find('{').unwrap()..=line.rfind('}').unwrap()])
}
pub(super) struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Child {
    pub(super) fn spawn(cmd: &mut Command, args: &[&str]) -> Self {
        Self(
            cmd.arg("artisan")
                .args(args)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        )
    }
    pub(super) fn succeeded(&mut self) -> bool {
        self.0.wait().unwrap().success()
    }
    pub(super) fn running(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
    pub(super) fn wait(&mut self, secs: u64, ok: bool) -> String {
        let start = Instant::now();
        let mut output = self.0.stdout.take().unwrap();
        let reader = thread::spawn(move || {
            let mut text = String::new();
            output.read_to_string(&mut text).unwrap();
            text
        });
        while self.running() {
            assert!(start.elapsed() < Duration::from_secs(secs));
            thread::sleep(Duration::from_millis(10));
        }
        let result = reader.join().unwrap();
        assert_eq!(self.0.wait().unwrap().success(), ok, "{result}");
        result
    }
    pub(super) fn marker(&mut self, path: PathBuf, secs: u64) {
        let start = Instant::now();
        while !path.exists() {
            assert!(
                self.running() && start.elapsed() < Duration::from_secs(secs),
                "{path:?}"
            );
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Site {
    fn spawn(&self, args: &[&str]) -> Child {
        Child::spawn(&mut self.app.cmd(), args)
    }
    fn stale_job(&self) {
        self.write("INSERT INTO jobs(queue,payload,attempts,available_at,created_at) SELECT 'webhook-stale',payload,attempts,available_at,created_at FROM jobs WHERE queue='webhook-outgoing'");
    }
}
impl Site {
    fn expect_send(&self, id: &str, state: &str) {
        let output = self.send(&[id]);
        assert!(output.contains(&format!("\"{state}\"")), "{id} {output}");
    }
}
const ALTERNATE: &str = "webhook-outbound-limit-alternate";
impl Site {
    fn node(&self, name: &str, server: bool) -> App {
        let mut peer = App::new(name, None);
        peer.database = self.app.database.clone();
        peer.vars = self.app.vars.clone();
        peer.vars.extend([
            (
                "APP_ROUTES_CACHE",
                peer.root.path().join("routes.json").display().to_string(),
            ),
            ("APP_URL", format!("http://{}", peer.addr)),
        ]);
        peer.cli(&["config:cache"]);
        if server {
            peer.cli(&["route:cache"]);
        }
        peer
    }
    fn available(&self, id: &str) -> u64 {
        self.sql(&format!(
            "SELECT available_at FROM webhook_deliveries WHERE id='{id}'"
        ))
        .parse()
        .unwrap()
    }
    fn pair(&self) {
        for key in ["one", "two"] {
            self.admin(&["create", key]);
        }
    }
}
impl Child {
    pub(super) fn kill(&mut self) {
        assert!(self.running());
        self.0.kill().unwrap();
        assert!(!self.0.wait().unwrap().success());
    }
}
const RECOVER: &str = "webhook-server:recover";
impl Site {
    fn ready(&self, id: &str) {
        self.update(id, "available_at=0");
    }
    fn invoke(&self, args: &[&str], seconds: u64) -> (bool, String, String) {
        let log = acceptance::Scratch::new("webhook-process");
        let [stdout, stderr] = ["out", "err"].map(|name| log.path().join(name));
        let status = super::run(
            self.app
                .cmd()
                .arg("artisan")
                .args(args)
                .stdout(fs::File::create(&stdout).unwrap())
                .stderr(fs::File::create(&stderr).unwrap()),
            seconds,
        );
        (
            status.success(),
            fs::read_to_string(stdout).unwrap(),
            fs::read_to_string(stderr).unwrap(),
        )
    }
}
const RECOVERED: &str = "1\tunknown\t0\n2\tsucceeded\t204";
fn events(path: PathBuf) -> Vec<Value> {
    if path.exists() {
        fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(json)
            .collect()
    } else {
        vec![]
    }
}
impl Site {
    fn unknown(&self, id: &str, observed: bool) {
        let records = events(self.path("delivery-events.jsonl"))
            .into_iter()
            .filter(|v| v["kind"] == "WebhookCallUnknownEvent" && v["id"] == id)
            .collect::<Vec<_>>();
        if observed {
            assert_eq!(
                records,
                [
                    json!({"kind":"WebhookCallUnknownEvent","id":id,"scope":SCOPE,"attempt_number":1,"committed":true})
                ]
            )
        } else {
            assert!(records.is_empty())
        }
    }
}
