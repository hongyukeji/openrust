//! 子进程必须在断言失败时也被回收。正常路径还要验证服务的退出码。
use super::{App, http};
use acceptance::Scratch;
use std::{
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

struct Process(Child);
impl Process {
    fn start(command: &mut Command) -> Self {
        Self(command.stdin(Stdio::null()).spawn().unwrap())
    }
    fn alive(&mut self) {
        assert!(self.0.try_wait().unwrap().is_none(), "验收进程提前退出");
    }
    fn marker(&mut self, path: &Path) {
        let end = Instant::now() + Duration::from_secs(5);
        while !path.is_file() {
            self.alive();
            assert!(Instant::now() < end, "等待 {path:?} 超时");
            thread::sleep(Duration::from_millis(25));
        }
    }
    fn finish(mut self, expected: i32, secs: u64) {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(result) = self.0.try_wait().unwrap() {
                assert_eq!(result.code(), Some(expected));
                break;
            }
            assert!(Instant::now() < end, "子进程退出超时");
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

pub struct Replica {
    pub port: u16,
    pub url: String,
    process: Process,
}
impl Replica {
    pub fn stop(mut self) {
        self.process.alive();
        #[cfg(unix)]
        {
            assert!(
                Command::new("kill")
                    .args(["-TERM", &self.process.0.id().to_string()])
                    .status()
                    .unwrap()
                    .success()
            );
            self.process.finish(0, 15);
        }
        #[cfg(windows)]
        {
            self.process.0.kill().unwrap();
            self.process.finish(1, 15);
        }
    }
}

impl App {
    pub fn replica(&self, port: u16, factor: bool) -> Replica {
        let mut cmd = self.command();
        cmd.env("APP_PORT", port.to_string());
        if factor {
            cmd.env("USER_TWO_FACTOR", "true");
        }
        let mut process = Process::start(&mut cmd);
        let address = ([127, 0, 0, 1], port).into();
        let until = Instant::now() + Duration::from_secs(10);
        while std::net::TcpStream::connect(address).is_err() {
            process.alive();
            assert!(Instant::now() < until, "HTTP 未就绪");
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            http::request(address, "GET", "/up", "*/*", [], "", Duration::from_secs(2))
                .unwrap()
                .status(),
            200
        );
        Replica {
            port,
            url: format!("http://localhost:{port}"),
            process,
        }
    }
    pub fn coordination(&self) {
        #[cfg(not(windows))]
        let mut command = self.command();
        #[cfg(windows)]
        let mut command = {
            let lock = self.artifacts.join("migration-lock.exe");
            fs::copy(&self.binary, &lock).unwrap();
            self.configured(&lock)
        };
        let mut owner = Process::start(command.args(["artisan", "init-full-test:migration-lock"]));
        owner.marker(&self.artifacts.join("migration-ready"));
        let migrate = ["migrate", "--isolated=12", "--no-interaction"];
        assert!(
            self.execute(&migrate, &[], Some(12))
                .contains("already running")
        );
        let message = self.execute(&["install:full"], &[], None);
        assert!(message.contains("already running") && !message.contains("完整初始化通过"));
        fs::File::create_new(self.artifacts.join("migration-release")).unwrap();
        owner.finish(0, 18);
        self.cli(&migrate);
        self.cli(&["init-full-test:enqueue"]);
        let text = fs::read_to_string(self.root.join(".env")).unwrap();
        let name = regex::Regex::new("(?m)^APP_NAME=.*$").unwrap();
        assert_eq!(name.find_iter(&text).count(), 1);
        fs::write(
            self.root.join(".env.worker-acceptance"),
            name.replace(&text, "APP_NAME=WorkerAcceptance").as_bytes(),
        )
        .unwrap();
        let args = [
            "queue:work",
            "redis",
            "--queue=init-full-recovery",
            "--once",
            "--tries=2",
            "--env=worker-acceptance",
        ];
        let mut worker = Process::start(
            self.command()
                .arg("artisan")
                .args(args)
                .env("INIT_TEST_PAUSE_WORKER", "1"),
        );
        worker.marker(&self.artifacts.join("worker-ready"));
        worker.0.kill().unwrap();
        assert!(!worker.0.wait().unwrap().success());
        let done = self.artifacts.join("worker-finished");
        assert!(!done.exists());
        thread::sleep(Duration::from_secs(3));
        self.cli(&args);
        assert!(done.is_file());
        let sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            % 60;
        if sec > 54 {
            thread::sleep(Duration::from_secs(61 - sec));
        }
        self.cli(&["schedule:run"]);
        self.cli(&["schedule:run"]);
        assert_eq!(
            fs::read_to_string(self.artifacts.join("scheduler")).unwrap(),
            "tick\n"
        );
    }
    pub fn execute(&self, args: &[&str], changes: &[(&str, &str)], status: Option<i32>) -> String {
        let mut cmd = self.command();
        cmd.arg("artisan");
        self.invoke(&mut cmd, args, changes, status)
    }
    pub fn invoke(
        &self,
        cmd: &mut Command,
        args: &[&str],
        changes: &[(&str, &str)],
        status: Option<i32>,
    ) -> String {
        let log = Scratch::new("command");
        let file = log.path().join("transcript");

        cmd.args(args).envs(changes.iter().copied());
        let timeout = if args[0] == "install:full" {
            self.timeout
        } else {
            900
        };
        let exit = supervised(cmd, timeout, &file);
        let text = fs::read_to_string(file).unwrap();
        let Some(exit) = exit else {
            panic!("{} 超时 {timeout}s，输出共 {} 字节", args[0], text.len());
        };
        assert!(!text.contains(&self.database_url), "输出泄露 DB_URL");
        assert!(
            status.map_or(!exit.success(), |code| exit.code() == Some(code)),
            "{} {exit} {text}",
            args[0]
        );
        text
    }
    pub fn cli(&self, args: &[&str]) -> String {
        self.execute(args, &[], Some(0))
    }
}

/// 安装器可能在超时后还保有 Cargo 子进程。POSIX 只向新建的进程组发送信号。
fn supervised(cmd: &mut Command, timeout: u64, file: &Path) -> Option<std::process::ExitStatus> {
    let output = fs::File::create_new(file).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    let mut handle = {
        // 沿用构建守卫的 Job 对象。由守卫挂入 Job 后才允许运行目标命令。
        let python = Command::new("py")
            .args(["-3", "-B", "-c", "import sys; print(sys.executable)"])
            .output()
            .unwrap();
        assert!(python.status.success());
        let mut job = Command::new(String::from_utf8(python.stdout).unwrap().trim());
        job.arg("-B")
            .arg(acceptance::source().join("scripts/build_guard_windows.py"))
            .arg("--job")
            .arg(cmd.get_program())
            .args(cmd.get_args());
        if let Some(root) = cmd.get_current_dir() {
            job.current_dir(root);
        }
        for (k, v) in cmd.get_envs() {
            if let Some(value) = v {
                job.env(k, value);
            } else {
                job.env_remove(k);
            }
        }
        Process::start(job.stdout(output.try_clone().unwrap()).stderr(output))
    };
    #[cfg(unix)]
    let mut handle = Process::start(cmd.stdout(output.try_clone().unwrap()).stderr(output));
    let end = Instant::now() + Duration::from_secs(timeout);
    loop {
        if let Some(code) = handle.0.try_wait().unwrap() {
            return Some(code);
        }
        if Instant::now() >= end {
            #[cfg(unix)]
            {
                use rustix::process::{Pid, Signal, kill_process_group};
                let group = Pid::from_child(&handle.0);
                let _ = kill_process_group(group, Signal::TERM);
                thread::sleep(Duration::from_millis(800));
                let _ = kill_process_group(group, Signal::KILL);
            }
            #[cfg(windows)]
            {
                handle.0.kill().unwrap(); // 关闭守卫进程的 Job 句柄后整个进程树一起退出。
            }
            let _ = handle.0.wait();
            return None;
        }
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn timeout_preserves_output_and_stops_descendants() {
    const STAGE: &str = "OPENRUST_TEST_INSTALL_TREE";
    let command = || {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "process::timeout_preserves_output_and_stops_descendants",
            "--nocapture",
        ]);
        cmd
    };
    match std::env::var(STAGE).as_deref() {
        Ok("descendant") => {
            fs::write("running", "").unwrap();
            thread::sleep(Duration::from_secs(6));
            fs::write("late", "").unwrap();
        }
        Ok("parent") => {
            let mut descendant = Process::start(command().env(STAGE, "descendant"));
            descendant.marker(Path::new("running"));
            println!("installer started");
            thread::sleep(Duration::from_secs(30));
        }
        _ => {
            let scratch = Scratch::new("process-tree");
            let root = scratch.path();
            let file = root.join("output");
            let start = Instant::now();
            assert!(
                supervised(command().current_dir(root).env(STAGE, "parent"), 4, &file).is_none()
            );
            assert!(root.join("running").is_file());
            assert!(
                fs::read_to_string(file)
                    .unwrap()
                    .contains("installer started")
            );
            thread::sleep(Duration::from_secs(7).saturating_sub(start.elapsed()));
            assert!(!root.join("late").exists());
        }
    }
}
