//! 本地接收方保留原始请求，按事件或目标注入失败，并用条件变量精确控制崩溃窗口。
use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Condvar,
};

#[derive(Default)]
pub(super) struct Receiver {
    hits: Mutex<BTreeMap<String, Vec<Request>>>,
    unexpected: Mutex<Vec<String>>,
    release: Mutex<BTreeSet<String>>,
    changed: Condvar,
    released: Condvar,
    pub retry_at: Mutex<Option<std::time::SystemTime>>,
}
impl Receiver {
    pub fn wait(&self, key: &str, seconds: u64) {
        let (hits, _) = self
            .changed
            .wait_timeout_while(
                self.hits.lock().unwrap(),
                Duration::from_secs(seconds),
                |hits| !hits.contains_key(key),
            )
            .unwrap();
        assert!(hits.contains_key(key), "未收到 {key}");
    }
    pub fn release(&self, key: &str) {
        self.release.lock().unwrap().insert(key.into());
        self.released.notify_all();
    }
    pub fn check(&self, key: &str, verify: impl FnOnce(&[Request])) {
        let hits = self.hits.lock().unwrap();
        verify(hits.get(key).map_or(&[], Vec::as_slice));
    }
    pub fn count(&self, key: &str) -> usize {
        self.hits.lock().unwrap().get(key).map_or(0, Vec::len)
    }
    pub fn clean(&self) {
        assert!(self.unexpected.lock().unwrap().is_empty())
    }
    pub fn handle(&self, stream: &mut (impl Read + Write)) {
        let req = Request::read_from(stream);
        if req.method != "POST" {
            self.unexpected.lock().unwrap().push(req.uri);
            let _ = stream.write_all(b"HTTP/1.1 405 Not Allowed\r\nContent-Length: 0\r\n\r\n");
            return;
        }
        let name = req.header("webhook-id").unwrap().to_owned();
        let key = name.as_str();
        let (attempt, backup) = {
            let mut hits = self.hits.lock().unwrap();
            let list = hits.entry(name.clone()).or_default();
            let n = list.iter().filter(|prev| prev.uri == req.uri).count();
            let body = String::from_utf8_lossy(&req.body);
            let backup = req.uri == "/receiver?endpoint=backup"
                && ((n == 0 && body.contains(r#""status":"retry""#))
                    || (n < 3 && body.contains(r#""status":"fail-original""#)));
            list.push(req);
            self.changed.notify_all();
            (list.len(), backup)
        };
        if attempt == 1
            && (matches!(
                key,
                "concurrent"
                    | "crash"
                    | "crash-expired"
                    | "stale"
                    | "owner-case"
                    | "timeout"
                    | "endpoint-inflight"
            ) || key.starts_with("slot-hold-"))
        {
            let (allowed, _) = self
                .released
                .wait_timeout_while(
                    self.release.lock().unwrap(),
                    Duration::from_secs(12),
                    |keys| !keys.contains(key),
                )
                .unwrap();
            if !allowed.contains(key) {
                return;
            }
        }
        if key == "transport-disconnected" {
            return;
        }
        let first = matches!(
            key,
            "retry"
                | "retry-date"
                | "retry-malformed"
                | "retry-duplicate"
                | "retry-after-deadline"
                | "custom-continue"
                | "endpoint-replay-source"
        ) || key.starts_with("replay-failed-");
        let fails = backup
            || (first && attempt == 1)
            || key.starts_with("custom-stop")
            || matches!(
                key,
                "exhausted" | "excluded" | "sync-throws" | "worker-throws"
            );
        let status = match key {
            "redirect" => 302,
            "transport-large-response" => 200,
            _ if fails => 503,
            _ => 204,
        };
        let mut fields = String::new();
        if attempt == 1 {
            let delay = match key {
                "retry" => Some("15".into()),
                "retry-date" => Some(httpdate::fmt_http_date(
                    self.retry_at.lock().unwrap().unwrap(),
                )),
                "retry-malformed" => Some("15, 30".into()),
                "retry-after-deadline" => Some("86400".into()),
                _ => None,
            };
            if let Some(delay) = delay {
                fields = format!("Retry-After: {delay}\r\n")
            }
            if key == "retry-duplicate" {
                fields.push_str("Retry-After: 15\r\nRetry-After: 30\r\n");
            }
        }
        if key == "redirect" {
            fields.push_str("Location: /unapproved\r\n")
        }
        let body = if key.starts_with("custom-") && fails {
            "fixture-remote-response".to_owned()
        } else if key == "transport-large-response" {
            "fixture-private-response".repeat(3000)
        } else {
            String::new()
        };
        let _ = write!(
            stream,
            "HTTP/1.1 {status} Fixture\r\n{fields}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.flush();
    }
}
