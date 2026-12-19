//! Cache repositories, stores, and atomic locks.

mod tables;

/// 注册默认缓存驱动的数据库表。
#[macro_export]
macro_rules! cache_tables {
    () => {
        pub use $crate::cache::CacheTables as Definition;
    };
}

pub use crate::cache_tables as tables;
pub use tables::CacheTables;

mod array_lock;
mod array_store;
mod batch;
mod cache_manager;
mod cache_service_provider;
pub(crate) mod console;
mod database_lock;
mod database_store;
mod drivers;
pub use drivers::{Drivers, StoreDefinition};
mod memory;
mod string_adapter;
mod string_store;
pub use memory::MemoryStore;
pub use string_store::{ErasedStore, Store};
#[cfg(feature = "dynamodb")]
mod dynamo_db_lock;
#[cfg(feature = "dynamodb")]
mod dynamo_db_store;
mod engine;
pub mod events;
mod facade;
mod failover_store;
mod file_lock;
mod file_store;
mod flexible;
mod helper;
pub mod limiters;
mod lock;
mod macro_support;
mod memcached_connector;
mod memcached_lock;
mod memcached_store;
mod memoized_store;
mod no_lock;
mod null_store;
pub(crate) mod rate_limiter;
pub mod rate_limiting;
#[cfg(feature = "redis")]
mod redis_lock;
#[cfg(feature = "redis")]
mod redis_store;
#[cfg(feature = "redis")]
mod redis_tag_set;
#[cfg(feature = "redis")]
mod redis_tagged_cache;
mod repository;
pub use macro_support::CacheMacro;
pub mod fence;
mod native;
mod native_lock;
mod session_store;
mod storage_store;
mod store;
mod store_registry;
mod tag_set;
mod tagged_cache;
mod typed;
pub use native::{
    TypedRepository, add, decrement, flexible, flush, forget, get, has, increment,
    increment_or_add, manager, many, memo, pull, put, put_many, remember, store, touch,
};
pub use native_lock::{Block, LockTimeout, TypedLock, lock, owner_token, restore_lock};

use std::{
    error::Error,
    future::Future,
    pin::Pin,
    time::{Duration, SystemTime},
};

use crate::time::{ExactDuration, SignedDuration, Span};

pub use array_lock::ArrayLock;
pub use array_store::ArrayStore;
pub use cache_manager::{CacheManager, StoreSelector};
pub use cache_service_provider::CacheServiceProvider;
pub use database_lock::DatabaseLock;
pub use database_store::DatabaseStore;
#[cfg(feature = "dynamodb")]
pub use dynamo_db_lock::DynamoDbLock;
#[cfg(feature = "dynamodb")]
pub use dynamo_db_store::{DynamoDbAttributes, DynamoDbStore};
pub use facade::Cache;
pub use failover_store::FailoverStore;
pub use file_lock::FileLock;
pub use file_store::FileStore;
pub use flexible::FlexibleOptions;
pub use helper::cache;
pub use lock::{IntoLockLease, Lock};
pub(crate) use lock::{ScopedLock, acquire_scoped as acquire_scoped_lock};
pub use memcached_connector::Client as MemcachedClient;
pub use memcached_lock::MemcachedLock;
pub use memcached_store::MemcachedStore;
pub use no_lock::NoLock;
pub use null_store::{DiscardStore, NullStore};

/// 自定义缓存驱动对原始整数字符串进行有溢出检查的加法。
pub fn add_to_integer(key: &str, value: &str, by: i64) -> CacheResult<i64> {
    let current = value.parse::<i64>().map_err(|_| CacheError::InvalidType {
        key: key.to_owned(),
        expected: "i64",
    })?;
    current.checked_add(by).ok_or(CacheError::InvalidValue)
}
pub use rate_limiter::RateLimiter;
#[cfg(feature = "redis")]
pub use redis_lock::RedisLock;
#[cfg(feature = "redis")]
pub use redis_store::RedisStore;
pub use repository::Repository;
pub use session_store::SessionStore;
pub use storage_store::StorageStore;
pub use tag_set::TagSet;
pub use tagged_cache::TaggedCache;

/// An asynchronous cache operation.
pub type CacheFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The result of a cache operation.
pub type CacheResult<T> = Result<T, CacheError>;

/// A configuration, backend, or lock failure.
#[derive(Debug)]
#[non_exhaustive]
pub enum CacheError {
    UnknownStore {
        name: String,
    },
    UnknownMacro {
        name: String,
    },
    UnsupportedDriver,
    InvalidConfiguration,
    FailoverCycle,
    StoreResolutionCycle,
    InvalidValue,
    InvalidType {
        key: String,
        expected: &'static str,
    },
    MissingCounter,
    SessionUnavailable,
    InvalidOwner,
    Unavailable(crate::contracts::container::BindingResolutionError),
    TagsUnsupported,
    StaleTagPruningUnsupported,
    AtomicUpdateUnsupported,
    LocksUnsupported,
    FlushUnsupported,
    LockFlushUnsupported,
    LockStoreNotSeparate,
    LockTimeout,
    LimiterTimeout,
    LockInspectionUnsupported,
    LockRetryIntervalUnsupported,
    Backend {
        source: Box<dyn Error + Send + Sync>,
    },
}

/// A relative or absolute expiry for a cached value.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub enum Ttl {
    Seconds(i64),
    Until(SystemTime),
}

impl From<i64> for Ttl {
    fn from(value: i64) -> Self {
        Self::Seconds(value)
    }
}

