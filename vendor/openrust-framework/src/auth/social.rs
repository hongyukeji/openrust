//! 应用第三方登录的公开类型。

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
