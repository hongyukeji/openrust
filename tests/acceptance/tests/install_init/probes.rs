use super::{http, pty};
use acceptance::cargo;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    os::unix::process::CommandExt,
    path::Path,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

/// 仅接受握手和连接探测，同时检查安装过程没有发送邮件。
pub struct Mail {
    pub port: u16,
    stop: Arc<AtomicBool>,
    handler: Option<thread::JoinHandle<(usize, usize)>>,
}
impl Mail {
    pub fn listen() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let handler = thread::spawn(move || {
            let (mut probes, mut sends) = (0, 0);
            while !stopping.load(Ordering::Acquire) {
                let (mut socket, _) = match listener.accept() {
                    Ok(client) => client,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(10));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                // macOS 上 accept 的连接可能继承监听套接字的非阻塞模式。
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                socket.write_all(b"220 localhost ESMTP\r\n").unwrap();
                for line in BufReader::new(socket.try_clone().unwrap()).lines() {
                    let command = line
                        .unwrap()
                        .split_whitespace()
                        .next()
                        .unwrap()
                        .to_ascii_uppercase();
                    let reply = match command.as_str() {
                        "EHLO" | "HELO" => "250-localhost\r\n250 HELP\r\n",
                        "QUIT" => "221 Bye\r\n",
                        "NOOP" => {
                            probes += 1;
                            "250 OK\r\n"
                        }
                        "MAIL" | "RCPT" | "DATA" => {
                            sends += 1;
                            "550 blocked\r\n"
                        }
                        _ => "250 OK\r\n",
                    };
                    socket.write_all(reply.as_bytes()).unwrap();
                    if command == "QUIT" {
                        break;
                    }
                }
            }
            (probes, sends)
        });
        Self {
            port,
            stop,
            handler: Some(handler),
        }
    }
    pub fn verify(mut self) {
        self.stop.store(true, Ordering::Release);
        let (probes, sends) = self.handler.take().unwrap().join().unwrap();
        assert!(probes >= 1);
        assert_eq!(sends, 0);
    }
}
impl Drop for Mail {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.handler.take() {
            let _ = worker.join();
        }
    }
}

pub fn interactive(cmd: &mut Command) {
    let mut terminal = pty::Terminal::new(150);
    let slave = || terminal.slave.try_clone().unwrap();
    let mut child = pty::Driver(
        cmd.args(["artisan", "install:init"])
            .stdin(slave())
            .stdout(slave())
            .stderr(slave())
            .spawn()
            .unwrap(),
    );
    let mut pending = Vec::new();
    let mut history = Vec::new();
    let mut count = 0;
    let ansi = regex::bytes::Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]|\r").unwrap();
    let status = child.finish(120, |_| {
        let before = history.len();
        pty::drain(&terminal.master, &mut history);
        if before == history.len() {
            return;
        }
        pending.extend_from_slice(&history[before..]);
        let plain = ansi.replace_all(&pending, b"".as_slice());
        let prompt = String::from_utf8_lossy(&plain);
        if [": ", "[Y/n] ", "[y/N] "]
            .iter()
            .any(|end| prompt.ends_with(end))
        {
            let answer = if prompt.contains("EXTENSIONS [") {
                "api,broadcasting,reverb,grpc\n"
            } else if prompt.contains("APP_NAME [") {
                "Init acceptance 中文\n"
            } else {
                "\n"
            };
            terminal.master.write_all(answer.as_bytes()).unwrap();
            pending.clear();
            count += 1;
        }
    });
    assert_eq!(status, 0);
    assert!(count >= 16, "{count}");
    assert!(String::from_utf8_lossy(&history).contains("DB_PASSWORD [Enter keeps existing value]"));
}

fn handshake(port: u16, credentials: &[String]) {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let value = credentials
        .iter()
        .find_map(|s| s.strip_prefix("REVERB_APP_KEY="))
        .unwrap();
    let key: String = if value.starts_with('"') {
        serde_json::from_str(value).unwrap()
    } else {
        value.to_owned()
    };
    let nonce = STANDARD.encode(b"init-acceptance!");
    let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(socket,"GET /app/{key}?protocol=7&client=init-acceptance&version=1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {nonce}\r\n\r\n").unwrap();
    let mut bytes = Vec::new();
    let mut chunk = [0; 8192];
    while !String::from_utf8_lossy(&bytes).contains("pusher:connection_established") {
        let n = socket.read(&mut chunk).unwrap();
        assert!(n > 0 && bytes.len() < 16384);
        bytes.extend_from_slice(&chunk[..n]);
    }
    assert!(bytes.starts_with(b"HTTP/1.1 101 Switching Protocols"));
}

pub fn api(root: &Path, after: bool, reverb: Option<(u16, &[String])>) {
    let mut cmd = cargo();
    cmd.current_dir(root)
        .env("APP_BASE_PATH", root)
        .args(["run", "--quiet", "--locked"]);
    let mut server = http::Server::launch(cmd.process_group(0));
    let get = |path, headers: Vec<(&str, &str)>| {
        server.send_headers("GET", path, "application/json", headers)
    };
    assert_eq!(get("/up", vec![]).status(), 200);
    let endpoint = if after {
        "/api/admin/user"
    } else {
        "/api/user"
    };
    let unauthorized = get(endpoint, vec![]);
    assert_eq!(unauthorized.status(), 401);
    if after {
        assert!(
            serde_json::from_str::<Value>(&unauthorized.body)
                .unwrap()
                .is_object()
        );
    }
    let response = get(
        endpoint,
        vec![("Authorization", "Bearer 9871|init-acceptance-token")],
    );
    assert_eq!(response.status(), 200);
    let data: Value = serde_json::from_str(&response.body).unwrap();
    assert_eq!(data["success"], json!(true));
    assert_eq!(data["data"]["id"], 9871);
    if !after {
        stop(&mut server);
        return;
    }
    for (tag, locale, heading) in [
        ("en-US", "en", "Let’s get started"),
        ("zh-CN", "zh-Hans", "开始使用"),
        ("zh-TW", "zh-Hant", "開始使用"),
    ] {
        let page = server.send_headers("GET", "/", "text/html", [("Accept-Language", tag)]);
        assert_eq!(page.status(), 200);
        assert_eq!(page.header("Content-Language"), Some(locale));
        for expected in [
            heading.to_owned(),
            format!("lang=\"{locale}\""),
            format!("/docs/{locale}/README.md"),
        ] {
            assert!(page.body.contains(&expected), "{expected}");
        }
    }
    for locale in ["zh-Hans", "zh-Hant"] {
        assert!(
            root.join(format!(
                "vendor/openrust-framework/src/localization/lang/{locale}/welcome.json"
            ))
            .is_file()
        );
    }
    for old in ["zh_CN", "zh_TW"] {
        assert!(!root.join("lang").join(old).exists());
    }
    if let Some((port, keys)) = reverb {
        handshake(port, keys);
    }
    stop(&mut server);
}

// 和终端按 Ctrl+C 一样只通知本次 cargo run 的独立进程组。
fn stop(server: &mut http::Server) {
    use rustix::process::{Pid, Signal, kill_process_group};
    let group = Pid::from_child(&server.child);
    kill_process_group(group, Signal::INT).unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while server.child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() >= until {
            let _ = kill_process_group(group, Signal::KILL);
            panic!("cargo run 没有在 10 秒内退出");
        }
        thread::sleep(Duration::from_millis(25));
    }
}
