use std::{collections::BTreeMap, sync::Arc, time::Duration};

use http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use indexmap::IndexMap;
use reqwest::Request;
use serde_json::{Map, Value};
use tokio::time::Instant;
use tracing::Instrument as _;
use url::Position;

#[cfg(feature = "opentelemetry")]
fn trace_attempt(span: &tracing::Span, request: &mut Request, redact_url: bool) {
    use opentelemetry::propagation::{Injector, TextMapPropagator};
    use opentelemetry_sdk::propagation::TraceContextPropagator;
    use tracing_opentelemetry::OpenTelemetrySpanExt;

    struct Headers<'a>(&'a mut HeaderMap);
    impl Injector for Headers<'_> {
        fn set(&mut self, key: &str, value: String) {
            if let (Ok(name), Ok(value)) = (
                header::HeaderName::from_bytes(key.as_bytes()),
                HeaderValue::from_str(&value),
            ) {
                self.0.insert(name, value);
            }
        }
    }

    let method = crate::foundation::observability::http_span_method(request.method());
    if method == "HTTP" {
        span.record("http.request.method", "_OTHER");
        span.record("http.request.method_original", request.method().as_str());
    } else {
        span.record("http.request.method", method);
    }
    if !redact_url {
        let mut url = request.url().clone();
        let _ = url.set_password(None);
        let _ = url.set_username("");
        url.set_fragment(None);
        if let Some(query) = url.query() {
            let redacted = query
                .split('&')
                .map(|pair| match pair.split_once('=') {
                    Some((name, _)) => format!("{name}=REDACTED"),
                    None => pair.to_owned(),
                })
                .collect::<Vec<_>>()
                .join("&");
            url.set_query(Some(&redacted));
        }
        span.record("url.full", url.as_str());
        span.record("server.address", url.host_str());
        span.record("server.port", url.port_or_known_default().map(i64::from));
    }
    TraceContextPropagator::new()
        .inject_context(&span.context(), &mut Headers(request.headers_mut()));
}

use super::{
    Error, Factory, InvalidRequest, RecordedMultipartField, RecordedRequest,
    RecordedRequestDataSource, Response, Result,
    digest::DigestCredentials,
    events::{ConnectionFailed, ConnectionFailure, RequestSending, ResponseReceived},
    factory::has_diagnostic_data,
    pending_request::RequestMiddleware,
};

pub(super) struct MultipartObservation {
    fields: Arc<BTreeMap<String, RecordedMultipartField>>,
    order: Arc<[String]>,
    content_type: HeaderValue,
    descriptors: Arc<[Value]>,
}

impl MultipartObservation {
    pub(super) fn new(
        fields: IndexMap<String, RecordedMultipartField>,
        content_type: HeaderValue,
        descriptors: Vec<Value>,
    ) -> Self {
        Self {
            order: fields.keys().cloned().collect(),
            fields: Arc::new(fields.into_iter().collect()),
            content_type,
            descriptors: descriptors.into(),
        }
    }

    fn record(&self, request: &mut RecordedRequest) {
        request.multipart = Some(Arc::clone(&self.fields));
        request.diagnostic_source = Some(RecordedRequestDataSource::Multipart(Arc::clone(
            &self.order,
        )));
    }

    fn record_event(&self, request: &mut RecordedRequest) {
        let multipart = request
            .headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.contains("multipart"));
        if multipart {
            self.record(request);
        } else if !self.descriptors.is_empty() {
            request.diagnostic_source = Some(RecordedRequestDataSource::MultipartDescriptors(
                Arc::clone(&self.descriptors),
            ));
        }
    }
}

