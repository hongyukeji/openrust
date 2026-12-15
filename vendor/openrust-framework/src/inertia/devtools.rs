use std::{
    collections::VecDeque,
    io::{self, Write},
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use aws_lc_rs::rand::{SecureRandom as _, SystemRandom};
use axum::extract::ConnectInfo;
use http::{HeaderMap, Method, StatusCode, header};
use serde_json::{Map, Value, json};

use crate::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
};

const ENTRIES: &str = "/_inertia/devtools/entries/";
const ID_HEADER: &str = "x-inertia-devtools-id";
const PARENT_HEADER: &str = "x-inertia-devtools-parent-out";
const MAX_PAGE: usize = 64 * 1024;
const MAX_ENTRIES: usize = 128;
const MAX_AGE: Duration = Duration::from_secs(600);

/// 为本地 Inertia 浏览器工具在进程内保留近期请求。
#[derive(Default)]
pub struct DevToolsRecorder(Mutex<VecDeque<Entry>>);

impl std::fmt::Debug for DevToolsRecorder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DevToolsRecorder")
            .finish_non_exhaustive()
    }
}

struct Entry {
    id: String,
    started: Instant,
    json: bytes::Bytes,
}

#[derive(Clone)]
pub(super) struct Capture {
    id: Arc<str>,
    data: Arc<Mutex<Captured>>,
}

#[derive(Default)]
struct Captured {
    route: Option<Value>,
    component: Option<String>,
    page: Option<Value>,
}

impl Capture {
    pub(super) fn mark(&self, request: &Request) {
        let route = request.current_route();
        let route = json!({
            "uri": route.map_or("", crate::routing::CurrentRoute::uri),
            "name": request.route_name(),
            "action": route.map(crate::routing::CurrentRoute::handler),
        });
        self.data
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .route = Some(route);
    }

    pub(super) fn page(&self, page: &inertia::Page) {
        let mut json = BoundedPage(Vec::new());
        let page_value = serde_json::to_writer(&mut json, page)
            .ok()
            .and_then(|()| serde_json::from_slice::<Value>(&json.0).ok())
            .map(|mut page| {
                redact(&mut page);
                if let Some(url) = page["url"].as_str() {
                    page["url"] = json!(safe_url(url));
                }
                page
            });
        let mut captured = self.data.lock().unwrap_or_else(PoisonError::into_inner);
        captured.component = Some(page.component.clone());
        captured.page = page_value;
    }

    pub(super) fn append_discovery(&self, head: &mut String) {
        use std::fmt::Write as _;
        write!(
            head,
            r#"<script data-inertia-devtools-id type="application/json">"{}"</script>"#,
            self.id
        )
        .expect("向 String 写入不会失败");
    }
}

struct BoundedPage(Vec<u8>);

impl Write for BoundedPage {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > MAX_PAGE - self.0.len() {
            return Err(io::Error::other("页面超过开发工具记录上限"));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Snapshot {
    started: Instant,
    timestamp: jiff::Timestamp,
    method: Method,
    url: String,
    headers: HeaderMap,
}

impl Middleware for DevToolsRecorder {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if !is_loopback(request) {
                return Ok(next.run(request).await);
            }
            if let Some(id) = request.path().strip_prefix(ENTRIES) {
                return Ok(self.read(request.get_real_method(), id));
            }

            let mut random = [0; 16];
            if SystemRandom::new().fill(&mut random).is_err() {
                return Ok(next.run(request).await);
            }
            let id = format!("{:032x}", u128::from_be_bytes(random));
            let capture = Capture {
                id: Arc::from(id.as_str()),
                data: Arc::default(),
            };
            let snapshot = Snapshot {
                started: Instant::now(),
                timestamp: jiff::Timestamp::now(),
                method: request.method().clone(),
                url: request.url(),
                headers: request.headers().clone(),
            };
            request.extensions_mut().insert(capture.clone());
            let response = next.run(request).await;
            request.extensions_mut().remove::<Capture>();
            let captured =
                std::mem::take(&mut *capture.data.lock().unwrap_or_else(PoisonError::into_inner));
            if captured.route.is_none() {
                return Ok(response);
            }

            let kind = request_type(&snapshot.headers, captured.component.is_some());
            let batch = correlation(&snapshot.headers, "x-inertia-devtools-parent");
            let parent = if kind == "prefetch" {
                &id
            } else {
                batch.unwrap_or(&id)
            };
            let response = response
                .with_header(ID_HEADER, id.as_str())
                .with_header(PARENT_HEADER, parent)
                .with_header(header::CACHE_CONTROL, "no-store");
            let json = snapshot.record(&id, &response, &captured, kind, batch);
            let mut entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
            entries.retain(|entry| entry.started.elapsed() < MAX_AGE);
            if entries.len() == MAX_ENTRIES {
                entries.pop_front();
            }
            entries.push_back(Entry {
                id,
                started: snapshot.started,
                json,
            });
            Ok(response)
        })
    }
}

