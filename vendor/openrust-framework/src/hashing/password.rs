use std::fmt;

use serde::{Deserialize, Deserializer};
use zeroize::Zeroizing;

/// 类型化密码输入支持的最大 UTF-8 字节数。
pub const MAX_PASSWORD_BYTES: usize = 72;

/// 用于输入和哈希的密码。其调试输出已脱敏，释放时清零缓冲区。
#[derive(Clone)]
pub struct Password(Zeroizing<String>);

impl Password {
    /// 显式读取原始密码。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Password {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Password([redacted])")
    }
}

impl PartialEq for Password {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Password {}

impl AsRef<str> for Password {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl AsRef<[u8]> for Password {
    fn as_ref(&self) -> &[u8] {
        self.as_str().as_bytes()
    }
}

impl From<String> for Password {
    fn from(value: String) -> Self {
        Self(Zeroizing::new(value))
    }
}

impl From<&str> for Password {
    fn from(value: &str) -> Self {
        value.to_owned().into()
    }
}

impl From<&String> for Password {
    fn from(value: &String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<&Password> for Password {
    fn from(value: &Password) -> Self {
        value.clone()
    }
}

impl<'de> Deserialize<'de> for Password {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Self::from)
    }
}
