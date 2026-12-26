use std::{
    pin::Pin,
    task::{Context, Poll},
};

use futures_util::Stream;
use http::{HeaderMap, StatusCode, header};
use serde::de::DeserializeOwned;

use crate::foundation::observability::{Execution, Outcome};

use super::{Error, Result, transport_error};

/// Transport timing for the final HTTP hop. Fake responses have no network handler stats.
#[derive(Clone, Debug)]
pub struct TransferStats {
    pub(super) duration: std::time::Duration,
    pub(super) network: bool,
}
impl TransferStats {
    /// 实际网络跳的耗时。模拟响应没有网络测量值。
    pub fn network_duration(&self) -> Option<std::time::Duration> {
        self.network.then_some(self.duration)
    }

    pub fn get_transfer_time(&self) -> f64 {
        self.duration.as_secs_f64()
    }
    pub fn get_handler_stats(&self) -> std::collections::HashMap<&'static str, f64> {
        if self.network {
            [("total_time", self.get_transfer_time())].into()
        } else {
            Default::default()
        }
    }
}

/// 出站响应正文的异步字节流。
pub type ResponseStream =
    std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<axum::body::Bytes>> + Send>>;

struct ObservedStream {
    inner: ResponseStream,
    observation: Option<(tracing::Span, Execution)>,
    status: StatusCode,
}

impl ObservedStream {
    fn finish(&mut self, outcome: Outcome) {
        if let Some((span, mut execution)) = self.observation.take() {
            if matches!(outcome, Outcome::HttpClientBodyFailed { .. }) {
                span.record("otel.status_code", "ERROR");
            }
            execution.finish(outcome);
        }
    }
}

impl Stream for ObservedStream {
    type Item = Result<axum::body::Bytes>;

    fn poll_next(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        let this = self.get_mut();
        let Some((span, execution)) = &this.observation else {
            return Poll::Ready(None);
        };
        let result = {
            let _entered = span.enter();
            let mut result = Poll::Pending;
            execution.in_scope(&mut || result = this.inner.as_mut().poll_next(cx));
            result
        };
        match &result {
            Poll::Ready(None) => this.finish(Outcome::HttpClient(Ok(this.status))),
            Poll::Ready(Some(Err(error))) => this.finish(Outcome::HttpClientBodyFailed {
                status: this.status,
                category: transfer_error_category(error),
            }),
            _ => {}
        }
        result
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        if self.observation.is_some() {
            self.inner.size_hint()
        } else {
            (0, Some(0))
        }
    }
}

impl Drop for ObservedStream {
    fn drop(&mut self) {
        self.finish(Outcome::HttpClientBodyCancelled(self.status));
    }
}

pub(super) fn transfer_error_category(error: &Error) -> &'static str {
    match error {
        Error::Timeout => "timeout",
        Error::BodyTooLarge => "body_too_large",
        Error::Connection(_) | Error::ResponseBody(_) => "response_body",
        Error::Sink(_) => "sink",
        _ => "transport",
    }
}

/// 出站响应无法解码为指定类型，保留状态及原始 JSON 错误。
#[derive(Clone)]
pub struct DecodeError {
    status: StatusCode,
    target: &'static str,
    address: String,
    summary: Option<String>,
    source: std::sync::Arc<serde_json::Error>,
}

impl DecodeError {
    pub fn status(&self) -> StatusCode {
        self.status
    }
}

impl std::fmt::Debug for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DecodeError")
            .field("status", &self.status)
            .field("target", &self.target)
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Display for DecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "无法将 {} 的 HTTP 响应（{}）解码为 {}",
            self.address, self.status, self.target
        )?;
        if let Some(summary) = &self.summary {
            write!(f, "，正文开头：{summary:?}")?;
        }
        Ok(())
    }
}

impl std::error::Error for DecodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

/// 出站 HTTP 响应。普通正文可重复读取，流式正文可消费一次。
#[derive(Clone)]
pub struct Response {
    #[cfg(feature = "opentelemetry")]
    pub(super) decode_span: Option<tracing::Span>,
    pub transfer_stats: Option<TransferStats>,
    pub(super) url: Option<std::sync::Arc<str>>,
    pub(super) redact_url: bool,
    pub(super) redact_body: bool,
    status: StatusCode,
    headers: HeaderMap,
    original: axum::body::Bytes,
    body: super::body::Body,
}

