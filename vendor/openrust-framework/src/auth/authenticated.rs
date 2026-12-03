use std::{any::Any, ops::Deref};

use crate::{
    contracts::auth::Authenticatable,
    http::{HttpError, Request},
    support::facades::RequestHandle,
};

use super::{AuthError, AuthResult};

/// 通过当前请求的守卫提取登录用户。访客走应用的未认证响应。
#[derive(Clone, Debug)]
pub struct Authenticated<U>(pub U);

impl<U> Deref for Authenticated<U> {
    type Target = U;

    fn deref(&self) -> &U {
        &self.0
    }
}

impl<U: Authenticatable + Clone> Authenticated<U> {
    pub(crate) async fn resolve() -> Result<Self, HttpError> {
        RequestHandle::for_current_request()?
            .with_async(|request| {
                Box::pin(async move {
                    request
                        .user_as::<U>(None)
                        .await?
                        .map(Self)
                        .ok_or(HttpError::Unauthenticated)
                })
            })
            .await
    }
}

impl Request {
    /// 以具体模型类型读取当前守卫的身份。仅访客返回 `None`。
    pub async fn user_as<U: Authenticatable + Clone>(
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

pub(super) fn typed_user<U: Authenticatable>(user: &dyn Authenticatable) -> AuthResult<&U> {
    let erased: &dyn Any = user;
    erased.downcast_ref::<U>().ok_or_else(|| {
        AuthError::backend(std::io::Error::other(format!(
            "认证守卫返回的用户类型与声明的 `{}` 不匹配",
            std::any::type_name::<U>()
        )))
    })
}
