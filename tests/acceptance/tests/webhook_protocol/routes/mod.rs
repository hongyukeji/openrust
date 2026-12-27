//! 回调路由、签名、存储、处理租约和独立进程恢复。三库分别在一次性夹具内执行。
use super::{
    App, B64, STANDARD, db, digest, http, redis_service, run, service::Service, signature,
};
use base64::Engine;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
const SECRET: &str = "route-private-key";
const SCOPE: &str = "webhook-acceptance";
const JSON: &str = "application/json";
const BINARY: &str = "application/octet-stream";
const POST: &str = "/api/package/post";
const WORK: &[&str] = &[
    "queue:work",
    "database",
    "--queue=webhook-receipts",
    "--once",
    "--tries=1",
];
const INSPECT: &str = "webhook-client:inspect";
const OUTPUT: &str = "WEBHOOK_TEST_RECEIPT_OUTPUT";
mod package;
mod pruning;

struct Host {
    app: App,
    driver: &'static str,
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
fn read(path: &Path) -> Value {
    json(&fs::read_to_string(path).unwrap())
}
fn lines(path: &Path) -> Value {
    Value::Array(
        fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(json)
            .collect(),
    )
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms))
}
fn standard(id: &str, ts: &str, body: &[u8]) -> String {
    let mut data = format!("{id}.{ts}.").into_bytes();
    data.extend(body);
    format!(
        "v1,{}",
        B64.encode(digest(&B64.decode(&STANDARD[6..]).unwrap(), &data))
    )
}
impl Host {
    fn new(driver: &'static str) -> Self {
        Self::make(driver, false)
    }
    fn make(driver: &'static str, admin: bool) -> Self {
        let mut app = App::new("webhook-routes", Some(driver));
        if admin {
            app.vars.push((super::WEBHOOK_ADMIN, "1".into()));
        }
        app.vars.extend([
            ("APP_HOST", "127.0.0.1".into()),
            ("APP_URL", format!("http://{}", app.addr)),
            ("QUEUE_CONNECTION", "database".into()),
            (
                "APP_ROUTES_CACHE",
                app.root.path().join("routes.json").display().to_string(),
            ),
            ("FIXTURE_SPATIE_SECRET", SECRET.into()),
        ]);
        app.cli(&["migrate", "--force"]);
        Self { app, driver }
    }
    fn path(&self, file: &str) -> PathBuf {
        self.app.root.path().join(file)
    }
    fn sql(&self, sql: &str) -> String {
        self.app.db().text_rows(sql).join("\n")
    }
    fn write(&self, sql: &str) {
        self.app.db().fixture_write(sql)
    }
    fn ids(&self) -> BTreeSet<String> {
        self.app
            .db()
            .text_rows("SELECT id FROM webhook_calls")
            .into_iter()
            .collect()
    }
    fn cli(&self, args: &[&str]) -> String {
        self.app.cli(args)
    }
    fn launch(&self, name: &str, cmd: &mut Command) -> http::Server {
        let log = fs::File::create(self.path(&format!("{name}.log"))).unwrap();
        http::Server::launch_with_output(
            cmd.env("WEBHOOK_HTTP", "1")
                .stderr(log.try_clone().unwrap()),
            log.into(),
        )
    }
    fn record(&self, id: &str, scope: &str) -> Value {
        self.app.json(&["webhooks:record", id, scope])
    }
    fn jobs(&self, n: usize) {
        assert_eq!(self.sql("SELECT COUNT(*) FROM jobs"), n.to_string());
    }
}
fn exercise(driver: &'static str) {
    let mut host = Host::new(driver);
    match std::env::var("WEBHOOK_ROUTES_SUITE").as_deref() {
        Ok("mass-pruning") => return host.mass(),
        Ok("recovery") => return host.recovery(true),
        Ok(key) => panic!("未知 Webhook 路由验收范围 {key}"),
        Err(_) => {}
    }
    if std::env::var("WEBHOOK_HINTS_ONLY").as_deref() == Ok("1") {
        host.hints();
        host.hint_retention();
        return;
    }
    host.instances();
    host.mass();
    host.package();
    host.processing();
    host.identity();
    host.deferred();
    host.deduplicate();
    host.hints();
    host.hint_retention();
    host.audit();
    host.attachments();
    host.retention();
    host.recovery(false);
}
#[test]
fn sqlite() {
    exercise("sqlite")
}
#[test]
fn mysql() {
    db::isolated_with_timeout("routes::mysql", "mysql", 3600, || exercise("mysql"))
}
#[test]
fn postgres() {
    db::isolated_with_timeout("routes::postgres", "postgres", 3600, || exercise("pgsql"))
}

