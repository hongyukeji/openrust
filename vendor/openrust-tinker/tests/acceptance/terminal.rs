use super::{MANIFEST, Scratch, cli, engine, evidence, fs, pty};
use std::{
    io::{self, Write},
    os::unix::process::CommandExt,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

struct Session {
    terminal: pty::Terminal,
    driver: pty::Driver,
    transcript: Vec<u8>,
    log: PathBuf,
}
impl Session {
    fn read(&mut self, until: Instant) {
        pty::drain(&self.terminal.master, &mut self.transcript);
        assert!(
            self.driver.0.try_wait().unwrap().is_none(),
            "伪终端提前关闭"
        );
        assert!(
            Instant::now() < until,
            "等待 Tinker 终端超时，见 {}",
            self.log.display()
        );
        thread::sleep(Duration::from_millis(15));
    }
    fn expect(&mut self, from: usize, marker: &[u8]) -> usize {
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(pos) = self.transcript[from..]
                .windows(marker.len())
                .position(|w| w == marker)
            {
                return from + pos + marker.len();
            }
            self.read(until);
        }
    }
    fn enter(&mut self, line: &str) {
        write!(self.terminal.master, "\x1b[200~{line}\x1b[201~").unwrap();
        thread::sleep(Duration::from_millis(300));
        self.terminal.master.write_all(b"\r").unwrap();
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = fs::write(&self.log, &self.transcript);
        if matches!(self.driver.0.try_wait(), Ok(None)) {
            // SAFETY: 子进程已自建会话，失败时只清理该会话的前台进程组。
            unsafe {
                libc::killpg(self.driver.0.id() as libc::pid_t, libc::SIGKILL);
            }
        }
    }
}
#[test]
fn interrupt_and_continue() {
    let stage = Scratch::new("tinker-terminal");
    let base = stage.path();
    for name in ["app", "tmp", "workspace/eval", "workspace/config"] {
        fs::create_dir_all(base.join(name)).unwrap();
    }
    let workspace = base.join("workspace");
    fs::write(workspace.join("Cargo.toml"), MANIFEST).unwrap();
    let terminal = pty::Terminal::new(160);
    let mut cmd = cli(&base.join("app"));
    cmd.arg(format!("--workspace={}", workspace.display()))
        .arg(format!("--engine={}", engine().display()))
        .env("APP_LOCALE", "en")
        .env("APP_FALLBACK_LOCALE", "en")
        .env("TMPDIR", base.join("tmp"))
        .env("TERM", "xterm")
        .stdin(terminal.slave.try_clone().unwrap())
        .stdout(terminal.slave.try_clone().unwrap())
        .stderr(terminal.slave.try_clone().unwrap());
    // SAFETY: exec 前仅用异步信号安全的系统调用建立控制终端，描述符 0 为从端。
    unsafe {
        cmd.pre_exec(|| {
            let size = libc::winsize {
                ws_row: 40,
                ws_col: 160,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            if libc::setsid() < 0
                || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0
                || libc::ioctl(0, libc::TIOCSWINSZ, &size) < 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut s = Session {
        terminal,
        log: evidence("terminal").join("transcript.log"),
        driver: pty::Driver(cmd.spawn().unwrap()),
        transcript: Vec::new(),
    };
    let prompt = s.expect(0, b">>");
    s.enter("40 + 2");
    let answer = s.expect(prompt, b"\r\n42");
    s.expect(answer, b">>");
    s.enter(r#"{ std::fs::write("worker-ready", "ready").unwrap(); std::thread::sleep(std::time::Duration::from_secs(60)); }"#);
    let deadline = Instant::now() + Duration::from_secs(30);
    while !workspace.join("worker-ready").exists() && !workspace.join("eval/worker-ready").exists()
    {
        s.read(deadline);
    }
    let start = s.transcript.len();
    s.terminal.master.write_all(b"\x03").unwrap();
    let prompt = s.expect(start, b">>");
    let line = r#"println!("AFTER_INTERRUPT");"#;
    s.enter(line);
    let result = s.expect(prompt, b"\r\nAFTER_INTERRUPT");
    s.expect(result, b">>");
    s.enter(":quit");
    assert_eq!(
        s.driver
            .finish(15, |_| pty::drain(&s.terminal.master, &mut s.transcript)),
        0
    );
    let history = fs::read_to_string(workspace.join("config/history.txt")).unwrap();
    assert_eq!(history.matches(line).count(), 1, "{history}");
    // macOS 在控制会话退出时撤销从端，之后 tcgetattr 将返回 ENOTTY。
    // 从主端的退出记录核对最后一次输入已结束括号粘贴模式。
    #[cfg(target_os = "macos")]
    {
        let tail = s
            .transcript
            .windows(5)
            .rposition(|w| w == b":quit")
            .unwrap();
        assert!(s.transcript[tail..].windows(8).any(|w| w == b"\x1b[?2004l"));
    }
    #[cfg(not(target_os = "macos"))]
    s.terminal.restored();
}
