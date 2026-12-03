use std::{
    future::Future as _,
    io,
    path::PathBuf,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll, ready},
};

use http_body::{Body as HttpBody, Frame, SizeHint};
use tokio::{runtime::Handle, task::JoinHandle};

use crate::{
    log::{Level, Log, LogManager},
    support::facades::Facade as _,
};

use super::Body;

pub(super) struct DeleteAfterSend {
    body: Body,
    path: Option<PathBuf>,
    removal: Option<JoinHandle<()>>,
    logger: Option<Arc<LogManager>>,
}

impl DeleteAfterSend {
    pub(super) fn new(body: Body, path: PathBuf) -> Self {
        Self {
            body,
            path: Some(path),
            removal: None,
            logger: Log::get_facade_root().ok(),
        }
    }

    fn start_removal(&mut self) {
        let Some(path) = self.path.take() else {
            return;
        };
        // 关闭响应流后再删除路径，兼顾要求先释放文件句柄的平台。
        drop(std::mem::replace(&mut self.body, Body::empty()));
        let logger = self.logger.take();
        let remove = move || {
            if let Err(error) = std::fs::remove_file(path)
                && error.kind() != io::ErrorKind::NotFound
                && let Some(logger) = logger
            {
                let _ = logger.log_exception(
                    Level::Warning,
                    "无法删除本次响应的临时文件",
                    &error,
                    &Default::default(),
                );
            }
        };
        match Handle::try_current() {
            Ok(handle) => self.removal = Some(handle.spawn_blocking(remove)),
            Err(_) => remove(),
        }
    }
}

impl HttpBody for DeleteAfterSend {
    type Data = axum::body::Bytes;
    type Error = axum::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        if self.path.is_some() {
            if let Some(frame) = ready!(Pin::new(&mut self.body).poll_frame(context)) {
                return Poll::Ready(Some(frame));
            }
            self.start_removal();
        }
        if let Some(removal) = &mut self.removal {
            let _ = ready!(Pin::new(removal).poll(context));
            self.removal = None;
        }
        Poll::Ready(None)
    }

    fn is_end_stream(&self) -> bool {
        self.path.is_none() && self.removal.is_none()
    }

    fn size_hint(&self) -> SizeHint {
        self.body.size_hint()
    }
}

impl Drop for DeleteAfterSend {
    fn drop(&mut self) {
        self.start_removal();
    }
}