pub(super) struct Transport<'a> {
    pub sent_body: Option<super::request::SentBody>,
    pub configure: &'a [super::native::Configure],
    pub configured: super::service::TransportCache,
    pub middleware: &'a [std::sync::Arc<super::Middleware>],
    pub factory: &'a Factory,
    pub client: &'a reqwest::Client,
    pub before_sending: &'a [Box<RequestMiddleware>],
    pub attributes: &'a Map<String, Value>,
    pub multipart: Option<MultipartObservation>,
    pub query_override: Option<(url::Url, Option<RecordedRequestDataSource>)>,
    pub diagnostic_source: Option<RecordedRequestDataSource>,
    pub form_body: Option<reqwest::Body>,
    pub redact_payload: bool,
    pub redact_response: bool,
    pub decode_summary: bool,
    pub native: bool,
    pub redact_url: bool,
    pub digest: Option<&'a DigestCredentials>,
    pub digest_origin: url::Origin,
    pub max_redirects: Option<usize>,
    pub destination: Option<&'a super::destination::PinnedDestination>,
    pub timeout: Duration,
    pub distinguish_connection_setup_failure: bool,
    pub body_limit: usize,
    pub sink: Option<&'a super::Sink>,
    pub stream: bool,
    pub diagnose_rejected_stream: bool,
    pub upgrade: Option<&'a super::websocket::Upgrade>,
}

