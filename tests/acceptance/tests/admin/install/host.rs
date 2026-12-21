use super::*;
use std::{
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};
pub(super) struct Rejection {
    port: u16,
    live: Arc<AtomicBool>,
    task: Option<thread::JoinHandle<()>>,
}
impl Rejection {
    fn new() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let live = Arc::new(AtomicBool::new(true));
        let flag = live.clone();
        let task = Some(thread::spawn(move || {
            while flag.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        stream.write_all(b"421 fixture unavailable\r\n").unwrap()
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    Err(e) => panic!("{e}"),
                }
            }
        }));
        Self { port, live, task }
    }
}
impl Drop for Rejection {
    fn drop(&mut self) {
        self.live.store(false, Ordering::Relaxed);
        self.task.take().unwrap().join().unwrap();
    }
}
pub(super) enum Mail {
    Reject(Rejection),
    Smtp(service::Service),
}
impl Mail {
    fn port(&self) -> u16 {
        match self {
            Self::Reject(r) => r.port,
            Self::Smtp(s) => s.address(1025).port(),
        }
    }
    fn api(&self, path: &str) -> Value {
        let Self::Smtp(service) = self else {
            panic!("拒信服务没有邮箱")
        };
        let out = Command::new("curl")
            .args(["-qsSf", "--noproxy", "*", "--max-time", "5"])
            .arg(format!("http://{}/api/v1/{path}", service.address(8025)))
            .output()
            .unwrap();
        assert!(out.status.success());
        serde_json::from_slice(&out.stdout).unwrap()
    }
    pub fn empty(&self) {
        if matches!(self, Self::Smtp(_)) {
            assert_eq!(self.api("messages")["total"], 0);
        }
    }
    pub fn message(&self, total: u64, index: usize) -> Value {
        let list = self.api("messages");
        assert_eq!(list["total"], total);
        let id = list["messages"][index]["ID"].as_str().unwrap();
        let path = format!("message/{id}");
        self.api(&path)
    }
}
impl Host {
    pub(super) fn new(tmp: &Scratch, bin: &Path, mode: Mode) -> Self {
        let root = tmp.path().join("site");
        fs::create_dir(&root).unwrap();
        let db = root.join("app.sqlite");
        fs::File::create_new(&db).unwrap();
        let binary = root.join(bin.file_name().unwrap());
        if fs::hard_link(bin, &binary).is_err() {
            fs::copy(bin, &binary).unwrap();
        }
        let mail = if mode.api {
            Mail::Reject(Rejection::new())
        } else {
            let folder = tmp.path().join("mailpit");
            fs::create_dir(&folder).unwrap();
            Mail::Smtp(service::Service::smtp(
                &folder,
                &[
                    "--disable-version-check",
                    "--smtp-disable-rdns",
                    "--database=/fixture/admin.sqlite",
                ],
            ))
        };
        let preview = std::env::var("TEST_ADMIN_PREVIEW_PORT")
            .map(|s| s.parse::<u16>().unwrap())
            .unwrap_or(0);
        let port = TcpListener::bind(("127.0.0.1", preview))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let host = if mode.fortify {
            "localhost"
        } else {
            "127.0.0.1"
        };
        let base = format!("http://{host}:{port}");
        if mode.inertia {
            let dist = PathBuf::from(
                std::env::var_os("TEST_ADMIN_INERTIA_BUILD").expect("需要隔离构建的前端产物"),
            );
            let target = root.join("public/build");
            fs::create_dir_all(&target).unwrap();
            copy(&dist, &target);
        }
        Self {
            mode,
            root,
            binary,
            db,
            base,
            port,
            mail,
        }
    }
    pub fn queue(&self) -> &'static str {
        if self.mode.inbox || self.mode.queue {
            "database"
        } else {
            "sync"
        }
    }
    pub fn command(&self) -> Command {
        let mut cmd = site::command(&self.binary, &self.root);
        if self.mode.local_catalog {
            cmd.env("APP_ENV", "local");
        }
        cmd.env("PATH", &self.root)
            .env("APP_URL", &self.base)
            .env("APP_HOST", "127.0.0.1")
            .env("APP_PORT", self.port.to_string())
            .env("DB_CONNECTION", "sqlite")
            .env("DB_DATABASE", &self.db)
            .env(
                "SESSION_DRIVER",
                if self.mode.sessions {
                    "database"
                } else {
                    "file"
                },
            )
            .env("SESSION_ENCRYPT", "false")
            .env("QUEUE_CONNECTION", self.queue())
            .env("INERTIA_HOME", self.mode.inertia.to_string())
            .env("MAIL_MAILER", "log")
            .env("MAIL_HOST", "127.0.0.1")
            .env("MAIL_SCHEME", "smtp")
            .env("MAIL_PORT", self.mail.port().to_string())
            .env("MAIL_FROM_ADDRESS", "default@example.test")
            .env("MAIL_FROM_NAME", "Host")
            .env_remove("MAIL_URL")
            .env_remove("MAIL_USERNAME")
            .env_remove("MAIL_PASSWORD");
        if self.mode.queue {
            cmd.env("APP_DISABLED_RUNNERS", "queue,schedule");
        }
        cmd
    }
    pub fn cli(&self, args: &[&str]) {
        assert!(
            run(self.command().arg("artisan").args(args), 30).success(),
            "{args:?}"
        );
    }
}
fn copy(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            fs::create_dir(&dest).unwrap();
            copy(&entry.path(), &dest);
        } else {
            assert!(kind.is_file());
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}
