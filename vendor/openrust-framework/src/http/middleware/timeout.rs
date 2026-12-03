use std::{any::Any, fmt, sync::Arc, time::Duration};

use jiff::{Timestamp, ZonedArithmetic, tz::TimeZone};

use crate::{
    contracts::http::Middleware,
    http::{HttpError, HttpFuture, Next, Request, Response},
};

/// 限制处理器返回响应所需的时间。优先采用离路由最近的配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timeout(Option<Duration>);

impl Timeout {
    pub(crate) const DEFAULT: Self = Self(Some(Duration::from_secs(30)));

    /// 按当前 UTC 时刻计算时间跨度，负值按零处理。
    #[must_use]
    pub fn after(duration: impl Into<ZonedArithmetic>) -> Self {
        let start = crate::support::frozen_utc_now()
            .unwrap_or_else(Timestamp::now)
            .to_zoned(TimeZone::UTC);
        let duration = start.checked_add(duration).map_or(Duration::MAX, |end| {
            Duration::try_from(end.timestamp().duration_since(start.timestamp()))
                .unwrap_or(Duration::ZERO)
        });
        Self(Some(duration))
    }

    /// 关闭此处理器的超时限制。
    #[must_use]
    pub const fn none() -> Self {
        Self(None)
    }

    pub(crate) const fn duration(self) -> Option<Duration> {
        self.0
    }

    pub(crate) fn closest(stack: &[Arc<dyn Middleware>]) -> Option<Self> {
        stack.iter().rev().find_map(|middleware| {
            let middleware: &dyn Any = middleware.as_ref();
            middleware.downcast_ref::<Self>().copied()
        })
    }
}

impl Middleware for Timeout {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move { Ok(next.run(request).await) })
    }
}

/// 处理器超过配置的时间后产生的异常。
#[derive(Clone, Copy, Debug)]
pub struct TimedOut {
    after: Duration,
}

impl TimedOut {
    pub(crate) const fn new(after: Duration) -> Self {
        Self { after }
    }

    #[must_use]
    pub const fn after(&self) -> Duration {
        self.after
    }
}

impl fmt::Display for TimedOut {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "请求处理时间超过 {:?}", self.after)
    }
}

impl std::error::Error for TimedOut {}
