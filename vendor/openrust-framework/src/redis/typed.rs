use std::{fmt, future::IntoFuture, marker::PhantomData, sync::Arc};

use ::redis::{Cmd, FromRedisValue, ToRedisArgs, aio::ConnectionLike};
use futures_util::Stream;

use super::{
    Pipeline, Redis, RedisError, RedisFuture, RedisManager, RedisResult, Value, backend,
    connections,
};
use crate::support::facades::Facade;

#[track_caller]
pub fn manager() -> crate::container::Inject<RedisManager> {
    Redis::get_facade_root()
        .expect("redis::manager 需要已注册 Redis 的应用作用域")
        .into()
}

pub fn default_connection() -> RedisResult<Connection> {
    Redis::get_facade_root()?.default_connection()
}

pub fn connection(name: &str) -> RedisResult<Connection> {
    Redis::get_facade_root()?.connection(name)
}

/// 与 Facade 共用传输的类型化连接，原生命令的键按原样传递。
#[derive(Clone)]
pub struct Connection(pub(super) Arc<connections::Connection>);

impl fmt::Debug for Connection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Connection")
            .field("name", &self.name())
            .finish()
    }
}

impl Connection {
    pub fn name(&self) -> &str {
        self.0.name()
    }

    pub(super) fn prefixed_keys(&self, keys: impl ToRedisArgs) -> Vec<Vec<u8>> {
        let prefix = self.0.key("");
        let mut keys = keys.to_redis_args();
        if !prefix.is_empty() {
            for key in &mut keys {
                key.splice(..0, prefix.bytes());
            }
        }
        keys
    }

    pub(super) fn prefixed_key(&self, key: impl ::redis::ToSingleRedisArg) -> RedisResult<Vec<u8>> {
        let [key]: [Vec<u8>; 1] = self
            .prefixed_keys(key)
            .try_into()
            .map_err(|_| RedisError::InvalidConfiguration)?;
        Ok(key)
    }

    pub fn command<T>(&self, name: &str) -> PendingCommand<T> {
        PendingCommand {
            connection: self.clone(),
            command: ::redis::cmd(name),
            reply: PhantomData,
        }
    }

    pub fn eval<T>(&self, script: &str) -> PendingScript<T> {
        PendingScript {
            connection: self.clone(),
            script: ::redis::Script::new(script),
            reply: PhantomData,
            keys: Vec::new(),
            args: Vec::new(),
        }
    }

    pub async fn pipeline<T: FromRedisValue>(
        &self,
        commands: impl FnOnce(&mut Pipeline),
    ) -> RedisResult<T> {
        let mut pipeline = ::redis::pipe();
        commands(&mut pipeline);
        pipeline
            .query_async(&mut self.clone())
            .await
            .map_err(backend)
    }

    pub async fn transaction<T: FromRedisValue>(
        &self,
        commands: impl FnOnce(&mut Pipeline),
    ) -> RedisResult<T> {
        self.pipeline(|pipeline| commands(pipeline.atomic())).await
    }

    pub async fn dedicated(&self) -> RedisResult<::redis::aio::MultiplexedConnection> {
        self.0.dedicated().await
    }

    pub async fn publish(
        &self,
        channel: &str,
        message: impl serde::Serialize,
    ) -> RedisResult<usize> {
        let body = match serde_json::to_value(message).map_err(backend)? {
            serde_json::Value::String(text) => text,
            value => value.to_string(),
        };
        self.command("PUBLISH").arg(channel).arg(body).await
    }

    pub async fn subscribe(&self, channels: impl ToRedisArgs) -> RedisResult<Subscription> {
        self.0
            .standalone_subscription(channels.to_redis_args(), false)
            .await
            .map(Subscription)
    }

    pub async fn psubscribe(&self, patterns: impl ToRedisArgs) -> RedisResult<Subscription> {
        self.0
            .standalone_subscription(patterns.to_redis_args(), true)
            .await
            .map(Subscription)
    }
}

pub struct Subscription(connections::Subscription);

impl Stream for Subscription {
    type Item = Message;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Message>> {
        std::pin::Pin::new(&mut self.0).poll_next(cx).map(|item| {
            item.map(|message| Message {
                channel: message.get_channel_name().into(),
                pattern: message
                    .from_pattern()
                    .then(|| message.get_pattern().ok())
                    .flatten(),
                body: message.get_payload_bytes().to_vec(),
            })
        })
    }
}

#[derive(Clone, Debug)]
pub struct Message {
    channel: String,
    pattern: Option<String>,
    body: Vec<u8>,
}

impl Message {
    pub fn channel(&self) -> &str {
        &self.channel
    }

    pub fn pattern(&self) -> Option<&str> {
        self.pattern.as_deref()
    }

    pub fn body(&self) -> &[u8] {
        &self.body
    }

    pub fn text(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.body)
    }

    pub fn json<T: serde::de::DeserializeOwned>(&self) -> crate::Result<T> {
        Ok(serde_json::from_slice(&self.body)?)
    }
}

fn client_error(error: RedisError) -> ::redis::RedisError {
    if let RedisError::Backend { source } = error
        && let Ok(error) = source.downcast::<::redis::RedisError>()
    {
        return *error;
    }
    std::io::Error::other("Redis 命令执行失败").into()
}

impl ConnectionLike for Connection {
    fn req_packed_command<'a>(&'a mut self, cmd: &'a Cmd) -> ::redis::RedisFuture<'a, Value> {
        Box::pin(async move { self.0.query(cmd).await.map_err(client_error) })
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a Pipeline,
        offset: usize,
        count: usize,
    ) -> ::redis::RedisFuture<'a, Vec<Value>> {
        Box::pin(async move {
            self.0
                .packed_commands(pipeline, offset, count)
                .await
                .map_err(client_error)
        })
    }

    fn get_db(&self) -> i64 {
        self.0.standalone_location().map_or(0, |(db, _)| db)
    }
}

#[must_use]
pub struct PendingCommand<T> {
    connection: Connection,
    command: Cmd,
    reply: PhantomData<fn() -> T>,
}

impl<T> PendingCommand<T> {
    pub fn arg(mut self, arg: impl ToRedisArgs) -> Self {
        self.command.arg(arg);
        self
    }
}

impl<T: FromRedisValue + Send + 'static> IntoFuture for PendingCommand<T> {
    type Output = RedisResult<T>;
    type IntoFuture = RedisFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.connection.0.query(&self.command).await })
    }
}

#[must_use]
pub struct PendingScript<T> {
    connection: Connection,
    script: ::redis::Script,
    reply: PhantomData<fn() -> T>,
    keys: Vec<Vec<u8>>,
    args: Vec<Vec<u8>>,
}

impl<T> PendingScript<T> {
    pub fn key(mut self, key: impl ToRedisArgs) -> Self {
        key.write_redis_args(&mut self.keys);
        self
    }

    pub fn arg(mut self, arg: impl ToRedisArgs) -> Self {
        arg.write_redis_args(&mut self.args);
        self
    }
}

impl<T: FromRedisValue + Send + 'static> IntoFuture for PendingScript<T> {
    type Output = RedisResult<T>;
    type IntoFuture = RedisFuture<'static, Self::Output>;

    fn into_future(mut self) -> Self::IntoFuture {
        Box::pin(async move {
            self.script
                .key(&self.keys)
                .arg(&self.args)
                .invoke_async(&mut self.connection)
                .await
                .map_err(backend)
        })
    }
}
