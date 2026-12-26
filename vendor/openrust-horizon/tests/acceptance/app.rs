use acceptance::{Scratch, source, target_dir};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[path = "../../../../tests/support/child.rs"]
mod child;

pub fn binary() -> PathBuf {
    target_dir()
        .join("debug/examples")
        .join(format!("horizon-acceptance{}", env::consts::EXE_SUFFIX))
}

// 同一工作流预先构建应用。由 Docker 夹具注入真实子进程的环境，避免测试线程修改全局变量。
pub fn isolated(name: &str, case: impl FnOnce()) {
    if env::var("HORIZON_ACCEPTANCE_REDIS_DIRECT").as_deref() == Ok("1")
        && env::var_os("HORIZON_ACCEPTANCE_REDIS_CONTAINER").is_none()
    {
        assert_eq!(env::var("HORIZON_REQUIRE_REDIS").as_deref(), Ok("1"));
        let version = redis(&["INFO", "server"]);
        assert!(
            version
                .lines()
                .any(|line| line.starts_with("redis_version:8."))
        );
        case();
        return;
    }
    if env::var("HORIZON_TEST_CASE").as_deref() == Ok(name) {
        assert_eq!(env::var("HORIZON_REQUIRE_REDIS").as_deref(), Ok("1"));
        assert!(
            env::var("HORIZON_ACCEPTANCE_REDIS_CONTAINER")
                .unwrap()
                .starts_with("openrust-horizon-")
        );
        assert!(
            env::var("HORIZON_TEST_REDIS_URL")
                .unwrap()
                .contains("@127.0.0.1:")
        );
        case();
        println!("finished horizon case {name}");
        return;
    }
    assert!(
        binary().is_file(),
        "请先在同一工作流构建 horizon-acceptance"
    );
    let out = Command::new(env!("CARGO_BIN_EXE_horizon-redis"))
        .current_dir(source())
        .arg("--")
        .arg(env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture", "--include-ignored"])
        .env("HORIZON_TEST_CASE", name)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    println!("{text}");
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    assert!(
        out.status.success()
            && text
                .lines()
                .any(|line| line == format!("finished horizon case {name}")),
        "{name}: {}",
        out.status
    );
}

pub fn until<T>(ms: u64, seconds: u64, mut test: impl FnMut() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(value) = test() {
            return value;
        }
        assert!(
            started.elapsed() < Duration::from_secs(seconds),
            "等待状态超时"
        );
        thread::sleep(Duration::from_millis(ms));
    }
}

pub struct App {
    scratch: Scratch,
    pub vars: Vec<(&'static str, String)>,
}

impl App {
    pub fn new() -> Self {
        let scratch = Scratch::new("horizon");
        fs::File::create_new(scratch.path().join("database.sqlite")).unwrap();
        Self {
            scratch,
            vars: vec![],
        }
    }
    pub fn root(&self) -> &Path {
        self.scratch.path()
    }
    pub fn var(&mut self, k: &'static str, v: impl Into<String>) {
        self.vars.push((k, v.into()));
    }
    pub fn read(&self, name: &str) -> String {
        let path = self.root().join(name);
        if !path.try_exists().unwrap() {
            return String::new();
        }
        fs::read_to_string(path).unwrap()
    }
    pub fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(binary());
        cmd.current_dir(source())
            .args(args)
            .env("APP_BASE_PATH", self.root())
            .env("APP_ENV", "testing")
            .env("LOG_CHANNEL", "null")
            .envs(self.vars.iter().map(|(k, v)| (*k, v)))
            .stdin(Stdio::null());
        cmd
    }
    pub fn artisan(&self, args: &[&str]) -> Command {
        let mut cmd = self.command(&["artisan"]);
        cmd.args(args);
        cmd
    }
    pub fn run(&self, args: &[&str]) -> String {
        capture(self.artisan(args), &[0], 15)
    }
    pub fn probe(&self, key: &str, value: impl ToString) -> String {
        let mut cmd = self.command(&[]);
        cmd.env(key, value.to_string());
        capture(cmd, &[0], 15)
    }
    pub fn prepare(&self) {
        self.probe("HORIZON_PROBE_PREPARE_DATABASE", "1");
    }
    pub fn dispatch(&self, data: Value) -> String {
        self.dispatch_to("", data)
    }
    pub fn dispatch_to(&self, queue: &str, data: Value) -> String {
        let mut cmd = self.command(&[]);
        if !queue.is_empty() {
            cmd.env("HORIZON_PROBE_DISPATCH_QUEUE", queue);
        }
        cmd.env("HORIZON_PROBE_DISPATCH", data.to_string())
            .env("HORIZON_PROBE_DISPATCH_UUID", "1");
        let result = capture(cmd, &[0], 15).trim().to_owned();
        assert!(!result.is_empty());
        result
    }
    pub fn queue(&self, name: &str, command: &str, options: Value, master: bool) {
        self.probe("HORIZON_PROBE_COMMAND_QUEUE",json!({"action":"push","name":name,"command":command,"options":options,"master":master}));
    }
    pub fn status(&self, codes: &[i32]) -> Vec<Value> {
        serde_json::from_str(&capture(
            self.artisan(&["horizon:status", "--json"]),
            codes,
            15,
        ))
        .unwrap()
    }
    pub fn supervisor_status(&self, name: &str) -> String {
        capture(
            self.artisan(&["horizon:supervisor-status", name]),
            &[0, 1, 2],
            15,
        )
    }
}

