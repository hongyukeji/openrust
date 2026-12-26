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
use futures_util::stream::{FuturesUnordered, StreamExt as _};
use tokio::sync::{mpsc, oneshot};
use tower::{Service, ServiceExt};

use crate::{
    container::Container,
    contracts::http::Middleware,
    cookie::{CookieJar, middleware::accept_branch_queue},
    head::RequestHead,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::MiddlewareEntry,
    session::BranchSessions,
    support::facades::current_container,
};

use super::request_context::{self, Metadata};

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

#[derive(Clone)]
struct ForwardedRequest {
    owner: Arc<()>,
    branch: Arc<Mutex<Option<Branch>>>,
}

struct Branch {
    request: Request,
    queue: Option<CookieJar>,
    head: Option<RequestHead>,
}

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
            let parallel = current_container();
            let snapshot = request.snapshot_for_tower_layer(parallel.is_some());
            let mut transport = request.for_tower_layer();
            transport.extensions_mut().insert(continuation.clone());
            let service = CONTINUATION.scope(continuation, self.service.clone().oneshot(transport));
            if let Some(container) = parallel {
                return run_parallel(service, receiver, &next, request, snapshot, container).await;
            }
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

async fn run_parallel(
    service: impl Future<Output = Result<TransportResponse, Infallible>>,
    mut receiver: mpsc::Receiver<Forward>,
    next: &BorrowedNext<'_>,
    request: &mut Request,
    snapshot: Request,
    container: Arc<Container>,
) -> Result<Response, HttpError> {
    tokio::pin!(service);
    let owner = Arc::new(());
    let parent_sessions = BranchSessions::current();
    let root_sessions = parent_sessions.is_none();
    let sessions = parent_sessions.unwrap_or_default();
    let mut running = FuturesUnordered::new();
    let mut last: Option<ForwardedRequest> = None;
    let mut overlapped = false;
    loop {
        tokio::select! {
            result = &mut service => {
                drop(running);
                let mut response = result.unwrap();
                // 并行分支的返回值以响应来源为准。顺序重试也支持层重新构造最后的响应。
                let selected = response.extensions_mut().remove::<ForwardedRequest>()
                    .filter(|selected| Arc::ptr_eq(&selected.owner, &owner))
                    .or(last.filter(|_| !overlapped));
                let branch = selected.and_then(|selected| selected.branch.lock().expect("Tower 请求锁已损坏").take());
                let selected = match branch {
                    Some(branch) => accept_branch(request, branch, root_sessions).await,
                    None => Ok(()),
                };
                if root_sessions {
                    let released = sessions.release().await;
                    selected?;
                    released?;
                } else {
                    selected?;
                }
                return Ok(Response::from_http(response));
            }
            Some((transport, respond)) = receiver.recv() => {
                if !respond.is_closed() {
                    overlapped |= !running.is_empty();
                    let previous = last.as_ref().map(|last| last.branch.lock().expect("Tower 请求锁已损坏"));
                    let previous = previous.as_deref().and_then(Option::as_ref);
                    let branch = Branch {
                        request: snapshot.fork_for_tower_layer(transport, previous.map(|branch| &branch.request)),
                        queue: previous.and_then(|branch| branch.queue.as_ref()).map(CookieJar::fork_request),
                        head: previous.and_then(|branch| branch.head.clone()).or_else(request_context::active_page_head),
                    };
                    running.push(run_branch(container.clone(), next, branch, owner.clone(), sessions.clone(), respond));
                }
            }
            Some(completed) = running.next() => {
                if completed.is_some() {
                    last = completed;
                }
            }
        }
    }
}

async fn accept_branch(
    request: &mut Request,
    branch: Branch,
    root_sessions: bool,
) -> Result<(), HttpError> {
    request
        .accept_tower_branch(branch.request, root_sessions)
        .await?;
    request_context::refresh_metadata(request);
    if let Some(queue) = branch.queue {
        accept_branch_queue(queue);
    }
    if let Some(head) = branch.head {
        request_context::with_page_head(|current| *current = head);
    }
    Ok(())
}

async fn run_branch(
    container: Arc<Container>,
    next: &BorrowedNext<'_>,
    branch: Branch,
    owner: Arc<()>,
    sessions: Arc<BranchSessions>,
    mut respond: oneshot::Sender<TransportResponse>,
) -> Option<ForwardedRequest> {
    let Branch {
        mut request,
        queue,
        head,
    } = branch;
    let metadata = Metadata::capture(&request);
    let ((mut response, head), queue) = tokio::select! {
        () = respond.closed() => return None,
        result = sessions.scope(crate::cookie::middleware::branch_scope(queue, request_context::scope(container, metadata, async {
            request_context::refresh_metadata(&request);
            if let Some(head) = head {
                request_context::with_page_head(|current| *current = head);
            }
            let response = run_downstream(next, &mut request).await;
            (response, request_context::active_page_head())
        }))) => result,
    };
    let completed = ForwardedRequest {
        owner,
        branch: Arc::new(Mutex::new(Some(Branch {
            request,
            queue,
            head,
        }))),
    };
    response.extensions_mut().insert(completed.clone());
    respond.send(response).ok().map(|()| completed)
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
