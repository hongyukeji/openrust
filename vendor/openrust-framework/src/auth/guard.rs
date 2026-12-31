//! 当前请求的类型化认证操作。

use std::{any::TypeId, future::IntoFuture, marker::PhantomData, sync::Arc};

use crate::{
    contracts::{
        auth::{Authenticatable, Guard as _, StatefulGuard as _},
        container::Container as _,
    },
    database::Value,
    hashing::{HashOptions, Password},
    http::{HttpError, Request},
    support::facades::{Hash, Lang, RequestHandle, current_container},
    validation::InvalidInput,
};

use super::{
    Ability, Auth as Facade, AuthError, AuthFuture, AuthIdentifier, AuthResult, Credentials,
    SessionGuard, authenticated::typed_user, configuration::SessionConfigured,
};

pub use super::native_request_guard::{AuthenticateVia, RequestGuard, RequestUser};

type ProviderFactory<U> = fn(
    Arc<crate::container::Container>,
) -> AuthFuture<'static, crate::Result<Arc<dyn super::Provider<U>>>>;

/// 原生会话守卫的提供器定义。
pub struct Definition<U: super::Authenticatable> {
    #[doc(hidden)]
    pub provider: ProviderFactory<U>,
}

impl<U: super::Authenticatable> std::fmt::Debug for Definition<U> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Definition").finish_non_exhaustive()
    }
}

/// 同一请求内，所有模型共享受作用域约束的请求句柄，不缓存身份快照。
#[derive(Clone, Default)]
pub struct AuthCache(Arc<std::sync::OnceLock<Arc<RequestHandle>>>);

impl std::fmt::Debug for AuthCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthCache").finish_non_exhaustive()
    }
}

impl AuthCache {
    pub(crate) fn same_request(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(super) fn request_for_parts(
        parts: &http::request::Parts,
    ) -> Result<(Arc<crate::container::Container>, Arc<RequestHandle>), HttpError> {
        let cache = parts
            .extensions
            .get::<Self>()
            .filter(|cache| crate::http::request_context::owns_auth_cache(cache))
            .ok_or(AuthError::Configuration("认证请求部件不属于当前请求"))?;
        let container = current_container().ok_or(AuthError::Configuration("缺少请求容器"))?;
        let identity = crate::http::request_context::identity(&container)
            .ok_or(AuthError::Configuration("缺少请求作用域"))?;
        let request = cache
            .0
            .get_or_init(|| Arc::new(RequestHandle::scoped(identity)))
            .clone();
        Ok((container, request))
    }
}

/// 异步路由处理器的认证参数，复用当前请求的守卫和会话。
#[derive(Clone)]
pub struct Auth<U> {
    request: Arc<RequestHandle>,
    user: PhantomData<fn() -> U>,
}

impl<U> std::fmt::Debug for Auth<U> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Auth").finish_non_exhaustive()
    }
}

impl<U: Clone + Send + Sync + 'static> Auth<U> {
    #[doc(hidden)]
    pub async fn of(parts: &http::request::Parts) -> Result<Self, HttpError> {
        let (container, request) = AuthCache::request_for_parts(parts)?;
        if container.bound::<SessionConfigured>() {
            let session = container.make::<SessionConfigured>()?;
            let preset = parts.extensions.get::<RequestUser<U>>().is_some();
            if session.user_type != TypeId::of::<U>() {
                if !preset {
                    return Err(AuthError::Configuration("该用户类型未配置会话守卫").into());
                }
            } else if crate::http::request_context::session_cache(&container).is_some() {
                (session.prepare)(container).await?;
            } else if !preset {
                return Err(AuthError::Configuration(
                    "当前路由没有会话，请配置请求守卫或使用 web 路由组",
                )
                .into());
            }
        }
        Ok(Self {
            request,
            user: PhantomData,
        })
    }

    pub(crate) fn current() -> Result<Self, HttpError> {
        Ok(Self {
            request: RequestHandle::for_current_request()?,
            user: PhantomData,
        })
    }

    pub async fn user(&self) -> Result<Option<U>, HttpError> {
        self.read(|user| user.cloned()).await
    }

    /// 保留模型声明的标识类型，不经过会话存储格式转换。
    pub async fn id(&self) -> Result<Option<U::Id>, HttpError>
    where
        U: super::Authenticatable,
    {
        self.read(|user| user.map(super::Authenticatable::auth_id))
            .await
    }

    /// 读取动态守卫使用的通用标识。
    pub async fn identifier(&self) -> Result<Option<AuthIdentifier>, HttpError>
    where
        U: Authenticatable,
    {
        self.read(|user| user.map(Authenticatable::get_auth_identifier))
            .await
    }

    pub async fn check(&self) -> Result<bool, HttpError> {
        self.read(|user| user.is_some()).await
    }

    /// 使用当前身份执行类型化策略；接受可选用户的策略也可以允许访客。
    pub async fn can<Args: Send, Mode>(
        &self,
        ability: impl Ability<U, Args, Mode>,
        args: Args,
    ) -> Result<bool, HttpError> {
        Ok(ability
            .check(self.user().await?.as_ref(), args)
            .await?
            .allowed())
    }

    /// 执行类型化策略并保留拒绝状态和文案。
    pub async fn authorize<Args: Send, Mode>(
        &self,
        ability: impl Ability<U, Args, Mode>,
        args: Args,
    ) -> Result<(), HttpError> {
        ability
            .check(self.user().await?.as_ref(), args)
            .await?
            .authorize()
    }

    /// 验证当前用户的密码。访客和无密码用户返回 false。
    pub async fn check_password(&self, password: &Password) -> Result<bool, HttpError>
    where
        U: super::Authenticatable,
    {
        let hash = self
            .read(|user| {
                user.and_then(super::Authenticatable::auth_password)
                    .cloned()
            })
            .await?;
        let Some(hash) = hash else {
            return Ok(false);
        };
        Ok(crate::hash::check(password, &hash).await)
    }
}

