//! 应用第三方登录。

pub(super) mod drivers;
mod fake;
mod flow;
mod oidc;

pub use drivers::{Driver, Drivers, Profile, Tokens};
pub(super) use fake::register as register_fakes;
pub use fake::{FakeUser, SocialFake, fake};
pub use flow::{Error, PendingRedirect, provider, redirect, user};

use std::{borrow::Cow, fmt};

use serde::{Deserialize, Serialize};

use crate::database::{
    DatabaseResult, JsonElement, QueryDecode, QueryParameter, QueryValue, Value,
};

/// 第三方登录供应商名称，可从路由参数提取并以文本列保存。
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Provider(Cow<'static, str>);

impl Provider {
    pub const GOOGLE: Self = Self(Cow::Borrowed("google"));
    pub const GITHUB: Self = Self(Cow::Borrowed("github"));
    pub const MICROSOFT: Self = Self(Cow::Borrowed("microsoft"));

    pub fn new(name: impl Into<Cow<'static, str>>) -> Self {
        Self(name.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&'static str> for Provider {
    fn from(name: &'static str) -> Self {
        Self::new(name)
    }
}

impl From<String> for Provider {
    fn from(name: String) -> Self {
        Self::new(name)
    }
}

impl From<&Provider> for Provider {
    fn from(provider: &Provider) -> Self {
        provider.clone()
    }
}

impl PartialEq<str> for Provider {
    fn eq(&self, name: &str) -> bool {
        self.as_str() == name
    }
}

impl PartialEq<&str> for Provider {
    fn eq(&self, name: &&str) -> bool {
        self.as_str() == *name
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl From<Provider> for Value {
    fn from(provider: Provider) -> Self {
        Self::Text(provider.0.into_owned())
    }
}

impl From<&Provider> for Value {
    fn from(provider: &Provider) -> Self {
        Self::from(provider.as_str())
    }
}

impl From<&&Provider> for Value {
    fn from(provider: &&Provider) -> Self {
        Self::from(*provider)
    }
}

impl QueryParameter for Provider {
    fn query_value(&self) -> QueryValue<'_> {
        self.as_str().query_value()
    }

    fn null_query_value() -> QueryValue<'static> {
        str::null_query_value()
    }
}

impl QueryDecode for Provider {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        String::decode_query_value(value).map(Self::from)
    }
}

impl JsonElement for Provider {}

/// 第三方账户的电子邮件和供应商提供的验证状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Email {
    pub address: String,
    pub verified: bool,
}

/// OAuth 供应商发给当前应用的访问凭据。
#[derive(Clone, Serialize, Deserialize)]
pub struct Token {
    pub access: String,
    pub refresh: Option<String>,
    pub expires_at: Option<crate::time::Timestamp>,
    pub scopes: Vec<String>,
}

impl fmt::Debug for Token {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Token")
            .field("access", &"[redacted]")
            .field("refresh", &self.refresh.as_ref().map(|_| "[redacted]"))
            .field("expires_at", &self.expires_at)
            .field("scopes", &self.scopes)
            .finish()
    }
}

impl crate::encryption::Encryptable for Token {
    fn __to_value(&self) -> DatabaseResult<Value> {
        crate::encryption::__encrypted_json_value(self)
    }

    fn __from_value(value: Value) -> DatabaseResult<Self> {
        crate::encryption::__encrypted_json_from_value(value)
    }
}

/// 已完成授权的供应商身份。应用使用供应商名称和用户 ID 查找本地账户。
#[derive(Debug, Clone)]
pub struct User {
    pub provider: Provider,
    pub id: String,
    pub name: Option<String>,
    pub nickname: Option<String>,
    pub email: Option<Email>,
    pub avatar: Option<String>,
    pub token: Token,
    pub raw: serde_json::Value,
}

impl User {
    pub fn verified_email(&self) -> Option<&str> {
        self.email
            .as_ref()
            .filter(|email| email.verified)
            .map(|email| email.address.as_str())
    }
}
