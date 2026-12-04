use std::{
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use axum::body::Bytes;
use http_body::{Body as HttpBody, Frame, SizeHint};

use crate::{
    container::{Container, ScopeLease, ScopeSnapshot},
    localization::LocaleSnapshot,
    log::context::Origin,
    support::facades::{self, CloseContext, ContextSnapshot},
    view::{ViewValue, middleware as views},
};

use super::{Body, request_context::StreamRequestScope};

/// 正文与生产者持有原请求的应用、容器和只读请求数据作用域。
pub(super) struct CapturedStreamScope {
    owner: Arc<Container>,
    application: ContextSnapshot,
    container: ScopeSnapshot,
    request: StreamRequestScope,
    origin: Option<Origin>,
    locale: LocaleSnapshot,
    errors: Option<ViewValue>,
    _application_lease: CloseContext,
    _container_lease: ScopeLease,
}

impl CapturedStreamScope {
    pub(super) fn capture() -> Option<Self> {
        let owner = facades::current_container()?;
        let application_lease = facades::retain_context()?;
        let container_lease = ScopeLease::capture(&owner)?;
        Some(Self {
            owner,
            application: facades::context_snapshot(),
            container: ScopeSnapshot::capture(),
            request: StreamRequestScope::capture(),
            origin: Origin::current(),
            locale: LocaleSnapshot::capture(),
            errors: views::shared_errors(),
            _application_lease: application_lease,
            _container_lease: container_lease,
        })
    }

    pub(super) fn run<R>(&self, operation: impl FnOnce() -> R) -> R {
        self.application.run(|| {
            self.container.run(|| {
                self.request.run(|| {
                    self.locale.clone().run(|| {
                        views::render_scope(self.errors.clone(), || match &self.origin {
                            Some(origin) => origin.run(&self.owner, operation),
                            None => operation(),
                        })
                    })
                })
            })
        })
    }
}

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
