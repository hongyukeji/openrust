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

pub(super) fn id_column<U: LegacyUser>(request: &Request) -> Option<String> {
    let user = request.extensions().get::<RequestUser<U>>()?;
    Some(user.0.get_auth_identifier_name().to_owned())
}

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
    install_user(extensions, user.clone());
    extensions
        .get_or_insert_default::<TestActors>()
        .0
        .insert(TypeId::of::<U>(), user);
}

impl Request {
    /// 请求守卫优先，其次查询当前选中的认证守卫。
    pub async fn authenticated(&mut self) -> AuthResult<bool> {
        if self.extensions().get::<RequestIdentity>().is_some() {
            return Ok(true);
        }
        Ok(self.user(None).await?.is_some())
    }

    pub(crate) fn request_guard_key(&self) -> AuthResult<Option<String>> {
        let Some(identity) = self.extensions().get::<RequestIdentity>() else {
            return Ok(None);
        };
        let id = identity.id.as_ref().ok_or(AuthError::InvalidIdentity)?;
        Ok(Some(format!("{}:{id}", identity.user_type)))
    }

    pub(crate) fn request_guard_exclusion(&self) -> AuthResult<Option<(String, String)>> {
        use super::configuration::SessionConfigured;

        let Some(identity) = self.extensions().get::<RequestIdentity>() else {
            return Ok(None);
        };
        let id = match identity.id.as_ref() {
            Some(serde_json::Value::String(id)) => id.clone(),
            Some(serde_json::Value::Number(id)) => id.to_string(),
            _ => return Err(AuthError::InvalidIdentity),
        };
        // 只有与会话模型一致的身份才能沿用该模型的自定义主键列。
        let mut column = "id".to_owned();
        if let Some(container) = current_container()
            && container.bound::<SessionConfigured>()
        {
            let session = container.make::<SessionConfigured>()?;
            if session.user_type == identity.model {
                column = (session.request_id_column)(self).ok_or(AuthError::InvalidIdentity)?;
            }
        }
        Ok(Some((column, id)))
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

    pub(super) fn clear_request_guard_user<U: LegacyUser + Clone>(&mut self) {
        let extensions = self.extensions_mut();
        extensions.remove::<RequestUser<U>>();
        if extensions.get::<RequestIdentity>().is_some_and(|identity| identity.model == TypeId::of::<U>()) {
            extensions.remove::<RequestIdentity>();
        }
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
                install_user(request.extensions_mut(), Arc::new(user));
            }
            Ok(next.run(request).await)
        })
    }
}
