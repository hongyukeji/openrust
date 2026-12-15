use tokio::sync::oneshot;

use super::{BorrowedMiddleware, BorrowedNext, HttpError, HttpFuture, Request, Response};

struct ReturnSession(crate::session::MiddlewareSession);

impl Drop for ReturnSession {
    fn drop(&mut self) {
        // 整条中间件 Future 被取消时也要收回克隆句柄上的会话。
        let _ = self.0.release();
    }
}

/// 按值接管请求。返回错误时由当前请求的异常处理器渲染响应。
pub trait Middleware: Send + Sync + 'static {
    fn handle(
        &self,
        request: Request,
        next: Next,
    ) -> impl Future<Output = crate::Result<Response>> + Send;
}

/// 一次性传递请求，后续处理仍在原应用任务和请求作用域中运行。
pub struct Next {
    forward: oneshot::Sender<Request>,
    response: oneshot::Receiver<Response>,
}

impl Next {
    pub async fn run(self, request: Request) -> Response {
        let _ = self.forward.send(request);
        self.response.await.unwrap_or_else(|_| {
            Response::from_http(axum::response::IntoResponse::into_response(
                super::StatusCode::INTERNAL_SERVER_ERROR,
            ))
        })
    }
}

impl<M: Middleware> BorrowedMiddleware for M {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let mut owned = request.lend_to_middleware()?;
            let session = crate::session::MiddlewareSession::default();
            let _return_session = ReturnSession(session.clone());
            if owned.has_session() {
                owned.extensions_mut().insert(session.clone());
            }
            let (forward, incoming) = oneshot::channel();
            let (mut respond, response) = oneshot::channel();
            let result = {
                let handler = Middleware::handle(self, owned, Next { forward, response });
                tokio::pin!(handler);
                let relay = async {
                    if let Ok(mut owned) = incoming.await {
                        owned
                            .extensions_mut()
                            .remove::<crate::session::MiddlewareSession>();
                        session.release()?;
                        request.resume_middleware(owned)?;
                        super::request_context::refresh_metadata(request);
                        // 中间件可能放弃 next.run() 后继续等待其他工作。
                        tokio::select! {
                            biased;
                            () = respond.closed() => session.resume(request)?,
                            response = next.run(request) => {
                                session.resume(request)?;
                                let _ = respond.send(response);
                            }
                        }
                    }
                    Ok::<_, HttpError>(())
                };
                tokio::select! {
                    biased;
                    result = &mut handler => result.map_err(HttpError::Application),
                    forwarded = relay => match forwarded {
                        Ok(()) => handler.await.map_err(HttpError::Application),
                        Err(error) => Err(error),
                    }
                }
            };
            session.release()?;
            request.restore_handler_session()?;
            result
        })
    }
}