impl Transport<'_> {
    fn network_client(&self) -> Result<reqwest::Client> {
        if self.configure.is_empty() {
            return Ok(self.client.clone());
        }
        self.configured
            .get_or_init(|| {
                let builder = reqwest::Client::builder();
                self.configure
                    .iter()
                    .fold(builder, |builder, configure| configure(builder))
                    .build()
                    .map_err(|error| {
                        InvalidRequest::new("无法创建 HTTP 客户端").with_source(error.without_url())
                    })
            })
            .clone()
            .map_err(|error| {
                if self.native {
                    Error::Invalid(error)
                } else {
                    Error::Configuration
                }
            })
    }

    pub(super) async fn send(
        &self,
        mut request: Request,
        event_source: &Option<RecordedRequestDataSource>,
        send_count: &mut u64,
        faked: &mut bool,
        deadline: Option<tokio::time::Instant>,
    ) -> Result<Response> {
        let has_events = self.factory.events.is_some();
        let observe_payload = has_events && !self.redact_payload;
        let started_at = Instant::now();
        let stream_idle = self
            .stream
            .then_some((self.timeout, self.redact_url, self.native));
        let diagnostic_deadline = if self.diagnose_rejected_stream {
            tokio::time::Instant::now()
                .checked_add(self.timeout)
                .into_iter()
                .chain(deadline)
                .min()
        } else {
            None
        };
        let mut redirects = 0;
        let mut authentications = 0;
        loop {
            let mut sending = None;
            let mut sent = None;
            let mut redirect = None;
            let mut replay = None;
            let mut stats = None;
            let mut effective_url: Arc<str> = Arc::from(request.url().as_str());
            let recording = self.factory.is_recording();
            let remaining = self.timeout.saturating_sub(started_at.elapsed());
            let next = super::Next::new(|mut request: Request| {
                Box::pin(async {
                    sending = has_events.then(|| {
                        let mut snapshot = self.snapshot(&request);
                        snapshot.diagnostic_source.clone_from(event_source);
                        if observe_payload && let Some(multipart) = &self.multipart {
                            multipart.record_event(&mut snapshot);
                        }
                        snapshot
                    });
                    if let Some(request) = &sending {
                        self.factory
                            .emit(RequestSending {
                                request: request.clone(),
                            })
                            .await?;
                    }
                    for callback in self.before_sending {
                        callback(&mut request)?;
                    }
                    if let Some(destination) = self.destination {
                        destination.check_request(&request)?;
                    }
                    sent = (recording || has_events).then(|| self.snapshot(&request));
                    if effective_url.as_ref() != request.url().as_str() {
                        effective_url = Arc::from(request.url().as_str());
                    }
                    redirect = self
                        .max_redirects
                        .is_some()
                        .then(|| Redirect::from(&request));
                    replay = (authentications < 2
                        && self.digest.is_some()
                        && self.digest_origin == request.url().origin()
                        && (authentications > 0
                            || !request.headers().contains_key(header::AUTHORIZATION)))
                    .then(|| request.try_clone())
                    .flatten();
                    let transfer_started = Instant::now();
                    let sink = self.sink.map(super::Sink::writer);
                    if let Some(sink) = &sink {
                        tokio::time::timeout(remaining, sink.validate())
                            .await
                            .unwrap_or(Err(Error::Timeout))?;
                    }
                    let remaining = remaining.saturating_sub(transfer_started.elapsed());
                    let distinguish_setup = self.distinguish_connection_setup_failure
                        && redirects == 0
                        && authentications == 0;
                    let method =
                        crate::foundation::observability::http_span_method(request.method());
                    let span = tracing::info_span!(
                        target: "http::client",
                        "http_client",
                        otel.name = method,
                        otel.kind = "client",
                        otel.status_code = tracing::field::Empty,
                        error.type = tracing::field::Empty,
                        sentry.name = method,
                        sentry.op = "http.client",
                        http.request.method = tracing::field::Empty,
                        http.request.method_original = tracing::field::Empty,
                        url.full = tracing::field::Empty,
                        server.address = tracing::field::Empty,
                        server.port = tracing::field::Empty,
                        http.request.resend_count = (*send_count > 0).then_some(*send_count),
                        http.response.status_code = tracing::field::Empty,
                    );
                    #[cfg(feature = "opentelemetry")]
                    trace_attempt(&span, &mut request, self.redact_url);
                    *send_count = send_count.saturating_add(1);
                    let result = self
                        .factory
                        .dispatch(
                            || self.network_client(),
                            request,
                            super::factory::Attempt {
                                remaining,
                                distinguish_connection_setup_failure: distinguish_setup,
                                span: &span,
                                faked,
                            },
                            self,
                            |incoming| async {
                                if let Incoming::Network(response) = &incoming {
                                    effective_url = Arc::from(response.url().as_str());
                                }
                                let status = incoming.status();
                                span.record("http.response.status_code", status.as_u16());
                                if status.is_client_error() || status.is_server_error() {
                                    span.record("otel.status_code", "ERROR");
                                    #[cfg(feature = "opentelemetry")]
                                    crate::foundation::observability::failure::http(
                                        &span, status, false,
                                    );
                                }
                                if let Some(upgrade) = self.upgrade
                                    && status == StatusCode::SWITCHING_PROTOCOLS
                                {
                                    return match incoming {
                                        Incoming::Network(response) => {
                                            upgrade.accept(response).await
                                        }
                                        Incoming::Fake(_) => Err(Error::InvalidWebSocketUpgrade),
                                    };
                                }
                                // Redirect/authentication bodies remain unbuffered, as in the original transport.
                                let following = (incoming.status() == StatusCode::UNAUTHORIZED
                                    && replay
                                        .as_ref()
                                        .and_then(Request::try_clone)
                                        .and_then(|request| {
                                            self.digest?.authenticate(
                                                request,
                                                incoming.headers(),
                                                authentications > 0,
                                            )
                                        })
                                        .is_some())
                                    || redirect.as_ref().is_some_and(|redirect| {
                                        redirect.can_follow(incoming.status(), incoming.headers())
                                    });
                                incoming
                                    .finish(
                                        self.body_limit,
                                        following,
                                        sink,
                                        stream_idle,
                                        self.diagnose_rejected_stream,
                                        diagnostic_deadline,
                                    )
                                    .await
                            },
                        )
                        .instrument(span.clone())
                        .await;
                    if result.is_err() {
                        span.record("otel.status_code", "ERROR");
                        #[cfg(feature = "opentelemetry")]
                        if let Err(error) = &result
                            && !matches!(
                                error,
                                Error::Connection(_) | Error::ConnectionNotEstablished
                            )
                        {
                            crate::foundation::observability::failure::error(
                                &span, error, "_OTHER",
                            );
                        }
                    }
                    let (mut response, network) = result?;
                    response.url = Some(Arc::clone(&effective_url));
                    response.redact_url = self.redact_url;
                    response.redact_body = !self.decode_summary;
                    #[cfg(feature = "opentelemetry")]
                    if !span.is_disabled() {
                        response.decode_span = Some(span);
                    }
                    let measured = super::TransferStats {
                        duration: if network {
                            transfer_started.elapsed()
                        } else {
                            Duration::ZERO
                        },
                        network,
                    };
                    stats = Some(measured.clone());
                    response.transfer_stats = Some(measured);
                    Ok(response)
                })
            });
            let result = super::middleware::run(self.middleware, request, next).await;
            let result = result.map(|mut response| {
                response.url = Some(effective_url);
                response.redact_url = self.redact_url;
                response.redact_body = !self.decode_summary;
                if response.transfer_stats.is_none() {
                    response.transfer_stats = stats;
                }
                response
            });
            let response = match result {
                Ok(response) => response,
                Err(error) => {
                    if recording
                        && !matches!(error, Error::StrayRequest)
                        && let Some(sent) = &sent
                    {
                        self.factory.record(sent.clone(), None);
                    }
                    if has_events
                        && let Some(mut request) = sent
                        && let Some(exception) = ConnectionFailure::from_error(&error)
                    {
                        // 连接失败使用异常携带的实际请求，只有媒体类型允许时才解码正文。
                        request.diagnostic_source = None;
                        request.multipart = None;
                        self.factory
                            .emit(ConnectionFailed { request, exception })
                            .await?;
                    }
                    return Err(error);
                }
            };
            let authenticated = replay
                .filter(|_| response.status() == StatusCode::UNAUTHORIZED)
                .and_then(|request| {
                    self.digest?
                        .authenticate(request, response.headers(), authentications > 0)
                });
            let is_authenticated = authenticated.is_some();
            let next = authenticated.or_else(|| {
                redirect.and_then(|redirect| redirect.follow(response.status(), response.headers()))
            });
            let response =
                if self.diagnose_rejected_stream && !response.successful() && next.is_none() {
                    response.buffer_rejection(diagnostic_deadline).await
                } else {
                    response
                };
            if recording && let Some(sent) = &sent {
                self.factory
                    .record(sent.clone(), Some(self.observed_response(&response, sent)));
            }
            if let Some(next) = next {
                if is_authenticated {
                    authentications += 1;
                } else {
                    if Some(redirects) == self.max_redirects {
                        return Err(Error::RedirectLimit);
                    }
                    redirects += 1;
                    authentications = 0;
                }
                request = next;
                continue;
            }
            if let Some(request) = sending {
                self.factory
                    .emit(ResponseReceived {
                        response: self.observed_response(&response, &request),
                        request,
                    })
                    .await?;
            }
            return Ok(response);
        }
    }

    pub(super) fn event_source(&self, request: &Request) -> Option<RecordedRequestDataSource> {
        use RecordedRequestDataSource::{Form, Json, Payload, Query};

        if self.factory.events.is_none() || self.redact_payload {
            return None;
        }

        // 空参数使用当前请求的缓冲正文，非空参数在重定向及重试时沿用。
        let source = match &self.diagnostic_source {
            Some(Form(Some(fields))) => Some(Payload(Arc::clone(fields))),
            Some(Json) => {
                let body = request.body()?.as_bytes()?;
                serde_json::from_slice(body)
                    .ok()
                    .map(|data| Payload(Arc::new(data)))
            }
            _ if !self.redact_url
                && request.method() == Method::GET
                && request.body().is_none() =>
            {
                if let Some((url, original)) = &self.query_override
                    && request.url() == url
                {
                    original.clone()
                } else {
                    request.url().query().map(|query| Query(Arc::from(query)))
                }
            }
            _ => None,
        };
        source.filter(|source| match source {
            Payload(value) => has_diagnostic_data(value),
            Query(query) => crate::http::request::query::parse(query)
                .is_ok_and(|value| has_diagnostic_data(&value)),
            _ => true,
        })
    }

    fn observed_response(&self, response: &Response, request: &RecordedRequest) -> Response {
        let mut observed = self.response_snapshot(response, true);
        observed.url = Some(Arc::from(request.url.as_str()));
        observed
    }

    pub(super) fn response_snapshot(&self, response: &Response, omit_stream: bool) -> Response {
        if self.redact_response || (omit_stream && self.stream && response.successful()) {
            let headers = if self.redact_response {
                HeaderMap::new()
            } else {
                response.headers().clone()
            };
            let mut redacted = Response::new(response.status(), headers, Vec::new());
            redacted.transfer_stats.clone_from(&response.transfer_stats);
            redacted
        } else {
            #[cfg(feature = "opentelemetry")]
            {
                let mut snapshot = response.clone();
                snapshot.decode_span = None;
                snapshot
            }
            #[cfg(not(feature = "opentelemetry"))]
            response.clone()
        }
    }

    pub(super) fn redact_request(&self, url: &mut url::Url, headers: &mut HeaderMap) {
        if self.redact_url {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.set_path("/");
            url.set_query(None);
            url.set_fragment(None);
        }
        if self.redact_payload {
            url.set_query(None);
            headers.remove(header::AUTHORIZATION);
            let sensitive = headers
                .iter()
                .filter(|(_, value)| value.is_sensitive())
                .map(|(name, _)| name.clone())
                .collect::<Vec<_>>();
            for name in sensitive {
                headers.remove(name);
            }
        }
    }

    fn snapshot(&self, request: &Request) -> RecordedRequest {
        let mut snapshot = RecordedRequest::from(request);
        // HTTP 传输从目标地址补足 Host，诊断快照也保留同一主机与端口。
        if !snapshot.headers.contains_key(header::HOST)
            && request.url().has_host()
            && let Ok(host) =
                HeaderValue::from_str(&request.url()[Position::BeforeHost..Position::AfterPort])
        {
            snapshot.headers.insert(header::HOST, host);
        }
        if request.method() == Method::GET
            && request.body().is_none()
            && !self.redact_url
            && let Some((url, original_query)) = &self.query_override
            && request.url() == url
        {
            snapshot.diagnostic_source.clone_from(original_query);
        } else if snapshot.body.is_some() && request.url().origin() == self.digest_origin {
            snapshot.diagnostic_source = match &self.diagnostic_source {
                Some(RecordedRequestDataSource::Form(Some(_)))
                    if self.form_body.as_ref().and_then(reqwest::Body::as_bytes)
                        != snapshot.body.as_deref() =>
                {
                    Some(RecordedRequestDataSource::Form(None))
                }
                source => source.clone(),
            };
        }
        snapshot.attributes.clone_from(self.attributes);
        self.redact_request(&mut snapshot.url, &mut snapshot.headers);
        if self.redact_payload {
            snapshot.diagnostic_source = None;
            snapshot.body = None;
        } else if let Some(multipart) = &self.multipart
            && request.body().is_some_and(|body| body.as_bytes().is_none())
            && request.headers().get(header::CONTENT_TYPE) == Some(&multipart.content_type)
            && request.url().origin() == self.digest_origin
        {
            multipart.record(&mut snapshot);
        }
        snapshot
    }
}

