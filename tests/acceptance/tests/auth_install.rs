//! 在干净应用中检验 Fortify、Passkeys 和安装器生成的认证组合。
#![cfg(unix)]
#[path = "auth_install/browser.rs"]
mod browser;
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/otp.rs"]
mod otp;
#[path = "auth_install/scaffold.rs"]
mod scaffold;
#[path = "../../support/docker_service.rs"]
pub mod service;

use acceptance::{Scratch, run, source};
use base64::{Engine, engine::general_purpose::STANDARD};
use otp::totp;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    net::TcpListener,
    path::PathBuf,
    process::Command,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};
use url::Url;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Fortify,
    Passkeys,
    Custom,
    Init,
}
struct App {
    root: PathBuf,
    binary: PathBuf,
    origin: String,
    port: u16,
    mail: service::Service,
    kind: Kind,
    settings: BTreeMap<&'static str, String>,
}
impl App {
    fn configure(&self, cmd: &mut Command) {
        cmd.current_dir(&self.root)
            .envs(&self.settings)
            .env("APP_BASE_PATH", &self.root);
        for key in [
            "APP_CONFIG_CACHE",
            "APP_PACKAGES_CACHE",
            "APP_ROUTES_CACHE",
            "APP_EVENTS_CACHE",
            "APP_VIEW_CACHE",
            "APP_STORAGE_PATH",
            "MAIL_URL",
            "MAIL_USERNAME",
            "MAIL_PASSWORD",
        ] {
            cmd.env_remove(key);
        }
        if self.kind == Kind::Init {
            cmd.env_remove("APP_KEY");
        }
    }
    fn call(&self, args: &[&str], ok: bool) -> String {
        let mut cmd = Command::new(&self.binary);
        self.configure(&mut cmd);
        let scratch = Scratch::new("auth-cmd");
        let out = scratch.path().join("output");
        cmd.arg("artisan")
            .args(args)
            .stdout(fs::File::create_new(&out).unwrap());
        let status = run(&mut cmd, if args[0] == "install:init" { 900 } else { 30 });
        assert_eq!(status.success(), ok, "{args:?} {status}");
        fs::read_to_string(out).unwrap()
    }
    fn cli(&self, args: &[&str]) -> String {
        self.call(args, true)
    }
    fn cargo(&self, args: &[&str]) {
        let space = Command::new("df")
            .arg("-kP")
            .arg(&self.root)
            .output()
            .unwrap();
        assert!(space.status.success());
        assert!(
            String::from_utf8(space.stdout)
                .unwrap()
                .lines()
                .last()
                .unwrap()
                .split_whitespace()
                .nth(3)
                .unwrap()
                .parse::<u64>()
                .unwrap()
                > 31_250_000
        );
        let mut cmd = acceptance::cargo();
        self.configure(&mut cmd);
        // 最低版本工具链可以只安装编译器，格式和严格检查仍须单独执行。
        if matches!(args[0], "fmt" | "clippy")
            && let Some(tools) = env::var_os("TEST_AUTH_TOOLS_TOOLCHAIN")
        {
            cmd.env("RUSTUP_TOOLCHAIN", tools);
        }
        assert!(run(cmd.args(args), 1200).success(), "{args:?}");
    }
    fn inbox(&self, path: &str) -> Value {
        let out = Command::new("curl")
            .args([
                "--disable",
                "--silent",
                "--show-error",
                "--fail",
                "--max-time",
                "5",
                "--noproxy",
                "*",
            ])
            .arg(format!("http://{}/api/v1/{path}", self.mail.address(8025)))
            .output()
            .unwrap();
        assert!(out.status.success());
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn messages(&self, count: u64) -> Value {
        let list = self.inbox("messages");
        assert_eq!(list["total"], count);
        list
    }
    fn link(&self, count: u64, route: &str) -> String {
        let list = self.messages(count);
        let id = list["messages"][0]["ID"].as_str().unwrap();
        let message = self.inbox(&format!("message/{id}"));
        let text = format!(
            "{}\n{}",
            message["Text"].as_str().unwrap_or_default(),
            message["HTML"].as_str().unwrap_or_default()
        );
        let links = regex::Regex::new(r#"https?://[^\s<>"']+"#).unwrap();
        let link = links
            .find_iter(&text)
            .find(|m| m.as_str().contains(route))
            .expect("邮件缺少链接")
            .as_str();
        link.trim_end_matches(['.', ')'])
            .replace("&amp;", "&")
            .replace("&#x2F;", "/")
            .replace("&#47;", "/")
    }
    fn probe_status(&self, path: &str, accept: &str, seconds: u64) -> Result<u16, String> {
        let output = Command::new("curl")
            .args([
                "--disable",
                "--silent",
                "--show-error",
                "--noproxy",
                "*",
                "--proto",
                "=http",
                "--max-time",
                &seconds.to_string(),
                "--header",
                &format!("Accept: {accept}"),
                "--output",
                "/dev/null",
                "--write-out",
                "%{http_code}",
            ])
            .arg(format!("{}{path}", self.origin))
            .output()
            .unwrap();
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
        }
        String::from_utf8_lossy(&output.stdout)
            .parse()
            .map_err(|error| format!("无效的 HTTP 状态码，{error}"))
    }
    fn serve(&self, pristine: bool) {
        use rustix::process::{Pid, Signal, kill_process};
        let mut command = Command::new(&self.binary);
        self.configure(&mut command);
        let mut child = command.spawn().unwrap();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let until = Instant::now() + Duration::from_secs(if pristine { 30 } else { 20 });
            if pristine {
                loop {
                    let health = self.probe_status("/up", "*/*", 1);
                    if health == Ok(200) {
                        break;
                    }
                    assert!(
                        child.try_wait().unwrap().is_none() && Instant::now() < until,
                        "初始应用的 GET /up 未就绪，{health:?}"
                    );
                    thread::sleep(Duration::from_millis(100));
                }
                for (path, accept, status, seconds) in [
                    ("/", "text/html", 200, 3),
                    ("/api/user", "application/json", 401, 5),
                ] {
                    assert_eq!(
                        self.probe_status(path, accept, seconds),
                        Ok(status),
                        "GET {path}"
                    );
                }
            } else {
                while std::net::TcpStream::connect(("127.0.0.1", self.port)).is_err() {
                    assert!(
                        child.try_wait().unwrap().is_none() && Instant::now() < until,
                        "应用未启动"
                    );
                    thread::sleep(Duration::from_millis(50));
                }
                browser::check(self);
                if matches!(self.kind, Kind::Passkeys | Kind::Custom) {
                    let mut node =
                        Command::new(env::var_os("NODE_PATH").unwrap_or_else(|| "node".into()));
                    self.configure(&mut node);
                    node.env(
                        "TEST_PASSKEY_MODEL",
                        if self.kind == Kind::Custom { "1" } else { "0" },
                    )
                    .arg(source().join("tests/auth/passkeys_http.mjs"))
                    .arg(&self.origin)
                    .arg(env::var_os("PASSKEYS_CLIENT_BUNDLE").expect("提供已构建的官方 JS"));
                    assert!(run(&mut node, 120).success());
                }
            }
        }));
        if let Err(error) = result {
            let _ = child.kill();
            let _ = child.wait();
            std::panic::resume_unwind(error)
        }
        kill_process(Pid::from_child(&child), Signal::INT).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            if Instant::now() >= end {
                let _ = child.kill();
                let _ = child.wait();
                panic!("HTTP 未按时关停");
            }
            thread::sleep(Duration::from_millis(20));
        }
        assert!(child.wait().unwrap().success());
    }
}

