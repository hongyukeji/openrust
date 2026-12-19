use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ::redis::{
    Client, Cmd, Pipeline, RedisError, RedisFuture, RedisResult, ServerErrorKind, Value,
    aio::{ConnectionLike, ConnectionManager, ConnectionManagerConfig},
};
use tokio::time::Instant;

#[derive(Clone)]
pub(super) struct Shared(Arc<Server>);

struct Server {
    client: Client,
    discovery: Option<super::discovery::Discovery>,
    config: ConnectionManagerConfig,
    current: Mutex<Option<Arc<Session>>>,
}

struct Session {
    address: ::redis::ConnectionAddr,
    manager: ConnectionManager,
    answered: Mutex<Instant>,
}

impl Shared {
    pub(super) fn new(
        client: Client,
        config: ConnectionManagerConfig,
        discovery: Option<super::discovery::Discovery>,
    ) -> Self {
        Self(Arc::new(Server {
            client,
            discovery,
            config,
            current: Mutex::new(None),
        }))
    }

    async fn session(&self) -> RedisResult<Arc<Session>> {
        let client = match &self.0.discovery {
            Some(d) => Some(d.primary().await?),
            None => None,
        };
        let client = client.as_ref().unwrap_or(&self.0.client);
        let mut current = self
            .0
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(session) = current.as_ref()
            && &session.address == client.get_connection_info().addr()
        {
            return Ok(session.clone());
        }
        let manager =
            ConnectionManager::new_lazy_with_config(client.clone(), self.0.config.clone())?;
        let session = Arc::new(Session {
            address: client.get_connection_info().addr().clone(),
            manager,
            answered: Mutex::new(Instant::now()),
        });
        *current = Some(session.clone());
        Ok(session)
    }

    fn forget(&self, used: &Arc<Session>) {
        let mut current = self
            .0
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // 旧请求迟到的错误不能撤销并发请求刚换上的连接。
        if current
            .as_ref()
            .is_some_and(|active| Arc::ptr_eq(active, used))
        {
            *current = None;
            if let Some(discovery) = &self.0.discovery {
                discovery.invalidate(&used.address);
            }
        }
    }

    async fn checked(&self) -> RedisResult<Arc<Session>> {
        let session = self.session().await?;
        let idle = session
            .answered
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .elapsed();
        if idle > Duration::from_secs(5) {
            match session
                .manager
                .clone()
                .req_packed_command(&::redis::cmd("PING"))
                .await
            {
                Err(error) if unusable(&error) => {
                    self.forget(&session);
                    return self.session().await;
                }
                Ok(_) => session.answered(),
                Err(_) => {}
            }
        }
        Ok(session)
    }

    async fn send<T>(
        &self,
        send: impl AsyncFnOnce(ConnectionManager) -> RedisResult<T>,
        rejected: impl FnOnce(&T) -> bool,
    ) -> RedisResult<T> {
        let session = self.checked().await?;
        let reply = send(session.manager.clone()).await;
        match &reply {
            Ok(value) if rejected(value) => self.forget(&session),
            Err(error) if unusable(error) => self.forget(&session),
            Ok(_) => session.answered(),
            Err(_) => {}
        }
        reply
    }

    async fn command(&self, cmd: &Cmd) -> RedisResult<Value> {
        self.send(
            async |mut manager| manager.req_packed_command(cmd).await,
            read_only,
        )
        .await
    }
}

impl Session {
    fn answered(&self) {
        *self.answered.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }
}

impl ConnectionLike for Shared {
    fn req_packed_command<'a>(&'a mut self, cmd: &'a Cmd) -> RedisFuture<'a, Value> {
        Box::pin(async move {
            let reply = self.command(cmd).await;
            // READONLY 明确拒绝了命令；断线则无法确认写入结果。
            let retry = match &reply {
                Ok(value) => read_only(value),
                Err(error) => error.is_connection_dropped() && is_read(cmd),
            };
            if retry {
                self.command(cmd).await
            } else {
                reply
            }
        })
    }

    fn req_packed_commands<'a>(
        &'a mut self,
        pipeline: &'a Pipeline,
        offset: usize,
        count: usize,
    ) -> RedisFuture<'a, Vec<Value>> {
        Box::pin(self.send(
            async move |mut manager| manager.req_packed_commands(pipeline, offset, count).await,
            |replies: &Vec<Value>| replies.iter().any(read_only),
        ))
    }

    fn get_db(&self) -> i64 {
        self.0.client.get_connection_info().redis_settings().db()
    }
}

fn unusable(error: &RedisError) -> bool {
    error.is_connection_dropped() || error.is_timeout()
}

fn read_only(value: &Value) -> bool {
    matches!(value, Value::ServerError(error) if error.kind() == Some(ServerErrorKind::ReadOnly))
}

fn is_read(cmd: &Cmd) -> bool {
    let Some(::redis::Arg::Simple(name)) = cmd.args_iter().next() else {
        return false;
    };
    READS
        .iter()
        .any(|read| name.eq_ignore_ascii_case(read.as_bytes()))
}

const READS: &[&str] = &[
    "bitcount",
    "bitpos",
    "dbsize",
    "dump",
    "exists",
    "geodist",
    "geohash",
    "geopos",
    "geosearch",
    "get",
    "getbit",
    "getrange",
    "hexists",
    "hget",
    "hgetall",
    "hkeys",
    "hlen",
    "hmget",
    "hstrlen",
    "hvals",
    "keys",
    "lindex",
    "llen",
    "lpos",
    "lrange",
    "mget",
    "ping",
    "pttl",
    "randomkey",
    "scard",
    "sdiff",
    "sinter",
    "sismember",
    "smembers",
    "smismember",
    "srandmember",
    "strlen",
    "sunion",
    "time",
    "ttl",
    "type",
    "xinfo",
    "xlen",
    "xpending",
    "xrange",
    "xrevrange",
    "zcard",
    "zcount",
    "zlexcount",
    "zmscore",
    "zrange",
    "zrank",
    "zrevrank",
    "zscore",
];

#[cfg(test)]
#[path = "../../../tests/unit/redis/connections/shared/tests.rs"]
mod tests;
