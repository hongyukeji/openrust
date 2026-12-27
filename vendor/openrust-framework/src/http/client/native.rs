// 上游来源及许可见 ../../../THIRD_PARTY_NOTICES.md。
use axum::body::Bytes;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http::{HeaderMap, HeaderName, HeaderValue, Method, header};
use serde::Serialize;
use serde_json::Value;
use std::{future::IntoFuture, sync::Arc, time::Duration};

use super::{
    Backoff, Error, Http, InvalidRequest, Response, Result, pending_request::NO_ATTEMPT_TIMEOUT,
};
use crate::time::ExactDuration;

pub fn get(url: impl Into<String>) -> PendingRequest {
    request(Method::GET, url)
}

pub fn head(url: impl Into<String>) -> PendingRequest {
    request(Method::HEAD, url)
}

pub fn post(url: impl Into<String>) -> PendingRequest {
    request(Method::POST, url)
}

pub fn put(url: impl Into<String>) -> PendingRequest {
    request(Method::PUT, url)
}

pub fn patch(url: impl Into<String>) -> PendingRequest {
    request(Method::PATCH, url)
}

pub fn delete(url: impl Into<String>) -> PendingRequest {
    request(Method::DELETE, url)
}

pub fn request(method: Method, url: impl Into<String>) -> PendingRequest {
    PendingRequest::new().request(method, url)
}

pub fn base_url(url: impl Into<String>) -> PendingRequest {
    PendingRequest::new().base_url(url)
}

type RetryWhen = Arc<dyn Fn(&Error, u32) -> bool + Send + Sync>;
pub(super) type Configure =
    Arc<dyn Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder + Send + Sync>;

#[derive(Clone, Default)]
#[must_use = "等待请求后才会发送"]
pub struct PendingRequest {
    client: Option<Arc<super::Client>>,
    method: Method,
    url: Option<String>,
    base: Option<String>,
    headers: HeaderMap,
    query: Vec<(String, String)>,
    parameters: serde_json::Map<String, Value>,
    body: Option<Bytes>,
    file: Option<std::path::PathBuf>,
    fields: Option<Vec<(String, String)>>,
    attachments: Vec<(String, super::Attachment)>,
    timeout: Option<Duration>,
    total: Duration,
    retry: Option<(u32, Backoff)>,
    when: Option<RetryWhen>,
    configure: Vec<Configure>,
    ensure: bool,
    invalid: Option<InvalidRequest>,
    redact_url: bool,
    redact_payload: bool,
}

impl std::fmt::Debug for PendingRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingRequest")
            .field("method", &self.method)
            .field("timeout", &self.timeout)
            .field("total_timeout", &self.total)
            .finish_non_exhaustive()
    }
}

impl PendingRequest {
    pub(super) fn with_client(mut self, client: super::Client) -> Self {
        self.client = Some(Arc::new(client));
        self
    }

    pub fn new() -> Self {
        Self::default()
    }

    pub fn method(&self) -> &Method {
        &self.method
    }

    pub fn url(&self) -> Result<url::Url> {
        let target = self
            .url
            .as_deref()
            .ok_or_else(|| Error::Invalid(InvalidRequest::new("缺少 HTTP 请求地址")))?;
        let expanded = super::uri_template::expand(self.base.as_deref(), target, &self.parameters)
            .map_err(Error::native)?;
        let mut url = super::pending_request::parse_url(self.base.as_deref(), &expanded, false)
            .map_err(|source| {
                Error::Invalid(InvalidRequest::new("HTTP 请求地址无效").with_source(source))
            })?;
        if !self.query.is_empty() {
            url.query_pairs_mut().extend_pairs(&self.query);
        }
        Ok(url)
    }

    pub fn header_value(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }

    pub fn header_map(&self) -> &HeaderMap {
        &self.headers
    }

    pub fn body_bytes(&self) -> Option<Bytes> {
        (self.file.is_none() && self.attachments.is_empty())
            .then(|| self.body.clone().unwrap_or_default())
    }

    pub fn get(&self, url: impl Into<String>) -> Self {
        self.request(Method::GET, url)
    }