impl std::fmt::Debug for Response {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Response")
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl Response {
    pub(super) fn observe_stream(&self, span: &tracing::Span, execution: &mut Execution) {
        if span.is_disabled() && execution.is_disabled() {
            return;
        }
        self.body.wrap_stream(|inner| {
            Box::pin(ObservedStream {
                inner,
                observation: Some((span.clone(), std::mem::take(execution))),
                status: self.status,
            })
        });
    }

    pub fn new_stream(status: StatusCode, headers: HeaderMap, stream: ResponseStream) -> Self {
        Self {
            #[cfg(feature = "opentelemetry")]
            decode_span: None,
            transfer_stats: None,
            url: None,
            redact_url: false,
            redact_body: true,
            status,
            headers,
            original: Default::default(),
            body: super::body::Body::stream(stream),
        }
    }

    pub fn new(status: StatusCode, headers: HeaderMap, body: impl Into<Vec<u8>>) -> Self {
        Self::from_bytes(status, headers, axum::body::Bytes::from(body.into()))
    }

    pub(super) fn from_bytes(
        status: StatusCode,
        headers: HeaderMap,
        original: axum::body::Bytes,
    ) -> Self {
        Self {
            #[cfg(feature = "opentelemetry")]
            decode_span: None,
            transfer_stats: None,
            url: None,
            redact_url: false,
            redact_body: true,
            status,
            headers,
            body: super::body::Body::new(original.clone()),
            original,
        }
    }

    /// Returns measured transport statistics; durations are seconds, never fabricated phase timings.
    pub fn handler_stats(&self) -> std::collections::HashMap<&'static str, f64> {
        self.transfer_stats
            .as_ref()
            .map(TransferStats::get_handler_stats)
            .unwrap_or_default()
    }

    /// 最终响应的请求地址，尚未派发的手工响应为空字符串。
    pub fn url(&self) -> &str {
        self.url.as_deref().unwrap_or_default()
    }

    pub fn status(&self) -> StatusCode {
        self.status
    }

    pub fn headers(&self) -> &HeaderMap {
        &self.headers
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.header_value(name)?.to_str().ok()
    }

    pub fn header_value(&self, name: &str) -> Option<&http::HeaderValue> {
        self.headers.get(name)
    }

    /// 原始缓冲快照，不移动资源游标。文件与流在 into_response 前为空。
    pub fn bytes(&self) -> &axum::body::Bytes {
        &self.original
    }

    /// 按 UTF-8 读取快照，遇到无效序列时使用替换字符。
    pub fn text(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(self.bytes())
    }

    /// 按需读取完整正文；文件响应在调用此方法时才分配完整内存。
    pub fn body(&self) -> Result<axum::body::Bytes> {
        self.body.read().map_err(Error::ResponseBody)
    }

    pub(super) fn body_stream(self) -> Result<ResponseStream> {
        if self.body.is_stream()? {
            return self.into_stream();
        }
        let bytes = self.body()?;
        Ok(Box::pin(async_stream::stream! {
            let mut start = 0;
            for (index, byte) in bytes.iter().enumerate() {
                if *byte == b'\n' {
                    yield Ok(bytes.slice(start..=index));
                    start = index + 1;
                }
            }
            if start < bytes.len() {
                yield Ok(bytes.slice(start..));
            }
        }))
    }

    /// 读取流式正文，保留响应头及传输统计。
    pub async fn into_response(mut self) -> Result<Self> {
        use futures_util::StreamExt;
        if self.body.is_stream()? {
            let mut stream = self.body.take_stream()?;
            let mut bytes = Vec::new();
            while let Some(chunk) = stream.next().await {
                bytes.extend_from_slice(&chunk?);
            }
            self.original = bytes.into();
            self.body = super::body::Body::new(self.original.clone());
        } else if self.body.buffered().is_none() {
            self.original = self.body()?;
            self.body = super::body::Body::new(self.original.clone());
        }
        Ok(self)
    }