impl DevToolsRecorder {
    fn read(&self, method: &Method, id: &str) -> Response {
        let json = (method == Method::GET && id.len() == 32)
            .then(|| {
                self.0
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .iter()
                    .find(|entry| entry.id == id && entry.started.elapsed() < MAX_AGE)
                    .map(|entry| entry.json.clone())
            })
            .flatten();
        match json {
            Some(json) => Response::new(json).with_header(header::CONTENT_TYPE, "application/json"),
            None => Response::empty(StatusCode::NOT_FOUND),
        }
        .with_header(header::CACHE_CONTROL, "no-store")
    }
}

impl Snapshot {
    fn record(
        &self,
        id: &str,
        response: &Response,
        captured: &Captured,
        kind: &str,
        batch: Option<&str>,
    ) -> bytes::Bytes {
        let redirect = ["x-inertia-location", "x-inertia-redirect", "location"]
            .into_iter()
            .find_map(|name| response.headers().get(name)?.to_str().ok())
            .map(safe_url);
        let values = captured
            .page
            .as_ref()
            .and_then(|page| page["props"].as_object());
        let props: Map<String, Value> = values
            .into_iter()
            .flat_map(|values| values.keys())
            .map(|key| (key.clone(), json!({})))
            .collect();
        let request_body = if self.headers.contains_key(header::TRANSFER_ENCODING)
            || self
                .headers
                .get(header::CONTENT_LENGTH)
                .is_some_and(|value| value != "0")
        {
            json!({"status": "omitted", "reason": "not-captured"})
        } else {
            json!({"status": "empty"})
        };
        let response_body = match &captured.page {
            Some(page) => json!({"status": "present", "value": page}),
            None if captured.component.is_some() => {
                json!({"status": "omitted", "reason": "too-large"})
            }
            None => json!({"status": "omitted", "reason": "non-inertia-response"}),
        };
        bytes::Bytes::from(json!({
            "__meta": {
                "id": id,
                "tabUuid": correlation(&self.headers, "x-inertia-devtools-tab"),
                "batchId": batch,
                "timestamp": self.timestamp.to_string(),
                "utime": self.timestamp.as_second() as f64 + f64::from(self.timestamp.subsec_nanosecond()) / 1e9,
                "method": self.method.as_str(),
                "url": self.url,
                "component": captured.component,
                "requestType": kind,
                "status": response.status().as_u16(),
                "serverTimingMs": self.started.elapsed().as_secs_f64() * 1000.0,
                "redirectLocation": redirect,
                "visitId": correlation(&self.headers, "x-inertia-devtools-visit"),
            },
            "http": {
                "requestHeaders": allowed_headers(&self.headers),
                "responseHeaders": allowed_headers(response.headers()),
                "requestBody": request_body,
                "responseBody": response_body,
            },
            "props": props,
            "propValues": values,
            "route": captured.route,
            "renderSource": null,
            "componentPath": null,
        }).to_string())
    }
}

fn safe_url(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or_default()
}

fn redact(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                let name = name.to_ascii_lowercase().replace(['_', '-', '.'], "");
                let sensitive = [
                    "password",
                    "secret",
                    "token",
                    "cookie",
                    "authorization",
                    "apikey",
                ];
                if name == "head" || sensitive.iter().any(|key| name.contains(key)) {
                    *value = json!("[REDACTED]");
                } else {
                    redact(value);
                }
            }
        }
        Value::Array(values) => values.iter_mut().for_each(redact),
        _ => {}
    }
}

fn is_loopback(request: &Request) -> bool {
    let host = request.host();
    request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|peer| peer.0.ip().to_canonical().is_loopback())
        && request.ip().to_canonical().is_loopback()
        && (host.eq_ignore_ascii_case("localhost")
            || host
                .trim_matches(['[', ']'])
                .parse::<IpAddr>()
                .is_ok_and(|ip| ip.is_loopback()))
}

fn request_type(headers: &HeaderMap, page: bool) -> &'static str {
    if headers.contains_key("precognition") {
        "precognition"
    } else if !headers.contains_key("x-inertia") {
        if page { "initial" } else { "http" }
    } else if headers.contains_key("x-inertia-devtools-deferred") {
        "deferred"
    } else if headers.contains_key("x-inertia-devtools-poll") {
        "poll"
    } else if headers.contains_key("x-inertia-partial-component") {
        "partial"
    } else if headers
        .get("purpose")
        .is_some_and(|value| value == "prefetch")
    {
        "prefetch"
    } else {
        "navigate"
    }
}

fn allowed_headers(headers: &HeaderMap) -> Map<String, Value> {
    [
        "accept",
        "content-type",
        "x-inertia",
        "x-inertia-version",
        "x-inertia-partial-component",
        "x-inertia-partial-data",
        ID_HEADER,
        PARENT_HEADER,
    ]
    .into_iter()
    .filter_map(|name| {
        let value = headers.get(name)?.to_str().ok()?;
        (value.len() <= 1024).then(|| (name.to_owned(), json!(value)))
    })
    .collect()
}

fn correlation<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let value = headers.get(name)?.to_str().ok()?;
    (!value.is_empty()
        && value.len() <= 256
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_:.".contains(&byte)))
    .then_some(value)
}
