use std::{
    any::{Any, TypeId},
    collections::HashMap,
    marker::PhantomData,
    sync::Arc,
};

use crate::{
    contracts::{container::Container as _, http::Middleware},
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
    support::facades::current_container,
};

use super::{AuthError, AuthResult, Authenticatable};

/// 通过容器服务验证当前请求，由路由的 `Authenticate::via` 启用。
pub trait RequestGuard: Send + Sync + 'static {
    type User: Authenticatable;

    fn user(
        &self,
        request: &Request,
    ) -> impl Future<Output = crate::Result<Option<Self::User>>> + Send;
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
pub struct RequestUser<U>(Arc<U>);

impl<U> std::fmt::Debug for RequestUser<U> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RequestUser")
            .finish_non_exhaustive()
    }
}

impl<U: Authenticatable> RequestUser<U> {
    /// 将已验证的用户安装到当前请求，不创建登录会话。
    pub fn insert(extensions: &mut http::Extensions, user: U) {
        install_user(extensions, Arc::new(user));
    }
}

// 不知道具体用户类型的消费者也必须使用本次请求守卫选中的身份。
#[derive(Clone)]
struct RequestIdentity {
    model: TypeId,
    user_type: &'static str,
    id: Option<serde_json::Value>,
    password: Option<crate::hash::PasswordHash>,
}

fn install_user<U: Authenticatable>(extensions: &mut http::Extensions, user: Arc<U>) {
    extensions.insert(RequestIdentity {
        model: TypeId::of::<U>(),
        user_type: std::any::type_name::<U>(),
        id: serde_json::to_value(user.auth_id()).ok(),
        password: user.auth_password().cloned(),
    });
    extensions.insert(RequestUser(user));
}

fn identifier_column(model: TypeId, fallback: &str) -> AuthResult<String> {
    use super::configuration::SessionConfigured;

    if let Some(container) = current_container()
        && container.bound::<SessionConfigured>()
    {
        let session = container.make::<SessionConfigured>()?;
        if session.user_type == model {
            return Ok(session.id_column.to_owned());
        }
    }
    Ok(fallback.to_owned())
}

#[derive(Clone, Default)]
pub(super) struct TestActors(HashMap<TypeId, Arc<dyn Any + Send + Sync>>);

impl TestActors {
    pub(super) fn session_user<U: Send + Sync + 'static>(&self) -> Option<Arc<U>> {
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
    install_user(extensions, user.clone());
    extensions
        .get_or_insert_default::<TestActors>()
        .0
        .insert(TypeId::of::<U>(), user);
}

/// 读取当前请求的 JSON 用户标识和主键列，请求守卫优先于会话守卫。
pub async fn user_id(request: &mut Request) -> AuthResult<Option<(serde_json::Value, String)>> {
    if let Some(identity) = request.request_guard_identity()? {
        return Ok(Some(identity));
    }
    let Some(user) = request.user(None).await? else {
        return Ok(None);
    };
    let id =
        serde_json::to_value(user.get_auth_identifier()).map_err(|_| AuthError::InvalidIdentity)?;
    let model = user.wrapped_auth_user().unwrap_or(user.as_ref()).type_id();
    let column = identifier_column(model, user.get_auth_identifier_name())?;
    Ok(Some((id, column)))
}

#[doc(hidden)]
pub async fn __authenticated(request: &mut Request) -> crate::Result<bool> {
    if request.authenticated().await? {
        Ok(true)
    } else {
        Err(super::unauthenticated())
    }
}

pub(crate) struct ResolvedIdentity {
    pub(crate) key: String,
    pub(crate) user: Option<Arc<dyn crate::contracts::auth::Authenticatable>>,
}

impl Request {
    /// 请求守卫优先，其次查询当前选中的认证守卫。
    pub async fn authenticated(&mut self) -> AuthResult<bool> {
        Ok(self.resolve_identity().await?.is_some())
    }

    // 两种限流入口共用类型和 JSON 标识。仅动态用户提供额外的限流属性。
    pub(crate) async fn resolve_identity(&mut self) -> AuthResult<Option<ResolvedIdentity>> {
        if let Some(identity) = self.extensions().get::<RequestIdentity>() {
            let id = identity.id.as_ref().ok_or(AuthError::InvalidIdentity)?;
            return Ok(Some(ResolvedIdentity {
                key: format!("{}:{id}", identity.user_type),
                user: None,
            }));
        }
        let Some(user) = self.user(None).await? else {
            return Ok(None);
        };
        let id = serde_json::to_value(user.get_auth_identifier())
            .map_err(|_| AuthError::InvalidIdentity)?;
        Ok(Some(ResolvedIdentity {
            key: format!("{}:{id}", user.auth_model_type()),
            user: Some(user),
        }))
    }

    fn request_guard_identity(&self) -> AuthResult<Option<(serde_json::Value, String)>> {
        let Some(identity) = self.extensions().get::<RequestIdentity>() else {
            return Ok(None);
        };
        let id = identity.id.as_ref().ok_or(AuthError::InvalidIdentity)?;
        // 只有与会话模型一致的身份才能沿用该模型的自定义主键列。
        let column = identifier_column(identity.model, "id")?;
        Ok(Some((id.clone(), column)))
    }

    pub(crate) async fn check_request_guard_password(&mut self, password: &str) -> Option<bool> {
        let identity = self.extensions().get::<RequestIdentity>()?;
        Some(match &identity.password {
            Some(hash) => crate::hash::check(password, hash).await,
            None => false,
        })
    }

    pub(super) fn request_guard_user<U: Clone + Send + Sync + 'static>(&self) -> Option<&U> {
        self.extensions()
            .get::<RequestUser<U>>()
            .map(|user| user.0.as_ref())
    }

    pub(super) fn clear_request_guard_user<U: Clone + Send + Sync + 'static>(&mut self) {
        let extensions = self.extensions_mut();
        extensions.remove::<RequestUser<U>>();
        if extensions
            .get::<RequestIdentity>()
            .is_some_and(|identity| identity.model == TypeId::of::<U>())
        {
            extensions.remove::<RequestIdentity>();
        }
        if let Some(actors) = extensions.get_mut::<TestActors>() {
            actors.0.remove(&TypeId::of::<U>());
        }
    }
}

impl<G: RequestGuard> Middleware for AuthenticateVia<G> {
    fn priority_fallback(&self) -> Option<TypeId> {
        Some(TypeId::of::<super::middleware::Authenticate>())
    }

    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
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
                RequestUser::insert(request.extensions_mut(), user);
            }
            Ok(next.run(request).await)
        })
    }
}