#[test]
fn recovery_budget_sqlite() {
    Host::new("sqlite").recovery_budget();
}

#[test]
fn recovery_budget_mysql() {
    db::isolated("routes::recovery_budget_mysql", "mysql", || {
        Host::new("mysql").recovery_budget();
    });
}

#[test]
fn recovery_budget_postgres() {
    db::isolated("routes::recovery_budget_postgres", "postgres", || {
        Host::new("pgsql").recovery_budget();
    });
}

#[test]
fn terminal_replay_sqlite() {
    Host::new("sqlite").terminal_replay();
}

#[test]
fn terminal_replay_mysql() {
    db::isolated("routes::terminal_replay_mysql", "mysql", || {
        Host::new("mysql").terminal_replay()
    });
}

#[test]
fn terminal_replay_postgres() {
    db::isolated("routes::terminal_replay_postgres", "postgres", || {
        Host::new("pgsql").terminal_replay()
    });
}
mod identity;
fn valid_id(id: &str) {
    assert_eq!(id.len(), 36);
    assert!(id.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f'|b'-')));
}
mod processing;
use super::send::Child;
fn fields_clean(obj: &Value, fields: &[&str]) {
    for f in fields {
        assert!(obj.get(f).is_none(), "{f}");
    }
}
impl Host {
    fn exit_code(&self, cmd: &mut Command, args: &[&str], seconds: u64, code: i32) {
        let log = self.path("worker-output.log");
        let out = fs::File::create(&log).unwrap();
        let exit = run(
            cmd.arg("artisan")
                .args(args)
                .stdout(out.try_clone().unwrap())
                .stderr(out),
            seconds,
        );
        assert_eq!(
            exit.code(),
            Some(code),
            "{}",
            fs::read_to_string(log).unwrap()
        );
    }
    fn payload(&self) -> Value {
        json(&self.sql("SELECT payload FROM jobs"))
    }
    fn failed_jobs(&self) -> usize {
        self.sql("SELECT COUNT(*) FROM failed_jobs")
            .parse()
            .unwrap()
    }
    fn change(&self, id: &str, fields: &str) {
        valid_id(id);
        self.write(&format!(
            "UPDATE webhook_calls SET {fields} WHERE id='{id}'"
        ))
    }
    fn expire(&self, id: &str) {
        self.change(id, "processing_until=0");
    }
    fn inspect(&self, id: &str, scope: &str, args: &[&str]) -> Value {
        self.app
            .json(&[&[INSPECT, id, "--scope", scope][..], args].concat())
    }
}
mod deferred;
mod retention;
impl Host {
    fn reject(&self, cmd: &mut Command, args: &[&str], seconds: u64) {
        assert!(
            !run(
                cmd.arg("artisan")
                    .args(args)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null()),
                seconds
            )
            .success(),
            "{args:?}"
        );
    }
    fn new_id(&self, before: &BTreeSet<String>) -> String {
        let remaining = self.ids();
        let mut ids = remaining.difference(before);
        let id = ids.next().unwrap().clone();
        assert!(ids.next().is_none());
        valid_id(&id);
        id
    }
}
mod hints;
fn sha(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(bytes))
}
fn totals(rows: &Value, field: &str, expected: &[(&str, usize)]) {
    use std::collections::BTreeMap;
    let mut counts = BTreeMap::new();
    for row in array(rows) {
        *counts.entry(text(&row[field])).or_insert(0usize) += 1;
    }
    assert_eq!(counts, expected.iter().copied().collect());
}
mod attachments;
fn exited(server: &mut http::Server, code: i32) {
    let start = Instant::now();
    while server.child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(10));
        pause(20);
    }
    assert_eq!(server.child.wait().unwrap().code(), Some(code));
}
mod recovery;
