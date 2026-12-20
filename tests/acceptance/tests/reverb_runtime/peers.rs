use super::*;
use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::ErrorKind,
    net::TcpStream,
    time::{SystemTime, UNIX_EPOCH},
};
use tungstenite::{Error, Message, WebSocket};

fn sign(input: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(SECRET.as_bytes()).unwrap();
    mac.update(input.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}
pub(super) fn request(
    port: u16,
    prefix: &str,
    path: &str,
    payload: Option<Value>,
    info: Option<&str>,
) -> http::Reply {
    let mut query = BTreeMap::from([
        ("auth_key", "probe".into()),
        (
            "auth_timestamp",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs()
                .to_string(),
        ),
        ("auth_version", "1.0".into()),
    ]);
    if let Some(value) = info {
        query.insert("info", value.to_owned());
    }
    let (method, body) = if let Some(data) = payload {
        let body = data.to_string();
        query.insert("body_md5", hex::encode(md5::Md5::digest(body.as_bytes())));
        ("POST", body)
    } else {
        ("GET", String::new())
    };
    let raw = query
        .iter()
        .map(|(key, v)| format!("{key}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    query.insert("auth_signature", sign(&format!("{method}\n{path}\n{raw}")));
    let encoded = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(query)
        .finish();
    http::request(
        addr(port),
        method,
        &format!("{prefix}{path}?{encoded}"),
        "application/json",
        [("Content-Type", "application/json")],
        &body,
        Duration::from_secs(5),
    )
    .unwrap()
}
pub(super) fn ok(reply: http::Reply) -> Value {
    assert_eq!(reply.status(), 200, "{}", reply.body);
    serde_json::from_str(&reply.body).unwrap()
}
pub(super) fn publish(port: u16, data: Value) -> Value {
    ok(request(port, "", "/apps/42/events", Some(data), None))
}
pub(super) struct Peer {
    ws: WebSocket<TcpStream>,
    pub id: String,
    key: &'static str,
}
impl Peer {
    pub fn open(port: u16, key: &'static str) -> Self {
        Self::connect(port, key, "")
    }
    pub fn connect(port: u16, key: &'static str, prefix: &str) -> Self {
        let stream = TcpStream::connect(addr(port)).unwrap();
        let timeout = Some(Duration::from_secs(3));
        stream.set_read_timeout(timeout).unwrap();
        stream.set_write_timeout(timeout).unwrap();
        let (ws, _) =
            tungstenite::client(format!("ws://127.0.0.1:{port}{prefix}/app/{key}"), stream)
                .unwrap();
        let mut peer = Self {
            ws,
            id: String::new(),
            key,
        };
        peer.id = peer.event("pusher:connection_established")["socket_id"]
            .as_str()
            .unwrap()
            .to_owned();
        peer
    }
    pub fn send(&mut self, json: Value) {
        self.ws
            .send(Message::Text(json.to_string().into()))
            .unwrap();
    }
    pub fn raw(&mut self) -> Value {
        serde_json::from_str(self.ws.read().unwrap().to_text().unwrap()).unwrap()
    }
    pub fn frame(&mut self, event: &str) -> (Value, Value) {
        let frame = self.raw();
        assert_eq!(frame["event"], event, "{frame}");
        // 这两个客户端事件发送的是对象，服务端应保留类型。协议事件仍为 JSON 字符串。
        let data = match event {
            "client-private" | "client-presence" => {
                assert!(frame["data"].is_object(), "{frame}");
                frame["data"].clone()
            }
            _ => serde_json::from_str(frame["data"].as_str().unwrap()).unwrap(),
        };
        (frame, data)
    }
    pub fn event(&mut self, name: &str) -> Value {
        self.frame(name).1
    }
    pub fn quiet(&mut self) {
        self.ws
            .get_mut()
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        match self.ws.read() {
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            other => panic!("意外的 WebSocket 结果 {other:?}"),
        }
        self.timeout(3);
    }
    pub fn timeout(&mut self, secs: u64) {
        self.ws
            .get_mut()
            .set_read_timeout(Some(Duration::from_secs(secs)))
            .unwrap();
    }
    pub fn subscribe(&mut self, channel: &str, user: Option<&str>) -> Value {
        self.subscribe_request(channel, user);
        self.event("pusher_internal:subscription_succeeded")
    }
    pub fn subscribe_request(&mut self, channel: &str, user: Option<&str>) {
        let mut data = json!({"channel":channel});
        let mut text = format!("{}:{channel}", self.id);
        if let Some(user) = user {
            let info=json!({"user_id":user,"user_info":{"name":user,"nested":[],"serial":9007199254740993_u64}}).to_string();
            text.push(':');
            text.push_str(&info);
            data["channel_data"] = info.into();
        }
        data["auth"] = format!("{}:{}", self.key, sign(&text)).into();
        self.send(json!({"event":"pusher:subscribe","data":data}));
    }
    pub fn client(&mut self, ch: &str, event: &str) {
        self.send(json!({"event":event,"channel":ch,"user_id":"forged","data":{"message":event}}));
    }
    pub fn signin_as(&mut self, id: &str, user: &str) -> String {
        let data = json!({"id":user}).to_string();
        let sig = sign(&format!("{id}::user::{data}"));
        self.send(json!({"event":"pusher:signin","data":{"auth":format!("probe:{sig}"),"user_data":data}}));
        data
    }
    pub fn login(&mut self, user: &str) -> String {
        let data = self.signin_as(&self.id.clone(), user);
        assert_eq!(self.event("pusher:signin_success")["user_data"], data);
        let channel = format!("#server-to-user-{user}");
        self.send(json!({"event":"pusher:subscribe","data":{"channel":channel}}));
        assert_eq!(
            self.frame("pusher_internal:subscription_succeeded").0["channel"],
            channel
        );
        channel
    }
    pub fn close(mut self) {
        self.ws.close(None).unwrap();
        self.closed(5);
    }
    pub fn closed(&mut self, seconds: u64) {
        let end = Instant::now() + Duration::from_secs(seconds);
        loop {
            self.ws
                .get_mut()
                .set_read_timeout(Some(
                    end.checked_duration_since(Instant::now())
                        .expect("没有按时断开"),
                ))
                .unwrap();
            match self.ws.read() {
                Ok(Message::Close(_)) | Err(Error::ConnectionClosed | Error::AlreadyClosed) => {
                    break;
                }
                Err(Error::Io(e))
                    if matches!(
                        e.kind(),
                        ErrorKind::ConnectionReset | ErrorKind::UnexpectedEof
                    ) =>
                {
                    break;
                }
                Err(Error::Protocol(
                    tungstenite::error::ProtocolError::ResetWithoutClosingHandshake,
                )) => break,
                Ok(_) => continue,
                Err(e) => panic!("{e}"),
            }
        }
    }
}
impl Peer {
    pub fn try_subscription(&mut self) -> Option<Value> {
        match self.ws.read() {
            Ok(msg) => {
                let s: Value = serde_json::from_str(msg.to_text().unwrap()).unwrap();
                if s["event"] == "pusher:error" {
                    let problem: Value = serde_json::from_str(s["data"].as_str().unwrap()).unwrap();
                    assert_eq!(problem["code"], 4200, "{s}");
                    assert_eq!(problem["message"], "Presence scaling is unavailable", "{s}");
                    return None;
                }
                assert_eq!(s["event"], "pusher_internal:subscription_succeeded");
                Some(serde_json::from_str(s["data"].as_str().unwrap()).unwrap())
            }
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
            {
                None
            }
            Err(e) => panic!("恢复订阅失败 {e}"),
        }
    }
}
