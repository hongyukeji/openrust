#[path = "pty.rs"]
mod pty;
use pty::{Driver, Terminal, drain, nonblocking};
use std::{
    io::Write,
    os::unix::process::CommandExt,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub echo: Vec<u8>,
}
impl Output {
    fn read(&mut self, child: &mut Child, tty: &mut Terminal) {
        drain(child.stdout.as_mut().unwrap(), &mut self.stdout);
        if let Some(stderr) = child.stderr.as_mut() {
            drain(stderr, &mut self.stderr);
            drain(&mut tty.master, &mut self.echo);
        } else {
            drain(&mut tty.master, &mut self.stderr);
        }
    }
}
pub struct Session {
    child: Driver,
    pub tty: Terminal,
    pub output: Output,
}
impl Session {
    pub fn start(fixture: &str, stderr_tty: bool, options: impl FnOnce(&mut Command)) -> Self {
        let tty = Terminal::new(80);
        let mut cmd = tty.command(fixture);
        cmd.stdout(Stdio::piped())
            .stderr(if stderr_tty {
                Stdio::from(tty.slave.try_clone().unwrap())
            } else {
                Stdio::piped()
            })
            .env("APP_LOCALE", "en");
        options(&mut cmd);
        // SAFETY: fork 后只建立独立会话并把已重定向的 stdin 设为控制终端，不分配或加锁。
        unsafe {
            cmd.pre_exec(|| {
                rustix::process::setsid()?;
                rustix::process::ioctl_tiocsctty(rustix::stdio::stdin())?;
                Ok(())
            });
        }
        let child = Driver(cmd.spawn().unwrap());
        nonblocking(child.0.stdout.as_ref().unwrap());
        if let Some(stderr) = child.0.stderr.as_ref() {
            nonblocking(stderr);
        }
        Self {
            tty,
            child,
            output: Output::default(),
        }
    }
    pub fn wait_for(&mut self, ready: impl Fn(&Output) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            self.output.read(&mut self.child.0, &mut self.tty);
            if ready(&self.output) {
                return;
            }
            assert!(Instant::now() < deadline, "等待终端提示超时");
            assert!(self.child.0.try_wait().unwrap().is_none(), "子进程提前退出");
            thread::sleep(Duration::from_millis(10));
        }
    }
    pub fn send(&mut self, input: &str) {
        self.tty.master.write_all(input.as_bytes()).unwrap();
    }
    pub fn finish(mut self, expected: i32) -> Output {
        let code = self
            .child
            .finish(15, |child| self.output.read(child, &mut self.tty));
        assert_eq!(code, expected);
        self.output
    }
}
