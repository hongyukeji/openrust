use std::fmt;

use crate::database::{DatabaseError, DatabaseResult, QueryDecode, Value};

/// 已存储的记住登录令牌。调试输出隐藏内容，不支持自动序列化。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RememberToken(String);

impl RememberToken {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for RememberToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RememberToken([redacted])")
    }
}

impl From<String> for RememberToken {
    fn from(token: String) -> Self {
        Self(token)
    }
}

impl From<&str> for RememberToken {
    fn from(token: &str) -> Self {
        Self(token.to_owned())
    }
}

impl From<RememberToken> for Value {
    fn from(token: RememberToken) -> Self {
        Self::Text(token.0)
    }
}

impl From<&RememberToken> for Value {
    fn from(token: &RememberToken) -> Self {
        Self::from(token.as_str())
    }
}

impl TryFrom<&Value> for RememberToken {
    type Error = DatabaseError;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        match value {
            Value::Text(token) => Ok(Self::from(token.as_str())),
            _ => Err(DatabaseError::InvalidQuery("记住登录令牌必须为文本")),
        }
    }
}

impl QueryDecode for RememberToken {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        String::decode_query_value(value).map(Self::from)
    }
}