fn run_case(driver: &'static str, kind: Kind) {
    let scratch = Scratch::new("fortify");
    let source = source();
    let database_fixture = db::Database::new(
        if driver == "postgres" {
            "pgsql"
        } else {
            driver
        },
        scratch.path(),
    );
    let database = env::var(if driver == "postgres" {
        "TEST_POSTGRES_URL"
    } else {
        "TEST_MYSQL_URL"
    })
    .unwrap();
    let url = Url::parse(&database).unwrap();
    assert!(matches!(
        (driver, url.scheme()),
        ("postgres", "postgres" | "postgresql") | ("mysql", "mysql")
    ));
    // install:init 从默认骨架启动，直接执行 fortify:install 需先启用扩展。
    let binary = if kind == Kind::Init {
        acceptance::build(&source, &[])
    } else {
        acceptance::build(&source, &["fortify"])
    };
    let root = scratch.application(&source);
    let mailroot = scratch.path().join("mailpit");
    fs::create_dir(&mailroot).unwrap();
    let mail = service::Service::smtp(
        &mailroot,
        &[
            "--disable-version-check",
            "--smtp-disable-rdns",
            "--database=/fixture/auth.sqlite",
        ],
    );
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let origin = format!(
        "http://{}:{port}",
        if kind == Kind::Fortify {
            "127.0.0.1"
        } else {
            "localhost"
        }
    );
    let mut settings = BTreeMap::from([
        ("APP_ENV", "testing".to_owned()),
        ("APP_DEBUG", "false".into()),
        ("APP_URL", origin.clone()),
        ("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc".into()),
        ("APP_PORT", port.to_string()),
        ("SERVER_PORT", port.to_string()),
        ("SESSION_DRIVER", "array".into()),
        ("CACHE_STORE", "array".into()),
        ("DB_CONNECTION", database_fixture.driver.to_owned()),
        ("DB_URL", database),
        (
            "DB_PREFIX",
            if kind == Kind::Init {
                "ia_"
            } else {
                "fortify_generated_"
            }
            .into(),
        ),
        ("BCRYPT_ROUNDS", "4".into()),
        ("MAIL_MAILER", "smtp".into()),
        ("MAIL_HOST", "127.0.0.1".into()),
        ("MAIL_PORT", mail.address(1025).port().to_string()),
        ("MAIL_SCHEME", "smtp".into()),
        ("MAIL_FROM_ADDRESS", "noreply@example.test".into()),
        ("NO_COLOR", "1".into()),
    ]);
    if kind != Kind::Init {
        settings.insert("APP_KEY", format!("base64:{}", STANDARD.encode([b'a'; 32])));
    }
    let app = App {
        root,
        binary,
        origin,
        port,
        mail,
        kind,
        settings,
    };
    if kind == Kind::Init {
        app.install_init(&url);
    }
    app.scaffold();
    app.cargo(&["fmt", "--all"]);
    app.cli(&["fortify:install"]);
    app.cargo(&[
        "build",
        "--offline",
        "--locked",
        "--features",
        "fortify",
        "--bin",
        "main",
    ]);
    app.cli(&["migrate", "--force", "--no-interaction"]);
    app.cli(&["fortify:install"]);
    app.serve(false);
    app.cli(&[
        "migrate:rollback",
        "--step=1",
        "--force",
        "--no-interaction",
    ]);
    app.cli(&["migrate", "--force", "--no-interaction"]);
    app.cargo(&[
        "clippy",
        "--offline",
        "--locked",
        "--bin",
        "main",
        "--features",
        "fortify",
        "--",
        "-D",
        "warnings",
    ]);
    app.cargo(&[
        "build",
        "--offline",
        "--locked",
        "--no-default-features",
        "--bin",
        "main",
    ]);
}
static LOCK: Mutex<()> = Mutex::new(());
macro_rules! matrix{
  ($($case:ident:$driver:literal,$kind:ident;)+)=>{$(
    #[test]
    fn $case(){
       let _lock=LOCK.lock().unwrap_or_else(|e|e.into_inner());
       db::isolated_with_timeout(stringify!($case),$driver,5400,||run_case($driver,Kind::$kind));
    }
  )+};
}
matrix! {
 fortify_mysql:"mysql",Fortify;
 fortify_postgres:"postgres",Fortify;
 init_mysql:"mysql",Init;
 init_postgres:"postgres",Init;
 passkeys_mysql:"mysql",Passkeys;
 passkeys_postgres:"postgres",Passkeys;
 custom_mysql:"mysql",Custom;
 custom_postgres:"postgres",Custom;
}
