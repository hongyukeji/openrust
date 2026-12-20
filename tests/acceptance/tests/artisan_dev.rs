#![cfg(any(unix, windows))]
//! 使用真实 Artisan 进程、独立应用目录和 HTTP 服务核对开发服务器及 Pail。
#[path = "../../support/cargo_artifacts.rs"]
mod artifacts;
#[path = "../../support/child.rs"]
mod child;
#[path = "../../support/database_session.rs"]
pub mod db;
#[cfg(unix)]
#[path = "../../support/pty.rs"]
mod pty;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[cfg(windows)]
#[path = "artisan_dev/windows.rs"]
mod terminal;
#[cfg(unix)]
#[path = "artisan_dev/terminal.rs"]
mod terminal;
use acceptance::{Scratch, run, source};
use serde_json::Value;
use std::{
    fs,
    net::{SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::LazyLock,
    thread,
    time::{Duration, Instant},
};

static MAIN: LazyLock<PathBuf> = LazyLock::new(|| {
    artifacts::binary(
        &artifacts::build(&["build", "--bin", "main", "--features", "pail"]),
        "main",
    )
});

struct App {
    tmp: Scratch,
    db: db::Database,
    addr: SocketAddr,
    production: bool,
    cache_store: &'static str,
}
impl App {
    fn new(driver: &'static str, production: bool) -> Self {
        let tmp = Scratch::new("artisan-dev");
        for sub in ["public", "resources/views", "storage/app/public"] {
            fs::create_dir_all(tmp.path().join(sub)).unwrap();
        }
        let db = db::Database::new(driver, tmp.path());
        Self {
            tmp,
            db,
            addr: address(),
            production,
            cache_store: "array",
        }
    }
    fn root(&self) -> &Path {
        self.tmp.path()
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(&*MAIN);
        c.current_dir(source()).args(args);
        self.db.configure(&mut c);
        for key in [
            "APP_CONFIG_CACHE",
            "APP_PACKAGES_CACHE",
            "APP_ROUTES_CACHE",
            "APP_EVENTS_CACHE",
            "APP_VIEW_CACHE",
            "VAPOR_SSM_PATH",
            "PAIL_TESTS",
            "NO_COLOR",
            "FORCE_COLOR",
            "APP_DISABLED_RUNNERS",
        ] {
            c.env_remove(key);
        }
        c.env("APP_BASE_PATH", self.root())
            .env(
                "APP_ENV",
                if self.production {
                    "production"
                } else {
                    "local"
                },
            )
            .env("APP_URL", format!("http://{}", self.addr))
            .env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", self.addr.port().to_string())
            .env("SERVER_PORT", self.addr.port().to_string())
            .env("APP_DEBUG", "false")
            .env(
                "APP_KEY",
                "base64:YWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWFhYWE=",
            )
            .env("SESSION_DRIVER", "array")
            .env("CACHE_STORE", self.cache_store)
            .env("QUEUE_CONNECTION", "database")
            .env("LOG_CHANNEL", "single")
            .env("TERM", "xterm-256color");
        if self.production {
            c.env("NO_COLOR", "1")
                .env("APP_DISABLED_RUNNERS", "queue,schedule,reverb,grpc");
        }
        if self.root().join("bin").is_dir() {
            use std::env;
            let paths = env::var_os("PATH").unwrap();
            c.env(
                "PATH",
                env::join_paths(
                    std::iter::once(self.root().join("bin")).chain(env::split_paths(&paths)),
                )
                .unwrap(),
            );
        }
        c
    }
    fn cli(&self, args: &[&str], timeout: u64) -> String {
        let file = self.root().join("stdout");
        let mut c = self.command(&["artisan"]);
        assert!(
            run(
                c.args(args).stdout(fs::File::create(&file).unwrap()),
                timeout
            )
            .success(),
            "{args:?}"
        );
        fs::read_to_string(file).unwrap()
    }
    fn sessions(&self) -> Vec<PathBuf> {
        let p = self.root().join("storage/pail");
        if !p.exists() {
            return vec![];
        }
        fs::read_dir(p)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|ext| ext == "pail"))
            .collect()
    }
    fn event(&self) -> Option<Value> {
        for file in self.sessions() {
            for s in fs::read_to_string(file).unwrap().lines() {
                let Ok(v) = serde_json::from_str::<Value>(s) else {
                    continue;
                };
                let origin = &v["context"]["__pail"]["origin"];
                if origin["type"] == "http"
                    && origin["path"] == "/"
                    && v["context"]["status"] == 500
                {
                    return Some(v);
                }
            }
        }
        None
    }
    fn http(&self, path: &str) -> Option<(u16, String)> {
        let out = Command::new("curl")
            .args([
                "-qs",
                "--noproxy",
                "*",
                "--max-time",
                if self.production { "2" } else { "0.5" },
                "-w",
                "\n%{http_code}",
                &format!("http://{}{path}", self.addr),
            ])
            .output()
            .unwrap();
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8(out.stdout).unwrap();
        let (body, status) = text.rsplit_once('\n').unwrap();
        Some((status.parse().unwrap(), body.into()))
    }
    fn ready(&self) -> bool {
        self.http("/up").is_some_and(|(s, _)| s == 200)
    }
    fn stopped(&self, pids: &[u32]) {
        assert!(self.sessions().is_empty());
        assert!(TcpStream::connect_timeout(&self.addr, Duration::from_millis(500)).is_err());
        for pid in pids {
            assert!(!terminal::alive(*pid), "残留进程 {pid}");
        }
    }
}

