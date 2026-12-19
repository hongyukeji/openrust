use std::{collections::HashSet, time::Duration};

use ::redis::{
    AsyncConnectionConfig, Client, ConnectionInfo, FromRedisValue,
    aio::ConnectionManagerConfig,
    cluster::{ClusterClient, ClusterConfig},
};
use tokio::sync::OnceCell;
use tracing::Instrument as _;

use crate::contracts::redis::Connection as Contract;
use crate::redis::commands::expiry_seconds;

use super::{
    Subscription,
    cluster::{Cluster, ClusterTransport},
    discovery::Discovery,
    shared::Shared,
};
use crate::redis::{RedisError, RedisFuture, RedisResult, Value, backend};

/// A named Redis command connection with a shared reconnecting transport.
pub struct Connection {
    client: Backend,
    connect_timeout: Duration,
    transport: OnceCell<Transport>,
    prefix: String,
    events: Option<(
        String,
        std::sync::Arc<crate::redis::redis_manager::CommandEvents>,
    )>,
}

struct Standalone {
    client: Client,
    discovery: Option<Discovery>,
    config: ConnectionManagerConfig,
}

enum Backend {
    Standalone(Box<Standalone>),
    Cluster(Box<Cluster>),
}

#[derive(Clone)]
enum Transport {
    Standalone(Shared),
    Cluster(ClusterTransport),
}

pub(crate) struct BlockingTransport<'a>(BlockingBackend<'a>, &'a str);

enum BlockingBackend<'a> {
    Standalone(::redis::aio::MultiplexedConnection),
    Cluster(&'a Cluster, ClusterTransport),
}

impl BlockingTransport<'_> {
    pub(crate) async fn query<T: FromRedisValue>(
        &mut self,
        command: &::redis::Cmd,
    ) -> RedisResult<T> {
        trace_command(self.1, Some(command), 1, |_| None, async {
            match &mut self.0 {
                BlockingBackend::Standalone(transport) => command.query_async(transport).await,
                BlockingBackend::Cluster(cluster, transport) => {
                    cluster.query(transport.clone(), command, true, None).await
                }
            }
            .map_err(backend)
        })
        .await
    }
}

impl Connection {
    /// 通过原生 redis 客户端配置创建惰性连接，供自定义连接器复用。
    pub fn new(client: Client, config: ConnectionManagerConfig, prefix: String) -> Self {
        Self {
            client: Backend::Standalone(Box::new(Standalone {
                client,
                config,
                discovery: None,
            })),
            connect_timeout: Duration::from_secs(5),
            transport: OnceCell::new(),
            prefix,
            events: None,
        }
    }

    pub(crate) fn with_sentinel(mut self, service: String, urls: Vec<String>) -> RedisResult<Self> {
        let Backend::Standalone(server) = &mut self.client else {
            return Err(RedisError::InvalidConfiguration);
        };
        server.discovery = Some(Discovery::new(
            &server.client,
            service,
            urls,
            self.connect_timeout,
        )?);
        Ok(self)
    }

    pub(crate) fn with_connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    pub(crate) fn cluster(
        client: ClusterClient,
        blocking_client: ClusterClient,
        seed: ConnectionInfo,
        redirects: u32,
        prefix: String,
        connect_timeout: Duration,
        response_timeout: Option<Duration>,
    ) -> Self {
        Self {
            client: Backend::Cluster(Box::new(Cluster::new(
                client,
                blocking_client,
                seed,
                redirects,
                connect_timeout,
                response_timeout,
            ))),
            connect_timeout,
            transport: OnceCell::new(),
            prefix,
            events: None,
        }
    }

    /// 判断此连接是否使用 Redis Cluster。
    pub fn is_cluster(&self) -> bool {
        matches!(self.client, Backend::Cluster(_))
    }

