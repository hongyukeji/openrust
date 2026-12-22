//! 持久化视频审核共用的应用、隔离凭据和独立 Worker。每个场景显式传入业务配置。
use super::*;
use std::net::SocketAddr;
mod rate;
mod remote;
mod speech;
mod write_gate;
const SECRET: &str = "sightengine-video-private+/";
const CMD: &str = "drivers:moderation-review";
struct App<'a> {
    root: &'a Path,
    addr: SocketAddr,
    db: db::Database,
    bucket: &'a Bucket,
    endpoint: String,
    env: BTreeMap<&'static str, String>,
    private: Vec<&'a str>,
    private_version: Option<&'a str>,
}
fn id(review: &Value) -> &str {
    review["id"].as_str().unwrap()
}
fn check_id(review: &Value) -> &str {
    review["check_id"].as_str().unwrap()
}
impl<'a> App<'a> {
    fn new(root: &'a Path, driver: &'static str, bucket: &'a Bucket, supplier: &Fixture) -> Self {
        let mount = root.join("credentials");
        secret_directory(&mount);
        secret_file(
            &mount.join("sightengine.r1.json"),
            json!({"api_user":"local-sightengine-account","api_secret":SECRET}),
        );
        Self {
            root,
            addr: TcpListener::bind(("127.0.0.1", 0))
                .unwrap()
                .local_addr()
                .unwrap(),
            db: db::Database::new(driver, root),
            bucket,
            endpoint: supplier.url(),
            env: BTreeMap::new(),
            private: vec![SECRET],
            private_version: None,
        }
    }
    fn cmd(&self) -> Command {
        let mut cmd = base_command(self.root, self.addr);
        self.db.configure(&mut cmd);
        self.bucket.configure(&mut cmd);
        cmd.env(
            "MODERATION_CREDENTIAL_DIRECTORY",
            self.root.join("credentials"),
        )
        .env("MODERATION_FIXTURE_RESULT", self.root.join("worker.json"))
        .env_remove("MODERATION_FIXTURE_VIDEO_DURATION_MS")
        .env_remove("MODERATION_FIXTURE_VIDEO_AUDIO_TRACK_COUNT")
        .envs(&self.env)
        .envs([
            ("QUEUE_CONNECTION", "database"),
            ("MODERATION_FIXTURE_PIN_ENDPOINT", &self.endpoint),
            ("MODERATION_FIXTURE_SIGHTENGINE_VIDEO", &self.endpoint),
            ("MODERATION_FIXTURE_SIGHTENGINE_VIDEO_TIMEOUT", "18000"),
            ("AWS_TEMPORARY_URL", ORIGIN),
            ("MODERATION_FIXTURE_IMAGE_ORIGIN", ORIGIN),
        ]);
        cmd
    }
    fn cli(&self, cmd: &mut Command, args: &[&str]) -> String {
        self.run(cmd, args, true)
    }

    fn safe(&self, text: &str) {
        assert!(self.private.iter().all(|v| !text.contains(v)))
    }
    fn run(&self, cmd: &mut Command, args: &[&str], ok: bool) -> String {
        // 并发的 Artisan 进程分别保存输出，避免迟到响应覆盖另一条命令的结果。
        let output = Scratch::new("review-command");
        let result = artisan(output.path(), cmd, args, ok, SECRET, 35);
        self.safe(&result);
        self.safe(&fs::read_to_string(output.path().join("stderr")).unwrap());
        result
    }
    fn command(&self, action: &str, app: &str, tenant: &str, review: &Value) -> Value {
        serde_json::from_str(&self.cli(&mut self.cmd(), &[CMD, action, app, tenant, id(review)]))
            .unwrap()
    }
    fn post(&self, action: &str, review: &Value, status: u16) -> Value {
        let header = format!("X-Fixture-{action}-Review");
        let res = http::request(
            self.addr,
            "POST",
            "/api/drivers/moderation/sightengine-video",
            "application/json",
            [("X-Fixture-Tenant", "tenant"), (&header, id(review))],
            "",
            Duration::from_secs(20),
        )
        .unwrap();
        self.safe(&res.body);
        assert_eq!(res.status(), status, "{}", res.body);
        serde_json::from_str(&res.body).unwrap()
    }
    fn worker(&self, action: &str, review: &Value, tenant: &str) -> Value {
        assert_eq!(
            self.command(&format!("queue-{action}"), "app", tenant, review),
            json!({"queued":true})
        );
        let payload = self.single("SELECT payload FROM jobs");
        self.safe(&payload);
        if let Some(version) = self.private_version {
            assert!(!payload.contains(version));
        }
        assert!(payload.contains(id(review)));
        self.cli(&mut self.cmd(), &["queue:work", "database", "--once"]);
        let path = self.root.join("worker.json");
        let result = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        fs::remove_file(path).unwrap();
        result
    }
    fn single(&self, sql: &str) -> String {
        let [result]: [String; 1] = self.db.column(sql).try_into().unwrap();
        result
    }
    fn due(&self, review: &Value) {
        self.db.fixture_write(&format!(
            "UPDATE moderation_checks SET available_at = 1 WHERE id = '{}'",
            check_id(review)
        ));
    }
}
mod hive;

// HTTP 的 JSON 序列化会把 1.0 写成 1。仅统一置信度数值类型，保留字段、数量及原值。
fn normalize_scores(expected: &mut Value) {
    if let Some(labels) = expected["assessment"]["labels"].as_array_mut() {
        for label in labels {
            if let Some(score) = label.get_mut("confidence").filter(|v| v.is_object()) {
                for key in ["value", "maximum"] {
                    score[key] = json!(score[key].as_f64().unwrap());
                }
            }
        }
    }
}
mod ingress;
