use std::fmt;

use crate::database::{DatabaseError, DatabaseResult, QueryDecode, Value};

/// 已存储的密码哈希。调试输出隐藏内容，不支持自动序列化。
#[derive(Clone, Default, PartialEq, Eq)]
pub struct PasswordHash(String);

impl PasswordHash {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Debug for PasswordHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PasswordHash([redacted])")
    }
}

impl AsRef<str> for PasswordHash {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl From<String> for PasswordHash {
    fn from(hash: String) -> Self {
        Self(hash)
    }
}

impl From<&str> for PasswordHash {
    fn from(hash: &str) -> Self {
        Self(hash.to_owned())
    }
}

impl From<PasswordHash> for String {
    fn from(hash: PasswordHash) -> Self {
        hash.into_string()
    }
}

impl From<PasswordHash> for Value {
    fn from(hash: PasswordHash) -> Self {
        Self::Text(hash.into_string())
    }
}

impl From<&PasswordHash> for Value {
    fn from(hash: &PasswordHash) -> Self {
        Self::from(hash.as_str())
    }
}

impl TryFrom<&Value> for PasswordHash {
    type Error = DatabaseError;

    fn try_from(value: &Value) -> Result<Self, Self::Error> {
        match value {
            Value::Text(hash) => Ok(Self::from(hash.as_str())),
            _ => Err(DatabaseError::InvalidQuery("密码哈希必须为文本")),
        }
    }
}

impl QueryDecode for PasswordHash {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        String::decode_query_value(value).map(Self::from)
    }
}
