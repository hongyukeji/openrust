//! 通过真实应用缓存、命令行和 HTTP 请求验证内容审核协议，不使用供应商凭据。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "moderation_protocol/hive.rs"]
mod hive;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "moderation_protocol/sightengine.rs"]
mod sightengine;
#[path = "../../support/http_fixture.rs"]
mod supplier;

use acceptance::{Scratch, run, source};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap, fs, net::TcpListener, path::PathBuf, process::Command, sync::LazyLock,
    time::Duration,
};
use supplier::{Fixture, Reply, Request};

static BINARY: LazyLock<PathBuf> = LazyLock::new(|| {
    artifacts::binary(
        &artifacts::build(&[
            "test",
            "--no-run",
            "--test",
            "driver_extensions_app",
            "--features",
            "sms,pay,s3,content-moderation,webhook-client,redis",
        ]),
        "driver_extensions_app",
    )
});
static VALUES: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../moderation/text.json")).unwrap());

type Form = BTreeMap<String, String>;
struct Driver {
    name: &'static str,
    key: &'static str,
    secret: &'static str,
    rotated: &'static str,
    private: &'static str,
    original: &'static str,
    id: &'static str,
    uri: &'static str,
    reply: fn(&str, &str, &str) -> Reply,
    verify: fn(&Request, &str, &str, &str, &str),
}
type Credentials = [(&'static str, &'static str); 3];
impl Driver {
    fn credentials(&self) -> Option<(Credentials, Credentials)> {
        match self.name {
            "tencent" => Some((tencent::CURRENT, tencent::ROTATED)),
            "aliyun" => Some((aliyun::CURRENT, aliyun::ROTATED)),
            _ => None,
        }
    }
    fn assert_private(&self, text: &str) {
        if let Some((initial, rotated)) = self.credentials() {
            for (_, value) in initial.into_iter().chain(rotated) {
                assert!(!text.contains(value));
            }
        }
    }
    fn allowed(&self) -> Value {
        json!({"decision":"Allow","request_id":self.id,"labels":[]})
    }
    fn check(&self, req: &Request, text: &str, language: &str, profile: &str, secret: &str) {
        assert_eq!(req.method, "POST");
        assert_eq!(req.uri, self.uri);
        (self.verify)(req, text, language, profile, secret);
    }
    fn exercise(&self, expected: usize, cases: impl FnOnce(&mut Session<'_>)) {
        let dir = Scratch::new(self.name);
        let root = dir.path();
        let supplier = Fixture::new();
        let addr = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let endpoint = format!("MODERATION_FIXTURE_{}", self.name.to_ascii_uppercase());
        let config = root.join("config.json");
        let command = |cached: bool| {
            let mut c = base_command(root, addr);
            c.env(
                &endpoint,
                if cached {
                    "http://127.0.0.1:1".to_string()
                } else {
                    supplier.url()
                },
            )
            .env(self.key, if cached { self.rotated } else { self.secret });
            if let Some((initial, rotated)) = self.credentials() {
                c.envs(if cached { rotated } else { initial });
            }
            if self.name == "sightengine" {
                c.env("FIXTURE_SIGHTENGINE_USER", "local-user");
            }
            c
        };
        let artisan = |cmd: &mut Command, args: &[&str], success: bool| {
            artisan(root, cmd, args, success, self.private, 20)
        };
        let name = format!("drivers:moderation-{}", self.name);
        let args = [name.as_str(), self.original];
        for cached in [false, true] {
            let (out, requests) = supplier.exchange(&[(self.reply)(self.original, "", "")], || {
                artisan(&mut command(cached), &args, true)
            });
            self.check(
                &requests[0],
                self.original,
                "",
                "",
                if cached { self.rotated } else { self.secret },
            );
            assert_eq!(serde_json::from_str::<Value>(&out).unwrap(), self.allowed());
            if !cached {
                supplier.exchange(&[], || {
                    for op in ["config:cache", "route:cache"] {
                        artisan(&mut command(false), &[op], true);
                    }
                });
                let cache = fs::read_to_string(&config).unwrap();
                self.assert_private(&cache);
                assert!(
                    cache.contains(self.key)
                        && !cache.contains(self.secret)
                        && !cache.contains(self.rotated)
                );
            }
        }
        supplier.exchange(&[], || {
            artisan(command(true).env(self.key, ""), &args, false)
        });
        let log = root.join("http.log");
        let output = fs::File::create_new(&log).unwrap();
        let app = http::Server::launch_with_output(
            command(true).stderr(output.try_clone().unwrap()),
            output.into(),
        );
        let mut session = Session {
            app,
            driver: self,
            supplier: &supplier,
            calls: 2,
        };
        cases(&mut session);
        assert_eq!(session.calls, expected);
        drop(session);
        let traces = fs::read_to_string(log).unwrap();
        self.assert_private(&traces);
        for value in [self.secret, self.private, self.rotated, self.original] {
            assert!(!traces.contains(value));
        }
    }
}

struct Session<'a> {
    app: http::Server,
    driver: &'a Driver,
    supplier: &'a Fixture,
    calls: usize,
}
impl Session<'_> {
    fn post(
        &mut self,
        text: &str,
        language: &str,
        profile: &str,
        status: u16,
        send: bool,
    ) -> Value {
        let driver = self.driver;
        let headers = [
            ("X-Fixture-Language", language),
            ("X-Fixture-Profile", profile),
        ]
        .into_iter()
        .filter(|(_, v)| !v.is_empty());
        let reply = send.then(|| (driver.reply)(text, language, profile));
        let (response, calls) = self.supplier.exchange(reply.as_slice(), || {
            http::request(
                self.app.address,
                "POST",
                &format!("/api/drivers/moderation/{}", driver.name),
                "application/json",
                headers,
                text,
                Duration::from_secs(10),
            )
            .unwrap()
        });
        if send {
            driver.check(&calls[0], text, language, profile, driver.rotated);
            self.calls += 1;
        }
        assert!(!response.body.contains(driver.private));
        assert_eq!(response.status(), status, "{}", response.body);
        serde_json::from_str(&response.body).unwrap()
    }
    fn request(&mut self, text: &str, status: u16) -> Value {
        self.post(text, "", "", status, true)
    }
    fn invalid(&mut self, text: &str, language: &str, profile: &str) {
        let response = self.post(text, language, profile, 400, false);
        assert!(
            response["error"]
                .as_str()
                .unwrap()
                .starts_with("InvalidInput")
        );
    }
    fn errors(&mut self, cases: &[(&str, u16, &str)]) {
        for &(text, status, error) in cases {
            assert_eq!(self.request(text, status), json!({"error":error}));
        }
    }
}

