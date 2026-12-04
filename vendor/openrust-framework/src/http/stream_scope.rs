use std::{
    pin::Pin,
    task::{Context, Poll},
};

use axum::body::Bytes;
use http_body::{Body as HttpBody, Frame, SizeHint};

use super::Body;
pub(super) use crate::task::CapturedScope as CapturedStreamScope;

pub(super) struct ScopedBody {
    inner: Body,
    scope: Option<CapturedStreamScope>,
}

impl ScopedBody {
    pub(super) fn new(inner: Body, scope: CapturedStreamScope) -> Self {
        Self {
            inner,
            scope: Some(scope),
        }
    }

    fn finish(&mut self) {
        if let Some(scope) = self.scope.take() {
            let body = std::mem::replace(&mut self.inner, Body::empty());
            scope.run(|| drop(body));
        }
    }
}

impl HttpBody for ScopedBody {
    type Data = Bytes;
    type Error = axum::Error;

    fn poll_frame(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        let result = match &this.scope {
            Some(scope) => scope.run(|| Pin::new(&mut this.inner).poll_frame(context)),
            None => Pin::new(&mut this.inner).poll_frame(context),
        };
        if matches!(result, Poll::Ready(None | Some(Err(_)))) {
            this.finish();
        }
        result
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl Drop for ScopedBody {
    fn drop(&mut self) {
        self.finish();
    }
}
