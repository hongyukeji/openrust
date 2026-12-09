use std::{
    any::{TypeId, type_name},
    convert::Infallible,
    sync::{Arc, Mutex},
};

use axum::{
    extract::Request as TransportRequest,
    response::{IntoResponse, Response as TransportResponse},
    routing::Route,
};
use tokio::sync::oneshot;
use tower::{Service, ServiceExt};

use crate::{
    contracts::http::Middleware,
    http::{HttpError, HttpFuture, Next, Request, Response, StatusCode},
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
struct RouteContinuation(Arc<Mutex<Option<oneshot::Sender<Forward>>>>);

tokio::task_local! {
    static CONTINUATION: RouteContinuation;
}

async fn forward(mut request: TransportRequest) -> TransportResponse {
    let continuation = request.extensions_mut().remove::<RouteContinuation>();
    let Some(continuation) = continuation.or_else(|| CONTINUATION.try_with(Clone::clone).ok())
    else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let sender = continuation
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take();
    let (respond, response) = oneshot::channel();
    if let Some(sender) = sender
        && sender.send((request, respond)).is_ok()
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
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let (sender, receiver) = oneshot::channel();
            let continuation = RouteContinuation(Arc::new(Mutex::new(Some(sender))));
            let mut transport = request.for_tower_layer();
            transport.extensions_mut().insert(continuation.clone());
            let service = CONTINUATION.scope(continuation, self.service.clone().oneshot(transport));
            tokio::pin!(service);
            // 在原请求任务中执行下游，让请求作用域与路由绑定保持有效。
            let forwarded = tokio::select! {
                result = &mut service => return Ok(Response::from_http(result.unwrap())),
                forwarded = receiver => forwarded,
            };
            if let Ok((transport, respond)) = forwarded {
                request.resume_after_tower_layer(transport);
                let downstream = async {
                    let mut response = next.run(request).await;
                    if let Err(error) = response.resolve_pending_file().await {
                        let mut rendered = Next::render_error(request, error).await;
                        rendered.preserve_non_file_headers(&response);
                        if let Err(error) = rendered.resolve_pending_file().await {
                            rendered = error.bare_response();
                        }
                        response = rendered;
                    }
                    response.prepare_binary_file(request.method(), request.headers());
                    let _ = respond.send(response.into_tower_response());
                };
                tokio::select! {
                    result = &mut service => return Ok(Response::from_http(result.unwrap())),
                    () = downstream => {}
                }
            }
            Ok(Response::from_http(service.await.unwrap()))
        })
    }
}
