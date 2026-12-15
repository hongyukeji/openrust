use std::{any::Any, ops::Deref};

use crate::{
    contracts::auth::Authenticatable,
    http::{HttpError, Request, RequestPartsGuard, native_rejection},
    support::facades::RequestHandle,
};

use super::{AuthError, AuthResult, EmailVerification, MustVerifyEmail, Passwords, guard::Auth};

/// 通过当前请求的守卫提取登录用户。访客走应用的未认证响应。
#[derive(Clone, Debug)]
pub struct Authenticated<U>(pub U);

impl<'a, U> crate::mail::Recipients for &'a Authenticated<U>
where
    &'a U: Into<crate::mail::Address>,
{
    fn into_addresses(self) -> Vec<crate::mail::Address> {
        vec![(&self.0).into()]
    }
}

impl<U> Deref for Authenticated<U> {
    type Target = U;

    fn deref(&self) -> &U {
        &self.0
    }
}

impl<U: Clone + Send + Sync + 'static> Authenticated<U> {
    async fn extract(request: &mut Request) -> Result<Self, HttpError> {
        request
            .user_as::<U>(None)
            .await?
            .map(Self)
            .ok_or(HttpError::Unauthenticated)
    }

    pub(crate) async fn resolve() -> Result<Self, HttpError> {
        RequestHandle::for_current_request()?
            .with_async(|request| Box::pin(Self::extract(request)))
            .await
    }
}

impl<S: Send + Sync, U: Clone + Send + Sync + 'static> axum::extract::FromRequestParts<S>
    for Authenticated<U>
{
    type Rejection = axum::response::Response;

    async fn from_request_parts(
        parts: &mut ::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        Self::extract(RequestPartsGuard::new(parts).request())
            .await
            .map_err(native_rejection)
    }
}

async fn extract_dependency<T: crate::routing::RouteDependency>(
    parts: &mut ::http::request::Parts,
) -> Result<T, HttpError> {
    let mut guard = RequestPartsGuard::new(parts);
    T::resolve(guard.request()).await
}

impl<S: Send + Sync, U: Clone + Send + Sync + 'static> axum::extract::FromRequestParts<S>
    for Auth<U>
{
    type Rejection = axum::response::Response;

    async fn from_request_parts(
        parts: &mut ::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        extract_dependency(parts).await.map_err(native_rejection)
    }
}

impl<S: Send + Sync, U: MustVerifyEmail> axum::extract::FromRequestParts<S>
    for EmailVerification<U>
{
    type Rejection = axum::response::Response;

    async fn from_request_parts(
        parts: &mut ::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        extract_dependency(parts).await.map_err(native_rejection)
    }
}

impl<S: Send + Sync, U: super::Authenticatable> axum::extract::FromRequestParts<S>
    for Passwords<U>
{
    type Rejection = axum::response::Response;

    async fn from_request_parts(
        parts: &mut ::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        extract_dependency(parts).await.map_err(native_rejection)
    }
}

impl Request {
    /// 以具体模型类型读取当前守卫的身份。仅访客返回 `None`。
    pub async fn user_as<U: Clone + Send + Sync + 'static>(
        &mut self,
        guard: Option<&str>,
    ) -> AuthResult<Option<U>> {
        if guard.is_none()
            && let Some(user) = self.request_guard_user::<U>()
        {
            return Ok(Some(user.clone()));
        }
        self.user(guard)
            .await?
            .map(|user| typed_user(user.as_ref()).cloned())
            .transpose()
    }
}

pub(super) fn typed_user<U: Any>(user: &dyn Authenticatable) -> AuthResult<&U> {
    let erased = user.wrapped_auth_user().unwrap_or(user);
    erased.downcast_ref::<U>().ok_or_else(|| {
        AuthError::backend(std::io::Error::other(format!(
            "认证守卫返回的用户类型与声明的 `{}` 不匹配",
            std::any::type_name::<U>()
        )))
    })
}
