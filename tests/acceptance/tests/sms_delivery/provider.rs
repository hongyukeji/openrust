//! 仅接收本机请求。记录受理后再回包，允许在该窗口终止 Worker。
use super::{NUMBER, request::Request};
use base64::{Engine, engine::general_purpose::STANDARD};
use hmac::{Hmac, KeyInit, Mac};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    io::Write,
    net::{TcpListener, TcpStream},
    sync::{
        Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
type Receipt = (&'static str, Value);
pub(super) struct Provider {
    pub endpoint: String,
    receipts: Receiver<Receipt>,
    resume: Sender<()>,
    stop: Sender<()>,
    thread: Option<JoinHandle<()>>,
}
impl Provider {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let (tx, receipts) = mpsc::channel();
        let (resume, wait) = mpsc::channel();
        let (stop, done) = mpsc::channel();
        let thread = thread::spawn(move || {
            let seen = Mutex::new(HashSet::new());
            let wait = Mutex::new(wait);
            // 受理后暂停一个响应时仍须记录其他 Worker 发来的请求，避免串行服务掩盖重复投递。
            thread::scope(|scope| {
                let (tx, wait, seen) = (&tx, &wait, &seen);
                while done.try_recv().is_err() {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            stream.set_nonblocking(false).unwrap();
                            stream
                                .set_read_timeout(Some(Duration::from_secs(5)))
                                .unwrap();
                            let req = Request::read_with_empty_body(&mut stream, |method, uri| {
                                method == "POST" && uri.starts_with("/?")
                            });
                            scope.spawn(move || serve(&req, stream, tx, wait, seen));
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(5))
                        }
                        Err(e) => panic!("{e}"),
                    }
                }
            });
        });
        Self {
            endpoint,
            receipts,
            resume,
            stop,
            thread: Some(thread),
        }
    }
    pub fn take(&self) -> Receipt {
        self.receipts.recv_timeout(Duration::from_secs(5)).unwrap()
    }
    pub fn expect(&self, profile: &str, fields: Value) {
        let (who, body) = self.take();
        assert_eq!(who, profile);
        assert_eq!(body, fields)
    }
    pub fn empty(&self) {
        assert_eq!(
            self.receipts.try_recv().unwrap_err(),
            mpsc::TryRecvError::Empty
        )
    }
    pub fn release(&self) {
        self.resume.send(()).unwrap()
    }
}
impl Drop for Provider {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        let _ = self.resume.send(());
        let result = self.thread.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
            assert!(
                self.receipts.try_iter().next().is_none(),
                "未核对的额外投递"
            );
        }
    }
}
fn fields(bytes: &[u8]) -> Value {
    let mut map = json!({});
    for pair in bytes.split(|&b| b == b'&') {
        assert!(pair.contains(&b'='));
    }
    for (k, v) in url::form_urlencoded::parse(bytes) {
        assert!(map.get(k.as_ref()).is_none());
        map[k.as_ref()] = json!(v);
    }
    map
}
fn serve(
    req: &Request,
    mut stream: TcpStream,
    tx: &Sender<Receipt>,
    wait: &Mutex<Receiver<()>>,
    seen: &Mutex<HashSet<String>>,
) {
    let (path, query) = req.uri.split_once('?').unwrap_or((&req.uri, ""));
    let mut code = 200;
    let mut disconnect = false;
    let body = match (req.method.as_str(), path) {
        ("GET", "/sms" | "/wsms") => {
            let profile = if path == "/sms" {
                "smsbao"
            } else {
                "smsbao-global"
            };
            let mut f = fields(query.as_bytes());
            let m = f.as_object_mut().unwrap();
            assert_eq!(m.len(), 4);
            assert!(m.contains_key("m"));
            let pass = m.remove("p").unwrap();
            let user = m.remove("u").unwrap();
            assert!(pass == format!("{profile}-worker-secret") || pass == "shared-worker-secret");
            assert!(user == format!("{profile}-user") || user == "shared-user");
            let text = f["c"].as_str().unwrap();
            tx.send((profile, f.clone())).unwrap();
            if text.starts_with("crash-before-receipt-") {
                wait.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(15))
                    .unwrap();
                disconnect = true;
            }
            if text == "dropped-after-acceptance" {
                return;
            }
            if text.starts_with("rate-limited-") && seen.lock().unwrap().insert(text.to_owned()) {
                code = 429;
            }
            if text == "redirect" {
                code = 307;
            }
            if code != 200 {
                String::new()
            } else if text == "reject" {
                "30".into()
            } else {
                "0\n".into()
            }
        }
        ("POST", "/alpha" | "/beta") => {
            assert!((1..=16384).contains(&req.body.len()));
            let fields: Value = serde_json::from_slice(&req.body).unwrap();
            let (profile, keys, auth) = if path == "/alpha" {
                (
                    "primary",
                    ["to", "text"],
                    "Bearer worker-alpha-secret".to_owned(),
                )
            } else {
                (
                    "backup",
                    ["recipient", "message"],
                    format!("Basic {}", STANDARD.encode("demo:worker-beta-secret")),
                )
            };
            assert_eq!(req.header("authorization"), Some(auth.as_str()));
            assert_eq!(fields.as_object().unwrap().len(), 2);
            assert!(keys.iter().all(|k| fields.get(k).is_some()));
            tx.send((profile, fields)).unwrap();
            json!({"accepted":true}).to_string()
        }
        ("POST", "/") => aliyun(req, query, tx).to_string(),
        ("POST", path) => {
            assert!(req.headers["content-type"].starts_with("application/x-www-form-urlencoded"));
            let f = fields(&req.body);
            if path == "/vonage" {
                assert_eq!(
                    req.headers["authorization"],
                    format!(
                        "Basic {}",
                        STANDARD.encode("vonage-worker-key:vonage-worker-secret")
                    )
                );
                if f["text"] == "redirect" {
                    code = 307;
                }
                vonage(f, tx, &mut seen.lock().unwrap()).to_string()
            } else {
                yunpian(path, f, tx).to_string()
            }
        }
        _ => panic!("意外路径 {path}"),
    };
    let location = if code == 307 {
        "Location: /should-not-follow\r\n"
    } else {
        ""
    };
    let content = if req.method == "POST" {
        "application/json"
    } else {
        "text/plain"
    };
    let result = write!(
        stream,
        "HTTP/1.1 {code} Fixture\r\n{location}Content-Type: {content}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    if let Err(e) = result {
        assert!(
            disconnect
                && matches!(
                    e.kind(),
                    std::io::ErrorKind::BrokenPipe | std::io::ErrorKind::ConnectionReset
                ),
            "{e}"
        );
    }
}
fn aliyun(req: &Request, query: &str, tx: &Sender<Receipt>) -> Value {
    assert!(req.body.is_empty());
    let f = fields(query.as_bytes());
    let (profile, version, mut id, mut secret) = match req.headers["x-acs-action"].as_str() {
        "SendSms" => ("aliyun", "2017-05-25", "cn-worker-id", "cn-worker-secret"),
        "SendMessageToGlobe" => (
            "alerts_global",
            "2018-05-01",
            "intl-worker-id",
            "intl-worker-secret",
        ),
        _ => panic!("未知接口"),
    };
    if f["Message"] == "shared-credentials" {
        id = "cn-worker-id";
        secret = "cn-worker-secret";
    }
    assert_eq!(req.headers["x-acs-version"], version);
    let digest = hex::encode(Sha256::digest([]));
    assert_eq!(req.headers["x-acs-content-sha256"], digest);
    let (scheme, signature) = req.headers["authorization"]
        .rsplit_once(",Signature=")
        .unwrap();
    let keys = scheme
        .strip_prefix(&format!("ACS3-HMAC-SHA256 Credential={id},SignedHeaders="))
        .unwrap();
    let headers: String = keys
        .split(';')
        .map(|k| format!("{k}:{}\n", req.headers[k]))
        .collect();
    let canonical = format!("POST\n/\n{query}\n{headers}\n{keys}\n{digest}");
    let to_sign = format!(
        "ACS3-HMAC-SHA256\n{}",
        hex::encode(Sha256::digest(canonical))
    );
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(to_sign.as_bytes());
    assert_eq!(signature, hex::encode(mac.finalize().into_bytes()));
    tx.send((profile, f.clone())).unwrap();
    if profile == "aliyun" {
        return json!({"Code":"OK","BizId":"cn-fixture"});
    }
    match f["Message"].as_str().unwrap() {
        "reject" => {
            json!({"ResponseCode":"DENIED","ResponseDescription":"private upstream detail"})
        }
        "missing id" => json!({"ResponseCode":"OK"}),
        _ => json!({"ResponseCode":"OK","MessageId":"intl-fixture"}),
    }
}
fn vonage(f: Value, tx: &Sender<Receipt>, seen: &mut HashSet<String>) -> Value {
    let text = f["text"].as_str().unwrap();
    assert_eq!(f["from"], "FixtureBrand");
    assert_eq!(f["to"], &NUMBER[1..]);
    assert_eq!(f["client-ref"], "fixture-reference");
    assert_eq!(f["callback"], "https://example.test/sms-status");
    assert_eq!(
        f["type"],
        if text.contains("中文") {
            "unicode"
        } else {
            "text"
        }
    );
    tx.send(("vonage", f.clone())).unwrap();
    let messages = match text {
        s if s.starts_with("rate-limited-vonage-") && seen.insert(s.to_owned()) => {
            json!([{"status":"1","error-text":"private throttled detail"}])
        }
        "reject" => json!([{"status":"29","error-text":"private rejected detail"}]),
        "malformed" => json!([]),
        "mixed" => json!([{"status":"0","message-id":"accepted-part"},{"status":"1"}]),
        "missing-id" => json!([{"status":"0"}]),
        "invalid-status" => json!([{"status":"not-a-number"}]),
        _ => json!([{"status":"0","message-id":"vonage-fixture"}]),
    };
    json!({"messages":messages})
}
fn yunpian(path: &str, mut f: Value, tx: &Sender<Receipt>) -> Value {
    let mut profile = if f["mobile"].as_str().unwrap().starts_with('+') {
        "yunpian-global"
    } else {
        "yunpian"
    };
    let m = f.as_object_mut().unwrap();
    let key = m.remove("apikey").unwrap();
    if key == "orders-cn-worker-secret" {
        assert_eq!(profile, "yunpian");
        profile = "orders_cn";
    } else {
        assert!(key == format!("{profile}-worker-secret") || key == "shared-worker-secret");
    }
    if path == "/v2/sms/tpl_single_send.json" {
        assert_eq!(profile, "yunpian");
        assert_eq!(m.len(), 3);
        assert!(m.contains_key("tpl_id"));
        f["tpl_value"] = fields(f["tpl_value"].as_str().unwrap().as_bytes());
    } else {
        assert_eq!(path, "/v2/sms/single_send.json");
        assert_eq!(m.len(), 2);
        assert!(m.contains_key("text"));
    }
    tx.send((profile, f.clone())).unwrap();
    match f["text"].as_str() {
        Some("reject") => json!({"code":2,"msg":"private upstream detail"}),
        Some("missing sid") => json!({"code":0}),
        _ => json!({"code":0,"sid":3310228978u64}),
    }
}