pub fn capture(mut command: Command, codes: &[i32], seconds: u64) -> String {
    let scratch = Scratch::new("horizon-command");
    let stdout = scratch.path().join("stdout");
    let mut cmd = command
        .stdout(fs::File::create_new(&stdout).unwrap())
        .spawn()
        .unwrap();
    let result = child::wait(&mut cmd, seconds);
    let text = fs::read_to_string(stdout).unwrap();
    assert!(
        result.code().is_some_and(|c| codes.contains(&c)),
        "{:?} {result} {text}",
        command.get_args()
    );
    text
}

pub struct Process(pub Child);
impl Process {
    pub fn start(mut command: Command) -> Self {
        Self(command.spawn().unwrap())
    }
    pub fn alive(&mut self) {
        assert!(self.0.try_wait().unwrap().is_none());
    }
    pub fn finish(&mut self, seconds: u64, code: i32) {
        assert_eq!(child::wait(&mut self.0, seconds).code(), Some(code));
    }
    #[cfg(unix)]
    pub fn signal(&mut self, signal: rustix::process::Signal) {
        self.alive();
        rustix::process::kill_process(rustix::process::Pid::from_child(&self.0), signal).unwrap();
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            #[cfg(unix)]
            {
                use rustix::process::{Pid, Signal, kill_process};
                let _ = kill_process(Pid::from_child(&self.0), Signal::TERM);
                let start = Instant::now();
                while start.elapsed() < Duration::from_secs(10) {
                    if self.0.try_wait().ok().flatten().is_some() {
                        return;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
            }
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

// 使用与框架同版本的客户端，容器内的验收无需 Docker 套接字。
pub fn redis(args: &[&str]) -> String {
    let url = env::var("HORIZON_TEST_REDIS_URL").unwrap();
    let mut connection = redis::Client::open(url.as_str())
        .unwrap()
        .get_connection_with_timeout(Duration::from_secs(5))
        .unwrap();
    connection
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    connection
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let mut command = redis::cmd(args[0]);
    command.arg(&args[1..]);
    if args[0] == "LRANGE" {
        return command
            .query::<Vec<String>>(&mut connection)
            .unwrap()
            .join("\n");
    }
    command
        .query::<Option<String>>(&mut connection)
        .unwrap()
        .unwrap_or_default()
}

#[cfg(unix)]
pub fn ps(pid: u32, field: &str) -> String {
    let mut cmd = Command::new("ps");
    cmd.args(["-p", &pid.to_string(), "-o", field]);
    capture(cmd, &[0, 1], 5).trim().to_owned()
}

pub fn wait_status(child: &mut Child, seconds: u64) -> std::process::ExitStatus {
    child::wait(child, seconds)
}
