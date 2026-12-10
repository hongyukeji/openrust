use crate::auth::{AuthError, AuthFuture, AuthIdentifier, AuthResult, Credentials};

use super::{Authenticatable, UserModels};

/// Loads users, verifies credentials, and persists credential changes.
pub trait UserProvider: Send + Sync {
    /// Compiled model identity corresponding to an Eloquent provider's getModel.
    fn get_model(&self) -> Option<std::any::TypeId> {
        None
    }

    /// 批量读取模型主键。返回 `None` 表示 Provider 不提供模型查询。
    fn retrieve_by_model_keys<'a>(
        &'a self,
        _keys: &'a [AuthIdentifier],
    ) -> AuthFuture<'a, AuthResult<Option<UserModels>>> {
        Box::pin(async { Ok(None) })
    }

    fn retrieve_by_id<'a>(
        &'a self,
        id: &'a AuthIdentifier,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>>;

    fn retrieve_by_token<'a>(
        &'a self,
        id: &'a AuthIdentifier,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>>;

    fn retrieve_by_api_token<'a>(
        &'a self,
        _column: &'a str,
        _token: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async { Ok(None) })
    }

    fn update_remember_token<'a>(
        &'a self,
        user: &'a mut dyn Authenticatable,
        token: &'a str,
    ) -> AuthFuture<'a, AuthResult<()>>;

    fn retrieve_by_credentials<'a>(
        &'a self,
        credentials: &'a Credentials,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>>;

    /// 该提供器额外接受的密码重置邮箱字段。
    fn password_reset_email_field(&self) -> Option<&'static str> {
        None
    }

    fn find_by_email<'a>(
        &'a self,
        email: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async move {
            let credentials = Credentials::new([("email", email.into())], "");
            self.retrieve_by_credentials(&credentials).await
        })
    }

    fn validate_credentials<'a>(
        &'a self,
        user: &'a dyn Authenticatable,
        credentials: &'a Credentials,
    ) -> AuthFuture<'a, AuthResult<bool>>;

    fn rehash_password_if_required<'a>(
        &'a self,
        user: &'a mut dyn Authenticatable,
        credentials: &'a Credentials,
        force: bool,
    ) -> AuthFuture<'a, AuthResult<()>>;

    /// 按当前凭据条件更新密码哈希，并从写入源返回刷新后的用户。
    fn update_password_hash<'a>(
        &'a self,
        _user: &'a dyn Authenticatable,
        _hash: &'a str,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async { Err(AuthError::Configuration("用户提供器未实现密码更新")) })
    }

    /// 按当前邮箱条件写入验证状态，并返回持久化后的用户。
    fn verify_email<'a>(
        &'a self,
        _user: &'a dyn Authenticatable,
    ) -> AuthFuture<'a, AuthResult<Option<Box<dyn Authenticatable>>>> {
        Box::pin(async {
            Err(AuthError::Configuration("用户提供器未实现邮箱验证写入"))
        })
    }
}
