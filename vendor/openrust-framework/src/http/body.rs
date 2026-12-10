use std::{
    error::Error,
    fmt,
    pin::Pin,
    task::{Context, Poll, ready},
    time::Duration,
};

pub use axum::body::Body;
use bytes::Bytes;
use http_body::{Body as _, Frame, SizeHint};
use tokio::time::{Instant, Sleep};

/// 请求正文在配置的时限内未能继续读取。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BodyTimedOut;

impl fmt::Display for BodyTimedOut {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("等待请求正文超时")
    }
}

impl Error for BodyTimedOut {}

#[derive(Clone, Copy)]
pub(crate) struct BodyTimeout(Option<Duration>);

impl BodyTimeout {
    const DEFAULT: u64 = 60;
    const MAX_SECONDS: u64 = 365 * 24 * 60 * 60;

    pub(crate) fn from_config(
        config: &dyn crate::contracts::config::Repository,
    ) -> Result<Self, crate::config::ConfigError> {
        let seconds = match config.get("server.body_timeout") {
            None => Self::DEFAULT,
            Some(value) => {
                value
                    .as_u64()
                    .ok_or_else(|| crate::config::ConfigError::InvalidType {
                        key: "server.body_timeout".into(),
                        expected: "a non-negative integer in seconds",
                    })?
            }
        };
        Ok(Self((seconds != 0).then(|| {
            Duration::from_secs(seconds.min(Self::MAX_SECONDS))
        })))
    }

    pub(crate) async fn within<T>(
        self,
        read: impl Future<Output = Result<T, super::HttpError>>,
    ) -> Result<T, super::HttpError> {
        match self.0 {
            Some(timeout) => tokio::time::timeout(timeout, read)
                .await
                .unwrap_or(Err(super::HttpError::BodyTimedOut)),
            None => read.await,
        }
    }

    pub(crate) fn wrap(self, body: Body) -> Body {
        match self.0 {
            Some(timeout) if !body.is_end_stream() => Body::new(TimedBody {
                body: Some(body),
                timeout,
                timer: None,
                waiting: false,
            }),
            _ => body,
        }
    }
}

impl Default for BodyTimeout {
    fn default() -> Self {
        Self(Some(Duration::from_secs(Self::DEFAULT)))
    }
}

struct TimedBody {
    body: Option<Body>,
    timeout: Duration,
    timer: Option<Pin<Box<Sleep>>>,
    waiting: bool,
}

impl http_body::Body for TimedBody {
    type Data = Bytes;
    type Error = axum::BoxError;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let Some(body) = &mut self.body else {
            return Poll::Ready(None);
        };
        if let Poll::Ready(frame) = Pin::new(body).poll_frame(context) {
            self.waiting = false;
            if !matches!(frame, Some(Ok(_))) {
                self.body = None;
                self.timer = None;
            }
            return Poll::Ready(frame.map(|frame| frame.map_err(Into::into)));
        }
        if !self.waiting {
            let deadline = Instant::now() + self.timeout;
            if let Some(timer) = &mut self.timer {
                timer.as_mut().reset(deadline);
            } else {
                self.timer = Some(Box::pin(tokio::time::sleep_until(deadline)));
            }
            self.waiting = true;
        }
        let timer = self.timer.as_mut().expect("正文等待计时器已启动");
        ready!(timer.as_mut().poll(context));
        self.body = None;
        self.timer = None;
        Poll::Ready(Some(Err(Box::new(BodyTimedOut))))
    }

    fn is_end_stream(&self) -> bool {
        self.body
            .as_ref()
            .is_none_or(http_body::Body::is_end_stream)
    }

    fn size_hint(&self) -> SizeHint {
        self.body
            .as_ref()
            .map_or_else(SizeHint::default, http_body::Body::size_hint)
    }
}

pub(crate) fn is_length_limit_error(error: &(dyn Error + 'static)) -> bool {
    std::iter::successors(Some(error), |&source| source.source())
        .take(32)
        .any(|source| source.is::<http_body_util::LengthLimitError>())
}

pub(crate) fn is_body_timeout(error: &(dyn Error + 'static)) -> bool {
    std::iter::successors(Some(error), |&source| source.source())
        .take(32)
        .any(|source| source.is::<BodyTimedOut>())
}
