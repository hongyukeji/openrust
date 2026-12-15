// 基于固定 Laravel Rust v0.1.3 的 HTTP 模拟器，许可证见 LICENSE-UPSTREAM.md。
use super::{Error, Request, Response};
use crate::{
    http::IntoStatusCode,
    support::{Str, facades::Facade},
};
use axum::body::Bytes;
use http::header::{self, HeaderName, HeaderValue};
use http::{HeaderMap, StatusCode};
use serde::Serialize;
use std::collections::VecDeque;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Default)]
pub struct Fakes(Mutex<Vec<Arc<Recording>>>);

impl Fakes {
    pub(super) fn active(&self) -> Option<Arc<Recording>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .last()
            .cloned()
    }
}

#[track_caller]
pub fn fake() -> HttpFake {
    let factory = super::Http::get_facade_root().expect("HTTP 模拟器需要应用上下文");
    let recording = Arc::new(Recording::default());
    factory
        .fakes
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(recording.clone());
    HttpFake {
        recording,
        stack: factory.fakes.clone(),
    }
}

impl Drop for HttpFake {
    fn drop(&mut self) {
        self.stack
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|item| !Arc::ptr_eq(item, &self.recording));
    }
}

pub fn response() -> FakeResponse {
    FakeResponse::default()
}

pub fn sequence() -> Sequence {
    Sequence::default()
}

pub fn failed_connection() -> FakeHandler {
    FakeHandler(Kind::FailedConnection)
}

#[must_use]
pub struct HttpFake {
    recording: Arc<Recording>,
    stack: Arc<Fakes>,
}

impl HttpFake {
    pub fn with(self, pattern: &str, fake: impl Into<FakeHandler>) -> Self {
        let handler = (pattern.to_owned(), fake.into());
        self.recording.lock().handlers.push(handler);
        self
    }

    pub fn prevent_stray_requests(self) -> Self {
        self.recording.lock().prevent_stray_requests = true;
        self
    }

    pub fn allow_stray_requests<S: Into<String>>(
        self,
        patterns: impl IntoIterator<Item = S>,
    ) -> Self {
        let patterns: Vec<String> = patterns.into_iter().map(Into::into).collect();
        self.recording.lock().allowed.extend(patterns);
        self
    }

    pub fn sent(&self) -> Vec<Request> {
        self.recording
            .lock()
            .sent
            .iter()
            .map(|(request, _)| request.clone())
            .collect()
    }

    pub fn recorded(&self) -> Vec<(Request, Response)> {
        self.recording
            .lock()
            .sent
            .iter()
            .filter_map(|(request, response)| Some((request.clone(), response.clone()?)))
            .collect()
    }

    #[track_caller]
    pub fn assert_sent(&self, predicate: impl Fn(&Request) -> bool) -> &Self {
        let sent = self.sent();
        assert!(
            sent.iter().any(predicate),
            "expected a request matching the predicate to be sent; sent: {}",
            describe(&sent),
        );
        self
    }

    #[track_caller]
    pub fn assert_not_sent(&self, predicate: impl Fn(&Request) -> bool) -> &Self {
        let sent = self.sent();
        assert!(
            !sent.iter().any(predicate),
            "expected no request matching the predicate to be sent; sent: {}",
            describe(&sent),
        );
        self
    }

    #[track_caller]
    pub fn assert_sent_count(&self, expected: usize) -> &Self {
        let sent = self.sent();
        assert_eq!(
            sent.len(),
            expected,
            "expected {expected} request(s) to be sent, but {} were: {}",
            sent.len(),
            describe(&sent),
        );
        self
    }

    #[track_caller]
    pub fn assert_nothing_sent(&self) -> &Self {
        let sent = self.sent();
        assert!(
            sent.is_empty(),
            "expected no requests to be sent; sent: {}",
            describe(&sent)
        );
        self
    }
}

impl fmt::Debug for HttpFake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpFake")
            .field("sent", &describe(&self.sent()))
            .finish_non_exhaustive()
    }
}

