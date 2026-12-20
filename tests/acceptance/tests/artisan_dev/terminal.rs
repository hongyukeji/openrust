use super::{
    App, Value, db,
    pty::{Driver, Terminal, drain},
    reports, until,
};
use rustix::process::{Pid, Signal, kill_process, kill_process_group};
use std::{
    fs,
    io::Write,
    os::{
        fd::AsRawFd,
        unix::{fs::PermissionsExt, process::CommandExt},
    },
    process::Command,
};

pub fn descendants(pid: u32) -> Vec<u32> {
    let result = Command::new("ps")
        .args(["-axo", "pid=,ppid="])
        .output()
        .unwrap();
    assert!(result.status.success());
    let mut found = vec![pid];
    let mut cursor = 0;
    let text = String::from_utf8(result.stdout).unwrap();
    while cursor < found.len() {
        for line in text.lines() {
            let mut parts = line.split_whitespace().map(|v| v.parse::<u32>().unwrap());
            let id = parts.next().unwrap();
            if parts.next() == Some(found[cursor]) && !found.contains(&id) {
                found.push(id)
            }
        }
        cursor += 1;
    }
    found.remove(0);
    found
}
pub fn alive(pid: u32) -> bool {
    let result = Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .unwrap();
    assert!(result.status.success() || result.status.code() == Some(1));
    result.status.success()
        && !String::from_utf8_lossy(&result.stdout)
            .trim()
            .starts_with('Z')
}

