use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
    time::Instant,
};

use axum::body::Bytes;
use http::{Method, StatusCode, header::CONTENT_LENGTH};
use http_body::{Body as _, Frame, SizeHint};

use crate::{
    console::theme,
    contracts::{container::Container as _, foundation::Application as _},
    foundation::Application,
    http::{Body, ResponseParts, request_id::RequestId},
    log::{Level, LogContext, LogManager},
};

use super::{RequestObservation, observability::Outcome};

#[derive(Clone)]
pub(super) struct RedactPath;

pub(super) struct AccessLog {
    manager: Arc<LogManager>,
    level: Level,
    started: Instant,
    method: Method,
    path: String,
    id: RequestId,
    status: u16,
}

impl AccessLog {
    pub(super) fn start(
        app: &Application,
        request: &http::Request<Body>,
        id: &RequestId,
    ) -> Option<Self> {
        let config = app.config().ok()?;
        let manager = app.container().make::<LogManager>().ok()?;
        let local = config.get("app.env").as_ref().and_then(|env| env.as_str()) == Some("local");
        Some(Self {
            manager,
            level: if local { Level::Info } else { Level::Debug },
            started: Instant::now(),
            method: request.method().clone(),
            path: request.uri().path().to_owned(),
            id: id.clone(),
            status: 499,
        })
    }

    pub(super) fn redact_path(&mut self) {
        self.path = "/[redacted]".to_owned();
    }

    pub(super) fn wrap(self, response: &ResponseParts, body: Body) -> Body {
        let method = self.method.clone();
        track_response(Some(self), None, &method, response, body)
    }
}

pub(super) fn track_response(
    mut log: Option<AccessLog>,
    observation: Option<RequestObservation>,
    method: &Method,
    response: &ResponseParts,
    body: Body,
) -> Body {
    let mut observation = observation.filter(|observation| !observation.is_disabled());
    if log.is_none() && observation.is_none() {
        return body;
    }
    let status = response.status;
    let remaining = body.size_hint().exact().or_else(|| {
        response
            .headers
            .get(CONTENT_LENGTH)?
            .to_str()
            .ok()?
            .parse::<u64>()
            .ok()
    });
    if method == Method::HEAD
        || remaining == Some(0)
        || !crate::http::Response::allows_body(status)
        || body.is_end_stream()
    {
        if let Some(log) = &mut log {
            log.status = status.as_u16();
        }
        if let Some(observation) = &mut observation {
            observation.finish(Outcome::Http(status));
        }
        return body;
    }
    Body::new(TrackedBody {
        body,
        log,
        observation,
        status,
        remaining,
    })
}

impl Drop for AccessLog {
    fn drop(&mut self) {
        // 应用日志处理器可执行用户代码。展开期间跳过写入，避免二次 panic。
        if std::thread::panicking() {
            return;
        }
        let elapsed = self.started.elapsed();
        let duration_ms = elapsed.as_secs_f64() * 1000.0;
        let context = LogContext::from_iter([
            ("method".into(), self.method.as_str().into()),
            ("path".into(), self.path.as_str().into()),
            ("request_id".into(), self.id.as_str().into()),
            ("status".into(), self.status.into()),
            ("duration_ms".into(), duration_ms.into()),
        ]);
        let message = format!(
            "{} {} {} {}",
            self.method,
            self.path,
            self.status,
            theme::elapsed(elapsed)
        );
        let _ = self.manager.log(self.level, &message, &context);
    }
}

struct TrackedBody {
    body: Body,
    log: Option<AccessLog>,
    observation: Option<RequestObservation>,
    status: StatusCode,
    remaining: Option<u64>,
}

impl TrackedBody {
    fn finish(&mut self, outcome: Outcome) {
        if !matches!(outcome, Outcome::HttpBodyCancelled(_))
            && let Some(log) = &mut self.log
        {
            log.status = self.status.as_u16();
        }
        if let Some(mut observation) = self.observation.take() {
            observation.finish(outcome);
        }
    }
}

impl http_body::Body for TrackedBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let this = self.get_mut();
        let frame = if let Some(observation) = &this.observation {
            let _span = observation.span.enter();
            let mut frame = Poll::Pending;
            observation
                .execution
                .in_scope(&mut || frame = Pin::new(&mut this.body).poll_frame(cx));
            frame
        } else {
            Pin::new(&mut this.body).poll_frame(cx)
        };
        let outcome = match &frame {
            Poll::Ready(Some(Ok(frame))) => {
                if let (Some(remaining), Some(bytes)) = (&mut this.remaining, frame.data_ref()) {
                    *remaining = remaining.saturating_sub(bytes.len() as u64);
                }
                if this.remaining == Some(0) || this.body.is_end_stream() {
                    Some(Outcome::Http(this.status))
                } else {
                    None
                }
            }
            Poll::Ready(Some(Err(_))) => Some(Outcome::HttpBodyFailed(this.status)),
            Poll::Ready(None) => Some(Outcome::Http(this.status)),
            Poll::Pending => None,
        };
        if let Some(outcome) = outcome {
            this.finish(outcome);
        }
        frame
    }

    fn is_end_stream(&self) -> bool {
        self.body.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

impl Drop for TrackedBody {
    fn drop(&mut self) {
        if self.body.is_end_stream() {
            self.finish(Outcome::Http(self.status));
        } else if self.observation.is_some() {
            self.finish(Outcome::HttpBodyCancelled(self.status));
        }
    }
}