    /// 判断键的第一对花括号是否包含有效的 Redis Cluster hash tag。
    pub fn has_hash_tag(key: &str) -> bool {
        key.split_once('{')
            .and_then(|(_, rest)| rest.split_once('}'))
            .is_some_and(|(tag, _)| !tag.is_empty())
    }

    pub(crate) fn with_events(
        mut self,
        name: &str,
        events: std::sync::Arc<crate::redis::redis_manager::CommandEvents>,
    ) -> Self {
        self.events = Some((name.into(), events));
        self
    }

    pub(crate) async fn query<T: FromRedisValue>(&self, command: &::redis::Cmd) -> RedisResult<T> {
        self.query_command(command, false).await
    }

    // The caller has already ensured this command targets one Redis slot.
    pub(crate) async fn query_slot<T: FromRedisValue>(
        &self,
        command: &::redis::Cmd,
    ) -> RedisResult<T> {
        self.query_command(command, true).await
    }

    /// Give SCAN a routing key so Redis redirects it if the slot has moved.
    pub async fn scan_slot_keys(
        &self,
        key: &str,
        pattern: &str,
        cursor: u64,
        count: usize,
    ) -> RedisResult<(u64, Vec<Vec<u8>>)> {
        if !self.is_cluster() {
            return Err(RedisError::UnsupportedClusterOperation("slot-scoped SCAN"));
        }
        self.query_slot(
            ::redis::cmd("EVAL")
                .arg("return redis.call('SCAN', ARGV[1], 'MATCH', ARGV[2], 'COUNT', ARGV[3])")
                .arg(1)
                .arg(key)
                .arg(cursor)
                .arg(pattern)
                .arg(count),
        )
        .await
    }

    async fn query_command<T: FromRedisValue>(
        &self,
        command: &::redis::Cmd,
        known_single_target: bool,
    ) -> RedisResult<T> {
        let started = std::time::Instant::now();
        let result = trace_command(self.name(), Some(command), 1, |_| None, async {
            match self.transport().await? {
                Transport::Standalone(mut transport) => command.query_async(&mut transport).await,
                Transport::Cluster(transport) => {
                    let Backend::Cluster(cluster) = &self.client else {
                        unreachable!("cluster transport")
                    };
                    cluster
                        .query(
                            transport,
                            command,
                            known_single_target,
                            cluster.response_timeout,
                        )
                        .await
                }
            }
            .map_err(backend)
        })
        .await?;
        if let Some((name, events)) = &self.events
            && events.enabled.load(std::sync::atomic::Ordering::Acquire)
        {
            let dispatcher = events
                .dispatcher
                .read()
                .unwrap_or_else(|error| error.into_inner())
                .clone();
            if let Some(dispatcher) = dispatcher {
                use crate::contracts::events::Dispatcher as _;
                let mut arguments = command.args_iter().map(|argument| match argument {
                    ::redis::Arg::Simple(bytes) => bytes.to_vec(),
                    _ => Vec::new(),
                });
                let command =
                    String::from_utf8_lossy(&arguments.next().unwrap_or_default()).into_owned();
                dispatcher
                    .dispatch(
                        std::sync::Arc::new(crate::redis::events::CommandExecuted {
                            command,
                            parameters: arguments.collect(),
                            time: started.elapsed(),
                            connection_name: name.clone(),
                        }),
                        &mut crate::events::EventContext::new(),
                    )
                    .await
                    .map_err(backend)?;
            }
        }
        Ok(result)
    }

    /// Executes a native command pipeline. Keys must already include their configured prefix.
    pub async fn pipeline(&self, pipeline: &::redis::Pipeline) -> RedisResult<()> {
        trace_command(self.name(), None, pipeline.len(), |_| None, async {
            match self.transport().await? {
                Transport::Standalone(mut transport) => pipeline.query_async(&mut transport).await,
                Transport::Cluster(mut transport) => pipeline.query_async(&mut transport).await,
            }
            .map_err(backend)
        })
        .await
    }

