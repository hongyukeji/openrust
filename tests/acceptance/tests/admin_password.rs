//! 在真实伪终端和两个 HTTP 进程中验证管理员密码重置。
#![cfg(unix)]
#[path = "../../support/database_session.rs"]
pub mod db;
#[path = "../../support/live_http.rs"]
pub mod http;
#[path = "../../support/pty.rs"]
pub mod pty;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/session.rs"]
mod session;
#[path = "admin/site.rs"]
pub mod site;
use acceptance::{Scratch, build, run, source};
use pty::{Driver, Terminal};
use serde_json::{Value, json};
use session::Session;
use std::{
    fs,
    io::{self, Write},
    os::unix::process::CommandExt,
    process::Command,
    thread,
    time::{Duration, Instant},
};

const NEW: &str = "New!Admin7843";
const OLD: &str = "admin-session-fixture";
const RESET: &str = "admin:reset-password";
type Step<'a> = (&'static str, &'a str);
fn steps(password: &str, yes: bool) -> [Step<'_>; 3] {
    [
        ("密码", password),
        ("确认密码", password),
        ("重置管理员", if yes { "yes" } else { "no" }),
    ]
}

fn dialogue(
    mut cmd: Command,
    user: &str,
    steps: &[Step<'_>],
    expected: &str,
    success: bool,
    mut before_confirm: impl FnMut(),
) {
    let terminal = Terminal::new(110);
    let slave = || terminal.slave.try_clone().unwrap();
    cmd.args(["artisan", RESET, user])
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
        for (_, value) in steps.iter().filter(|(_, v)| v.len() > 3) {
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
        if label == "重置管理员" {
            before_confirm()
        } else {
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
    let code = process.finish(30, |_| read(&mut output));
    assert_eq!(code == 0, success, "{user} {expected}");
    assert!(
        String::from_utf8_lossy(&output).contains(expected),
        "{user} 未返回 {expected}"
    );
    // 控制会话退出后 macOS 会撤销从端，按原用例从主端核对完整属性。
    terminal.restored_at(&terminal.master);
}

fn check(driver: &'static str, host: bool) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let binary = build(&source(), &["admin", "blog", "forum"]);
    let scratch = Scratch::new("admin-recovery");
    let root = scratch.path();
    let exe = root.join(binary.file_name().unwrap());
    fs::copy(binary, &exe).unwrap();
    let db = db::Database::new(driver, root);
    let app = || {
        let mut c = site::command(&exe, root);
        db.configure(&mut c);
        c.env_remove("AUTH_PASSWORD_RESET_TOKEN_TABLE")
            .env_remove("AUTH_GUARD");
        if host {
            c.env("AUTH_GUARD", "external");
        }
        c
    };
    let artisan = |args: &[&str], ok: bool, pipe: bool| {
        let mut cmd = app();
        let log = root.join("log");
        let file = fs::File::create(&log).unwrap();
        cmd.arg("artisan")
            .args(args)
            .stdout(file.try_clone().unwrap())
            .stderr(file);
        if pipe {
            let mut child = Driver(cmd.stdin(std::process::Stdio::piped()).spawn().unwrap());
            writeln!(child.0.stdin.take().unwrap(), "{NEW}").unwrap();
            assert_ne!(child.finish(45, |_| {}), 0);
        } else {
            assert_eq!(run(&mut cmd, 45).success(), ok, "{args:?}");
        }
        fs::read_to_string(log).unwrap()
    };
    assert!(artisan(&["help", RESET], true, false).contains(RESET));
    artisan(&["migrate", "--force"], true, false);
    db.fixture_write(site::ACCOUNT);
    db.fixture_write("UPDATE users SET remember_token='old' WHERE id=1");
    db.fixture_write("INSERT INTO users(name,email,password) SELECT 'Writer','writer@example.test',password FROM users WHERE id=1");
    artisan(&["admin:user", "1"], true, false);
    let hash = || db.column("SELECT password FROM users WHERE id=1");
    let initial = hash();
    assert_eq!(initial.len(), 1);
    let refuse = |user: &str, answers: &[Step<'_>], message: &str| {
        dialogue(app(), user, answers, message, false, || {})
    };
    if host {
        refuse("1", &[], "由宿主接管");
        assert_eq!(hash(), initial);
        return;
    }
    artisan(&[RESET, "0"], false, false);
    artisan(&[RESET, "1", "--no-interaction"], false, false);
    artisan(&[RESET, "1"], false, true);
    for id in ["2", "999"] {
        refuse(id, &[], "未停用的内置管理员");
    }
    db.fixture_write("INSERT INTO admin_suspensions(user_id) VALUES (1)");
    refuse("1", &[], "未停用的内置管理员");
    db.fixture_write("DELETE FROM admin_suspensions WHERE user_id=1");
    let mut custom = app();
    custom.env("AUTH_PASSWORD_RESET_TOKEN_TABLE", "custom_reset");
    dialogue(custom, "1", &[], "自定义密码重置服务", false, || {});
    assert_eq!(hash(), initial);
    refuse("1", &[("密码", "abc")], "密码至少");
    refuse(
        "1",
        &[("密码", NEW), ("确认密码", "Mismatch!674")],
        "两次输入",
    );
    refuse("1", &steps(NEW, false), "已取消");
    refuse("1", &steps(OLD, true), "原密码不同");
    db.fixture_write(
        "INSERT INTO password_reset_tokens(email,token) VALUES ('admin@example.test','!active')",
    );
    let tokens = || db.column("SELECT token FROM password_reset_tokens");
    refuse("1", &steps(NEW, true), "重置请求在处理中");
    assert_eq!(hash(), initial);
    assert_eq!(tokens(), ["!active"]);
    db.fixture_write("UPDATE password_reset_tokens SET token='pending'");
    assert_eq!(
        db.column("SELECT remember_token FROM users WHERE id=1"),
        ["old"]
    );
    db.reject_password_updates(true);
    refuse("1", &steps(NEW, true), "重置失败");
    assert_eq!(hash(), initial);
    assert_eq!(tokens(), ["pending"]);
    db.reject_password_updates(false);
    let left = http::Server::launch(&mut app());
    let right = http::Server::launch(&mut app());
    let mut first = Session::login(&left, "admin");
    let mut second = Session::login(&right, "admin");
    let mut changed = false;
    dialogue(
        app(),
        "1",
        &steps("Stale!456Fixture", true),
        "密码已被其他操作修改",
        false,
        || {
            dialogue(
                app(),
                "1",
                &steps(NEW, true),
                "已重置管理员用户",
                true,
                || {},
            );
            changed = true;
        },
    );
    assert!(changed);
    assert_ne!(hash(), initial);
    assert_eq!(db.column("SELECT password FROM users WHERE id=2"), initial);
    assert_eq!(
        db.column("SELECT id FROM users WHERE id=1 AND remember_token IS NULL"),
        ["1"]
    );
    assert!(
        db.column("SELECT email FROM password_reset_tokens")
            .is_empty()
    );
    for client in [&mut first, &mut second] {
        client.call("GET", "me", Value::Null, 401);
    }
    first.call("GET", "session", Value::Null, 200);
    let mut login = |password: &str, status| {
        first.call(
            "POST",
            "login",
            json!({"email":"admin@example.test","password":password}),
            status,
        )
    };
    login(OLD, 401);
    assert_eq!(login(NEW, 200)["allowed"], true);
    first.call(
        "GET",
        "audit?event=admin.console.arbitrary",
        Value::Null,
        422,
    );
    let audit = first.call(
        "GET",
        "audit?event=admin.console.password.reset",
        Value::Null,
        200,
    );
    let [event] = audit["items"].as_array().unwrap().as_slice() else {
        panic!("重置事件应只有一条")
    };
    assert_eq!(event["user"], 1);
    assert_eq!(event.get("actor"), Some(&Value::Null));
    assert_eq!(event["event"], "admin.console.password.reset");
    assert_eq!(event["status"], 200);
    assert!(!audit.to_string().contains(NEW));
}
#[test]
fn sqlite() {
    check("sqlite", false)
}
#[test]
fn external() {
    check("sqlite", true)
}
#[test]
fn mysql() {
    db::isolated("mysql", "mysql", || check("mysql", false))
}
#[test]
fn postgres() {
    db::isolated("postgres", "postgres", || check("pgsql", false))
}
