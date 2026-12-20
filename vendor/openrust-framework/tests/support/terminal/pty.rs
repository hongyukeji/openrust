//! 每个子进程使用独立的主从终端，保留从端以便比较退出前后的完整终端属性。
use rustix::{
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    io::{FdFlags, fcntl_setfd},
};
use std::{
    fs::File,
    io::{self, Read},
    os::fd::{AsFd, AsRawFd, FromRawFd},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq)]
struct Attributes {
    flags: [libc::tcflag_t; 4],
    speeds: [libc::speed_t; 2],
    codes: [libc::cc_t; libc::NCCS],
}

fn attributes(file: &File) -> Attributes {
    // SAFETY: 使用有效的从端和可写结构，成功后只读取 termios 的公开字段，不比较填充字节。
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        let status = libc::tcgetattr(file.as_raw_fd(), &mut t);
        assert_eq!(status, 0, "{}", io::Error::last_os_error());
        Attributes {
            flags: [t.c_iflag, t.c_oflag, t.c_cflag, t.c_lflag],
            speeds: [libc::cfgetispeed(&t), libc::cfgetospeed(&t)],
            codes: t.c_cc,
        }
    }
}

pub struct Terminal {
    pub master: File,
    pub slave: File,
    original: Attributes,
}

pub fn nonblocking(fd: impl AsFd) {
    let flags = fcntl_getfl(&fd).unwrap();
    fcntl_setfl(fd, flags | OFlags::NONBLOCK).unwrap();
}
impl Terminal {
    pub fn new(columns: u16) -> Self {
        let mut size = libc::winsize {
            ws_row: 24,
            ws_col: columns,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let (mut m, mut s) = (-1, -1);
        // SAFETY: 两个可写描述符和窗口参数的生命周期覆盖系统调用。成功后各转交 File 一次。
        let (master, slave) = unsafe {
            let rc = libc::openpty(
                &mut m,
                &mut s,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            );
            assert_eq!(rc, 0, "{}", io::Error::last_os_error());
            (File::from_raw_fd(m), File::from_raw_fd(s))
        };
        for fd in [&master, &slave] {
            fcntl_setfd(fd, FdFlags::CLOEXEC).unwrap();
        }
        nonblocking(&master);
        let original = attributes(&slave);
        Self {
            master,
            slave,
            original,
        }
    }
    pub fn restored(&self) {
        assert_eq!(attributes(&self.slave), self.original, "终端属性未恢复");
    }
    pub fn command(&self, fixture: &str) -> Command {
        let mut cmd = Command::new(std::env::current_exe().unwrap());
        cmd.args(["--exact", fixture, "--ignored", "--nocapture"])
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "")
            .env_remove("NO_COLOR")
            .env("COLUMNS", "80")
            .env("LINES", "24")
            .stdin(self.slave.try_clone().unwrap());
        cmd
    }
}

pub fn drain(mut reader: impl Read, buffer: &mut Vec<u8>) {
    let mut chunk = [0; 8192];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(count) => buffer.extend_from_slice(&chunk[..count]),
            Err(err) if err.kind() == io::ErrorKind::WouldBlock => break,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => panic!("{err}"),
        }
    }
}

pub struct Driver(pub Child);
impl Driver {
    pub fn finish(&mut self, seconds: u64, mut read: impl FnMut(&mut Child)) -> i32 {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            read(&mut self.0);
            if let Some(status) = self.0.try_wait().unwrap() {
                read(&mut self.0);
                return status.code().expect("子进程被信号终止");
            }
            assert!(Instant::now() < end, "等待终端子进程超时");
            thread::sleep(Duration::from_millis(10));
        }
    }
}
impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
