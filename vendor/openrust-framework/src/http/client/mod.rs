//! Outbound HTTP requests, responses, and application-local testing.

pub mod aliyun_rpc;
mod attachment;
mod batch;
mod body;
mod destination;
mod digest;
pub mod events;
mod facade;
mod factory;
mod fake;
mod middleware;
mod multipart_input;
mod native;
mod pending_request;
mod pool;
mod request;
mod response;
mod retry_after;
mod service;
mod sink;
mod stream;
pub mod tencent_rpc;
mod transport;
mod uri_template;
mod websocket;

pub use attachment::Attachment;
pub use batch::{Batch, BatchProgress, BatchResults};
pub use body::ResponseResource;
pub use destination::{PinnedHttpProxy, PinnedProxy, PinnedSocksProxy};
pub use facade::{Http, HttpClientServiceProvider};
pub use factory::{
    Factory, RecordedMultipartField, RecordedRequest, RecordedRequestDataSource, ResponseSequence,
};
pub use fake::{
    FakeHandler, FakeResponse, HttpFake, Sequence, failed_connection, fake, response, sequence,
};
pub use middleware::{Middleware, Next};
pub use native::{PendingRequest, base_url, delete, get, head, patch, post, put, request};
pub use pending_request::{Backoff, RequestBuilder};
pub use pool::Pool;
pub use request::{Request, SentFile};
pub use reqwest;
pub use reqwest::multipart::{Form, Part};
pub use reqwest::{
    Certificate as TlsCertificate, Identity as TlsIdentity, Request as TransportRequest,
};
pub use response::{DecodeError, Response, ResponseStream, TransferStats};
pub use service::Client;
pub use stream::ServerSentEvent;
pub type StreamedResponse = Response;
pub use retry_after::RetryAfter;
pub use sink::Sink;
pub use websocket::{WebSocket, WebSocketConfig, WebSocketMessage};

use std::fmt;

#[derive(Clone, Debug)]
pub struct ConnectionError {
    url: String,
    timeout: bool,
    source: Option<std::sync::Arc<reqwest::Error>>,
}

impl ConnectionError {
    pub fn url(&self) -> &str {
        &self.url
    }
    pub fn is_timeout(&self) -> bool {
        self.timeout
    }
}

impl fmt::Display for ConnectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.timeout {
            "HTTP 连接超时"
        } else {
            "HTTP 连接失败"
        })?;
        if !self.url.is_empty() {
            write!(f, "：{}", self.url)?;
        }
        Ok(())
    }
}

impl std::error::Error for ConnectionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_deref().map(|source| source as _)
    }
}

/// 原生请求无法发送时的首个构造错误。
#[derive(Clone, Debug)]
pub struct InvalidRequest {
    message: &'static str,
    stray: bool,
    source: Option<std::sync::Arc<dyn std::error::Error + Send + Sync>>,
}

impl InvalidRequest {
    fn new(message: &'static str) -> Self {
        Self {
            message,
            stray: false,
            source: None,
        }
    }

    fn with_source(mut self, error: impl std::error::Error + Send + Sync + 'static) -> Self {
        self.source = Some(std::sync::Arc::new(error));
        self
    }

    pub fn is_stray(&self) -> bool {
        self.stray
    }
}

impl fmt::Display for InvalidRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for InvalidRequest {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.source.as_deref().map(|source| source as _)
    }
}

#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Invalid(InvalidRequest),
    Configuration,
    Sink(std::io::Error),
    Attachment(std::io::Error),
    ResponseBody(std::io::Error),
    InvalidRequest,
    DestinationMismatch,
    InvalidUriTemplate,
    InvalidWebSocketUpgrade,
    Connection(ConnectionError),
    ConnectionNotEstablished,
    Timeout,
    BodyTooLarge,
    InvalidJson(serde_json::Error),
    Decode(DecodeError),
    UnreplayableRequest,
    OutsideLifecycle,
    RedirectLimit,
    StrayRequest,
    SequenceExhausted,
    Status(Box<Response>),
    Event(crate::events::EventError),
    Unavailable(crate::contracts::container::BindingResolutionError),
}

impl Error {
    pub fn connection_failed() -> Self {
        Self::Connection(ConnectionError {
            url: String::new(),
            timeout: false,
            source: None,
        })
    }

    fn at_url(self, url: &url::Url, redact: bool, native: bool) -> Self {
        let mut error = match self {
            Self::Timeout if native => ConnectionError {
                url: String::new(),
                timeout: true,
                source: None,
            },
            Self::Connection(error) => error,
            other => return other,
        };
        error.url = diagnostic_url(url, redact);
        Self::Connection(error)
    }