struct Redirect {
    request: Request,
    replayable: bool,
}

impl From<&Request> for Redirect {
    fn from(request: &Request) -> Self {
        let replay = request.try_clone();
        Self {
            replayable: replay.is_some(),
            request: replay.unwrap_or_else(|| {
                let mut skeleton = Request::new(request.method().clone(), request.url().clone());
                *skeleton.version_mut() = request.version();
                skeleton.headers_mut().clone_from(request.headers());
                skeleton
            }),
        }
    }
}

impl Redirect {
    fn can_follow(&self, status: StatusCode, headers: &HeaderMap) -> bool {
        let mut candidate = Self::from(&self.request);
        candidate.replayable = self.replayable;
        candidate.follow(status, headers).is_some()
    }

    fn follow(self, status: StatusCode, headers: &HeaderMap) -> Option<Request> {
        let mut request = self.request;
        if !status.is_redirection() {
            return None;
        }
        if status <= StatusCode::SEE_OTHER {
            if !matches!(
                *request.method(),
                Method::GET | Method::HEAD | Method::OPTIONS
            ) {
                *request.method_mut() = Method::GET;
            }
            *request.body_mut() = None;
            for name in [header::CONTENT_LENGTH, header::TRANSFER_ENCODING] {
                request.headers_mut().remove(name);
            }
        } else if !self.replayable {
            return None;
        }
        let location = headers.get(header::LOCATION)?.to_str().ok()?;
        let mut target = request.url().join(location).ok()?;
        if !matches!(target.scheme(), "http" | "https") || target.host_str().is_none() {
            return None;
        }
        let _ = target.set_password(None);
        let _ = target.set_username("");
        request.headers_mut().remove(header::REFERER);
        request.headers_mut().remove(header::HOST);
        if target.origin() != request.url().origin() {
            for name in [
                header::AUTHORIZATION,
                header::COOKIE,
                header::PROXY_AUTHORIZATION,
            ] {
                request.headers_mut().remove(name);
            }
            request.headers_mut().remove("cookie2");
        }
        if request
            .headers()
            .get(header::AUTHORIZATION)
            .is_some_and(|auth| {
                auth.as_bytes()
                    .get(..7)
                    .is_some_and(|scheme| scheme.eq_ignore_ascii_case(b"digest "))
            })
        {
            request.headers_mut().remove(header::AUTHORIZATION);
        }
        *request.url_mut() = target;
        Some(request)
    }
}

