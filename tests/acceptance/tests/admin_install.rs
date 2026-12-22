//! 后台独立安装、页面与设置指南、消息、设备、认证、跨模块权限和真实 Chromium。
use acceptance::{Scratch, build, run, source};
use base64::{Engine, engine::general_purpose::STANDARD as B64};
use serde_json::{Value, Value::Null, json};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
#[path = "admin/install/authentication.rs"]
mod authentication;
#[path = "admin/install/browser.rs"]
mod browser;
#[path = "admin/install/catalog.rs"]
mod catalog;
#[path = "admin/install/client.rs"]
mod client;
#[path = "admin/install/data.rs"]
mod data;
#[path = "admin/guide.rs"]
mod guide;
#[path = "admin/install/host.rs"]
mod host;
#[path = "admin/install/login.rs"]
mod login;
#[path = "admin/install/media.rs"]
mod media;
#[path = "admin/install/monitor.rs"]
mod monitor;
#[cfg(unix)]
#[path = "admin/operator.rs"]
mod operator;
#[path = "admin/install/organization.rs"]
mod organization;
#[path = "../../support/otp.rs"]
mod otp;
#[path = "admin/install/page_checks.rs"]
mod page_checks;
#[path = "admin/install/profile.rs"]
mod profile;
#[cfg(unix)]
#[path = "../../support/pty.rs"]
pub mod pty;
#[path = "admin/install/scopes.rs"]
mod scopes;
#[path = "../../support/docker_service.rs"]
pub mod service;
#[path = "admin/install/settings.rs"]
mod settings;
#[path = "admin/site.rs"]
pub mod site;
#[path = "admin/install/variants.rs"]
mod variants;
use client::{API, Client, endpoint};

#[track_caller]
fn array(v: &Value) -> &[Value] {
    v.as_array().expect("需要 JSON 数组")
}
fn text(v: &Value) -> &str {
    v.as_str().unwrap()
}
fn number(v: &Value) -> u64 {
    v.as_u64().unwrap()
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
}
#[track_caller]
fn record(v: &Value, id: u64) -> &Value {
    array(v).iter().find(|row| row["id"] == id).unwrap()
}
#[track_caller]
fn identifiers(v: &Value) -> Vec<u64> {
    array(v).iter().map(|row| number(&row["id"])).collect()
}
#[track_caller]
fn find<'a>(v: &'a Value, key: &str, expected: &str) -> &'a Value {
    let mut matches = array(v).iter().filter(|row| row[key] == expected);
    let row = matches
        .next()
        .unwrap_or_else(|| panic!("缺少 {key}={expected}"));
    assert!(matches.next().is_none());
    row
}
fn updated(value: &Value, changes: Value) -> Value {
    let mut result = value.clone();
    let Value::Object(fields) = changes else {
        panic!("需要完整字段")
    };
    result.as_object_mut().unwrap().extend(fields);
    result
}
fn snapshot(value: &Value) -> Value {
    json!({"original":value["values"],"revision":value["revision"]})
}
#[derive(Clone, Copy, Default)]
struct Mode {
    modules: &'static [&'static str],
    api: bool,
    protected: bool,
    queue: bool,
    sessions: bool,
    browser: bool,
    page: bool,
    inbox: bool,
    settings: bool,
    interactive: bool,
    fortify: bool,
    passkey: bool,
    inertia: bool,
    local_catalog: bool,
}
struct Host {
    mode: Mode,
    root: PathBuf,
    binary: PathBuf,
    db: PathBuf,
    base: String,
    port: u16,
    mail: host::Mail,
}
struct Server(std::process::Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Server {
    fn start(h: &Host) -> Self {
        let mut command = h.command();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP);
        }
        let mut server = Self(command.spawn().unwrap());
        let limit = std::time::Instant::now() + Duration::from_secs(10);
        while std::net::TcpStream::connect(("127.0.0.1", h.port)).is_err() {
            assert!(
                std::time::Instant::now() < limit && server.0.try_wait().unwrap().is_none(),
                "后台 HTTP 未能启动"
            );
            std::thread::sleep(Duration::from_millis(80));
        }
        server
    }
    fn shutdown(mut self) {
        assert!(self.0.try_wait().unwrap().is_none());
        #[cfg(unix)]
        // SAFETY: 仅向尚未回收的直属应用子进程发送中断信号。
        unsafe {
            assert_eq!(libc::kill(self.0.id() as i32, libc::SIGINT), 0);
        }
        #[cfg(windows)]
        // SAFETY: 应用使用 CREATE_NEW_PROCESS_GROUP 启动，限定到该进程组。
        unsafe {
            use windows_sys::Win32::System::Console::{CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
            assert_ne!(GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, self.0.id()), 0);
        }
        let limit = std::time::Instant::now() + Duration::from_secs(15);
        while self.0.try_wait().unwrap().is_none() {
            assert!(std::time::Instant::now() < limit, "关闭超时");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}
fn exercise(bin: &Path, mode: Mode, manage: bool) {
    let tmp = Scratch::new("admin-host");
    let host = Host::new(&tmp, bin, mode);
    host.install();
    let server = Server::start(&host);
    let mut c = Client::new(&host);
    c.assets();
    if let Some(mut context) = login::authenticate(&mut c, manage) {
        catalog::check(&c, &mut context);
        organization::check(&c, &mut context);
        profile::features(&c, &mut context);
        media::check(&c, &mut context);
        settings::setup(&c, &mut context);
        if mode.queue {
            monitor::check(&c);
        }
        if mode.browser {
            browser::check(&mut c, context.clone());
        }
        settings::finish(&c, &context);
        scopes::check(&c, &context);
        profile::personal(&c, &context);
        profile::revoke(&c, &context);
    }
    server.shutdown();
}
static LOCK: Mutex<()> = Mutex::new(());
