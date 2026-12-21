//! 回环负载均衡、独立节点目录和进程、共享存储、分区、主从提升及扩缩容。
use super::{
    App, B64, BINARY, SPATIE, STANDARD, backend_gate, db, http, redis_service, request, run,
    service, signature, storage,
};
use acceptance::Scratch;
use backend_gate::Endpoint;
use base64::Engine;
use request::Request;
use serde_json::{Value, json};
use service::Service;
use std::{
    env, fs,
    io::Write,
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use storage::Bucket;
use url::Url;
use uuid::Uuid;
mod router;
pub(super) use router::Listener;
use router::Router;
const SECRET: &str = "outbound-isolated-test-key";
const ROTATED: &str = "outbound-isolated-rotated-key";
const SCOPE: &str = "webhook-outbound-test";
const RECOVERY: &str = "webhook-recovery-scope";
const WIRE: &[u8] = b"\x00sealed\x80\xff";
const BODY: &[u8] = b"shared receipt\x00\xff";
const ATTACHMENT:&[u8]=b"--disk\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\nstored\r\n--disk\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"sample.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n\x00\xffsample\r\n--disk--\r\n";

struct Receiver {
    listener: Listener,
    received: Arc<Mutex<Vec<Request>>>,
}
impl Receiver {
    fn new() -> Self {
        let received = Arc::new(Mutex::new(Vec::new()));
        let entries = received.clone();
        let listener = Listener::start(move |mut s| {
            let req = Request::read(&mut s);
            assert_eq!(req.method, "POST");
            assert!(req.header("webhook-id").is_some());
            entries.lock().unwrap().push(req);
            s.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n")
                .unwrap();
        });
        Self { listener, received }
    }
    fn count(&self, key: &str) -> usize {
        self.received
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.header("webhook-id") == Some(key))
            .count()
    }
    fn check(&self, key: &str, verify: impl FnOnce(&Request)) {
        let entries = self.received.lock().unwrap();
        let mut matches = entries
            .iter()
            .filter(|r| r.header("webhook-id") == Some(key));
        let request = matches.next().unwrap_or_else(|| panic!("未收到 {key}"));
        assert!(matches.next().is_none(), "重复收到 {key}");
        verify(request);
    }
    fn signed(&self, key: &str, secret: &str) {
        self.check(key, |req| {
            assert_eq!(req.body, WIRE);
            assert_eq!(req.header("signature").unwrap(), signature(secret, WIRE));
        });
    }
}

