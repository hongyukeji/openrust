//! 默认连接上的快捷命令，与 Facade 共用键前缀。
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

use ::redis::{AsyncTypedCommands, ToRedisArgs, ToSingleRedisArg};

use super::{RedisResult, backend, default_connection};

pub fn milliseconds(lifetime: Duration) -> u64 {
    lifetime.as_millis().clamp(1, (i64::MAX / 2) as u128) as u64
}

pub(super) fn expiry_seconds(ttl: impl Into<crate::time::ExactDuration>) -> u64 {
    let duration = ttl.into();
    duration
        .as_secs()
        .saturating_add(u64::from(duration.subsec_nanos() > 0))
}

pub async fn set_ex(
    key: impl ToSingleRedisArg + Send + Sync,
    value: impl ToSingleRedisArg + Send + Sync,
    ttl: impl Into<crate::time::ExactDuration>,
) -> RedisResult<()> {
    let mut connection = default_connection()?;
    let key = connection.prefixed_key(key)?;
    connection
        .set_ex(key, value, expiry_seconds(ttl))
        .await
        .map_err(backend)
}

pub async fn expire(
    key: impl ToSingleRedisArg + Send + Sync,
    ttl: impl Into<crate::time::ExactDuration>,
) -> RedisResult<bool> {
    let mut connection = default_connection()?;
    let key = connection.prefixed_key(key)?;
    let seconds = i64::try_from(expiry_seconds(ttl)).unwrap_or(i64::MAX);
    connection.expire(key, seconds).await.map_err(backend)
}

macro_rules! command {
    ($name:ident($($arg:ident: $ty:ty),* $(,)?) -> $reply:ty) => {
        pub async fn $name(
            key: impl ToSingleRedisArg + Send + Sync,
            $($arg: $ty),*
        ) -> RedisResult<$reply> {
            let mut connection = default_connection()?;
            let key = connection.prefixed_key(key)?;
            connection.$name(key, $($arg),*).await.map_err(backend)
        }
    };
}

command!(get() -> Option<String>);
command!(ttl() -> ::redis::IntegerReplyOrNoOp);
command!(set(value: impl ToSingleRedisArg + Send + Sync) -> ());
command!(set_nx(value: impl ToSingleRedisArg + Send + Sync) -> bool);
command!(incr(delta: impl ToSingleRedisArg + Send + Sync) -> isize);
command!(decr(delta: impl ToSingleRedisArg + Send + Sync) -> isize);
command!(hget(field: impl ToSingleRedisArg + Send + Sync) -> Option<String>);
command!(
    hset(
        field: impl ToSingleRedisArg + Send + Sync,
        value: impl ToSingleRedisArg + Send + Sync,
    ) -> usize
);
command!(hdel(fields: impl ToRedisArgs + Send + Sync) -> usize);
command!(hgetall() -> HashMap<String, String>);
command!(lpush(values: impl ToRedisArgs + Send + Sync) -> usize);
command!(rpush(values: impl ToRedisArgs + Send + Sync) -> usize);
command!(lrange(start: isize, stop: isize) -> Vec<String>);
command!(llen() -> usize);
command!(sadd(members: impl ToRedisArgs + Send + Sync) -> usize);
command!(srem(members: impl ToRedisArgs + Send + Sync) -> usize);
command!(smembers() -> HashSet<String>);
command!(sismember(member: impl ToSingleRedisArg + Send + Sync) -> bool);
command!(
    zadd(
        member: impl ToSingleRedisArg + Send + Sync,
        score: impl ToSingleRedisArg + Send + Sync,
    ) -> usize
);
command!(zrem(members: impl ToRedisArgs + Send + Sync) -> usize);
command!(zrange(start: isize, stop: isize) -> Vec<String>);
command!(zscore(member: impl ToSingleRedisArg + Send + Sync) -> Option<f64>);

pub async fn lpop(key: impl ToSingleRedisArg + Send + Sync) -> RedisResult<Option<String>> {
    let connection = default_connection()?;
    connection
        .command("LPOP")
        .arg(connection.prefixed_key(key)?)
        .await
}

pub async fn rpop(key: impl ToSingleRedisArg + Send + Sync) -> RedisResult<Option<String>> {
    let connection = default_connection()?;
    connection
        .command("RPOP")
        .arg(connection.prefixed_key(key)?)
        .await
}

pub async fn del(keys: impl ToRedisArgs + Send + Sync) -> RedisResult<usize> {
    let mut connection = default_connection()?;
    let keys = connection.prefixed_keys(keys);
    connection.del(keys).await.map_err(backend)
}

pub async fn exists(keys: impl ToRedisArgs + Send + Sync) -> RedisResult<bool> {
    let mut connection = default_connection()?;
    let keys = connection.prefixed_keys(keys);
    connection.exists(keys).await.map_err(backend)
}
