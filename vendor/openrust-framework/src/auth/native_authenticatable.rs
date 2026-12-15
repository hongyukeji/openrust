use serde::{Serialize, de::DeserializeOwned};

use super::{AuthIdentifier, AuthResult};
use crate::contracts::auth::Authenticatable as LegacyUser;
use crate::hash::PasswordHash;

/// 将用户标识转为链接或缓存键中的文本，字符串不附加 JSON 引号。
pub fn id_string<Id: Serialize>(id: &Id) -> crate::Result<String> {
    Ok(match serde_json::to_value(id)? {
        serde_json::Value::String(text) => text,
        value => value.to_string(),
    })
}

/// 用户的类型化身份及凭据。
pub trait Authenticatable: Clone + Send + Sync + 'static {
    type Id: Serialize + DeserializeOwned + PartialEq + Send + Sync + 'static;

    const LOGIN_FIELD: &'static str = "email";

    #[doc(hidden)]
    const RESET_EMAIL_FIELD: Option<&'static str> = Some("email");

    fn auth_id(&self) -> Self::Id;
    fn auth_password(&self) -> Option<&PasswordHash>;
    fn remember_token(&self) -> Option<&str>;

    #[doc(hidden)]
    fn __session_user(self) -> AuthResult<Box<dyn LegacyUser>> {
        let id = serde_json::from_value(serde_json::to_value(self.auth_id())?)?;
        Ok(Box::new(SessionUser {
            id,
            token: self.remember_token().map(str::to_owned),
            user: self,
        }))
    }
}

// 原生用户没有令牌写入方法；守卫单独保存本次请求内轮换后的值。
struct SessionUser<U> {
    user: U,
    id: AuthIdentifier,
    token: Option<String>,
}

impl<U: Authenticatable> LegacyUser for SessionUser<U> {
    fn wrapped_auth_user(&self) -> Option<&dyn std::any::Any> {
        Some(&self.user)
    }

    fn auth_model_type(&self) -> &'static str {
        std::any::type_name::<U>()
    }

    fn get_auth_identifier_name(&self) -> &str {
        "id"
    }

    fn get_auth_identifier(&self) -> AuthIdentifier {
        self.id.clone()
    }

    fn get_auth_password_name(&self) -> &str {
        "password"
    }

    fn get_auth_password(&self) -> Option<&str> {
        self.user.auth_password().map(PasswordHash::as_str)
    }

    fn get_remember_token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    fn set_remember_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    fn get_remember_token_name(&self) -> &str {
        "remember_token"
    }
}