impl<U: Authenticatable + Clone> Auth<U> {
    /// 从动态认证契约读取密码哈希，保留哈希驱动的错误。
    pub async fn check_legacy_password(&self, password: &Password) -> Result<bool, HttpError> {
        let Some(hash) = self
            .read(|user| {
                user.and_then(Authenticatable::get_auth_password)
                    .map(str::to_owned)
            })
            .await?
        else {
            return Ok(false);
        };
        Ok(Hash::check(password, &hash, &HashOptions::default())
            .await
            .map_err(AuthError::backend)?)
    }
}

impl<U: super::Authenticatable> Auth<U> {
    /// 更新当前用户的密码，并为当前设备更新会话凭据。
    pub async fn update_password(&self, password: &Password) -> Result<(), HttpError> {
        let password = password.clone();
        self.request
            .with_async(move |request| {
                Box::pin(async move {
                    session_for::<U>(request)?
                        .update_password::<U>(&password)
                        .await?;
                    request.clear_request_guard_user::<U>();
                    Ok(())
                })
            })
            .await
    }
}

impl<U: Clone + Send + Sync + 'static> Auth<U> {
    async fn read<T: 'static>(&self, read: fn(Option<&U>) -> T) -> Result<T, HttpError> {
        self.request
            .with_async(move |request| {
                Box::pin(async move {
                    if let Some(user) = request.request_guard_user::<U>() {
                        return Ok(read(Some(user)));
                    }
                    let user = request.user(None).await?;
                    Ok(read(user.as_deref().map(typed_user).transpose()?))
                })
            })
            .await
    }
}

impl<U: super::Authenticatable> Auth<U> {
    /// 验证凭据并返回用户，保留当前登录状态。
    pub async fn validate(&self, login: &str, password: &Password) -> Result<Option<U>, HttpError> {
        self.validate_credentials(credentials(U::LOGIN_FIELD, login, password))
            .await
    }

    pub fn attempt<'a>(&'a self, login: &str, password: &Password) -> PendingAttempt<'a, U> {
        self.pending_attempt(U::LOGIN_FIELD, login, password)
    }

    pub fn login<'a>(&'a self, user: &'a U) -> PendingLogin<'a, U> {
        PendingLogin {
            auth: self,
            user,
            convert: U::__session_user,
            remember: false,
        }
    }
}

impl<U: Authenticatable + Clone> Auth<U> {
    pub async fn validate_legacy(
        &self,
        login: &str,
        password: &Password,
    ) -> Result<Option<U>, HttpError> {
        self.validate_credentials(credentials(U::username_field(), login, password))
            .await
    }

    pub fn attempt_legacy(&self, login: &str, password: &Password) -> PendingAttempt<'_, U> {
        self.pending_attempt(U::username_field(), login, password)
    }

    pub fn login_legacy<'a>(&'a self, user: &'a U) -> PendingLogin<'a, U> {
        PendingLogin {
            auth: self,
            user,
            convert: |user| Ok(Box::new(user)),
            remember: false,
        }
    }
}