pub(super) enum Incoming {
    Fake(Response),
    Network(reqwest::Response),
}

impl Incoming {
    fn status(&self) -> StatusCode {
        match self {
            Self::Fake(response) => response.status(),
            Self::Network(response) => response.status(),
        }
    }

    fn headers(&self) -> &HeaderMap {
        match self {
            Self::Fake(response) => response.headers(),
            Self::Network(response) => response.headers(),
        }
    }

    async fn finish(
        self,
        limit: usize,
        following: bool,
        sink: Option<super::sink::Writer>,
        stream_idle: Option<(Duration, bool, bool)>,
        diagnose_rejected_stream: bool,
        diagnostic_deadline: Option<tokio::time::Instant>,
    ) -> Result<Response> {
        let diagnose = diagnose_rejected_stream && !following && !self.status().is_success();
        let response = match self {
            Self::Network(mut response) if following && sink.is_none() => {
                let status = response.status();
                let headers = std::mem::take(response.headers_mut());
                Ok(Response::new(status, headers, Vec::new()))
            }
            Self::Network(response) => {
                if let Some((idle, redact, native)) =
                    stream_idle.filter(|_| response.status().is_success() || diagnose)
                {
                    Response::from_transport_stream(response, limit, idle, redact, native)
                } else {
                    Response::from_transport(response, limit, sink).await
                }
            }
            Self::Fake(response) => {
                if !(following && sink.is_none()) && response.body_len()? > limit as u64 {
                    return Err(Error::BodyTooLarge);
                }
                if let Some(mut sink) = sink {
                    sink.write(&response.body()?).await?;
                    let _ = sink.finish().await?;
                }
                Ok(response)
            }
        }?;
        if diagnose {
            Ok(response.buffer_rejection(diagnostic_deadline).await)
        } else {
            Ok(response)
        }
    }
}
