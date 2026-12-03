use std::{marker::PhantomData, sync::Arc};

use crate::{
    contracts::{auth::Authenticatable as LegacyUser, container::Container as _, http::Middleware},
    http::{HttpError, HttpFuture, Next, Request, Response},
    support::facades::current_container,
};

use super::{AuthError, AuthResult, Authenticatable};

/// 通过容器服务验证当前请求，由路由的 `Authenticate::via` 启用。
pub trait RequestGuard: Send + Sync + 'static {
    type User: Authenticatable + LegacyUser;

    fn user(
        &self,
        request: &mut Request,
    ) -> impl Future<Output = AuthResult<Option<Self::User>>> + Send;
}

/// 从指定请求守卫提取当前身份；同一请求内同类型身份只解析一次。
pub struct AuthenticateVia<G>(PhantomData<fn() -> G>);

impl<G> AuthenticateVia<G> {
    pub(super) fn new() -> Self {
        Self(PhantomData)
    }
}

impl<G> std::fmt::Debug for AuthenticateVia<G> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("AuthenticateVia")
            .field(&std::any::type_name::<G>())
            .finish()
    }
}

#[derive(Clone)]
struct RequestUser<U>(Arc<U>);

impl Request {
    pub(super) fn request_guard_user<U: LegacyUser + Clone>(&self) -> Option<&U> {
        self.extensions()
            .get::<RequestUser<U>>()
            .map(|user| user.0.as_ref())
    }

    pub(super) fn clear_request_guard_user<U: LegacyUser + Clone>(&mut self) {
        self.extensions_mut().remove::<RequestUser<U>>();
    }
}

impl<G: RequestGuard> Middleware for AuthenticateVia<G> {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if request.request_guard_user::<G::User>().is_none() {
                let container =
                    current_container().ok_or(AuthError::Configuration("请求守卫需要应用容器"))?;
                let guard = request.with_container(container.make_async::<G>()).await?;
                let user = guard
                    .user(request)
                    .await?
                    .ok_or(HttpError::Unauthenticated)?;
                request.extensions_mut().insert(RequestUser(Arc::new(user)));
            }
            Ok(next.run(request).await)
        })
    }
}