    pub(crate) async fn dedicated(&self) -> RedisResult<::redis::aio::MultiplexedConnection> {
        let Backend::Standalone(standalone) = &self.client else {
            return Err(RedisError::UnsupportedClusterOperation("dedicated"));
        };
        let config = AsyncConnectionConfig::new()
            .set_connection_timeout(Some(self.connect_timeout))
            .set_response_timeout(None);
        let client = match &standalone.discovery {
            Some(discovery) => discovery.primary().await.map_err(backend)?,
            None => standalone.client.clone(),
        };
        client
            .get_multiplexed_async_connection_with_config(&config)
            .await
            .map_err(backend)
    }

    pub(crate) async fn blocking_transport(&self) -> RedisResult<BlockingTransport<'_>> {
        // 每个阻塞消费者拥有独立传输，队列对每次等待设置期限。
        tokio::time::timeout(self.connect_timeout, async {
            match &self.client {
                Backend::Standalone(_) => self.dedicated().await.map(BlockingBackend::Standalone),
                Backend::Cluster(cluster) => cluster
                    .blocking_client
                    .get_async_generic_connection()
                    .await
                    .map(|transport| BlockingBackend::Cluster(cluster, transport))
                    .map_err(backend),
            }
        })
        .await
        .map_err(backend)?
        .map(|transport| BlockingTransport(transport, self.name()))
    }

    pub(crate) fn name(&self) -> &str {
        self.events
            .as_ref()
            .map_or("default", |(name, _)| name.as_str())
    }

    pub(crate) async fn packed_commands(
        &self,
        pipeline: &::redis::Pipeline,
        offset: usize,
        count: usize,
    ) -> RedisResult<Vec<Value>> {
        use ::redis::aio::ConnectionLike;
        trace_command(
            self.name(),
            None,
            pipeline.len(),
            |replies: &Vec<Value>| pipeline_error(replies),
            async {
                match self.transport().await? {
                    Transport::Standalone(mut transport) => {
                        transport.req_packed_commands(pipeline, offset, count).await
                    }
                    Transport::Cluster(mut transport) => {
                        transport.req_packed_commands(pipeline, offset, count).await
                    }
                }
                .map_err(backend)
            },
        )
        .await
    }

    async fn transport(&self) -> RedisResult<Transport> {
        self.transport
            .get_or_try_init(|| async {
                match &self.client {
                    Backend::Standalone(standalone) => Ok(Transport::Standalone(Shared::new(
                        standalone.client.clone(),
                        standalone.config.clone(),
                        standalone.discovery.clone(),
                    ))),
                    Backend::Cluster(cluster) => cluster
                        .client
                        .get_async_generic_connection()
                        .await
                        .map(Transport::Cluster),
                }
            })
            .await
            .cloned()
            .map_err(backend)
    }

    pub(crate) fn standalone_location(&self) -> Option<(i64, &::redis::ConnectionAddr)> {
        let Backend::Standalone(standalone) = &self.client else {
            return None;
        };
        let info = standalone.client.get_connection_info();
        Some((info.redis_settings().db(), info.addr()))
    }

    pub(crate) async fn server_id(&self) -> RedisResult<String> {
        let info: String = self.query(::redis::cmd("INFO").arg("server")).await?;
        info.lines()
            .find_map(|line| line.strip_prefix("run_id:").filter(|id| !id.is_empty()))
            .map(str::to_owned)
            .ok_or(RedisError::InvalidConfiguration)
    }

    pub(crate) async fn cluster_members(&self) -> RedisResult<HashSet<String>> {
        if !self.is_cluster() {
            let info: String = self.query(::redis::cmd("INFO").arg("cluster")).await?;
            match info
                .lines()
                .find_map(|line| line.strip_prefix("cluster_enabled:"))
            {
                Some("0") => return Ok(HashSet::new()),
                Some("1") => (),
                _ => return Err(RedisError::InvalidConfiguration),
            }
        }
        let status: String = self.query(::redis::cmd("CLUSTER").arg("INFO")).await?;
        if !status.lines().any(|line| line == "cluster_state:ok") {
            return Err(RedisError::InvalidConfiguration);
        }
        let nodes: String = self.query(::redis::cmd("CLUSTER").arg("NODES")).await?;
        let mut members = HashSet::new();
        for line in nodes.lines() {
            let id = line
                .split_whitespace()
                .next()
                .ok_or(RedisError::InvalidConfiguration)?;
            if id.len() != 40 || !id.bytes().all(|byte| byte.is_ascii_hexdigit()) {
                return Err(RedisError::InvalidConfiguration);
            }
            members.insert(id.to_owned());
        }
        if members.is_empty() {
            return Err(RedisError::InvalidConfiguration);
        }
        Ok(members)
    }

    /// Applies the connection prefix to a key used in a raw command.
    pub fn key(&self, key: &str) -> String {
        format!("{}{key}", self.prefix)
    }

    pub async fn get(&self, key: &str) -> RedisResult<Option<Vec<u8>>> {
        self.query(::redis::cmd("GET").arg(self.key(key))).await
    }

    pub async fn set(&self, key: &str, value: &[u8]) -> RedisResult<()> {
        self.query(::redis::cmd("SET").arg(self.key(key)).arg(value))
            .await
    }

    /// 写入具有服务端有效期的值，正的亚秒时长向上取整。
    pub async fn set_ex(
        &self,
        key: &str,
        value: &[u8],
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> RedisResult<()> {
        self.query(
            ::redis::cmd("SETEX")
                .arg(self.key(key))
                .arg(expiry_seconds(ttl))
                .arg(value),
        )
        .await
    }

    /// 更新现有键的服务端有效期。
    pub async fn expire(
        &self,
        key: &str,
        ttl: impl Into<crate::time::ExactDuration>,
    ) -> RedisResult<bool> {
        let seconds = i64::try_from(expiry_seconds(ttl)).unwrap_or(i64::MAX);
        self.query(::redis::cmd("EXPIRE").arg(self.key(key)).arg(seconds))
            .await
    }

    /// 返回 Redis 原生的剩余秒数，-1 表示永久，-2 表示键不存在。
    pub async fn ttl(&self, key: &str) -> RedisResult<i64> {
        self.query(::redis::cmd("TTL").arg(self.key(key))).await
    }

    pub async fn command(&self, method: &str, parameters: &[&[u8]]) -> RedisResult<Value> {
        let mut command = ::redis::cmd(method);
        for parameter in parameters {
            command.arg(*parameter);
        }
        self.query(&command).await
    }

    pub(crate) async fn standalone_subscription(
        &self,
        names: Vec<Vec<u8>>,
        pattern: bool,
    ) -> RedisResult<Subscription> {
        let Backend::Standalone(standalone) = &self.client else {
            return Err(RedisError::UnsupportedClusterOperation("subscriptions"));
        };
        if names.is_empty() {
            return Err(RedisError::InvalidConfiguration);
        }
        Subscription::open(
            standalone.client.clone(),
            standalone.discovery.clone(),
            self.connect_timeout,
            names,
            pattern,
        )
        .await
    }

    async fn subscription(&self, names: &[&str], pattern: bool) -> RedisResult<Subscription> {
        if names.is_empty() {
            return Err(crate::redis::RedisError::InvalidConfiguration);
        }
        match &self.client {
            Backend::Standalone(_) => {
                self.standalone_subscription(::redis::ToRedisArgs::to_redis_args(&names), pattern)
                    .await
            }
            Backend::Cluster(cluster) => {
                let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
                let mut transport = cluster
                    .client
                    .get_async_connection_with_config(ClusterConfig::new().set_push_sender(sender))
                    .await
                    .map_err(backend)?;
                if pattern {
                    transport.psubscribe(names).await.map_err(backend)?;
                } else {
                    transport.subscribe(names).await.map_err(backend)?;
                }
                Ok(Subscription::cluster(transport, receiver))
            }
        }
    }
}

