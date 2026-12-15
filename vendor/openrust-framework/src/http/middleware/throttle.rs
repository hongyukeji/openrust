use std::fmt::Write;

use crate::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
    rate_limit::{self, Limit},
    time::ZonedDateTimeArithmetic,
};

/// 按请求身份、共享键或全局额度限制请求，多个周期必须同时允许。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Throttle {
    limits: Vec<Limit>,
    bucket: Option<String>,
    scope: Scope,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Scope {
    Client,
    Global,
    Custom(String),
}

impl Throttle {
    pub fn new(limit: Limit) -> Self {
        Self {
            limits: vec![limit],
            bucket: None,
            scope: Scope::Client,
        }
    }

    pub fn per_second(max: u32) -> Self {
        Self::new(Limit::per_second(max))
    }
    pub fn per_minute(max: u32) -> Self {
        Self::new(Limit::per_minute(max))
    }
    pub fn per_hour(max: u32) -> Self {
        Self::new(Limit::per_hour(max))
    }
    pub fn per_day(max: u32) -> Self {
        Self::new(Limit::per_day(max))
    }
    pub fn per(max: u32, span: impl Into<ZonedDateTimeArithmetic>) -> Self {
        Self::new(Limit::per(max, span))
    }

    #[must_use]
    pub fn and(mut self, limit: Limit) -> Self {
        self.limits.push(limit);
        self.limits.sort_by_key(|limit| limit.millis());
        self
    }

    #[must_use]
    pub fn bucket(mut self, name: impl Into<String>) -> Self {
        self.bucket = Some(name.into());
        self
    }

    #[must_use]
    pub fn by(mut self, key: impl Into<String>) -> Self {
        self.scope = Scope::Custom(key.into());
        self
    }

    #[must_use]
    pub fn global(mut self) -> Self {
        self.scope = Scope::Global;
        self
    }

    async fn key(&self, request: &mut Request) -> Result<String, HttpError> {
        let mut key = String::from("throttle");
        if let Some(bucket) = &self.bucket {
            let _ = write!(key, "|bucket:{bucket:?}");
        } else {
            for limit in &self.limits {
                let _ = write!(key, ":{}/{}", limit.max(), limit.millis());
            }
        }
        match &self.scope {
            Scope::Global => key.push_str("|global"),
            Scope::Custom(value) => {
                let _ = write!(key, "|by:{value:?}");
            }
            Scope::Client => {
                if let Some(identity) = request.resolve_identity().await? {
                    let _ = write!(key, "|user:{}", identity.key);
                } else {
                    let _ = write!(key, "|ip:{}", request.ip());
                }
            }
        }
        Ok(key)
    }
}

impl Middleware for Throttle {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let key = self.key(request).await?;
            let keys: Vec<_> = self
                .limits
                .iter()
                .map(|limit| format!("{key}|per:{}", limit.millis()))
                .collect();
            let limits: Vec<_> = keys
                .iter()
                .zip(&self.limits)
                .map(|(key, limit)| (key.as_str(), *limit))
                .collect();
            let quota = rate_limit::admit(&limits).await??;
            let mut response = next.run(request).await;
            let headers = &mut response.parts_mut().headers;
            let remaining = headers
                .get("x-ratelimit-remaining")
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.parse::<u32>().ok());
            if remaining.is_none_or(|value| value > quota.remaining()) {
                headers.insert("x-ratelimit-limit", quota.limit().into());
                headers.insert("x-ratelimit-remaining", quota.remaining().into());
            }
            Ok(response)
        })
    }
}