struct Process(Child);
impl Process {
    fn wait(&mut self, seconds: u64) -> i32 {
        let limit = Instant::now() + Duration::from_secs(seconds);
        loop {
            if let Some(exit) = self.0.try_wait().unwrap() {
                return exit.code().unwrap();
            }
            assert!(Instant::now() < limit, "节点退出超时");
            thread::sleep(Duration::from_millis(25));
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Gate {
    proxy: Endpoint,
    target: SocketAddr,
}
impl Gate {
    fn new(url: &mut Url) -> Self {
        let target = url.socket_addrs(|| None).unwrap()[0];
        assert!(target.ip().is_loopback());
        let proxy = Endpoint::new(target);
        url.set_host(Some("127.0.0.1")).unwrap();
        url.set_port(Some(proxy.address.port())).unwrap();
        Self { proxy, target }
    }
    fn cut(&self) {
        self.proxy.change(None)
    }
    fn restore(&self) {
        self.proxy.change(Some(self.target))
    }
}
struct Site<'a> {
    nodes: Vec<App>,
    processes: Vec<Option<Process>>,
    router: Router,
    receiver: Receiver,
    root: Scratch,
    prefix: String,
    queue: &'static str,
    count: usize,
    redis: Option<Service>,
    db_gate: Option<Gate>,
    redis_gate: Option<Gate>,
    storage_gate: Option<Gate>,
    node_gate: Option<Gate>,
    bucket: Option<&'a Bucket>,
}
#[derive(Default, Copy, Clone)]
struct Options {
    redis: bool,
    outage: bool,
    failover: bool,
    ownership: bool,
    file: bool,
    scaling: bool,
}

impl<'a> Site<'a> {
    fn new(driver: &'static str, options: Options, bucket: Option<&'a Bucket>) -> Self {
        let count = if driver == "sqlite" || options.file {
            1
        } else {
            2
        };
        assert!(!options.failover || (options.redis && options.outage));
        assert!(
            count == 2
                || !(options.redis
                    || options.outage
                    || options.ownership
                    || options.scaling
                    || bucket.is_some())
        );
        let queue = if options.redis { "redis" } else { "database" };
        let root = Scratch::new("webhook-topology");
        let prefix = format!("{}:", Uuid::new_v4().simple());
        let db = Arc::new(db::Database::new(driver, root.path()));
        let disk = root.path().join("shared-private");
        fs::create_dir(&disk).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&disk, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let receiver = Receiver::new();
        let sink = receiver.listener.addr;
        let saved = (0..count + usize::from(options.scaling))
            .map(|_| TcpListener::bind(("127.0.0.1", 0)).unwrap())
            .collect::<Vec<_>>();
        let addresses = saved
            .iter()
            .map(|socket| socket.local_addr().unwrap())
            .collect::<Vec<_>>();
        let router = Router::new(addresses.clone(), count);
        let redis = options.redis.then(|| redis_service::redis8(15));
        let mut redis_url = redis
            .as_ref()
            .map(|r| Url::parse(&format!("redis://{}", r.address(6379))).unwrap());
        let redis_gate = if options.outage {
            redis_url.as_mut().map(Gate::new)
        } else {
            None
        };
        let mut url = options.outage.then(|| {
            let mut cmd = Command::new(&*BINARY);
            db.configure(&mut cmd);
            let (_, v) = cmd.get_envs().find(|(k, _)| *k == "DB_URL").unwrap();
            let mut url = Url::parse(v.unwrap().to_str().unwrap()).unwrap();
            url.query_pairs_mut().append_pair("acquire_timeout", "2");
            url
        });
        let db_gate = url.as_mut().map(Gate::new);
        let mut first = url.clone();
        let node_gate = if options.failover {
            first.as_mut().map(Gate::new)
        } else {
            None
        };
        let mut storage_url = bucket.map(|b| Url::parse(&b.endpoint).unwrap());
        let storage_gate = storage_url.as_mut().map(Gate::new);
        let mut nodes = Vec::new();
        for (i, addr) in addresses.into_iter().enumerate() {
            let mut node = App::new("webhook-node", None);
            node.addr = addr;
            node.database = Some(db.clone());
            node.vars = vec![
                ("APP_URL", format!("http://{}", router.endpoint.addr)),
                (
                    "APP_ROUTES_CACHE",
                    node.root.path().join("routes.json").display().to_string(),
                ),
                (
                    "CACHE_STORE",
                    if options.file { "file" } else { queue }.into(),
                ),
                ("CACHE_PREFIX", format!("{prefix}cache:")),
                ("QUEUE_CONNECTION", queue.into()),
                ("FIXTURE_RECOVERY_QUEUE", queue.into()),
                ("FIXTURE_SEND_QUEUE", queue.into()),
                ("DB_QUEUE_RETRY_AFTER", "8".into()),
                ("FILESYSTEM_LOCAL_ROOT", disk.display().to_string()),
                ("FIXTURE_SEND_SCHEDULE", "1".into()),
                ("FIXTURE_SEND_SINGLE_SCHEDULER", "1".into()),
                (
                    "FIXTURE_SEND_TARGET",
                    format!("http://outgoing-fixture.invalid:{}/receiver", sink.port()),
                ),
                ("FIXTURE_SEND_ADDRESS", sink.to_string()),
            ];
            if let Some(redis_url) = &redis_url {
                node.vars.extend([
                    ("REDIS_URL", redis_url.to_string()),
                    ("REDIS_PREFIX", prefix.clone()),
                    ("REDIS_CACHE_DB", "0".into()),
                ]);
            }
            if let Some(b) = bucket {
                node.vars.extend([
                    ("AWS_ACCESS_KEY_ID", b.access.clone()),
                    ("AWS_SECRET_ACCESS_KEY", b.secret.clone()),
                    ("AWS_SESSION_TOKEN", String::new()),
                    ("AWS_DEFAULT_REGION", "us-east-1".into()),
                    ("AWS_USE_PATH_STYLE_ENDPOINT", "true".into()),
                    ("AWS_BUCKET", b.name.clone()),
                    ("AWS_ENDPOINT", storage_url.as_ref().unwrap().to_string()),
                    ("FIXTURE_ATTACHMENT_DISK", "s3".into()),
                ]);
            }
            if let Some(address) = if i == 0 { &first } else { &url } {
                node.vars.push(("DB_URL", address.to_string()));
            }
            nodes.push(node);
        }
        let processes = nodes.iter().map(|_| None).collect();
        Self {
            nodes,
            processes,
            router,
            receiver,
            root,
            prefix,
            queue,
            count,
            redis,
            db_gate,
            redis_gate,
            storage_gate,
            node_gate,
            bucket,
        }
    }
    fn command(&self, i: usize) -> Command {
        let mut cmd = self.nodes[i].cmd();
        if let Some((_, url)) = self.nodes[i].vars.iter().find(|(k, _)| *k == "DB_URL") {
            cmd.env("DB_URL", url);
        }
        cmd
    }
    fn artisan(&self, i: usize, args: &[&str]) -> String {
        self.nodes[i].run(&mut self.command(i), args, true)
    }
    fn start(&mut self, i: usize, extra: &[(&str, &str)]) {
        assert!(self.processes[i].is_none());
        let file = fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(self.nodes[i].root.path().join("http.log"))
            .unwrap();
        let mut child = Process(
            self.command(i)
                .env("WEBHOOK_HTTP", "1")
                .envs(extra.iter().copied())
                .stdout(file.try_clone().unwrap())
                .stderr(file)
                .spawn()
                .unwrap(),
        );
        let limit = Instant::now() + Duration::from_secs(20);
        loop {
            assert!(child.0.try_wait().unwrap().is_none(), "HTTP 进程提前退出");
            if TcpStream::connect_timeout(&self.nodes[i].addr, Duration::from_millis(250)).is_ok() {
                break;
            }
            assert!(Instant::now() < limit, "等待节点 {i} 启动超时");
            thread::sleep(Duration::from_millis(50));
        }
        self.processes[i] = Some(child);
    }
    fn stop(&mut self, i: usize) {
        drop(self.processes[i].take().unwrap());
    }
    fn post(&self, path: &str, body: &[u8], code: u16) -> (usize, Value) {
        self.send(path, body, code, "application/octet-stream", &[])
    }
    fn send(
        &self,
        path: &str,
        body: &[u8],
        code: u16,
        content: &str,
        extra: &[(&str, &str)],
    ) -> (usize, Value) {
        let sig = signature(SPATIE, body);
        let headers = [("content-type", content), ("signature", sig.as_str())];
        let res = http::request_bytes(
            self.router.endpoint.addr,
            "POST",
            &format!("/api/{path}"),
            "application/json",
            headers.into_iter().chain(extra.iter().copied()),
            body,
            Duration::from_secs(20),
        )
        .unwrap();
        assert_eq!(res.status(), code, "{path} {}", res.body);
        let index = res.header("x-fixture-node").unwrap().parse().unwrap();
        let data = if res.body.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&res.body).unwrap()
        };
        (index, data)
    }
    fn sql(&self, query: &str) -> String {
        self.nodes[0].db().text_rows(query).join("\n")
    }
    fn write(&self, query: &str) {
        self.nodes[0].db().fixture_write(query)
    }
    fn jobs(&self, connection: &str, name: &str) -> usize {
        if connection == "redis" {
            self.redis
                .as_ref()
                .unwrap()
                .cli("6379", &["LLEN", &format!("{}queues:{name}", self.prefix)])
                .trim()
                .parse()
                .unwrap()
        } else {
            assert_eq!(connection, "database");
            self.sql(&format!("SELECT COUNT(*) FROM jobs WHERE queue='{name}'"))
                .parse()
                .unwrap()
        }
    }
    fn work(&self, index: usize, name: &str, connection: &str, marker: Option<&Path>) {
        let mut cmd = self.command(index);
        if let Some(file) = marker {
            cmd.env("WEBHOOK_TEST_RECEIPT_OUTPUT", file);
        }
        self.nodes[index].run(
            &mut cmd,
            &[
                "queue:work",
                connection,
                &format!("--queue={name}"),
                "--once",
                "--tries=1",
            ],
            true,
        );
    }
    fn receipt(&self, profile: &str, body: Option<&[u8]>) -> String {
        let mut query = format!("SELECT id FROM webhook_calls WHERE name='{profile}'");
        if let Some(bytes) = body {
            query.push_str(&format!(" AND raw_body='{}'", B64.encode(bytes)));
        }
        let id = self.sql(&query);
        assert_eq!(Uuid::parse_str(&id).unwrap().to_string(), id);
        id
    }
    fn sync_send(&self, phase: &str, expected: &[usize]) {
        let key = format!("topology-sync-{phase}");
        let queued = self.jobs(self.queue, "webhook-outgoing");
        let mut first = None;
        for &node in expected {
            let (actual, data) = self.post(&format!("outbound/builder-sync-if/{key}"), WIRE, 202);
            assert_eq!(node, actual);
            let id = first.get_or_insert_with(|| data["id"].as_str().unwrap().to_owned());
            assert!(
                id.len() == 64
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            );
            assert_eq!(data, json!({"id":id}));
            assert_eq!(
                self.sql(&format!(
                    "SELECT state,attempts FROM webhook_deliveries WHERE id='{id}'"
                )),
                "succeeded\t1"
            );
            assert_eq!(self.sql(&format!("SELECT number,outcome,http_status FROM webhook_delivery_attempts WHERE delivery_id='{id}'")),"1\tsucceeded\t204");
            assert_eq!(self.jobs(self.queue, "webhook-outgoing"), queued);
            self.receiver
                .check(&key, |req| assert_eq!(req.uri, "/receiver"));
            self.receiver.signed(&key, SECRET);
        }
    }
}

