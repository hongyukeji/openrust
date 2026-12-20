//! 配置发布前后的签名必须绑定原始请求字节。对比独立实现，不使用被测签名器生成期望值。
use super::*;
use std::{
    io::{Read, Write},
    net::TcpStream,
};
const RAW: &str = "application/octet-stream";
fn exchange(addr: SocketAddr, profile: &str, data: &[u8], headers: &[(&str, &str)], expected: u16) {
    let mut fields = headers.to_vec();
    if !fields
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("content-type"))
    {
        fields.push(("Content-Type", RAW));
    }
    if data.is_empty() {
        fields.push(("Content-Length", "0"));
    }
    let r = http::request_bytes(
        addr,
        "POST",
        &format!("/api/webhooks/{profile}"),
        "application/json",
        fields,
        data,
        Duration::from_secs(5),
    )
    .unwrap();
    assert_eq!(r.status(), expected, "{}", r.body);
    if expected == 200 {
        assert_eq!(
            serde_json::from_str::<Value>(&r.body).unwrap(),
            json!({"message":"ok"})
        );
    }
}
fn incomplete(addr: SocketAddr, path: &str, oversized: bool) {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let (length, expect, body, code) = if oversized {
        (1048577, "Expect: 100-continue\r\n", "", 413)
    } else {
        (100, "", "partial", 408)
    };
    write!(stream,"POST {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Type: {RAW}\r\nContent-Length: {length}\r\nAccept: application/json\r\n{expect}Connection: close\r\n\r\n{body}").unwrap();
    let mut bytes = Vec::new();
    stream.read_to_end(&mut bytes).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    let statuses = text
        .lines()
        .filter(|l| l.starts_with("HTTP/"))
        .map(|s| s.split_whitespace().nth(1).unwrap().parse::<u16>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(statuses.last(), Some(&code), "{text}");
}
fn exercise(app: &App) {
    let server = app.server();
    let addr = server.address;
    for path in ["/api/webhooks/spatie", "/api/package/post"] {
        incomplete(addr, path, false);
    }
    for data in [
        b"".as_slice(),
        br#"{"id":1}"#,
        b"{ \"id\": 1 }\n",
        "中文繁體🙂".as_bytes(),
        b"a=1&a=2",
        b"\0\xff",
    ] {
        let mac = signature(SPATIE, data);
        let headers = [("Signature", mac.as_str())];
        exchange(addr, "spatie", data, &headers, 200);
        exchange(addr, "spatie", &[data, b" "].concat(), &headers, 403);
    }
    for(data,kind) in [
 (b"{ \"text\": \" keep whitespace \" }\n".as_slice(),"application/json"),
 (b"a=1&a=2&message=hello%20world","application/x-www-form-urlencoded"),
 (b"--sample\r\nContent-Disposition: form-data; name=\"message\"\r\n\r\nvalue\r\n--sample--\r\n","multipart/form-data; boundary=sample")
 ]{exchange(addr,"spatie",data,&[("Signature",&signature(SPATIE,data)),("Content-Type",kind)],200);}
    let body = r#"{"event":"fixture"}"#;
    for profile in ["spatie", "standard"] {
        let data = app.json(&["webhooks:sign", profile, body]);
        let headers = &data["headers"];
        verify(headers, profile, SPATIE, body.as_bytes());
        let fields: Vec<_> = headers
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str().unwrap()))
            .collect();
        if profile == "standard" {
            let mut expired = fields.clone();
            let ts = (headers["webhook-timestamp"]
                .as_str()
                .unwrap()
                .parse::<i64>()
                .unwrap()
                - 301)
                .to_string();
            expired
                .iter_mut()
                .find(|(key, _)| *key == "webhook-timestamp")
                .unwrap()
                .1 = &ts;
            exchange(addr, profile, body.as_bytes(), &expired, 403);
        }
        exchange(addr, profile, body.as_bytes(), &fields, 200);
        for &name in if profile == "spatie" {
            ["signature"].as_slice()
        } else {
            ["webhook-id", "webhook-signature", "webhook-timestamp"].as_slice()
        } {
            let mut invalid = fields.clone();
            invalid.push((name, headers[name].as_str().unwrap()));
            exchange(addr, profile, body.as_bytes(), &invalid, 403);
        }
    }
    exchange(addr, "spatie", b"unsigned", &[], 403);
    exchange(addr, "unknown", b"no", &[], 404);
    incomplete(addr, "/api/webhooks/spatie", true);
}
fn sender(app: &App) {
    let prepare = |mode: &str| app.json(&["webhooks:prepare-send", mode]);
    let secret = "outgoing-fixture-credential";
    let rendered = prepare("json");
    let expected = br#"{"z":"\u4e2d\/\ud83d\ude42","a":2}"#;
    assert_eq!(rendered["body"], json!(expected.as_slice()));
    assert_eq!(rendered["signed"], rendered["body"]);
    assert_eq!(
        rendered["headers"]["signature"],
        signature(secret, expected)
    );
    assert_eq!(rendered["headers"]["timestamp"], "1700000000");
    assert_eq!(rendered["headers"]["webhook-id"], "outgoing-fixture");
    assert_eq!(rendered["id"], "outgoing-fixture");
    assert_eq!(rendered["tries"], 3);
    assert_eq!(rendered["timeout"], 3);
    assert_eq!(rendered["queue"], "default");
    assert_eq!(rendered["backoff"], 100);
    assert_eq!(rendered["method"], "POST");
    let get = prepare("get");
    assert_eq!(get["method"], "GET");
    assert_eq!(get["body"], json!([]));
    assert_eq!(
        get["url"],
        "https://example.test/callback?label=a%20b&settings%5Benabled%5D=1"
    );
    let signed: Vec<u8> = serde_json::from_value(get["signed"].clone()).unwrap();
    assert_eq!(get["headers"]["signature"], signature(secret, &signed));
    let raw = prepare("raw");
    assert_eq!(raw["body"], json!(b"\0\xffraw\n"));
    for name in ["webhook-id", "signature"] {
        assert!(raw["headers"].get(name).is_none());
    }
    let custom = prepare("custom");
    assert_eq!(
        custom["headers"]["x-fixture-signature"],
        "outgoing-fixture:1700000000:4"
    );
    assert_eq!(custom["backoff"], 14);
    for (profile, field) in [
        ("blocked", ""),
        ("missing-url", "url"),
        ("missing-secret", "signing_secret"),
        ("zero-secret", "signing_secret"),
        ("bad-signer", "signer"),
        ("bad-backoff", "backoff_strategy"),
    ] {
        let data = app.run(&mut app.cmd(), &["webhooks:prepare-send", profile], false);
        assert!(!data.contains(secret) && !data.contains("private-body-sentinel"));
        if !field.is_empty() {
            assert!(
                data.contains(&format!("Webhook 发送配置无效：{field}")),
                "{data}"
            );
        }
    }
}
#[test]
fn discovery_signing_and_cache() {
    let mut app = App::new("webhook-signing", None);
    app.vars.push(("SERVER_BODY_TIMEOUT", "1".into()));
    app.cli(&["package:discover"]);
    let tags = [
        "vendor:publish",
        "--tag=webhook-client-config",
        "--tag=webhook-server-config",
    ];
    app.cli(&tags);
    let configs = ["webhook_client", "webhook_server"]
        .map(|name| app.root.path().join(format!("config/{name}.rs")));
    let marker = "// preserved customization\n";
    for path in &configs {
        let text = fs::read_to_string(path).unwrap();
        fs::write(path, text + "\n" + marker).unwrap();
    }
    app.cli(&tags);
    for path in configs {
        assert!(fs::read_to_string(path).unwrap().ends_with(marker));
    }
    exercise(&app);
    sender(&app);
    app.cli(&["config:cache"]);
    let wire = fs::read_to_string(app.config()).unwrap();
    assert!(wire.contains("FIXTURE_SPATIE_SECRET"));
    for text in [wire, app.cli(&["config:show", "webhook-client"])] {
        assert!(!text.contains(SPATIE) && !text.contains(STANDARD));
    }
    exercise(&app);
    sender(&app);
    let key = "rotated-private-key";
    let data = app.run(
        app.cmd().env("FIXTURE_SPATIE_SECRET", key),
        &["webhooks:sign", "spatie", "rotation"],
        true,
    );
    assert_eq!(
        serde_json::from_str::<Value>(&data).unwrap()["headers"]["signature"],
        signature(key, b"rotation")
    );
    app.cli(&["config:clear"]);
}
