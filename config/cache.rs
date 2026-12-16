use std::path::Path;

use openrust::config::{ConfigError, Environment, Value, cache::StoreConfig};
use serde_json::json;

use super::env::{get, optional_integer, path, slug};

pub(super) fn load(
    base_path: &Path,
    env: &Environment,
    app_name: &str,
) -> Result<Value, ConfigError> {
    let prefix = format!("{}-cache-", slug(app_name));
    let directory = env.storage_path(base_path, "framework/cache/data");
    let directory = path(&directory)?;
    let mut values = json!({
        /*
        |--------------------------------------------------------------------------
        | 默认缓存仓储
        |--------------------------------------------------------------------------
        |
        | CACHE_STORE 决定未指定仓储时使用哪个缓存后端。
        |
        */
        "default": get(env, "CACHE_STORE", "database")?,

        /*
        |--------------------------------------------------------------------------
        | 缓存仓储与原子锁
        |--------------------------------------------------------------------------
        |
        | 数据库和 Redis 可分别配置保存缓存数据与原子锁的连接。
        |
        */
        "stores": {
            "array": {"driver": "array", "serialize": false},
            "memory": StoreConfig::Memory,
            "discard": StoreConfig::Discard,
            "session": {"driver": "session", "key": get(env, "SESSION_CACHE_KEY", "_cache")?},
            "database": {
                "driver": "database",
                "connection": get(env, "DB_CACHE_CONNECTION", Value::Null)?,
                "table": get(env, "DB_CACHE_TABLE", "cache")?,
                "lock_connection": get(env, "DB_CACHE_LOCK_CONNECTION", Value::Null)?,
                "lock_table": get(env, "DB_CACHE_LOCK_TABLE", Value::Null)?,
                "prune_every": optional_integer(env, "DB_CACHE_PRUNE_EVERY")?.unwrap_or(3600),
            },
            "file": {"driver": "file", "path": directory, "lock_path": directory},
            "storage": {
                "driver": "storage",
                "disk": get(env, "CACHE_STORAGE_DISK", Value::Null)?,
                "path": get(env, "CACHE_STORAGE_PATH", "framework/cache/data")?,
            },
            "memcached": {
                "driver": "memcached",
                "persistent_id": get(env, "MEMCACHED_PERSISTENT_ID", Value::Null)?,
                "sasl": [get(env, "MEMCACHED_USERNAME", Value::Null)?, get(env, "MEMCACHED_PASSWORD", Value::Null)?],
                "options": {},
                "servers": [{
                    "host": get(env, "MEMCACHED_HOST", "127.0.0.1")?,
                    "port": get(env, "MEMCACHED_PORT", 11211)?,
                    "weight": 100,
                }],
            },
            "failover": StoreConfig::failover(["database", "array"]),
        },

        /*
        |--------------------------------------------------------------------------
        | 缓存键前缀
        |--------------------------------------------------------------------------
        |
        | 共享缓存后端时可用 CACHE_PREFIX 区分应用，默认根据 APP_NAME 生成。
        |
        */
        "prefix": get(env, "CACHE_PREFIX", prefix)?,
    });
    if openrust::foundation::starter::REDIS_ENABLED {
        values["stores"]["redis"] = json!({
            "driver": "redis",
            "connection": get(env, "REDIS_CACHE_CONNECTION", "cache")?,
            "lock_connection": get(env, "REDIS_CACHE_LOCK_CONNECTION", "default")?,
        });
    }
    if openrust::foundation::starter::DYNAMODB_ENABLED {
        values["stores"]["dynamodb"] = json!({
            "driver": "dynamodb",
            "key": get(env, "AWS_ACCESS_KEY_ID", Value::Null)?,
            "secret": get(env, "AWS_SECRET_ACCESS_KEY", Value::Null)?,
            "token": get(env, "AWS_SESSION_TOKEN", Value::Null)?,
            "region": get(env, "AWS_DEFAULT_REGION", "us-east-1")?,
            "table": get(env, "DYNAMODB_CACHE_TABLE", "cache")?,
            "endpoint": get(env, "DYNAMODB_ENDPOINT", Value::Null)?,
        });
    }
    Ok(values)
}
