//! Named limiter results and request limit policies.

pub(crate) mod counters;
pub mod continuous;
mod limit;
mod unlimited;

use crate::http::{HeaderMap, HttpError, HttpFuture, Request, Response};

pub use limit::Limit;
pub use unlimited::Unlimited;

/// Resolves a named limiter against a queued job's payload.
pub type JobLimiter = dyn Fn(&crate::queue::Payload) -> JobLimiterResponse + Send + Sync;

/// The limits for a queued job. An empty set permits the job without a charge.
pub struct JobLimiterResponse(pub(crate) Vec<Limit>);

impl From<Limit> for JobLimiterResponse {
    fn from(limit: Limit) -> Self {
        Self(vec![limit])
    }
}

impl From<Vec<Limit>> for JobLimiterResponse {
    fn from(limits: Vec<Limit>) -> Self {
        Self(limits)
    }
}

impl From<Unlimited> for JobLimiterResponse {
    fn from(_: Unlimited) -> Self {
        Self(Vec::new())
    }
}

/// Resolves a named limiter against the current request.
pub type Limiter = dyn Fn(&Request) -> LimiterResponse + Send + Sync;

/// Resolves a named limiter while borrowing the current request for asynchronous input.
pub type AsyncLimiter = dyn for<'a> Fn(&'a mut Request) -> HttpFuture<'a, Result<LimiterResponse, HttpError>>
    + Send
    + Sync;

/// Determines whether a completed response consumes an attempt.
pub type AfterCallback = dyn Fn(&Response) -> bool + Send + Sync;

/// Renders a rejected request with the throttling response headers.
pub type ResponseCallback = dyn Fn(&Request, HeaderMap) -> Response + Send + Sync;

/// The result of a named limiter callback.
pub enum LimiterResponse {
    Limit(Limit),
    Limits(Vec<Limit>),
    Unlimited(Unlimited),
    Response(Response),
}

/// Distinguishes a skipped attempt from a callback that returned a value.
pub enum Attempt<T> {
    Throttled,
    Executed(T),
}

impl From<Limit> for LimiterResponse {
    fn from(limit: Limit) -> Self {
        Self::Limit(limit)
    }
}

impl From<Vec<Limit>> for LimiterResponse {
    fn from(limits: Vec<Limit>) -> Self {
        Self::Limits(limits)
    }
}

impl From<Unlimited> for LimiterResponse {
    fn from(unlimited: Unlimited) -> Self {
        Self::Unlimited(unlimited)
    }
}

impl From<Response> for LimiterResponse {
    fn from(response: Response) -> Self {
        Self::Response(response)
    }
}