    pub fn is_stray(&self) -> bool {
        matches!(self, Self::StrayRequest)
            || matches!(self, Self::Invalid(error) if error.is_stray())
    }

    fn native(self) -> Self {
        let message = match &self {
            Self::StrayRequest => "没有匹配的 HTTP 模拟响应，已禁止未匹配的请求",
            Self::SequenceExhausted => "HTTP 模拟响应序列已耗尽",
            Self::InvalidRequest => "HTTP 请求参数无效",
            Self::InvalidUriTemplate => "HTTP 地址模板无效",
            Self::Configuration => "无法创建 HTTP 客户端",
            Self::Attachment(_) => "无法读取 HTTP 请求文件",
            Self::UnreplayableRequest => "无法重放 HTTP 请求正文",
            _ => return self,
        };
        let mut invalid = InvalidRequest::new(message);
        invalid.stray = self.is_stray();
        Self::Invalid(invalid.with_source(self))
    }

    pub fn response(&self) -> Option<&Response> {
        match self {
            Self::Status(response) => Some(response),
            _ => None,
        }
    }

    pub fn is_timeout(&self) -> bool {
        matches!(self, Self::Timeout)
            || matches!(self, Self::Connection(error) if error.is_timeout())
    }

    pub fn is_permanent(&self) -> bool {
        self.response()
            .is_some_and(|response| is_permanent_status(response.status().as_u16()))
    }
}

/// 超时、冲突和限流可以重试，其余 4xx 表示请求本身被拒绝。
pub fn is_permanent_status(status: u16) -> bool {
    (400..500).contains(&status) && !matches!(status, 408 | 409 | 429)
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ResponseBody(error) => write!(formatter, "读取 HTTP 响应正文失败：{error}"),
            Self::Sink(error) => write!(formatter, "保存 HTTP 响应失败：{error}"),
            Self::Attachment(error) => write!(formatter, "打开 HTTP 附件失败：{error}"),
            Self::Configuration => formatter.write_str("invalid HTTP client configuration"),
            Self::InvalidRequest => formatter.write_str("invalid outgoing HTTP request"),
            Self::DestinationMismatch => formatter.write_str("HTTP 请求目标与固定连接地址不匹配"),
            Self::InvalidUriTemplate => {
                formatter.write_str("invalid HTTP URI template or parameter")
            }
            Self::Connection(error) => error.fmt(formatter),
            Self::InvalidWebSocketUpgrade => formatter.write_str("出站 WebSocket 握手无效"),
            Self::ConnectionNotEstablished => formatter.write_str("出站 HTTP 连接未能建立"),
            Self::Timeout => formatter.write_str("outgoing HTTP request timed out"),
            Self::BodyTooLarge => {
                formatter.write_str("outgoing HTTP response exceeded its body limit")
            }
            Self::InvalidJson(_) => formatter.write_str("HTTP 客户端无法编码 JSON"),
            Self::Decode(error) => error.fmt(formatter),
            Self::Invalid(error) => error.fmt(formatter),
            Self::UnreplayableRequest => {
                formatter.write_str("outgoing HTTP request cannot be replayed")
            }
            Self::RedirectLimit => {
                formatter.write_str("outgoing HTTP request exceeded its redirect limit")
            }
            Self::SequenceExhausted => {
                formatter.write_str("outgoing HTTP fake sequence is exhausted")
            }
            Self::OutsideLifecycle => {
                formatter.write_str("deferred HTTP batch requires an active application task")
            }
            Self::StrayRequest => formatter.write_str("outgoing HTTP request has no matching fake"),
            Self::Status(response) => response.fmt_status_error(formatter),
            Self::Event(error) => error.fmt(formatter),
            Self::Unavailable(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Sink(error) | Self::ResponseBody(error) | Self::Attachment(error) => Some(error),
            Self::InvalidJson(error) => Some(error),
            Self::Decode(error) => Some(error),
            Self::Invalid(error) => Some(error),
            Self::Connection(error) => Some(error),
            Self::Event(error) => Some(error),
            Self::Unavailable(error) => Some(error),
            _ => None,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

fn transport_error(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else {
        Error::Connection(ConnectionError {
            url: String::new(),
            timeout: false,
            source: Some(std::sync::Arc::new(error.without_url())),
        })
    }
}

fn diagnostic_url(url: &url::Url, redact: bool) -> String {
    if redact {
        return url.origin().ascii_serialization();
    }
    let mut url = url.clone();
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}
