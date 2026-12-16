use std::{
    error::Error,
    fmt,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    task::{Context, Poll, ready},
    time::Duration,
};

pub use axum::body::Body;
use bytes::Bytes;
use http_body::{Body as _, Frame, SizeHint};
use http_body_util::Limited;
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
                waiting_since: None,
                waited: Duration::ZERO,
                received: 0,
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
    waiting_since: Option<Instant>,
    waited: Duration,
    received: usize,
}

impl TimedBody {
    const PROGRESS: usize = 16 * 1024;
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
            if let Some(since) = self.waiting_since.take() {
                self.waited = self.waited.saturating_add(since.elapsed());
            }
            if let Some(Ok(frame)) = &frame {
                self.received = self
                    .received
                    .saturating_add(frame.data_ref().map_or(0, Bytes::len));
                if self.received >= Self::PROGRESS {
                    self.received %= Self::PROGRESS;
                    self.waited = Duration::ZERO;
                }
            }
            if !matches!(frame, Some(Ok(_))) {
                self.body = None;
                self.timer = None;
            }
            return Poll::Ready(frame.map(|frame| frame.map_err(Into::into)));
        }
        if self.waiting_since.is_none() {
            let now = Instant::now();
            let deadline = now + self.timeout.saturating_sub(self.waited);
            if let Some(timer) = &mut self.timer {
                timer.as_mut().reset(deadline);
            } else {
                self.timer = Some(Box::pin(tokio::time::sleep_until(deadline)));
            }
            self.waiting_since = Some(now);
        }
        let timer = self.timer.as_mut().expect("正文等待计时器已启动");
        ready!(timer.as_mut().poll(context));
        self.body = None;
        self.timer = None;
        self.waiting_since = None;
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

/// 由框架表单解析器在第一次读取前选择上传额度。
#[derive(Clone, Default)]
pub(super) struct StreamedForm(Arc<AtomicBool>);

impl StreamedForm {
    pub(super) fn enable(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub(super) fn wrap(self, body: Body, limit: usize) -> Body {
        Body::new(FormBody::Unread {
            body,
            limit,
            form: self,
        })
    }
}

enum FormBody {
    Unread {
        body: Body,
        limit: usize,
        form: StreamedForm,
    },
    Reading(Limited<Body>),
}

impl http_body::Body for FormBody {
    type Data = Bytes;
    type Error = Box<dyn Error + Send + Sync>;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        if let Self::Unread { body, limit, form } = &mut *self {
            let limit = if form.0.load(Ordering::Relaxed) {
                usize::MAX
            } else {
                *limit
            };
            *self = Self::Reading(Limited::new(std::mem::take(body), limit));
        }
        let Self::Reading(body) = &mut *self else {
            unreachable!()
        };
        Pin::new(body).poll_frame(context)
    }

    fn is_end_stream(&self) -> bool {
        match self {
            Self::Unread { body, .. } => body.is_end_stream(),
            Self::Reading(body) => body.is_end_stream(),
        }
    }

    fn size_hint(&self) -> SizeHint {
        match self {
            Self::Unread { body, .. } => body.size_hint(),
            Self::Reading(body) => body.size_hint(),
        }
    }
}

pub(crate) fn is_body_timeout(error: &(dyn Error + 'static)) -> bool {
    std::iter::successors(Some(error), |&source| source.source())
        .take(32)
        .any(|source| source.is::<BodyTimedOut>())
}