mod attachments;
fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}
fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}
fn same_minute(window: f64) {
    let remaining = 60. - now() % 60.;
    if remaining < window {
        thread::sleep(Duration::from_secs_f64(remaining + 0.15))
    }
}
fn concurrent<T: Send>(n: usize, task: impl Fn(usize) -> T + Sync) -> Vec<T> {
    thread::scope(|s| {
        let task = &task;
        let handles = (0..n).map(|i| s.spawn(move || task(i))).collect::<Vec<_>>();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    })
}
impl Site<'_> {
    fn parallel<T: Send>(&self, task: impl Fn(usize) -> T + Sync) -> Vec<T> {
        concurrent(self.count, task)
    }
    fn root_at(&self, i: usize) -> &Path {
        self.nodes[i].root.path()
    }
    fn initial(&mut self) {
        self.artisan(0, &["migrate", "--force"]);
        self.start(0, &[]);
        self.sync_send("uncached", &[0]);
        self.router.reset();
        assert_eq!(self.post("package/default", BODY, 200).0, 0);
        let marker = self.root_at(0).join("uncached.json");
        self.work(0, "webhook-receipts", "database", Some(&marker));
        assert_eq!(read_json(&marker)["body"], json!(BODY));
        self.stop(0);
        self.router.reset();
        for i in 0..self.count {
            self.artisan(i, &["config:cache"]);
            self.artisan(i, &["route:cache"]);
            assert!(
                self.artisan(i, &["schedule:list"])
                    .contains("webhook-server:recover")
            );
        }
        self.attachments();
    }
    fn incoming(&mut self) {
        let last = self.count - 1;
        let event = "topology-shared-event";
        let body = br#"{"source":"topology"}"#;
        let time = (now() as u64).to_string();
        let key = B64.decode(&STANDARD[6..]).unwrap();
        let data = [format!("{event}.{time}.").as_bytes(), body.as_slice()].concat();
        let sig = format!("v1,{}", B64.encode(super::digest(&key, &data)));
        let headers = [
            ("webhook-id", event),
            ("webhook-timestamp", time.as_str()),
            ("webhook-signature", sig.as_str()),
        ];
        let mut nodes = self.parallel(|_| {
            self.send(
                "package/event-dedup",
                body,
                200,
                "application/json",
                &headers,
            )
            .0
        });
        nodes.sort_unstable();
        assert_eq!(nodes, (0..self.count).collect::<Vec<_>>());
        let id = self.receipt("event-dedup", None);
        assert_eq!(self.jobs("database", "webhook-receipts"), 1);
        let marker = self.root_at(last).join("event.json");
        self.work(last, "webhook-receipts", "database", Some(&marker));
        let record = read_json(&marker);
        assert_eq!(record["id"], id);
        assert_eq!(record["body"], json!(body));
        assert_eq!(self.post("package/recovery", BODY, 502).0, 0);
        assert_eq!(self.processes[0].take().unwrap().wait(10), 80);
        let id = self.receipt("recovery", None);
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 0);
        if self.count == 1 {
            self.start(0, &[])
        }
        assert_eq!(self.post("package/recovery", BODY, 200).0, last);
        assert_eq!(self.receipt("recovery", None), id);
        if self.count == 2 {
            self.start(0, &[])
        }
        self.parallel(|i| {
            self.artisan(
                i,
                &[
                    "webhook-client:recover",
                    &format!("--scope={RECOVERY}"),
                    "--limit=1",
                ],
            )
        });
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 1);
        let marker = self.root_at(last).join("recovered.json");
        self.work(last, "webhook-recovery", self.queue, Some(&marker));
        let record = read_json(&marker);
        assert_eq!(record["id"], id);
        assert_eq!(record["body"], json!(BODY));
        assert_eq!(self.jobs(self.queue, "webhook-recovery"), 0);
    }
    fn identifier(&self, key: &str, mode: &str) -> (usize, String) {
        let (node, result) = self.post(&format!("outbound/{mode}/{key}"), WIRE, 202);
        let id = result["id"].as_str().unwrap();
        assert!(
            id.len() == 64
                && id
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        (node, id.to_owned())
    }
    fn state(&self, id: &str) -> String {
        self.sql(&format!(
            "SELECT state,attempts FROM webhook_deliveries WHERE id='{id}'"
        ))
    }
    fn outgoing(&self, file: bool) {
        let count = self.count;
        let tasks = (0..count)
            .map(|i| {
                let key = format!("topology-send-{i}");
                let (actual, id) = self.identifier(&key, "normal");
                assert_eq!(actual, i);
                (key, id)
            })
            .collect::<Vec<_>>();
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 0);
        same_minute(6.);
        let outputs = concurrent(if file { 2 } else { count }, |i| {
            self.artisan(if file { 0 } else { i }, &["schedule:run"])
        });
        let reports = outputs
            .iter()
            .flat_map(|s| s.lines())
            .filter_map(|l| {
                l.find('{')
                    .map(|pos| serde_json::from_str::<Value>(&l[pos..]).unwrap())
            })
            .collect::<Vec<_>>();
        assert_eq!(
            reports,
            [json!({"candidates":count,"queued":count,"retired":0,"skipped":0,"failed":0})],
            "{outputs:?}"
        );
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), count);
        self.parallel(|i| self.work(i, "webhook-outgoing", self.queue, None));
        assert_eq!(self.jobs(self.queue, "webhook-outgoing"), 0);
        for (key, id) in tasks {
            assert_eq!(self.state(&id), "succeeded\t1");
            self.receiver.signed(&key, SECRET);
        }
    }
}
mod outage;
mod ownership;
mod promotion;
mod scaling;
fn flag(name: &str) -> bool {
    let key = format!("TEST_WEBHOOK_TOPOLOGY_{name}");
    let suffix = format!("_{key}");
    for (name, _) in env::vars_os() {
        assert!(
            !name.to_string_lossy().ends_with(&suffix),
            "请使用 {key}，不要加前缀"
        );
    }
    match env::var(&key) {
        Ok(value) if value == "1" => true,
        Ok(value) if value == "0" => false,
        Err(env::VarError::NotPresent) => false,
        _ => panic!("{key} 仅接受 0 或 1"),
    }
}
fn exercise(driver: &'static str) {
    let options = Options {
        redis: flag("REDIS"),
        outage: flag("OUTAGE"),
        failover: flag("FAILOVER"),
        ownership: flag("OWNERSHIP"),
        file: flag("FILE_CACHE"),
        scaling: flag("SCALING"),
    };
    let run = |bucket: Option<&Bucket>| {
        let network = options.failover.then(service::Network::isolated);
        let mut site = Site::new(driver, options, bucket);
        site.initial();
        site.incoming();
        site.outgoing(options.file);
        if options.ownership {
            site.ownership()
        }
        if options.outage {
            site.outage()
        }
        if let Some(link) = network.as_ref() {
            site.failover(link)
        }
        site.limits();
        site.leased();
        if options.scaling {
            site.scaling()
        }
        println!("{driver}/{} 节点 {} 验收通过", site.queue, site.count);
    };
    if flag("S3") {
        storage::isolated(|b| run(Some(b)))
    } else {
        run(None)
    }
}
#[test]
fn sqlite() {
    exercise("sqlite")
}
#[test]
fn mysql() {
    db::isolated("topology::mysql", "mysql", || exercise("mysql"))
}
#[test]
fn postgres() {
    db::isolated("topology::postgres", "postgres", || exercise("pgsql"))
}
