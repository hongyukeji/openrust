use super::*;
use rustix::process::{Pid, Signal, kill_process};
use std::{
    collections::BTreeMap,
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
pub(super) struct Node {
    root: Scratch,
    binary: PathBuf,
    pub http: u16,
    pub port: u16,
    pub env: BTreeMap<&'static str, String>,
}
impl Node {
    pub fn new(binary: &Path) -> Self {
        let http = port();
        let ws = port();
        Self {
            root: Scratch::new("reverb"),
            binary: binary.into(),
            http,
            port: ws,
            env: BTreeMap::from([
                ("APP_URL", "http://127.0.0.1".into()),
                ("APP_HOST", "127.0.0.1".into()),
                ("APP_PORT", http.to_string()),
                ("CACHE_STORE", "file".into()),
                ("REVERB_ENABLED", "true".into()),
                ("APP_DISABLED_RUNNERS", "queue".into()),
                ("REVERB_SERVER_HOST", "127.0.0.1".into()),
                ("REVERB_SERVER_PORT", ws.to_string()),
                ("REVERB_APP_KEY", "probe".into()),
                ("REVERB_APP_SECRET", SECRET.into()),
                ("REVERB_APP_ID", "42".into()),
                ("REVERB_HOST", "configured-reverb.example.test".into()),
            ]),
        }
    }
    pub fn scaled(binary: &Path, channel: &str, addr: SocketAddr) -> Self {
        let mut node = Self::new(binary);
        node.env.extend([
            ("REVERB_SCALING_CHANNEL", channel.to_owned()),
            ("REDIS_URL", format!("redis://{addr}/0")),
            ("REDIS_TIMEOUT", "3".to_owned()),
        ]);
        node
    }
    pub fn cmd(&self) -> Command {
        let mut c = Command::new(&self.binary);
        for key in [
            "APP_CONFIG_CACHE",
            "REDIS_URL",
            "REDIS_HOST",
            "REVERB_SCALING_ENABLED",
            "REVERB_MODE",
            "REDIS_PASSWORD",
            "DB_URL",
            "DATABASE_URL",
        ] {
            c.env_remove(key);
        }
        c.env("APP_BASE_PATH", self.root.path()).envs(&self.env);
        c
    }
    pub fn command(&self, args: &[&str]) -> String {
        let (out, err, ok) = capture(self.cmd().arg("artisan").args(args), 10);
        assert!(ok, "{args:?}: {out} {err}");
        out
    }
    pub fn embedded(&self) -> Server {
        let mut s = self.start(&[]);
        s.ready(self.http);
        assert_eq!(
            http::request(
                addr(self.http),
                "GET",
                "/up",
                "*/*",
                [],
                "",
                Duration::from_secs(3)
            )
            .unwrap()
            .status(),
            200
        );
        s
    }
    pub fn standalone(&self) -> Server {
        self.start(&["artisan", "reverb:start", &format!("--port={}", self.port)])
    }
    pub fn start(&self, args: &[&str]) -> Server {
        let log = Scratch::new("node");
        let child = self
            .cmd()
            .args(args)
            .stdout(fs::File::create_new(log.path().join("out")).unwrap())
            .stderr(fs::File::create_new(log.path().join("err")).unwrap())
            .spawn()
            .unwrap();
        let mut s = Server { child, log };
        s.ready(self.port);
        s
    }
}
pub(super) fn capture(cmd: &mut Command, seconds: u64) -> (String, String, bool) {
    let scratch = Scratch::new("reverb-command");
    let mut c = cmd
        .stdout(fs::File::create_new(scratch.path().join("out")).unwrap())
        .stderr(fs::File::create_new(scratch.path().join("err")).unwrap())
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let ok = child::wait(&mut c, seconds).success();
    (
        fs::read_to_string(scratch.path().join("out")).unwrap(),
        fs::read_to_string(scratch.path().join("err")).unwrap(),
        ok,
    )
}
pub(super) struct Server {
    child: Child,
    log: Scratch,
}
impl Server {
    fn ready(&mut self, p: u16) {
        for _ in 0..200 {
            self.live();
            if TcpStream::connect(addr(p)).is_ok() {
                return;
            }
            thread::sleep(Duration::from_millis(25));
        }
        panic!("监听端口 {p} 启动超时");
    }
    pub fn live(&mut self) {
        assert!(
            self.child.try_wait().unwrap().is_none(),
            "{:?}",
            self.logs()
        );
    }
    fn logs(&self) -> (String, String) {
        let read = |name| fs::read_to_string(self.log.path().join(name)).unwrap();
        (read("out"), read("err"))
    }
    pub fn terminate(&mut self) {
        kill_process(Pid::from_child(&self.child), Signal::TERM).unwrap();
    }
    pub fn finish(mut self, secs: u64) -> (String, String) {
        assert!(
            child::wait(&mut self.child, secs).success(),
            "{:?}",
            self.logs()
        );
        self.logs()
    }
    pub fn stop(mut self, secs: u64) {
        self.terminate();
        self.finish(secs);
    }
    pub fn kill(mut self) {
        self.child.kill().unwrap();
        assert!(!child::wait(&mut self.child, 5).success());
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
