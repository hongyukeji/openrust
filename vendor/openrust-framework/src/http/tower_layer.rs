use std::{
    any::{TypeId, type_name},
    convert::Infallible,
};

use axum::{
    extract::Request as TransportRequest,
    response::{IntoResponse, Response as TransportResponse},
    routing::Route,
};
use tokio::sync::{mpsc, oneshot};
use tower::{Service, ServiceExt};

use crate::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::MiddlewareEntry,
};

/// 将 Tower 层注册到路由或应用的全局中间件栈。
#[derive(Clone, Debug)]
pub struct Layer<L>(L);

pub const fn layer<L>(layer: L) -> Layer<L> {
    Layer(layer)
}

impl<L> From<Layer<L>> for MiddlewareEntry
where
    L: tower::Layer<Route> + Clone + Send + Sync + 'static,
    L::Service: Service<TransportRequest, Error = Infallible> + Clone + Send + Sync + 'static,
    <L::Service as Service<TransportRequest>>::Response: IntoResponse + 'static,
    <L::Service as Service<TransportRequest>>::Future: Send + 'static,
{
    fn from(layer: Layer<L>) -> Self {
        let service = axum::Router::new().fallback(forward).layer(layer.0);
        Self::from(RouteLayer {
            service,
            id: TypeId::of::<L>(),
            wrapper_id: TypeId::of::<Layer<L>>(),
            name: type_name::<L>(),
        })
    }
}

struct RouteLayer {
    service: axum::Router,
    id: TypeId,
    wrapper_id: TypeId,
    name: &'static str,
}

type Forward = (TransportRequest, oneshot::Sender<TransportResponse>);

#[derive(Clone)]
struct RouteContinuation(mpsc::Sender<Forward>);

tokio::task_local! {
    static CONTINUATION: RouteContinuation;
}

async fn forward(mut request: TransportRequest) -> TransportResponse {
    let continuation = request.extensions_mut().remove::<RouteContinuation>();
    let Some(continuation) = continuation.or_else(|| CONTINUATION.try_with(Clone::clone).ok())
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (respond, response) = oneshot::channel();
    if continuation.0.send((request, respond)).await.is_ok()
        && let Ok(response) = response.await
    {
        return response;
    }
    StatusCode::INTERNAL_SERVER_ERROR.into_response()
}

impl Middleware for RouteLayer {
    fn middleware_type_id(&self) -> TypeId {
        self.id
    }

    fn matches_middleware_type(&self, id: TypeId) -> bool {
        self.id == id || self.wrapper_id == id
    }

    fn middleware_type_name(&self) -> &'static str {
        self.name
    }

    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let (sender, mut receiver) = mpsc::channel(1);
            let continuation = RouteContinuation(sender);
            let has_outer_session = request.has_session();
            let snapshot = request.snapshot_for_tower_layer();
            let mut transport = request.for_tower_layer();
            transport.extensions_mut().insert(continuation.clone());
            let service = CONTINUATION.scope(continuation, self.service.clone().oneshot(transport));
            tokio::pin!(service);
            let mut forwarded = false;
            // 在当前请求任务中依次执行，以保留请求作用域和独占会话。
            loop {
                let (transport, mut respond) = tokio::select! {
                    result = &mut service => return Ok(Response::from_http(result.unwrap())),
                    Some(item) = receiver.recv() => item,
                };
                if respond.is_closed() {
                    continue;
                }
                if forwarded {
                    if !has_outer_session {
                        // 下游要按本次请求的 Cookie 重新启动会话。
                        request.take_session();
                    }
                    request.restore_for_tower_layer(&snapshot);
                }
                forwarded = true;
                request.resume_after_tower_layer(transport);
                super::request_context::refresh_metadata(request);
                let response = tokio::select! {
                    result = &mut service => return Ok(Response::from_http(result.unwrap())),
                    () = respond.closed() => continue,
                    response = run_downstream(&next, request) => response,
                };
                let _ = respond.send(response);
            }
        })
    }
}

async fn run_downstream(next: &BorrowedNext<'_>, request: &mut Request) -> TransportResponse {
    let mut response = next.run_borrowed(request).await;
    if let Err(error) = response
        .resolve_pending_file(request.method(), request.headers())
        .await
    {
        let mut rendered = BorrowedNext::render_error(request, error).await;
        rendered.preserve_non_file_headers(&response);
        if let Err(error) = rendered
            .resolve_pending_file(request.method(), request.headers())
            .await
        {
            rendered = error.bare_response();
        }
        response = rendered;
    }
    response.prepare_binary_file(request.method(), request.headers());
    response.into_tower_response()
}