impl<U: Clone + Send + Sync + 'static> Auth<U> {
    async fn validate_credentials(&self, credentials: Credentials) -> Result<Option<U>, HttpError> {
        self.request
            .with_async(move |request| {
                Box::pin(async move {
                    Ok(session_for::<U>(request)?
                        .validate_user::<U>(&credentials)
                        .await?)
                })
            })
            .await
    }

    fn pending_attempt(
        &self,
        field: &'static str,
        login: &str,
        password: &Password,
    ) -> PendingAttempt<'_, U> {
        PendingAttempt {
            auth: self,
            credentials: credentials(field, login, password),
            field,
            remember: false,
        }
    }

    pub async fn logout(&self) -> Result<(), HttpError> {
        self.request
            .with_async(|request| {
                Box::pin(async {
                    session_for::<U>(request)?.logout_and_invalidate().await?;
                    request.clear_request_guard_user::<U>();
                    Ok(())
                })
            })
            .await
    }
}

/// 带可选记住登录策略的凭据登录。
#[must_use = "需要等待凭据验证和登录完成"]
pub struct PendingAttempt<'a, U> {
    auth: &'a Auth<U>,
    credentials: Credentials,
    field: &'static str,
    remember: bool,
}

impl<U> std::fmt::Debug for PendingAttempt<'_, U> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingAttempt")
            .field("remember", &self.remember)
            .finish_non_exhaustive()
    }
}

impl<U> PendingAttempt<'_, U> {
    pub fn remember(mut self, remember: bool) -> Self {
        self.remember = remember;
        self
    }
}

impl<'a, U: Clone + Send + Sync + 'static> IntoFuture for PendingAttempt<'a, U> {
    type Output = Result<U, HttpError>;
    type IntoFuture = AuthFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            auth,
            credentials,
            field,
            remember,
        } = self;
        Box::pin(async move {
            auth.request
                .with_async(move |request| {
                    Box::pin(async move {
                        let mut guard = session_for::<U>(request)?;
                        let Some(user) = guard
                            .login_candidate(
                                &credentials,
                                remember,
                                Some(|user| typed_user::<U>(user).map(|_| ())),
                            )
                            .await?
                        else {
                            let message = Lang::get("auth.failed", &Default::default(), None)
                                .ok()
                                .filter(|message| message != "auth.failed")
                                .unwrap_or_else(|| "登录凭据与记录不符。".into());
                            return Err(InvalidInput::new().with(field, message).into());
                        };
                        guard.login(user, remember).await?;
                        let current = guard.user().await?.ok_or(AuthError::InvalidIdentity)?;
                        let current = typed_user::<U>(current)?.clone();
                        request.clear_request_guard_user::<U>();
                        Ok(current)
                    })
                })
                .await
        })
    }
}

/// 使用调用方已取得的用户登录，可选择写入记住登录 Cookie。
#[must_use = "需要等待登录完成"]
pub struct PendingLogin<'a, U> {
    auth: &'a Auth<U>,
    user: &'a U,
    convert: fn(U) -> AuthResult<Box<dyn Authenticatable>>,
    remember: bool,
}

impl<U> std::fmt::Debug for PendingLogin<'_, U> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PendingLogin")
            .field("remember", &self.remember)
            .finish_non_exhaustive()
    }
}

impl<U> PendingLogin<'_, U> {
    pub fn remember(mut self, remember: bool) -> Self {
        self.remember = remember;
        self
    }
}

impl<'a, U: Clone + Send + Sync + 'static> IntoFuture for PendingLogin<'a, U> {
    type Output = Result<(), HttpError>;
    type IntoFuture = AuthFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let user = (self.convert)(self.user.clone());
        let remember = self.remember;
        Box::pin(async move {
            self.auth
                .request
                .with_async(move |request| {
                    Box::pin(async move {
                        session_for::<U>(request)?.login(user?, remember).await?;
                        request.clear_request_guard_user::<U>();
                        Ok(())
                    })
                })
                .await
        })
    }
}

pub(super) fn session_for<U: Clone + Send + Sync + 'static>(
    request: &mut Request,
) -> Result<SessionGuard<'_>, HttpError> {
    let owner = current_container().ok_or(AuthError::Configuration("认证需要应用容器"))?;
    let configured = owner.bound::<SessionConfigured>();
    if configured && owner.make::<SessionConfigured>()?.user_type != TypeId::of::<U>() {
        return Err(AuthError::Configuration("用户类型与会话守卫不匹配").into());
    }
    if request.request_guard_user::<U>().is_some() && (!request.has_session() || !configured) {
        return Err(AuthError::Configuration("当前无状态身份没有匹配的会话守卫").into());
    }
    Ok(Facade::session_guard(request, configured.then_some("web"))?)
}

fn credentials(field: &'static str, login: &str, password: &Password) -> Credentials {
    Credentials::new([(field, Value::from(login))], password.as_str())
}