    pub(super) async fn buffer_rejection(mut self, deadline: Option<tokio::time::Instant>) -> Self {
        use futures_util::StreamExt;

        const LIMIT: usize = 8 * 1024;
        let prefix = if let Some(body) = self.body.buffered() {
            if body.len() <= LIMIT {
                return self;
            }
            body.slice(..LIMIT)
        } else {
            let mut prefix = bytes::BytesMut::new();
            if let Ok(true) = self.body.is_stream()
                && let Ok(mut stream) = self.body.take_stream()
            {
                // 保留已收到的状态和字节，正文读错或超时时停止读取。
                let read = async {
                    while prefix.len() < LIMIT {
                        let Some(Ok(chunk)) = stream.next().await else {
                            break;
                        };
                        let length = chunk.len().min(LIMIT - prefix.len());
                        prefix.extend_from_slice(&chunk[..length]);
                    }
                };
                if let Some(deadline) = deadline {
                    let _ = tokio::time::timeout_at(deadline, read).await;
                } else {
                    read.await;
                }
            }
            prefix.freeze()
        };
        self.body = super::body::Body::new(prefix.clone());
        self.original = prefix;
        self
    }

    /// 读取流式正文；缓冲响应（包括 HTTP Fake）作为单块读取。
    pub fn into_stream(self) -> Result<ResponseStream> {
        self.body.take_stream()
    }

    pub fn resource(&self) -> Result<super::ResponseResource> {
        self.body.resource().map_err(Error::ResponseBody)
    }

    pub fn close(&self) -> Result<&Self> {
        self.body.close().map_err(Error::ResponseBody)?;
        Ok(self)
    }

    pub(super) fn body_len(&self) -> Result<u64> {
        self.body.len().map_err(Error::ResponseBody)
    }

    fn diagnostic_address(&self) -> String {
        let Ok(url) = url::Url::parse(self.url()) else {
            return "未知地址".to_owned();
        };
        super::diagnostic_url(&url, self.redact_url)
    }

    fn diagnostic_summary(&self, body: &[u8]) -> Option<String> {
        if self.redact_body {
            return None;
        }
        let text = String::from_utf8_lossy(body);
        let mut chars = text.trim().chars();
        let mut prefix: String = chars.by_ref().take(120).collect();
        if chars.next().is_some() {
            prefix.push_str("...");
        }
        (!prefix.is_empty()).then_some(prefix)
    }