#[path = "moderation_protocol/media/mod.rs"]
mod media;
#[path = "../../support/object_storage.rs"]
pub mod objects;
#[path = "../../support/docker_service.rs"]
pub mod service;
fn form(raw: &[u8]) -> Form {
    let mut form = Form::new();
    for part in raw.split(|b| *b == b'&') {
        assert!(part.contains(&b'='));
        let (k, v) = form_urlencoded::parse(part).next().unwrap();
        assert!(form.insert(k.into_owned(), v.into_owned()).is_none());
    }
    form
}
fn base_command(root: &std::path::Path, addr: std::net::SocketAddr) -> Command {
    let mut c = Command::new(&*BINARY);
    c.current_dir(source())
        .env("APP_BASE_PATH", root)
        .env("APP_PORT", addr.port().to_string())
        .env("APP_URL", format!("http://{addr}"))
        .env("APP_CONFIG_CACHE", root.join("config.json"))
        .env("APP_ROUTES_CACHE", root.join("routes.json"))
        .envs([
            ("APP_ENV", "testing"),
            ("APP_DEBUG", "false"),
            ("APP_HOST", "127.0.0.1"),
            ("APP_SUPPORTED_LOCALES", ""),
            ("APP_DISABLED_RUNNERS", "queue,schedule"),
            (
                "APP_KEY",
                "base64:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            ),
            ("CACHE_STORE", "file"),
            ("SESSION_DRIVER", "array"),
            ("DRIVER_HTTP", "1"),
        ]);
    c
}
fn artisan(
    root: &std::path::Path,
    cmd: &mut Command,
    args: &[&str],
    success: bool,
    private: &str,
    seconds: u64,
) -> String {
    let out = root.join("stdout");
    let err = root.join("stderr");
    cmd.arg("artisan")
        .args(args)
        .stdout(fs::File::create(&out).unwrap())
        .stderr(fs::File::create(&err).unwrap());
    let status = run(cmd, seconds);
    let stdout = fs::read_to_string(out).unwrap();
    let stderr = fs::read_to_string(err).unwrap();
    assert!(!format!("{stdout}{stderr}").contains(private));
    assert_eq!(status.success(), success, "{status} {stderr}");
    stdout
}

#[path = "moderation_protocol/tencent.rs"]
mod tencent;
fn text_form(req: &Request, key: &str, text: &str) -> Form {
    assert_eq!(
        req.header("content-type"),
        Some("application/x-www-form-urlencoded")
    );
    let mut fields = form(&req.body);
    assert_eq!(fields.remove(key).as_deref(), Some(text));
    fields
}
fn cloud_reply(text: &str, body: Value) -> Reply {
    let mut reply = Reply::json(body);
    reply.code = match text {
        "unauthorized" => 403,
        "rate" => 429,
        "unavailable" => 503,
        "redirect" => 302,
        _ => 200,
    };
    if text == "timeout" {
        reply.delay = Duration::from_millis(650);
    }
    reply
}

#[path = "moderation_protocol/aliyun.rs"]
mod aliyun;
fn raw(bytes: Vec<u8>) -> Reply {
    Reply {
        raw: Some(bytes),
        ..Reply::json(Value::Null)
    }
}
#[path = "moderation_protocol/callback.rs"]
mod callback;
#[path = "../../support/database_session.rs"]
pub mod db;

fn secret_directory(mount: &std::path::Path) {
    let mut create = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        create.mode(0o700);
    }
    create.create(mount).unwrap();
}
fn secret_file(path: &std::path::Path, credentials: Value) {
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o400);
    }
    let mut out = opts.open(path).unwrap();
    serde_json::to_writer(&mut out, &credentials).unwrap();
    #[cfg(windows)]
    {
        let mut perms = out.metadata().unwrap().permissions();
        perms.set_readonly(true);
        out.set_permissions(perms).unwrap();
    }
}
fn remove_secret(retired: &std::path::Path) {
    #[cfg(windows)]
    {
        let mut permissions = fs::metadata(retired).unwrap().permissions();
        permissions.set_readonly(false);
        fs::set_permissions(retired, permissions).unwrap();
    }
    fs::remove_file(retired).unwrap();
}

fn read_fixture_request(raw: &str) -> Request {
    use std::{io::Write, net::TcpStream};
    let socket = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let mut client = TcpStream::connect(socket.local_addr().unwrap()).unwrap();
    client.write_all(raw.as_bytes()).unwrap();
    Request::read(&mut socket.accept().unwrap().0)
}
#[test]
fn empty_lookup_without_length() {
    let req = read_fixture_request("GET /lookup HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!(req.uri, "/lookup");
    assert!(req.body.is_empty());
}
#[test]
#[should_panic(expected = "夹具请求缺少 Content-Length")]
fn submission_requires_length() {
    read_fixture_request("POST /submit HTTP/1.1\r\nHost: localhost\r\n\r\n");
}
#[test]
#[should_panic(expected = "夹具不支持传输编码")]
fn reject_chunked_lookup() {
    read_fixture_request("GET /lookup HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n");
}
#[path = "../../support/backend_gate.rs"]
mod gate;
#[path = "../../support/redis_service.rs"]
mod redis_service;
