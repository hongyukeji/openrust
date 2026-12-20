//! 检查真实服务器的空闲连接关闭与在途请求排空。
use super::*;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::{
    io::{Read, Write},
    net::TcpStream,
    process::Child,
    thread,
    time::Instant,
};
pub(super) struct Live(Child);
impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
impl Live {
    pub(super) fn start(app: &App, cmd: &mut Command) -> Self {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x200);
        }
        let mut server = Live(cmd.spawn().unwrap());
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            assert!(
                server.0.try_wait().unwrap().is_none() && Instant::now() < deadline,
                "应用未启动"
            );
            if TcpStream::connect(("127.0.0.1", app.port)).is_err() {
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            match http::request(
                ([127, 0, 0, 1], app.port).into(),
                "GET",
                "/up",
                "*/*",
                [],
                "",
                Duration::from_secs(3),
            ) {
                Ok(reply) => {
                    assert_eq!(reply.status(), 200);
                    return server;
                }
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
                    thread::sleep(Duration::from_millis(50))
                }
                Err(e) => panic!("{e}"),
            }
        }
    }
    fn signal(&self) {
        let pid = self.0.id();
        assert!(pid > 0);
        #[cfg(unix)]
        assert!(
            Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status()
                .unwrap()
                .success()
        );
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GenerateConsoleCtrlEvent(event: u32, group: u32) -> i32;
            }
            // CREATE_NEW_PROCESS_GROUP 创建的本次测试专属组。
            assert_ne!(unsafe { GenerateConsoleCtrlEvent(1, pid) }, 0);
        }
    }
    fn wait(mut self) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                assert!(status.success());
                return;
            }
            assert!(Instant::now() < deadline, "应用退出超时");
            thread::sleep(Duration::from_millis(20));
        }
    }
    pub(super) fn stop(self) {
        self.signal();
        self.wait();
    }
}
fn idle_connection(port: u16) -> TcpStream {
    let mut idle = TcpStream::connect(("127.0.0.1", port)).unwrap();
    idle.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(
        idle,
        "GET /up HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: keep-alive\r\n\r\n"
    )
    .unwrap();
    let mut head = vec![];
    let mut b = [0; 1];
    while !head.ends_with(b"\r\n\r\n") {
        idle.read_exact(&mut b).unwrap();
        head.push(b[0]);
        assert!(head.len() < 65536);
    }
    let headers = String::from_utf8(head).unwrap().to_lowercase();
    assert!(headers.starts_with("http/1.1 200 ") && !headers.contains("connection: close"));
    let n = headers
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .unwrap()
        .trim()
        .parse::<usize>()
        .unwrap();
    idle.read_exact(&mut vec![0; n]).unwrap();
    idle.set_nonblocking(true).unwrap();
    assert!(
        idle.peek(&mut b)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
    );
    idle.set_nonblocking(false).unwrap();
    idle
}
pub(super) fn drain(app: &App, cmd: &mut Command, secret: &str) {
    let gate = Scratch::new("shutdown");
    let mut server = Live::start(app, cmd.env("FIXTURE_INSTALLED_SHUTDOWN", gate.path()));
    let mut idle = idle_connection(app.port);
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    let body = r#"{"key":"shutdown"}"#;
    mac.update(body.as_bytes());
    let signature = hex::encode(mac.finalize().into_bytes());
    thread::scope(|scope| {
        let response = scope.spawn(|| {
            http::request(
                ([127, 0, 0, 1], app.port).into(),
                "POST",
                "/api/installed-webhooks/spatie",
                "*/*",
                [
                    ("Content-Type", "application/json"),
                    ("Signature", &signature),
                    ("X-Fixture-Shutdown", "1"),
                ],
                body,
                Duration::from_secs(10),
            )
            .unwrap()
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while !gate.path().join("accepted").exists() {
            assert!(
                server.0.try_wait().unwrap().is_none() && Instant::now() < deadline,
                "回调未进入排空夹具"
            );
            thread::sleep(Duration::from_millis(20));
        }
        server.signal();
        assert_eq!(idle.read(&mut [0; 1]).unwrap(), 0);
        assert!(server.0.try_wait().unwrap().is_none());
        fs::write(gate.path().join("release"), []).unwrap();
        let reply = response.join().unwrap();
        assert_eq!(reply.status(), 200);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&reply.body).unwrap(),
            serde_json::json!({"message":"ok"})
        );
    });
    server.wait();
}
