use super::pty::{self, Driver, Terminal};
use std::{
    io::{self, Write},
    os::unix::process::CommandExt,
    process::Command,
    thread,
    time::{Duration, Instant},
};
pub(super) fn dialogue(
    mut cmd: Command,
    args: [&str; 2],
    steps: &[(&str, &str)],
    expected: &str,
    success: bool,
    mut before_confirm: impl FnMut(),
) {
    let terminal = Terminal::new(110);
    let slave = || terminal.slave.try_clone().unwrap();
    let [command, user] = args;
    cmd.args(["artisan", command, user])
        .stdin(slave())
        .stdout(slave())
        .stderr(slave());
    // SAFETY: 子进程仅建立独立会话，将已经接到标准输入的从端设为控制终端。
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY as _, 0) < 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut process = Driver(cmd.spawn().unwrap());
    let mut output = Vec::new();
    let mut master = &terminal.master;
    let read = |buf: &mut Vec<u8>| {
        pty::drain(&terminal.master, buf);
        for (_, value) in steps
            .iter()
            .filter(|(label, v)| label.contains("密码") && v.len() > 3)
        {
            assert!(
                !buf.windows(value.len()).any(|b| b == value.as_bytes()),
                "终端泄露了输入"
            );
        }
    };
    for &(label, answer) in steps {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            read(&mut output);
            if output.ends_with(b" > ") && String::from_utf8_lossy(&output).contains(label) {
                break;
            }
            assert!(
                process.0.try_wait().unwrap().is_none() && Instant::now() < deadline,
                "缺少交互提示 {label}"
            );
            thread::sleep(Duration::from_millis(10));
        }
        if matches!(label, "重置管理员" | "创建用户") {
            before_confirm()
        } else if label.contains("密码") {
            use std::os::fd::AsRawFd;
            // SAFETY: 从端在此作用域内保持打开，仅在 tcgetattr 成功后读取回显标志。
            let echo = unsafe {
                let mut attrs = std::mem::MaybeUninit::uninit();
                assert_eq!(
                    libc::tcgetattr(terminal.slave.as_raw_fd(), attrs.as_mut_ptr()),
                    0
                );
                attrs.assume_init().c_lflag & libc::ECHO
            };
            assert_eq!(echo, 0, "密码输入仍在回显");
        }
        output.clear();
        write!(master, "{answer}\r").unwrap();
    }
    let code = process.finish(if command == "admin:user" { 15 } else { 30 }, |_| {
        read(&mut output)
    });
    assert_eq!(code == 0, success, "{user} {expected}");
    assert!(
        String::from_utf8_lossy(&output).contains(expected),
        "{user} 未返回 {expected}"
    );
    // 控制会话退出后 macOS 会撤销从端，按原用例从主端核对完整属性。
    terminal.restored_at(&terminal.master);
}
