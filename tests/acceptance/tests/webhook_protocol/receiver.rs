//! 收件箱原文、原始请求头、拒绝路径和独立消费。直接构造 HTTP 以覆盖非 UTF-8 和重复头。
use super::*;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    net::TcpStream,
    time::{SystemTime, UNIX_EPOCH},
};
const SECRET: &str = "receiver-private-key";
const SCOPE: &str = "webhook-acceptance";
struct Receiver<'a> {
    app: &'a App,
    seen: BTreeSet<String>,
    count: usize,
}
impl Receiver<'_> {
    fn send(&mut self, profile: &str, body: &[u8], status: u16, package: bool) {
        let addr = self.app.addr;
        let path = if package {
            "/api/package/post".to_owned()
        } else {
            format!("/api/received/{profile}")
        };
        let query = if status == 414 {
            format!("x={}", "a".repeat(8192))
        } else {
            "x=%2F".into()
        };
        let mut wire =
            format!("POST {path}?{query} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n")
                .into_bytes();
        if status == 431 {
            write!(wire, "X-Padding: {}\r\n", "a".repeat(65536)).unwrap();
        }
        write!(wire,"Content-Type: application/octet-stream\r\nContent-Length: {}\r\nAccept: application/json\r\nX-Source: test-supplier\r\nX-Duplicate: one\r\nX-Duplicate: two\r\n",body.len()).unwrap();
        if profile == "spatie" && status == 200 {
            wire.extend(b"X-Opaque: \xff\r\n");
        }
        wire.extend(b"Authorization: must-not-be-stored\r\n");
        if profile == "standard" {
            let id = format!("message-{}-{}", self.app.config().exists(), self.count);
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs();
            let mut data = format!("{id}.{ts}.").into_bytes();
            data.extend(body);
            let mac = B64.encode(digest(&B64.decode(&STANDARD[6..]).unwrap(), &data));
            write!(
                wire,
                "webhook-id: {id}\r\nwebhook-timestamp: {ts}\r\nwebhook-signature: v1,{mac}\r\n"
            )
            .unwrap();
        } else {
            let sig = if status == 403 {
                "0".repeat(64)
            } else {
                signature(SECRET, body)
            };
            write!(wire, "Signature: {sig}\r\n").unwrap();
        }
        if status == 413 {
            wire.extend(b"Expect: 100-continue\r\n\r\n");
        } else {
            wire.extend(b"\r\n");
            wire.extend(body);
        }
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        stream.write_all(&wire).unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let response = text.rsplit_once("HTTP/1.1 ").unwrap().1;
        let (headers, value) = response.split_once("\r\n\r\n").unwrap();
        assert_eq!(
            headers
                .split_whitespace()
                .next()
                .unwrap()
                .parse::<u16>()
                .unwrap(),
            status,
            "{profile} {value}"
        );
        assert!(!value.contains(SECRET) && !value.contains(STANDARD));
        if status == 200 {
            assert_eq!(
                serde_json::from_str::<Value>(value).unwrap(),
                json!({"message":"ok"})
            );
        }
        self.count += 1;
    }
    fn empty(&self) {
        assert_eq!(self.app.db().column("SELECT COUNT(*) FROM jobs"), ["0"]);
    }
    fn rejected(&mut self) {
        let app = self.app;
        let calls = || app.db().column("SELECT COUNT(*) FROM webhook_calls");
        let before = calls();
        self.send("spatie", b"invalid", 403, false);
        self.send("ignored", b"ignored-valid-event", 200, false);
        self.send("unknown", b"", 404, false);
        for package in [false, true] {
            self.send("spatie", b"", 414, package);
            self.send("spatie", b"", 431, package);
            self.send("spatie", &vec![b'x'; 1048577], 413, package);
            assert_eq!(calls(), before);
            self.empty();
        }
        app.db()
            .fixture_schema("ALTER TABLE webhook_calls RENAME TO webhook_calls_unavailable");
        self.send("spatie", b"storage-unavailable", 500, false);
        app.db()
            .fixture_schema("ALTER TABLE webhook_calls_unavailable RENAME TO webhook_calls");
        assert_eq!(calls(), before);
        self.empty();
    }
    fn accepted(&mut self, profile: &str, body: &[u8]) {
        self.send(profile, body, 200, false);
        let app = self.app;
        let ids: BTreeSet<_> = app
            .db()
            .column("SELECT id FROM webhook_calls WHERE name IN ('spatie','standard')")
            .into_iter()
            .collect();
        let [receipt]: [&String; 1] = ids
            .difference(&self.seen)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let data = app.json(&["webhooks:record", receipt, SCOPE]);
        assert_eq!(data["body"], json!(body));
        assert_eq!(data["revision"], "one");
        assert_eq!(data["method"], "POST");
        assert_eq!(
            data["url"],
            format!("http://{}/api/received/{profile}?x=%2F", app.addr)
        );
        let stored: Vec<(String, Vec<u8>)> =
            serde_json::from_value(data["headers"].clone()).unwrap();
        assert_eq!(
            stored
                .iter()
                .filter(|(n, _)| n == "x-duplicate")
                .map(|(_, v)| v.as_slice())
                .collect::<Vec<_>>(),
            [b"one", b"two"]
        );
        assert!(stored.iter().all(|(n, _)| !matches!(
            n.as_str(),
            "authorization" | "signature" | "webhook-signature"
        )));
        if profile == "spatie" {
            assert!(stored.contains(&("x-opaque".into(), vec![255])));
        }
        for scope in ["other-tenant", "WEBHOOK-ACCEPTANCE"] {
            app.run(&mut app.cmd(), &["webhooks:record", receipt, scope], false);
        }
        let [job]: [String; 1] = app
            .db()
            .column("SELECT payload FROM jobs")
            .try_into()
            .unwrap();
        assert!(
            job.contains(receipt)
                && !job.contains(SECRET)
                && !job.contains(STANDARD)
                && !job.contains("preserve spaces")
        );
        let marker = app.root.path().join(format!("{receipt}.json"));
        app.run(
            app.cmd()
                .env("WEBHOOK_TEST_RECEIPT_OUTPUT", &marker)
                .env("FIXTURE_SPATIE_SECRET", "worker-different-key")
                .env("FIXTURE_STANDARD_SECRET", "not-used"),
            &[
                "queue:work",
                "database",
                "--queue=webhook-receipts",
                "--once",
                "--tries=1",
            ],
            true,
        );
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(marker).unwrap()).unwrap(),
            data
        );
        assert!(self.seen.insert(receipt.clone()));
        self.empty();
    }
    fn failure(&mut self) {
        let app = self.app;
        let ids = || {
            app.db()
                .column("SELECT id FROM webhook_calls WHERE name='dispatch-fails'")
                .into_iter()
                .collect::<BTreeSet<_>>()
        };
        let before = ids();
        self.send("dispatch-fails", b"dispatch-failure-body", 500, false);
        let [id]: [String; 1] = ids()
            .difference(&before)
            .cloned()
            .collect::<Vec<_>>()
            .try_into()
            .unwrap();
        let record = || app.json(&["webhooks:record", &id, SCOPE]);
        assert_eq!(
            record()["exception"],
            json!({"code":0,"message":"Webhook 处理任务派发失败"})
        );
        self.empty();
        let manual = app.json(&[
            "webhooks:record",
            &id,
            SCOPE,
            "--save-exception",
            r#"{"code":"manual"}"#,
        ]);
        assert_eq!(manual["exception"], json!({"code":"manual"}));
        app.run(
            &mut app.cmd(),
            &[
                "webhooks:record",
                &id,
                SCOPE,
                "--save-exception",
                &json!({"oversize":"x".repeat(8192)}).to_string(),
            ],
            false,
        );
        assert_eq!(record()["exception"], json!({"code":"manual"}));
        for _ in 0..2 {
            assert_eq!(
                app.json(&["webhooks:record", &id, SCOPE, "--clear-exception"])
                    .get("exception"),
                Some(&Value::Null)
            );
        }
    }
}
fn exercise(driver: &'static str) {
    let mut app = App::new("webhook-receiver", Some(driver));
    app.vars.extend([
        ("QUEUE_CONNECTION", "database".into()),
        ("FIXTURE_SPATIE_SECRET", SECRET.into()),
        ("APP_URL", format!("http://{}", app.addr)),
    ]);
    app.cli(&["migrate", "--force"]);
    assert!(app.cli(&["migrate:status"]).contains("webhook_calls"));
    let mut receiver = Receiver {
        app: &app,
        seen: BTreeSet::new(),
        count: 0,
    };
    for cached in [false, true] {
        if cached {
            app.cli(&["config:cache"]);
        }
        let _server = app.server();
        receiver.rejected();
        for (profile, body) in [
            ("spatie", b"\0\xff raw\n".as_slice()),
            ("spatie", b"{ \"event\": \"preserve spaces\" }\n"),
            ("standard", "中文繁體🙂".as_bytes()),
        ] {
            receiver.accepted(profile, body);
        }
        receiver.failure();
    }
    assert_eq!(receiver.count, 28);
    assert_eq!(receiver.seen.len(), 6);
    assert_eq!(app.db().column("SELECT COUNT(*) FROM failed_jobs"), ["0"]);
    assert_eq!(app.db().column("SELECT COUNT(*) FROM webhook_calls"), ["8"]);
    assert_eq!(app.db().column(&format!("SELECT COUNT(*) FROM webhook_calls WHERE raw_body LIKE '%{SECRET}%' OR headers LIKE '%{SECRET}%' OR exception LIKE '%{SECRET}%'")),["0"]);
}
#[test]
fn sqlite() {
    exercise("sqlite");
}
#[test]
fn mysql() {
    db::isolated("receiver::mysql", "mysql", || exercise("mysql"));
}
#[test]
fn postgres() {
    db::isolated("receiver::postgres", "postgres", || exercise("pgsql"));
}