    pub(super) fn fmt_status_error(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "请求 {} 返回 HTTP {}",
            self.diagnostic_address(),
            self.status
        )?;
        if !self.redact_body
            && let Some(body) = self.body.buffered()
            && let Some(summary) = self.diagnostic_summary(&body)
        {
            write!(f, "，正文开头：{summary:?}")?;
        }
        Ok(())
    }

    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        let body = self.body()?;
        serde_json::from_slice(&body).map_err(|error| {
            #[cfg(feature = "opentelemetry")]
            if let Some(span) = &self.decode_span {
                crate::foundation::observability::failure::record(
                    span,
                    "decode",
                    "HTTP response decode failed",
                );
            }
            Error::Decode(DecodeError {
                status: self.status,
                target: std::any::type_name::<T>(),
                address: self.diagnostic_address(),
                summary: self.diagnostic_summary(&body),
                source: std::sync::Arc::new(error),
            })
        })
    }

    pub fn successful(&self) -> bool {
        self.status.is_success()
    }

    pub fn redirect(&self) -> bool {
        self.status.is_redirection()
    }

    pub fn client_error(&self) -> bool {
        self.status.is_client_error()
    }

    pub fn server_error(&self) -> bool {
        self.status.is_server_error()
    }

    pub fn failed(&self) -> bool {
        self.client_error() || self.server_error()
    }

    pub fn ok(&self) -> bool {
        self.status == StatusCode::OK
    }

    pub fn created(&self) -> bool {
        self.status == StatusCode::CREATED
    }

    pub fn accepted(&self) -> bool {
        self.status == StatusCode::ACCEPTED
    }

    pub fn no_content(&self) -> bool {
        self.status == StatusCode::NO_CONTENT
    }

    pub fn moved_permanently(&self) -> bool {
        self.status == StatusCode::MOVED_PERMANENTLY
    }

    pub fn found(&self) -> bool {
        self.status == StatusCode::FOUND
    }

    pub fn bad_request(&self) -> bool {
        self.status == StatusCode::BAD_REQUEST
    }

    pub fn unauthorized(&self) -> bool {
        self.status == StatusCode::UNAUTHORIZED
    }

    pub fn payment_required(&self) -> bool {
        self.status == StatusCode::PAYMENT_REQUIRED
    }

    pub fn forbidden(&self) -> bool {
        self.status == StatusCode::FORBIDDEN
    }

    pub fn not_found(&self) -> bool {
        self.status == StatusCode::NOT_FOUND
    }

    pub fn request_timeout(&self) -> bool {
        self.status == StatusCode::REQUEST_TIMEOUT
    }

    pub fn conflict(&self) -> bool {
        self.status == StatusCode::CONFLICT
    }

    pub fn unprocessable_entity(&self) -> bool {
        self.status == StatusCode::UNPROCESSABLE_ENTITY
    }

    pub fn too_many_requests(&self) -> bool {
        self.status == StatusCode::TOO_MANY_REQUESTS
    }

    /// 要求 2xx 响应，未跟随的重定向同样返回错误。
    pub fn ensure_successful(self) -> Result<Self> {
        if self.successful() {
            Ok(self)
        } else {
            Err(Error::Status(Box::new(self)))
        }
    }

    pub fn throw(self) -> Result<Self> {
        if self.failed() {
            return Err(Error::Status(Box::new(self)));
        }
        Ok(self)
    }

    pub(super) async fn from_transport(
        mut response: reqwest::Response,
        limit: usize,
        mut sink: Option<super::sink::Writer>,
    ) -> Result<Self> {
        let mut body = Vec::new();
        let mut received = 0usize;
        // HEAD and 304 may advertise the size of a representation they do not send.
        if response
            .content_length()
            .is_some_and(|size| size > limit as u64)
        {
            return Err(Error::BodyTooLarge);
        }
        while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
            if chunk.len() > limit.saturating_sub(received) {
                return Err(Error::BodyTooLarge);
            }
            received += chunk.len();
            if let Some(sink) = &mut sink {
                sink.write(&chunk).await?;
            } else {
                body.extend_from_slice(&chunk);
            }
        }
        let headers = std::mem::take(response.headers_mut());
        if let Some(sink) = sink {
            Ok(Self {
                #[cfg(feature = "opentelemetry")]
                decode_span: None,
                transfer_stats: None,
                url: None,
                redact_url: false,
                redact_body: true,
                status: response.status(),
                headers,
                original: Default::default(),
                body: super::body::Body::file(sink.finish().await?),
            })
        } else {
            Ok(Self::new(response.status(), headers, body))
        }
    }

    pub(super) fn from_transport_stream(
        mut response: reqwest::Response,
        limit: usize,
        idle: std::time::Duration,
        redact_url: bool,
        native: bool,
    ) -> Result<Self> {
        if response
            .content_length()
            .is_some_and(|size| size > limit as u64)
        {
            return Err(Error::BodyTooLarge);
        }
        let status = response.status();
        let headers = std::mem::take(response.headers_mut());
        let url = response.url().clone();
        let stream = async_stream::try_stream! {
            let mut remaining = limit;
            while let Some(chunk) = tokio::time::timeout(idle, response.chunk())
                .await
                .map_err(|_| Error::Timeout.at_url(&url, redact_url, native))?
                .map_err(|error| transport_error(error).at_url(&url, redact_url, native))?
            {
                remaining = remaining.checked_sub(chunk.len()).ok_or(Error::BodyTooLarge)?;
                yield chunk;
            }
        };
        Ok(Self {
            #[cfg(feature = "opentelemetry")]
            decode_span: None,
            transfer_stats: None,
            url: None,
            redact_url: false,
            redact_body: true,
            status,
            headers,
            original: Default::default(),
            body: super::body::Body::stream(Box::pin(stream)),
        })
    }

    pub fn from_json(status: StatusCode, value: &impl serde::Serialize) -> Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::CONTENT_TYPE,
            http::HeaderValue::from_static("application/json"),
        );
        Ok(Self::new(
            status,
            headers,
            serde_json::to_vec(value).map_err(Error::InvalidJson)?,
        ))
    }
}
