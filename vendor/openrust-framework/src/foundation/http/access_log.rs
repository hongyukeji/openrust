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

    pub(super) fn wrap(mut self, response: &ResponseParts, body: Body) -> Body {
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
        if self.method == Method::HEAD
            || remaining == Some(0)
            || status.is_informational()
            || matches!(status, StatusCode::NO_CONTENT | StatusCode::NOT_MODIFIED)
            || body.is_end_stream()
        {
            self.status = status.as_u16();
            return body;
        }
        Body::new(LoggedBody {
            body,
            log: self,
            status,
            remaining,
        })
    }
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

struct LoggedBody {
    body: Body,
    log: AccessLog,
    status: StatusCode,
    remaining: Option<u64>,
}

impl http_body::Body for LoggedBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Self::Error>>> {
        let frame = Pin::new(&mut self.body).poll_frame(cx);
        match &frame {
            Poll::Ready(Some(Ok(frame))) => {
                if let (Some(remaining), Some(bytes)) = (&mut self.remaining, frame.data_ref()) {
                    *remaining = remaining.saturating_sub(bytes.len() as u64);
                    if *remaining == 0 {
                        self.log.status = self.status.as_u16();
                    }
                }
            }
            Poll::Ready(_) => self.log.status = self.status.as_u16(),
            Poll::Pending => {}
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

impl Drop for LoggedBody {
    fn drop(&mut self) {
        if self.body.is_end_stream() {
            self.log.status = self.status.as_u16();
        }
    }
}