fn describe(requests: &[Request]) -> String {
    if requests.is_empty() {
        return "none".to_owned();
    }

    requests
        .iter()
        .map(|request| {
            format!(
                "{} {}",
                request.method(),
                request.url.origin().ascii_serialization()
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

#[derive(Debug, Clone)]
#[must_use]
pub struct FakeResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl FakeResponse {
    #[track_caller]
    pub fn status(mut self, status: impl IntoStatusCode) -> Self {
        self.status = status.into_status_code();
        self
    }

    #[track_caller]
    pub fn json(self, body: impl Serialize) -> Self {
        let json = serde_json::to_vec(&body).expect("the fake JSON body should serialize");

        self.header(header::CONTENT_TYPE.as_str(), "application/json")
            .body(json)
    }

    pub fn body(mut self, body: impl Into<Bytes>) -> Self {
        self.body = body.into();
        self
    }

    #[track_caller]
    pub fn header(mut self, name: &str, value: &str) -> Self {
        let name = HeaderName::try_from(name).expect("a valid header name");
        let value = HeaderValue::try_from(value).expect("a valid header value");
        self.headers.insert(name, value);
        self
    }

    fn into_response(self, request: &Request) -> Response {
        let mut response = Response::from_bytes(self.status, self.headers, self.body);
        response.url = Some(Arc::from(request.url()));
        response
    }
}

impl Default for FakeResponse {
    fn default() -> Self {
        Self {
            status: StatusCode::OK,
            headers: HeaderMap::new(),
            body: Bytes::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
#[must_use]
pub struct Sequence {
    responses: VecDeque<FakeHandler>,
    when_empty: Option<FakeHandler>,
}

impl Sequence {
    pub fn push(mut self, response: impl Into<FakeHandler>) -> Self {
        self.responses.push_back(response.into());
        self
    }

    pub fn when_empty(mut self, response: impl Into<FakeHandler>) -> Self {
        self.when_empty = Some(response.into());
        self
    }
}

#[derive(Clone)]
pub struct FakeHandler(Kind);

type Respond = Arc<dyn Fn(&Request) -> FakeHandler + Send + Sync>;

#[derive(Clone)]
enum Kind {
    Response(FakeResponse),
    Sequence(Arc<Mutex<Sequence>>),
    FailedConnection,
    Callback(Respond),
}

impl FakeHandler {
    fn respond(self, request: &Request) -> Result<Response, Error> {
        match self.0 {
            Kind::Response(response) => Ok(response.into_response(request)),
            Kind::FailedConnection => Err(Error::connection_failed()),
            Kind::Callback(respond) => respond(request).respond(request),
            Kind::Sequence(sequence) => match next(&sequence) {
                Some(handler) => handler.respond(request),
                None => Err(Error::SequenceExhausted),
            },
        }
    }
}

impl fmt::Debug for FakeHandler {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            Kind::Response(response) => f.debug_tuple("FakeHandler").field(response).finish(),
            Kind::Sequence(_) => f.write_str("FakeHandler(Sequence)"),
            Kind::FailedConnection => f.write_str("FakeHandler(FailedConnection)"),
            Kind::Callback(_) => f.write_str("FakeHandler(Callback)"),
        }
    }
}

impl From<FakeResponse> for FakeHandler {
    fn from(response: FakeResponse) -> Self {
        Self(Kind::Response(response))
    }
}

impl From<Sequence> for FakeHandler {
    fn from(sequence: Sequence) -> Self {
        Self(Kind::Sequence(Arc::new(Mutex::new(sequence))))
    }
}

fn next(sequence: &Mutex<Sequence>) -> Option<FakeHandler> {
    let mut sequence = sequence.lock().unwrap_or_else(PoisonError::into_inner);

    sequence
        .responses
        .pop_front()
        .or_else(|| sequence.when_empty.clone())
}

impl From<u16> for FakeHandler {
    #[track_caller]
    fn from(status: u16) -> Self {
        response().status(status).into()
    }
}

impl From<StatusCode> for FakeHandler {
    fn from(status: StatusCode) -> Self {
        response().status(status).into()
    }
}

impl From<&str> for FakeHandler {
    fn from(body: &str) -> Self {
        response().body(body.to_owned()).into()
    }
}

impl From<String> for FakeHandler {
    fn from(body: String) -> Self {
        response().body(body).into()
    }
}

impl From<serde_json::Value> for FakeHandler {
    fn from(body: serde_json::Value) -> Self {
        response().json(body).into()
    }
}

impl<F, R> From<F> for FakeHandler
where
    F: Fn(&Request) -> R + Send + Sync + 'static,
    R: Into<FakeHandler>,
{
    fn from(respond: F) -> Self {
        Self(Kind::Callback(Arc::new(move |request| {
            respond(request).into()
        })))
    }
}

#[derive(Default)]
pub struct Recording(Mutex<State>);

impl std::fmt::Debug for Recording {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Recording").finish_non_exhaustive()
    }
}

#[derive(Default)]
struct State {
    handlers: Vec<(String, FakeHandler)>,
    prevent_stray_requests: bool,
    allowed: Vec<String>,
    sent: Vec<(Request, Option<Response>)>,
}

pub(crate) enum Answer {
    Faked(Result<Response, Error>),
    Allowed,
    Stray(Error),
}

impl Recording {
    pub(super) fn answer(&self, request: &Request) -> Answer {
        let (handler, allowed, prevent_stray_requests) = {
            let state = self.lock();
            let handler = state
                .handlers
                .iter()
                .find(|(pattern, _)| matches(pattern, request.url()))
                .map(|(_, handler)| handler.clone());
            let allowed = state
                .allowed
                .iter()
                .any(|pattern| matches(pattern, request.url()));

            (handler, allowed, state.prevent_stray_requests)
        };

        match handler {
            Some(handler) => Answer::Faked(handler.respond(request)),
            None if allowed => Answer::Allowed,
            None if prevent_stray_requests => Answer::Stray(Error::StrayRequest),
            None => Answer::Faked(Ok(response().into_response(request))),
        }
    }

    pub(super) fn record(&self, request: &Request, response: Option<Response>) {
        self.lock().sent.push((request.clone(), response));
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn matches(pattern: &str, url: &str) -> bool {
    let pattern = format!("*{}", pattern.trim_start_matches('*'));

    Str::is(&[&pattern], url, false)
        || url
            .strip_suffix('/')
            .is_some_and(|url| Str::is(&[&pattern], url, false))
}
