use serde::{Serialize, de::DeserializeOwned};

use crate::hash::PasswordHash;

/// 用户的类型化身份及凭据。
pub trait Authenticatable: Clone + Send + Sync + 'static {
    type Id: Serialize + DeserializeOwned + PartialEq + Send + Sync + 'static;

    const LOGIN_FIELD: &'static str = "email";

    fn auth_id(&self) -> Self::Id;
    fn auth_password(&self) -> Option<&PasswordHash>;
    fn remember_token(&self) -> Option<&str>;
}
