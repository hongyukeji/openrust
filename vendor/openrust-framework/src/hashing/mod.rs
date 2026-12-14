//! Password hashing and named hash drivers.

mod argon2id_hasher;
mod argon_hasher;
mod bcrypt_hasher;
mod driver;
mod facade;
mod hash_manager;
mod hashing_service_provider;
mod legacy_bcrypt;
mod parameters;
mod password;
mod password_hash;

use std::{future::Future, pin::Pin};

pub use argon_hasher::ArgonHasher;
pub use argon2id_hasher::Argon2IdHasher;
pub use bcrypt_hasher::BcryptHasher;
pub use driver::{ArgonConfig, BcryptConfig, ExecutionLimits};
pub use facade::Hash;
pub use hash_manager::HashManager;
pub use hashing_service_provider::HashingServiceProvider;
pub(crate) use password::PASSWORD_NEWTYPE;
pub use password::{MAX_PASSWORD_BYTES, Password};
pub use password_hash::PasswordHash;

/// 检查 bcrypt 算法支持的轮数；运行时还须遵守应用的执行预算。
pub fn valid_rounds(rounds: u32) -> Result<u32, String> {
    if (4..=31).contains(&rounds) {
        Ok(rounds)
    } else {
        Err(format!("bcrypt 轮数必须介于 4 和 31 之间，当前为 {rounds}"))
    }
}

/// 使用当前应用配置生成可存储的密码哈希。
pub async fn make(password: impl AsRef<str>) -> HashResult<PasswordHash> {
    let password = password.as_ref();
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(HashError::PasswordTooLong);
    }
    Hash::make(password, &HashOptions::default())
        .await
        .map(PasswordHash::from)
}

/// 核对密码。不匹配或无法验证时返回 false。
pub async fn check(password: impl AsRef<str>, hash: impl AsRef<str>) -> bool {
    matches!(
        Hash::check(password.as_ref(), hash.as_ref(), &HashOptions::default()).await,
        Ok(true)
    )
}

/// 按当前应用配置检查哈希是否需要更新。
pub fn needs_rehash(hash: impl AsRef<str>) -> bool {
    Hash::needs_rehash(hash.as_ref(), &HashOptions::default()).unwrap_or(true)
}

pub type HashFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
pub type HashResult<T> = Result<T, HashError>;
pub type HashOptions = serde_json::Map<String, serde_json::Value>;

/// Algorithm identifier and parameters obtained from an encoded hash.
#[derive(Debug, serde::Serialize)]
pub struct HashInfo {
    pub algo: Option<String>,
    #[serde(rename = "algoName")]
    pub algo_name: String,
    pub options: HashOptions,
}

#[derive(Debug)]
#[non_exhaustive]
pub enum HashError {
    UnknownDriver,
    DriverBusy,
    DriverSelfReference,
    Unavailable(crate::contracts::container::BindingResolutionError),
    ExecutionLimit,
    CapacityExhausted,
    AlgorithmMismatch,
    InvalidOptions,
    InvalidInput,
    PasswordTooLong,
    HashingFailed,
}

impl std::fmt::Display for HashError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::UnknownDriver => "Unknown password hashing driver.",
            Self::DriverBusy => "The password hashing driver is being created.",
            Self::DriverSelfReference => "The hash manager cannot be its own driver.",
            Self::Unavailable(_) => "The application hash manager is unavailable.",
            Self::AlgorithmMismatch => "The stored hash does not use the configured algorithm.",
            Self::InvalidOptions => "Invalid password hashing options.",
            Self::InvalidInput => "Invalid password input for the configured hash driver.",
            Self::PasswordTooLong => "密码长度不能超过 72 字节。",
            Self::ExecutionLimit => "Password hashing parameters exceed the execution budget.",
            Self::CapacityExhausted => "Password hashing capacity is exhausted.",
            Self::HashingFailed => "The password hashing operation failed.",
        })
    }
}

impl std::error::Error for HashError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Unavailable(error) => Some(error),
            _ => None,
        }
    }
}

impl From<crate::contracts::container::BindingResolutionError> for HashError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::Unavailable(source)
    }
}