struct Screen {
    term: Terminal,
    proc: Driver,
    bytes: Vec<u8>,
}
fn resize(term: &Terminal, rows: u16, cols: u16) {
    let size = libc::winsize {
        ws_row: rows,
        ws_col: cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // SAFETY: 从端描述符和窗口参数均存活至 ioctl 返回。
    assert_eq!(
        unsafe { libc::ioctl(term.slave.as_raw_fd(), libc::TIOCSWINSZ, &size) },
        0
    );
}
const LEAVE: &str = "\x1b[?1049l";
impl Screen {
    fn launch(app: &App, modes: &[&str], rows: u16) -> Self {
        let term = Terminal::new(100);
        resize(&term, rows, 100);
        let fd = || term.slave.try_clone().unwrap();
        let mut cmd = app.command(&["artisan", "dev"]);
        let proc = cmd
            .args(modes)
            .process_group(0)
            .stdin(fd())
            .stdout(fd())
            .stderr(fd())
            .spawn()
            .unwrap();
        Self {
            term,
            proc: Driver(proc),
            bytes: vec![],
        }
    }
    fn send(&mut self, keys: &str) {
        self.term.master.write_all(keys.as_bytes()).unwrap()
    }
    fn expect(&mut self, mut matches: impl FnMut(&str) -> bool) {
        until(20, "终端未出现预期内容", || {
            drain(&self.term.master, &mut self.bytes);
            let text = String::from_utf8_lossy(&self.bytes);
            let frame = text.rsplit("\x1b[H").next().unwrap();
            if matches(frame) {
                return true;
            }
            assert!(self.proc.0.try_wait().unwrap().is_none(), "{frame}");
            false
        })
    }
    fn finish(&mut self) {
        let status = self
            .proc
            .finish(12, |_| drain(&self.term.master, &mut self.bytes));
        assert_eq!(status, 0, "{}", String::from_utf8_lossy(&self.bytes));
        self.term.restored();
    }
    fn tabs(&mut self, app: &App, index: &str) {
        self.expect(|s| s.contains("Tabs") && s.contains("vite [exited]"));
        assert!(app.ready());
        self.send(index);
        self.expect(|s| s.contains("needle-2") && !s.contains("early-1"));
        resize(&self.term, 4, 40);
        self.expect(|s| s.contains("q quit"));
        resize(&self.term, 16, 100);
        self.expect(|s| s.contains("needle-2"));
        self.send("/needle\r");
        self.expect(|s| s.contains("\x1b[7m"));
        self.send("n");
        self.expect(|s| s.contains("› needle-2"));
        self.send("Nr");
        self.expect(|s| {
            s.contains("needle-3")
                && fs::read_to_string(app.root().join("runs")).unwrap().trim() == "3"
        });
        self.send("c");
        self.expect(|s| !s.contains("needle-3"));
        self.send(&format!("sf{index}"));
        self.expect(|s| {
            s.contains("Stream") && s.contains(&format!("{index}:-vite")) && !s.contains("needle-3")
        });
        self.send(&format!("\r{index}f{index}\rt"));
        self.expect(|s| s.contains("Tabs"));
        self.send("q");
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        if self.proc.0.try_wait().unwrap().is_none() {
            cleanup(&mut self.proc.0);
        }
    }
}

pub fn cleanup(child: &mut std::process::Child) {
    let pid = Pid::from_child(child);
    let _ = kill_process(pid, Signal::TERM);
    for _ in 0..150 {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = kill_process_group(pid, Signal::KILL);
}
pub fn logs(app: &App, mode: &str) {
    let mut screen = Screen::launch(app, &[mode], 24);
    screen.expect(|_| app.ready() && app.sessions().len() == 1);
    assert_eq!(app.http("/").unwrap().0, 500);
    screen.expect(|_| app.event().is_some());
    if mode == "--tabs" {
        screen.send("3")
    }
    let message = reports(app).unwrap();
    // 队列刚建立 MySQL TLS 连接时的 DEBUG 日志有时会在首次绘制前挤走异常。
    // 保留原始 24 行和全部日志，必要时通过真实窗口变化查看同一条异常，不重发请求。
    let start = std::time::Instant::now();
    let mut expanded = false;
    until(20, "Pail 未显示异常", || {
        drain(&screen.term.master, &mut screen.bytes);
        if !expanded && start.elapsed() > std::time::Duration::from_millis(200) {
            resize(&screen.term, 120, 100);
            expanded = true;
        }
        String::from_utf8_lossy(&screen.bytes).contains(&message)
    });
    let pids = descendants(screen.proc.0.id());
    screen.send("\x03");
    screen.finish();
    app.stopped(&pids);
}

fn verify(driver: &'static str, modes: &[&str], rows: u16) {
    let app = App::new(driver, false);
    let root = app.root();
    fs::create_dir(root.join("bin")).unwrap();
    let npm = root.join("bin/npm");
    fs::write(
        &npm,
        r#"#!/bin/sh
last=$(cat runs 2>/dev/null || echo 0)
if [ "$last" = 0 ]; then printf "early-1\nneedle-1\nneedle-2\n"; echo 2 > runs
else next=$((last + 1)); printf "needle-%s\n" "$next"; echo "$next" > runs; fi
"#,
    )
    .unwrap();
    fs::set_permissions(npm, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(root.join("package.json"), "{}").unwrap();
    app.cli(&["migrate", "--force"], 30);
    let list: Vec<Value> = serde_json::from_str(&app.cli(&["dev:list", "--json"], 30)).unwrap();
    let index = list.iter().position(|v| v["name"] == "vite").unwrap() + 1;
    let mut screen = Screen::launch(&app, modes, rows);
    if rows < 8 {
        screen.expect(|s| s.contains("needle-2"));
        kill_process(Pid::from_child(&screen.proc.0), Signal::INT).unwrap();
    } else if modes.contains(&"--buffer-size=2") {
        screen.tabs(&app, &index.to_string());
    } else if modes == ["--stream"] {
        screen.expect(|s| s.contains("Stream") && s.contains("[vite] needle-2"));
        screen.send("\x03");
    } else {
        screen.expect(|s| s.contains("Tabs") && s.contains("vite [exited]"));
        screen.send("q");
    }
    screen.finish();
    let out = String::from_utf8_lossy(&screen.bytes);
    for seq in ["\x1b[?1049h", LEAVE] {
        assert_eq!(out.matches(seq).count(), usize::from(rows >= 8));
    }
    if rows >= 8 {
        let ansi = regex::Regex::new(r"\x1b\[[0-9;]*m").unwrap();
        let replay = ansi.replace_all(out.split_once(LEAVE).unwrap().1, "");
        assert!(
            regex::Regex::new(r"\[vite\] needle-[23]")
                .unwrap()
                .is_match(&replay),
            "{replay}"
        );
    }
    app.stopped(&[]);
}
fn suite(driver: &'static str) {
    verify(
        driver,
        &["--tabs", "--buffer-size=2", "--stream-buffer-size=64"],
        16,
    );
    verify(driver, &["--stream"], 16);
    verify(driver, &["--tabs"], 6);
    verify(driver, &[], 16);
    verify(driver, &["--tabs"], 16);
}
#[test]
fn sqlite() {
    suite("sqlite")
}
#[test]
fn mysql() {
    db::isolated("terminal::mysql", "mysql", || suite("mysql"))
}
