use std::sync::Arc;

use crate::contracts::{http::Middleware, routing::Handler};

use super::{Request, Response};

/// A continuation consumed when middleware passes a request downstream.
pub struct BorrowedNext<'a> {
    middleware: &'a [Arc<dyn Middleware>],
    handler: &'a dyn Handler,
}

impl<'a> BorrowedNext<'a> {
    pub(crate) fn new(middleware: &'a [Arc<dyn Middleware>], handler: &'a dyn Handler) -> Self {
        Self {
            middleware,
            handler,
        }
    }

    #[cfg(feature = "sanctum")]
    pub(crate) async fn run_through(
        self,
        before: &[Arc<dyn Middleware>],
        request: &mut Request,
    ) -> Response {
        BorrowedNext::new(before, &Continuation(self))
            .run(request)
            .await
    }

    pub(super) async fn run_borrowed(&self, request: &mut Request) -> Response {
        Self::new(self.middleware, self.handler).run(request).await
    }

    pub async fn run(self, request: &mut Request) -> Response {
        let Self {
            middleware,
            handler,
        } = self;
        let result = match middleware.split_first() {
            Some((middleware, rest)) => middleware.handle(request, Self::new(rest, handler)).await,
            None => handler.handle(request).await,
        };
        match result {
            Ok(mut response) => {
                if let Some(error) = response.take_build_error() {
                    return Self::render_error(request, error).await;
                }
                match response.resolve_pending_view(request).await {
                    Ok(()) => response,
                    Err(error) => Self::render_error(request, error).await,
                }
            }
            Err(error) => Self::render_error(request, error).await,
        }
    }

    // 中间件每层都持有此分支。只在真正出错时才分配异常处理状态。
    pub(crate) fn render_error(
        request: &mut Request,
        error: super::HttpError,
    ) -> super::HttpFuture<'_, Response> {
        Box::pin(async move {
            let Some(container) = request
                .exceptions
                .as_ref()
                .and_then(std::sync::Weak::upgrade)
            else {
                return error.bare_response();
            };
            use crate::contracts::container::Container as _;
            match container.make::<dyn crate::contracts::debug::ExceptionHandler>() {
                Ok(handler) => {
                    crate::foundation::exceptions::handle_http_error(
                        handler.as_ref(),
                        request,
                        error,
                    )
                    .await
                }
                Err(source) => super::HttpError::from(source).bare_response(),
            }
        })
    }
}

#[cfg(feature = "sanctum")]
struct Continuation<'a>(BorrowedNext<'a>);

#[cfg(feature = "sanctum")]
impl Handler for Continuation<'_> {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> super::HttpFuture<'a, Result<Response, super::HttpError>> {
        Box::pin(async move {
            Ok(BorrowedNext::new(self.0.middleware, self.0.handler)
                .run(request)
                .await)
        })
    }
}
