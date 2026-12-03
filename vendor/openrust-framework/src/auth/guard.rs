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
    Ability, Auth as Facade, AuthError, AuthFuture, AuthIdentifier, Credentials, SessionGuard,
    authenticated::typed_user, configuration::SessionConfigured,
};

pub use super::native_request_guard::{AuthenticateVia, RequestGuard};

/// 异步路由处理器的认证参数，复用当前请求的守卫和会话。
pub struct Auth<U> {
    request: Arc<RequestHandle>,
    user: PhantomData<fn() -> U>,
}

impl<U: Authenticatable + Clone> Auth<U> {
    pub(crate) fn current() -> Result<Self, HttpError> {
        Ok(Self {
            request: RequestHandle::for_current_request()?,
            user: PhantomData,
        })
    }

    pub async fn user(&self) -> Result<Option<U>, HttpError> {
        self.read(|user| user.cloned()).await
    }

    pub async fn id(&self) -> Result<Option<AuthIdentifier>, HttpError> {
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
    pub async fn check_password(&self, password: &Password) -> Result<bool, HttpError> {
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

    /// 验证凭据并返回用户，保留当前登录状态。
    pub async fn validate(&self, login: &str, password: &Password) -> Result<Option<U>, HttpError> {
        let credentials = credentials::<U>(login, password);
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

    pub fn attempt<'a>(&'a self, login: &str, password: &Password) -> PendingAttempt<'a, U> {
        PendingAttempt {
            auth: self,
            credentials: credentials::<U>(login, password),
            remember: false,
        }
    }

    pub fn login<'a>(&'a self, user: &'a U) -> PendingLogin<'a, U> {
        PendingLogin {
            auth: self,
            user,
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
    remember: bool,
}

impl<U> PendingAttempt<'_, U> {
    pub fn remember(mut self, remember: bool) -> Self {
        self.remember = remember;
        self
    }
}

impl<'a, U: Authenticatable + Clone> IntoFuture for PendingAttempt<'a, U> {
    type Output = Result<U, HttpError>;
    type IntoFuture = AuthFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            auth,
            credentials,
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
                            return Err(InvalidInput::new()
                                .with(U::username_field(), message)
                                .into());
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
    remember: bool,
}

impl<U> PendingLogin<'_, U> {
    pub fn remember(mut self, remember: bool) -> Self {
        self.remember = remember;
        self
    }
}

impl<'a, U: Authenticatable + Clone> IntoFuture for PendingLogin<'a, U> {
    type Output = Result<(), HttpError>;
    type IntoFuture = AuthFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let user = self.user.clone();
        let remember = self.remember;
        Box::pin(async move {
            self.auth
                .request
                .with_async(move |request| {
                    Box::pin(async move {
                        session_for::<U>(request)?
                            .login(Box::new(user), remember)
                            .await?;
                        request.clear_request_guard_user::<U>();
                        Ok(())
                    })
                })
                .await
        })
    }
}

pub(super) fn session_for<U: Authenticatable + Clone>(
    request: &mut Request,
) -> Result<SessionGuard<'_>, HttpError> {
    if request.request_guard_user::<U>().is_some() {
        let owner = current_container().ok_or(AuthError::Configuration("认证需要应用容器"))?;
        if !request.has_session()
            || !owner.bound::<SessionConfigured>()
            || owner.make::<SessionConfigured>()?.user_type != TypeId::of::<U>()
        {
            return Err(AuthError::Configuration("当前无状态身份没有匹配的会话守卫").into());
        }
        return Ok(Facade::session_guard(request, Some("web"))?);
    }
    Ok(Facade::session_guard(request, None)?)
}

fn credentials<U: Authenticatable>(login: &str, password: &Password) -> Credentials {
    Credentials::new(
        [(U::username_field(), Value::from(login))],
        password.as_str(),
    )
}