fn pipeline_error(replies: &[Value]) -> Option<&str> {
    replies.iter().find_map(|value| match value {
        Value::ServerError(error) => Some(error.code()),
        _ => None,
    })
}

async fn trace_command<T>(
    connection: &str,
    command: Option<&::redis::Cmd>,
    commands: usize,
    reply_error: impl FnOnce(&T) -> Option<&str>,
    operation: impl Future<Output = RedisResult<T>>,
) -> RedisResult<T> {
    let span = tracing::debug_span!(
        target: "redis",
        "redis",
        otel.name = tracing::field::Empty,
        otel.kind = "client",
        otel.status_code = tracing::field::Empty,
        sentry.name = tracing::field::Empty,
        sentry.op = "db.redis",
        db.system.name = "redis",
        db.response.status_code = tracing::field::Empty,
        error.type = tracing::field::Empty,
        db.operation.name = tracing::field::Empty,
    );
    let logging = tracing::enabled!(target: "redis", tracing::Level::DEBUG);
    if span.is_disabled() && !logging {
        return operation.await;
    }
    let name = match command {
        None => std::borrow::Cow::Borrowed("PIPELINE"),
        Some(command) => match command.args_iter().next() {
            Some(::redis::Arg::Simple(raw))
                if !raw.is_empty()
                    && raw.len() <= 64
                    && raw.iter().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.' | b'-')
                    }) =>
            {
                std::borrow::Cow::Owned(String::from_utf8_lossy(raw).to_ascii_uppercase())
            }
            _ => std::borrow::Cow::Borrowed("REDIS"),
        },
    };
    span.record("otel.name", name.as_ref());
    span.record("sentry.name", name.as_ref());
    span.record("db.operation.name", name.as_ref());
    let started = std::time::Instant::now();
    let result = operation.instrument(span.clone()).await;
    let code = match &result {
        Ok(reply) => reply_error(reply),
        Err(error) => {
            use std::error::Error as _;
            Some(
                error
                    .source()
                    .and_then(|source| source.downcast_ref::<::redis::RedisError>())
                    .and_then(|source| source.code())
                    .unwrap_or("_OTHER"),
            )
        }
    };
    let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
    if let Some(raw) = code {
        // 服务端消息可能回显键名、脚本或认证参数，只记录规范化错误码。
        let code = crate::redis::diagnostic_code(raw);
        span.record("otel.status_code", "ERROR");
        span.record("db.response.status_code", code);
        span.record("error.type", code);
        #[cfg(feature = "opentelemetry")]
        crate::foundation::observability::failure::record(
            &span,
            code,
            format!("redis error {code}"),
        );
        tracing::debug!(
            target: "redis", connection, command = %name, commands, duration_ms,
            error = code, "Redis command failed"
        );
    } else {
        tracing::debug!(
            target: "redis", connection, command = %name, commands, duration_ms,
            "Redis command executed"
        );
    }
    result
}

impl Contract for Connection {
    fn command<'a>(
        &'a self,
        method: &'a str,
        parameters: &'a [&'a [u8]],
    ) -> RedisFuture<'a, RedisResult<Value>> {
        Box::pin(self.command(method, parameters))
    }

    fn subscribe<'a>(
        &'a self,
        channels: &'a [&'a str],
    ) -> RedisFuture<'a, RedisResult<Subscription>> {
        Box::pin(self.subscription(channels, false))
    }

    fn psubscribe<'a>(
        &'a self,
        patterns: &'a [&'a str],
    ) -> RedisFuture<'a, RedisResult<Subscription>> {
        Box::pin(self.subscription(patterns, true))
    }
}