    pub fn head(&self, url: impl Into<String>) -> Self {
        self.request(Method::HEAD, url)
    }

    pub fn post(&self, url: impl Into<String>) -> Self {
        self.request(Method::POST, url)
    }

    pub fn put(&self, url: impl Into<String>) -> Self {
        self.request(Method::PUT, url)
    }

    pub fn patch(&self, url: impl Into<String>) -> Self {
        self.request(Method::PATCH, url)
    }

    pub fn delete(&self, url: impl Into<String>) -> Self {
        self.request(Method::DELETE, url)
    }

    pub fn request(&self, method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: Some(url.into()),
            ..self.clone()
        }
    }

    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base = Some(url.into());
        self
    }

    pub fn header(mut self, name: &str, value: impl AsRef<str>) -> Self {
        match (
            HeaderName::try_from(name),
            HeaderValue::try_from(value.as_ref()),
        ) {
            (Ok(name), Ok(mut value)) => {
                value.set_sensitive(matches!(
                    name,
                    header::AUTHORIZATION | header::PROXY_AUTHORIZATION | header::COOKIE
                ));
                self.headers.insert(name, value);
            }
            (Err(error), _) => {
                self.invalidate(InvalidRequest::new("HTTP 请求头名称无效").with_source(error))
            }
            (_, Err(error)) => {
                self.invalidate(InvalidRequest::new("HTTP 请求头值无效").with_source(error))
            }
        }
        self
    }

    pub fn headers<K: AsRef<str>, V: AsRef<str>>(
        self,
        items: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        items
            .into_iter()
            .fold(self, |req, (name, value)| req.header(name.as_ref(), value))
    }

    pub fn accept(self, value: impl AsRef<str>) -> Self {
        self.header("accept", value)
    }
    pub fn accept_json(self) -> Self {
        self.accept("application/json")
    }
    pub fn user_agent(self, value: impl AsRef<str>) -> Self {
        self.header("user-agent", value)
    }
    pub fn token(self, token: impl AsRef<str>) -> Self {
        self.header("authorization", format!("Bearer {}", token.as_ref()))
    }
    pub fn basic_auth(self, username: impl AsRef<str>, password: impl AsRef<str>) -> Self {
        let encoded = STANDARD.encode(format!("{}:{}", username.as_ref(), password.as_ref()));
        self.header("authorization", format!("Basic {encoded}"))
    }

    pub fn query(mut self, fields: impl Serialize) -> Self {
        match text_pairs(fields) {
            Ok(pairs) => self.query.extend(pairs),
            Err(_) => self.invalidate(InvalidRequest::new("无法编码 HTTP 查询参数")),
        }
        self
    }

    pub fn url_parameters(mut self, fields: impl Serialize) -> Self {
        match text_pairs(fields) {
            Ok(pairs) => self
                .parameters
                .extend(pairs.into_iter().map(|(k, v)| (k, Value::String(v)))),
            Err(_) => self.invalidate(InvalidRequest::new("无法编码 HTTP 地址参数")),
        }
        self
    }

    pub fn json(mut self, value: impl Serialize) -> Self {
        match serde_json::to_vec(&value) {
            Ok(bytes) => self.body(bytes, "application/json"),
            Err(error) => {
                self.invalidate(InvalidRequest::new("无法编码 JSON 请求正文").with_source(error));
                self
            }
        }
    }

    pub fn form(mut self, fields: impl Serialize) -> Self {
        match text_pairs(fields) {
            Ok(pairs) => {
                let mut encoder = url::form_urlencoded::Serializer::new(String::new());
                encoder.extend_pairs(&pairs);
                self.body = Some(encoder.finish().into());
                self.file = None;
                self.fields = Some(pairs);
                self
            }
            Err(_) => {
                self.invalidate(InvalidRequest::new("无法编码 HTTP 表单字段"));
                self
            }
        }
    }

    pub fn body(mut self, data: impl Into<Bytes>, content_type: impl AsRef<str>) -> Self {
        self.body = Some(data.into());
        self.fields = None;
        self.file = None;
        self.header("content-type", content_type)
    }

    pub fn body_file(
        mut self,
        path: impl AsRef<std::path::Path>,
        content_type: impl AsRef<str>,
    ) -> Self {
        self.file = Some(path.as_ref().to_owned());
        self.fields = None;
        self.body = None;
        self.header("content-type", content_type)
    }

    pub fn attach(mut self, name: &str, attachment: impl Into<super::Attachment>) -> Self {
        self.attachments.push((name.to_owned(), attachment.into()));
        self
    }

    pub fn timeout(mut self, duration: impl Into<ExactDuration>) -> Self {
        self.timeout = Some(duration.into().into());
        self
    }

    pub fn total_timeout(mut self, duration: impl Into<ExactDuration>) -> Self {
        self.total = duration.into().into();
        self
    }

    pub fn configure_transport(
        mut self,
        configure: impl Fn(reqwest::ClientBuilder) -> reqwest::ClientBuilder + Send + Sync + 'static,
    ) -> Self {
        self.configure.push(Arc::new(configure));
        self
    }

    pub fn retry(mut self, times: u32, backoff: impl Into<Backoff>) -> Self {
        self.retry = Some((times, backoff.into()));
        self.ensure = true;
        self
    }

    pub fn retry_when(
        mut self,
        when: impl Fn(&Error, u32) -> bool + Send + Sync + 'static,
    ) -> Self {
        self.when = Some(Arc::new(when));
        self
    }

    /// 事件与录制只保留请求的源站，不影响发送或模拟匹配。
    pub fn redact_url(mut self) -> Self {
        self.redact_url = true;
        self
    }

    /// 从事件和录制中移除正文、查询参数及敏感请求头。
    pub fn redact_payload(mut self) -> Self {
        self.redact_payload = true;
        self
    }

    pub fn ensure_successful(mut self) -> Self {
        self.ensure = true;
        self
    }

    fn invalidate(&mut self, error: InvalidRequest) {
        self.invalid.get_or_insert(error);
    }

    pub async fn send(self) -> Result<Response> {
        self.execute(false).await.map_err(Error::native)
    }

    pub async fn stream(self) -> Result<super::StreamedResponse> {
        self.execute(true).await.map_err(Error::native)
    }

    async fn execute(mut self, stream: bool) -> Result<Response> {
        let client = match self.client.take() {
            Some(client) => client,
            None => crate::support::facades::App::make::<super::Client>()
                .await
                .map_err(Error::Unavailable)?,
        };
        for hook in &client.before {
            self = hook(self);
        }
        if let Some(error) = self.invalid.take() {
            return Err(Error::Invalid(error));
        }
        let url = self.url()?;
        let mut builder = Http::pending_request()?.total_timeout(self.total);
        builder.native = true;
        if self.redact_url {
            builder = builder.redact_url();
        }
        if self.redact_payload {
            builder = builder.redact_payload();
        }
        let user_agent = client
            .user_agent
            .clone()
            .ok_or_else(|| Error::Invalid(InvalidRequest::new("HTTP 客户端的 User-Agent 无效")))?;
        self.headers.entry(header::USER_AGENT).or_insert(user_agent);
        let timeout = self.timeout.unwrap_or(client.timeout);
        builder = builder.timeout(if timeout.is_zero() {
            NO_ATTEMPT_TIMEOUT
        } else {
            timeout
        });
        if self.configure.is_empty() {
            builder.shared_transport = Some(client.transport.clone());
        }
        let connect = client.connect_timeout;
        builder.configure.push(Arc::new(move |builder| {
            if connect.is_zero() {
                builder
            } else {
                builder.connect_timeout(connect)
            }
        }));
        builder.configure.extend(client.configure.iter().cloned());
        builder.configure.extend(self.configure);
        if !client.after.is_empty() {
            builder = builder.after_response(move |response| {
                for hook in &client.after {
                    hook(&response);
                }
                Ok(response)
            });
        }
        if let Some((times, backoff)) = self.retry {
            builder = builder.retry(times as usize, backoff);
            if let Some(when) = self.when {
                let attempt = std::sync::atomic::AtomicU32::new(1);
                builder = builder.retry_when(move |error| {
                    let number = attempt.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    number < times && when(error, number)
                });
            }
        }
        if self.ensure {
            builder = builder.ensure_successful();
        }
        if stream {
            builder = builder.stream();
        }
        let mut headers = self.headers;
        let recording = builder.has_fake();
        if !self.attachments.is_empty() {
            if self.file.is_some() || (self.body.is_some() && self.fields.is_none()) {
                return Err(Error::Invalid(InvalidRequest::new(
                    "HTTP 附件只能与表单字段一起发送",
                )));
            }
            headers.remove(header::CONTENT_TYPE);
            builder = builder.with_headers(headers);
            let base = crate::support::facades::App::base_path("").map_err(Error::Unavailable)?;
            let fields = self.fields.unwrap_or_default();
            let recorded_fields = recording.then(|| fields.clone());
            for (name, value) in fields {
                builder = builder.attach(name, super::Part::text(value));
            }
            let mut files = Vec::new();
            // 保留上传对象，直到网络发送和重试完成后才释放暂存文件。
            for (name, attachment) in &self.attachments {
                let record_as = recording.then(|| name.clone());
                let (part, recorded) = attachment.outgoing_part(&base, record_as).await?;
                builder = builder.attach(name, part);
                files.extend(recorded);
            }
            if let Some(fields) = recorded_fields {
                builder.sent_body = Some(super::request::SentBody::Multipart { fields, files });
            }
        } else {
            let content_type = if self.fields.is_some() {
                Some(HeaderValue::from_static(
                    "application/x-www-form-urlencoded",
                ))
            } else {
                headers.get(header::CONTENT_TYPE).cloned()
            };
            let mut body = self.body.map(reqwest::Body::from);
            if content_type.is_some()
                && let Some(file) = self.file
            {
                let base =
                    crate::support::facades::App::base_path("").map_err(Error::Unavailable)?;
                let path = base.join(file);
                let (file_body, length) = if recording {
                    let contents = super::attachment::read_file(&path).await?;
                    let length = contents.len() as u64;
                    builder.sent_body = Some(super::request::SentBody::Bytes(contents.clone()));
                    (reqwest::Body::from(contents), length)
                } else {
                    super::attachment::file_body(&path).await?
                };
                if !headers.contains_key(header::TRANSFER_ENCODING) {
                    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
                }
                body = Some(file_body);
            }
            builder = builder.with_headers(headers);
            if let (Some(body), Some(content_type)) = (body, content_type) {
                builder = builder.with_body(body, content_type);
            }
        }
        builder.send(self.method, url.as_str()).await
    }
}

