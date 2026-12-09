use std::{
    any::{Any, TypeId},
    collections::HashMap,
    marker::PhantomData,
    sync::Arc,
};

use crate::{
    contracts::{auth::Authenticatable as LegacyUser, container::Container as _, http::Middleware},
    http::{HttpError, HttpFuture, Next, Request, Response},
    support::facades::current_container,
};

use super::{AuthError, AuthResult, Authenticatable};

/// 通过容器服务验证当前请求，由路由的 `Authenticate::via` 启用。
pub trait RequestGuard: Send + Sync + 'static {
    type User: Authenticatable;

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

#[derive(Clone, Default)]
pub(super) struct TestActors(HashMap<TypeId, Arc<dyn Any + Send + Sync>>);

impl TestActors {
    pub(super) fn session_user<U: LegacyUser>(&self) -> Option<Arc<dyn LegacyUser>> {
        let user = self
            .0
            .get(&TypeId::of::<U>())?
            .clone()
            .downcast::<U>()
            .ok()?;
        Some(user)
    }
}

pub(crate) fn insert_test_actor<U: Authenticatable>(extensions: &mut http::Extensions, user: &U) {
    let user = Arc::new(user.clone());
    extensions.insert(RequestUser(user.clone()));
    extensions
        .get_or_insert_default::<TestActors>()
        .0
        .insert(TypeId::of::<U>(), user);
}

impl Request {
    pub(super) fn request_guard_user<U: Clone + Send + Sync + 'static>(&self) -> Option<&U> {
        self.extensions()
            .get::<RequestUser<U>>()
            .map(|user| user.0.as_ref())
    }

    pub(super) fn clear_request_guard_user<U: LegacyUser + Clone>(&mut self) {
        let extensions = self.extensions_mut();
        extensions.remove::<RequestUser<U>>();
        if let Some(actors) = extensions.get_mut::<TestActors>() {
            actors.0.remove(&TypeId::of::<U>());
        }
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
