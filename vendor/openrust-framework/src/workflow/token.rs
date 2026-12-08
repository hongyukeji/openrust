//! 类型化工作流 token。
// 源自固定上游，许可证见 LICENSE-UPSTREAM.md。
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// 通过类型参数约束工作流等待与恢复时传递的值，序列化时仅保留名称。
pub struct Token<T> {
    name: String,
    value: PhantomData<fn() -> T>,
}

impl<T> Token<T> {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: PhantomData,
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.name
    }
}

impl<T> From<String> for Token<T> {
    fn from(name: String) -> Self {
        Self::new(name)
    }
}

impl<T> From<&str> for Token<T> {
    fn from(name: &str) -> Self {
        Self::new(name)
    }
}

impl<T> From<&String> for Token<T> {
    fn from(name: &String) -> Self {
        Self::new(name.as_str())
    }
}

impl<T> From<&Self> for Token<T> {
    fn from(token: &Self) -> Self {
        token.clone()
    }
}

impl<T> From<Token<T>> for String {
    fn from(token: Token<T>) -> Self {
        token.name
    }
}

impl<T> From<&Token<T>> for String {
    fn from(token: &Token<T>) -> Self {
        token.name.clone()
    }
}

impl<T> AsRef<str> for Token<T> {
    fn as_ref(&self) -> &str {
        &self.name
    }
}

impl<T> Clone for Token<T> {
    fn clone(&self) -> Self {
        Self::new(self.name.clone())
    }
}

impl<T> PartialEq for Token<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<T> Eq for Token<T> {}

impl<T> Hash for Token<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl<T> fmt::Debug for Token<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Token").field(&self.name).finish()
    }
}

impl<T> fmt::Display for Token<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

impl<T> Serialize for Token<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.name)
    }
}

impl<'de, T> Deserialize<'de> for Token<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::new)
    }
}
