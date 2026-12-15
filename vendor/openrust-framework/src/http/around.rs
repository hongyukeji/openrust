use std::{
    convert::Infallible,
    pin::Pin,
    sync::Arc,
    task::{Context, Poll},
};

use axum::{extract::Request, response::Response};
use tower::{Layer, Service, ServiceExt};

use super::{
    BorrowedNext, HttpError, HttpFuture,
    middleware::{BodyLimits, TimedOut, Timeout},
};
use crate::contracts::{http::Middleware, routing::Handler};

pub(crate) fn apply_group(router: axum::Router, stack: Vec<Arc<dyn Middleware>>) -> axum::Router {
    let limits = BodyLimits::closest(&stack);
    let timeout = Timeout::closest(&stack).and_then(Timeout::duration);
    let stack: Arc<[_]> = stack.into();
    axum::Router::new().fallback_service(tower::service_fn(move |native: Request| {
        let target = RouterHandler(router.clone(), timeout);
        let stack = Arc::clone(&stack);
        async move {
            let mut request = super::Request::from_http(native);
            let response = match request.overlay_body_limits(limits) {
                Ok(()) => BorrowedNext::new(&stack, &target).run(&mut request).await,
                Err(error) => BorrowedNext::render_error(&mut request, error).await,
            };
            Ok::<_, Infallible>(response.into_http())
        }
    }))
}

struct RouterHandler(axum::Router, Option<std::time::Duration>);

impl Handler for RouterHandler {
    fn handle<'a>(
        &'a self,
        request: &'a mut super::Request,
    ) -> HttpFuture<'a, Result<super::Response, HttpError>> {
        Box::pin(async move {
            let result = call_next(self.0.clone(), request.for_axum_router());
            let response = match self.1 {
                Some(after) => tokio::time::timeout(after, result)
                    .await
                    .map_err(|_| HttpError::TimedOut(TimedOut::new(after)))?,
                None => result.await,
            };
            Ok(super::Response::from_http(response))
        })
    }
}

/// 在原生请求进入下游服务之前和响应返回之后执行逻辑。
pub trait Around: Clone + Send + Sync + 'static {
    fn around<S>(
        self,
        request: Request,
        next: S,
    ) -> impl Future<Output = Response> + Send + 'static
    where
        S: Service<Request, Response = Response, Error = Infallible> + Send + 'static,
        S::Future: Send;
}

pub async fn call_next<S>(service: S, request: Request) -> Response
where
    S: Service<Request, Response = Response, Error = Infallible>,
{
    let Ok(response) = service.oneshot(request).await;
    response
}

#[derive(Debug, Clone)]
pub struct AroundLayer<A>(pub A);

impl<A: Clone, S> Layer<S> for AroundLayer<A> {
    type Service = AroundService<A, S>;

    fn layer(&self, inner: S) -> Self::Service {
        AroundService(self.0.clone(), Arc::new(inner))
    }
}

#[derive(Debug)]
pub struct AroundService<A, S>(A, Arc<S>);

impl<A: Clone, S> Clone for AroundService<A, S> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), Arc::clone(&self.1))
    }
}

impl<A, S> Service<Request> for AroundService<A, S>
where
    A: Around,
    S: Service<Request, Response = Response, Error = Infallible> + Clone + Send + Sync + 'static,
    S::Future: Send,
{
    type Response = Response;
    type Error = Infallible;
    type Future = Pin<Box<dyn Future<Output = Result<Response, Infallible>> + Send>>;

    fn poll_ready(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Infallible>> {
        // 真正处理请求的服务副本由 call_next 等待就绪。
        Poll::Ready(Ok(()))
    }

    fn call(&mut self, request: Request) -> Self::Future {
        let response = self.0.clone().around(request, self.1.as_ref().clone());
        Box::pin(async move { Ok(response.await) })
    }
}
