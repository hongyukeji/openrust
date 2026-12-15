use std::any::Any;

use crate::{
    auth::{AuthIdentifier, AuthResult},
    database::Value,
};

/// Identity and credential fields exposed by an authenticatable user.
pub trait Authenticatable: Any + Send + Sync {
    #[doc(hidden)]
    fn wrapped_auth_user(&self) -> Option<&dyn Any> {
        None
    }

    #[doc(hidden)]
    fn auth_model_type(&self) -> &'static str {
        std::any::type_name::<Self>()
    }

    /// 类型化登录表单提交的身份字段，默认使用邮箱。
    fn username_field() -> &'static str
    where
        Self: Sized,
    {
        "email"
    }

    /// 登录表单字段对应的存储列。
    fn username_column() -> &'static str
    where
        Self: Sized,
    {
        Self::username_field()
    }

    /// 编译时已知的密码重置邮箱字段。
    fn password_reset_email_field() -> Option<&'static str>
    where
        Self: Sized,
    {
        Some("email")
    }

    fn get_auth_identifier_name(&self) -> &str;
    fn get_auth_identifier(&self) -> AuthIdentifier;
    fn get_auth_password_name(&self) -> &str;
    fn get_auth_password(&self) -> Option<&str>;
    fn get_remember_token(&self) -> Option<&str>;
    fn set_remember_token(&mut self, token: Option<String>);
    fn get_remember_token_name(&self) -> &str;

    /// Reads a named attribute used by authentication-aware middleware.
    fn get_auth_attribute(&self, _name: &str) -> AuthResult<Option<Value>> {
        Ok(None)
    }

    fn as_password_reset(&self) -> Option<&dyn super::CanResetPassword> {
        None
    }
    fn as_password_reset_mut(&mut self) -> Option<&mut dyn super::CanResetPassword> {
        None
    }

    fn as_email_verification(&self) -> Option<&dyn super::MustVerifyEmail> {
        None
    }
}