impl From<Duration> for Ttl {
    fn from(value: Duration) -> Self {
        let seconds = value
            .as_secs()
            .saturating_add(u64::from(value.subsec_nanos() > 0));
        Self::Seconds(i64::try_from(seconds).unwrap_or(i64::MAX))
    }
}

impl From<ExactDuration> for Ttl {
    fn from(value: ExactDuration) -> Self {
        Duration::from(value).into()
    }
}

impl From<Span> for Ttl {
    fn from(value: Span) -> Self {
        ExactDuration::from(value).into()
    }
}

impl From<SignedDuration> for Ttl {
    fn from(value: SignedDuration) -> Self {
        ExactDuration::from(value).into()
    }
}

/// 将缓存门面的有效期参数转换为仓储的可选有效期。
pub trait IntoTtl {
    fn into_ttl(self) -> Option<Ttl>;
}

impl<T: Into<Ttl>> IntoTtl for T {
    fn into_ttl(self) -> Option<Ttl> {
        Some(self.into())
    }
}

impl IntoTtl for Option<Ttl> {
    fn into_ttl(self) -> Option<Ttl> {
        self
    }
}

/// A cached value, including binary payloads and null.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Value {
    Json(serde_json::Value),
    Bytes(Vec<u8>),
}

impl From<serde_json::Value> for Value {
    fn from(value: serde_json::Value) -> Self {
        Self::Json(value)
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::Json(value.into())
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Json(value.into())
    }
}

impl From<Vec<u8>> for Value {
    fn from(value: Vec<u8>) -> Self {
        Self::Bytes(value)
    }
}

impl Value {
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Json(serde_json::Value::Null))
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Json(serde_json::Value::String(text)) => text.trim().parse().ok(),
            Self::Json(value) => value.as_i64(),
            Self::Bytes(_) => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Json(value) => value.as_str(),
            Self::Bytes(_) => None,
        }
    }
}

impl std::fmt::Display for CacheError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownStore { name } => write!(f, "Cache store [{name}] is not configured."),
            Self::UnknownMacro { name } => write!(f, "未定义缓存宏 [{name}]"),
            Self::UnsupportedDriver => f.write_str("The cache driver is unsupported."),
            Self::InvalidConfiguration => f.write_str("Invalid cache configuration."),
            Self::StoreResolutionCycle => f.write_str("Cache store resolution contains a cycle."),
            Self::FailoverCycle => f.write_str("Cache failover stores form a cycle."),
            Self::InvalidValue => f.write_str("Invalid cache value or expiration."),
            Self::InvalidType { key, expected } => {
                write!(f, "Cache value for key [{key}] must be {expected}.")
            }
            Self::MissingCounter => f.write_str("The cache counter does not exist."),
            Self::SessionUnavailable => {
                f.write_str("Session cache requires an active HTTP session.")
            }
            Self::InvalidOwner => f.write_str("Invalid cache lock owner."),
            Self::Unavailable(_) => f.write_str("The application cache is unavailable."),
            Self::TagsUnsupported => f.write_str("This cache store does not support tagging."),
            Self::StaleTagPruningUnsupported => {
                f.write_str("This cache store does not support pruning stale tags.")
            }
            Self::LockFlushUnsupported => {
                f.write_str("This cache store does not support clearing locks.")
            }
            Self::LockStoreNotSeparate => {
                f.write_str("Clearing locks requires a separate lock store.")
            }
            Self::AtomicUpdateUnsupported => f.write_str("缓存仓储不支持所需的原子更新。"),
            Self::LocksUnsupported => f.write_str("The cache store does not support locks."),
            Self::FlushUnsupported => {
                f.write_str("The cache store does not support clearing the entire store.")
            }
            Self::LockTimeout => f.write_str("Timed out acquiring the cache lock."),
            Self::LimiterTimeout => f.write_str("Timed out acquiring a cache concurrency slot."),
            Self::LockInspectionUnsupported => {
                f.write_str("This cache lock does not support owner inspection.")
            }
            Self::LockRetryIntervalUnsupported => {
                f.write_str("This cache lock does not support a custom retry interval.")
            }
            Self::Backend { .. } => f.write_str("The cache backend operation failed."),
        }
    }
}

impl Error for CacheError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Backend { source } => Some(source.as_ref()),
            Self::Unavailable(source) => Some(source),
            _ => None,
        }
    }
}

pub(super) fn backend(source: impl Into<Box<dyn Error + Send + Sync>>) -> CacheError {
    CacheError::Backend {
        source: source.into(),
    }
}

impl CacheError {
    pub(crate) fn application_error(&self) -> Option<crate::Error> {
        match self {
            Self::Backend { source } => crate::Error::from_boxed_ref(source.as_ref()),
            _ => None,
        }
    }
}

impl From<CacheError> for crate::http::HttpError {
    fn from(source: CacheError) -> Self {
        if let Some(error) = source.application_error() {
            return Self::Application(error);
        }
        Self::Internal {
            source: Box::new(source),
        }
    }
}

impl From<crate::contracts::container::BindingResolutionError> for CacheError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::Unavailable(source)
    }
}

impl From<std::io::Error> for CacheError {
    fn from(source: std::io::Error) -> Self {
        backend(source)
    }
}

impl From<crate::database::DatabaseError> for CacheError {
    fn from(source: crate::database::DatabaseError) -> Self {
        backend(source)
    }
}

#[cfg(feature = "redis")]
impl From<crate::redis::RedisError> for CacheError {
    fn from(source: crate::redis::RedisError) -> Self {
        backend(source)
    }
}