impl IntoFuture for PendingRequest {
    type Output = Result<Response>;
    type IntoFuture = futures_util::future::BoxFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.send())
    }
}

fn text_pairs(value: impl Serialize) -> std::result::Result<Vec<(String, String)>, String> {
    let pairs: Vec<(Value, Value)> =
        match serde_json::to_value(value).map_err(|error| error.to_string())? {
            Value::Object(fields) => fields
                .into_iter()
                .map(|(key, value)| (Value::String(key), value))
                .collect(),
            Value::Array(items) => items
                .into_iter()
                .map(pair)
                .collect::<std::result::Result<_, _>>()?,
            _ => return Err("expected pairs, a struct or a map".to_owned()),
        };

    let mut texts = Vec::with_capacity(pairs.len());
    for (key, value) in pairs {
        let key = scalar(&key).ok_or("every key must be text or a number")?;
        if value.is_null() {
            continue;
        }
        let Some(value) = scalar(&value) else {
            return Err(format!(
                "`{key}` holds a list or an object, which can't be encoded"
            ));
        };
        texts.push((key, value));
    }

    Ok(texts)
}

fn pair(item: Value) -> std::result::Result<(Value, Value), String> {
    match item {
        Value::Array(pair) if pair.len() == 2 => {
            let [key, value] = <[Value; 2]>::try_from(pair).expect("the pair has two items");
            Ok((key, value))
        }
        _ => Err("expected pairs, such as `[(\"page\", 2)]`".to_owned()),
    }
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(boolean) => Some(boolean.to_string()),
        _ => None,
    }
}