fn address() -> SocketAddr {
    TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
}
fn until(seconds: u64, why: &str, mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(start.elapsed() < Duration::from_secs(seconds), "{why}");
        thread::sleep(Duration::from_millis(20));
    }
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().unwrap().is_none() {
            terminal::cleanup(&mut self.0);
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
fn spawn(mut c: Command, log: &Path) -> Process {
    #[cfg(windows)]
    terminal::console(&mut c);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    c.stdin(Stdio::null());
    if c.get_args().any(|arg| arg == "--json") {
        c.stdout(Stdio::piped()).stderr(Stdio::piped());
    } else {
        let file = fs::File::create(log).unwrap();
        c.stdout(file.try_clone().unwrap()).stderr(file);
    }
    Process(c.spawn().unwrap())
}
#[cfg(windows)]
fn signal(p: &mut Process, _: bool) {
    terminal::signal(p);
}
#[cfg(unix)]
fn signal(p: &mut Process, terminate: bool) {
    assert!(p.0.try_wait().unwrap().is_none());
    {
        use rustix::process::{Pid, Signal, kill_process};
        kill_process(
            Pid::from_child(&p.0),
            if terminate { Signal::TERM } else { Signal::INT },
        )
        .unwrap();
    }
}
#[test]
fn guest_report() {
    guest("sqlite")
}
#[test]
fn mysql_guest_report() {
    db::isolated("mysql_guest_report", "mysql", || guest("mysql"))
}
fn guest(driver: &'static str) {
    let app = App::new(driver, true);
    let log = app.root().join("pail.log");
    let mut pail = spawn(app.command(&["artisan", "pail", "--timeout=8"]), &log);
    until(5, "未创建 Pail 会话", || {
        assert!(
            pail.0.try_wait().unwrap().is_none(),
            "{}",
            fs::read_to_string(&log).unwrap()
        );
        app.sessions().len() == 1
    });
    let session = app.sessions().pop().unwrap();
    let mut server = spawn(app.command(&[]), &app.root().join("server.log"));
    until(10, "HTTP 启动", || {
        assert!(server.0.try_wait().unwrap().is_none());
        if let Some((code, body)) = app.http("/") {
            assert_eq!(code, 500, "{body}");
            true
        } else {
            false
        }
    });
    let event = app.event().expect("未记录 500");
    let ctx = &event["context"];
    let origin = &ctx["__pail"]["origin"];
    assert_eq!(origin["method"], "GET");
    for k in ["auth_id", "auth_email"] {
        assert_eq!(origin.get(k), Some(&Value::Null));
    }
    assert!(ctx.get("exception").is_some());
    fs::write(
        app.root().join("resources/views/welcome.blade.html"),
        "recovered",
    )
    .unwrap();
    assert_eq!(app.http("/"), Some((200, "recovered".into())));
    signal(&mut server, false);
    assert!(child::wait(&mut server.0, 10).success());
    assert!(child::wait(&mut pail.0, 12).success());
    assert!(!session.exists());
    let output = fs::read_to_string(log).unwrap();
    assert!(
        output.contains("GET") && output.contains("Maximum execution time exceeded."),
        "{output}"
    );
    assert!(!app.cli(&["inspire"], 10).trim().is_empty());
    app.stopped(&[]);
}
use terminal::descendants;

fn reports(app: &App) -> Option<String> {
    let record = app.event()?;
    assert!(
        record["context"]["exception"]
            .to_string()
            .contains("View not found."),
        "{record}"
    );
    Some(record["message"].as_str().unwrap().to_owned())
}
fn json_mode(app: &App) {
    let output = app.root().join("events");
    let mut dev = spawn(app.command(&["artisan", "dev", "--json"]), &output);
    let mut out = dev.0.stdout.take().unwrap();
    let mut err = dev.0.stderr.take().unwrap();
    let mut file = fs::File::create(&output).unwrap();
    let mut errors = fs::File::create(app.root().join("errors")).unwrap();
    let reader = thread::spawn(move || std::io::copy(&mut out, &mut file).unwrap());
    let stderr = thread::spawn(move || std::io::copy(&mut err, &mut errors).unwrap());
    until(20, "开发服务器未启动", || {
        app.ready() && app.sessions().len() == 1
    });
    assert_eq!(app.http("/").unwrap().0, 500);
    until(20, "Pail 未收到异常", || app.event().is_some());
    let msg = reports(app).unwrap();
    let events = || {
        let text = fs::read(&output).unwrap();
        text.split_inclusive(|b| *b == b'\n')
            .filter(|s| s.ends_with(b"\n"))
            .map(|line| serde_json::from_slice::<Value>(line).unwrap())
            .collect::<Vec<_>>()
    };
    until(20, "日志未转发", || {
        events()
            .iter()
            .any(|v| v["label"] == "logs" && v["text"].as_str().is_some_and(|s| s.contains(&msg)))
    });
    let started = events()
        .into_iter()
        .filter(|v| v["type"] == "start")
        .map(|v| (v["label"].as_str().unwrap().to_string(), v))
        .collect::<std::collections::BTreeMap<_, _>>();
    assert_eq!(
        started.keys().map(String::as_str).collect::<Vec<_>>(),
        ["logs", "queue", "server"]
    );
    assert_eq!(started["logs"]["command"], "./artisan pail --timeout=0");
    assert!(descendants(started["logs"]["pid"].as_u64().unwrap().try_into().unwrap()).is_empty());
    let pids = descendants(dev.0.id());
    assert!(pids.len() >= 4, "{pids:?}");
    signal(&mut dev, true);
    assert!(child::wait(&mut dev.0, 12).success());
    until(5, "子进程没有关闭输出管道", || {
        reader.is_finished() && stderr.is_finished()
    });
    reader.join().unwrap();
    stderr.join().unwrap();
    let all = events();
    let last = all.last().unwrap();
    assert_eq!(last["type"], "done");
    assert_eq!(last["code"], 0);
    assert!(
        !all.iter()
            .any(|v| v["type"] == "failed" || v["type"] == "error")
    );
    app.stopped(&pids);
}

#[test]
fn mysql_dev() {
    db::isolated("mysql_dev", "mysql", || {
        let app = App::new("mysql", false);
        let list: Vec<Value> = serde_json::from_str(&app.cli(&["dev:list", "--json"], 15)).unwrap();
        assert_eq!(
            list.iter()
                .map(|v| v["name"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["server", "queue", "logs"]
        );
        assert!(app.sessions().is_empty());
        app.cli(&["migrate", "--force"], 30);
        json_mode(&app);

        #[cfg(unix)]
        let mut app = app;
        #[cfg(unix)]
        for mode in ["--tabs", "--stream"] {
            app.addr = address();
            terminal::logs(&app, mode);
        }
        assert!(!app.cli(&["inspire"], 15).trim().is_empty());
    });
}
