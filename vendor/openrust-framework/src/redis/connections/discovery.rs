use ::redis::{
    Client, ConnectionAddr, RedisResult, TlsMode,
    sentinel::{Sentinel, SentinelNodeConnectionInfo},
};
use futures_util::{StreamExt, stream::FuturesUnordered};
use std::{sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::Instant};

#[derive(Clone)]
pub(super) struct Discovery(Arc<Config>);

struct Config {
    service: String,
    node: SentinelNodeConnectionInfo,
    timeout: Duration,
    state: Mutex<State>,
}

struct State {
    sentinels: Vec<Sentinel>,
    current: Option<(Instant, Client)>,
}

impl Discovery {
    pub(super) fn new(
        client: &Client,
        service: String,
        urls: Vec<String>,
        timeout: Duration,
    ) -> crate::redis::RedisResult<Self> {
        let invalid = || crate::redis::RedisError::InvalidConfiguration;
        if service.trim().is_empty()
            || service.chars().any(char::is_control)
            || urls.is_empty()
            || urls
                .iter()
                .any(|url| !url.starts_with("redis://") && !url.starts_with("rediss://"))
        {
            return Err(invalid());
        }
        let info = client.get_connection_info();
        let mut node = SentinelNodeConnectionInfo::default()
            .set_redis_connection_info(info.redis_settings().clone());
        match info.addr() {
            ConnectionAddr::Tcp(..) => {}
            ConnectionAddr::TcpTls {
                insecure: false, ..
            } => node = node.set_tls_mode(TlsMode::Secure),
            _ => return Err(invalid()),
        }
        if urls.iter().any(|url| url.starts_with("rediss://")) {
            crate::tls::install_crypto_provider();
        }
        let mut sentinels = Vec::new();
        let mut addresses = Vec::new();
        for url in urls {
            let client = Client::open(url).map_err(|_| invalid())?;
            let info = client.get_connection_info();
            if addresses.contains(info.addr())
                || matches!(info.addr(), ConnectionAddr::TcpTls { insecure: true, .. })
            {
                return Err(invalid());
            }
            addresses.push(info.addr().clone());
            sentinels.push(Sentinel::build(vec![info.clone()]).map_err(|_| invalid())?);
        }
        Ok(Self(Arc::new(Config {
            service,
            node,
            timeout,
            state: Mutex::new(State {
                sentinels,
                current: None,
            }),
        })))
    }

    // 不用静态地址兜底。发现失败时拒绝将写入发往不确定的旧主。
    pub(super) async fn primary(&self) -> RedisResult<Client> {
        tokio::time::timeout(self.0.timeout, async {
            let mut state = self.0.state.lock().await;
            if let Some((at, client)) = &state.current
                && at.elapsed() < Duration::from_secs(1)
            {
                return Ok(client.clone());
            }
            let client = self.resolve(&mut state.sentinels).await?;
            state.current = Some((Instant::now(), client.clone()));
            Ok(client)
        })
        .await
        .map_err(|_| {
            std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "Redis Sentinel 主节点发现超时",
            )
        })?
    }

    // 每个哨兵分别验证数据节点角色，按完成顺序计票，避免首个失联地址耗尽发现时限。
    async fn resolve(&self, sentinels: &mut [Sentinel]) -> RedisResult<Client> {
        let quorum = sentinels.len() / 2 + 1;
        let mut lookups = sentinels
            .iter_mut()
            .map(|sentinel| sentinel.async_master_for(&self.0.service, Some(&self.0.node)))
            .collect::<FuturesUnordered<_>>();
        let mut votes: Vec<(ConnectionAddr, usize)> = Vec::new();
        let mut last_error = None;
        while let Some(result) = lookups.next().await {
            let client = match result {
                Ok(client) => client,
                Err(error) => {
                    last_error = Some(error);
                    continue;
                }
            };
            let addr = client.get_connection_info().addr();
            let count = if let Some((_, count)) = votes.iter_mut().find(|(seen, _)| seen == addr) {
                *count += 1;
                *count
            } else {
                votes.push((addr.clone(), 1));
                1
            };
            if count >= quorum {
                return Ok(client);
            }
        }
        Err(last_error
            .unwrap_or_else(|| std::io::Error::other("Redis Sentinel 未取得主节点多数确认").into()))
    }

    pub(super) fn invalidate(&self, addr: &ConnectionAddr) {
        if let Ok(mut state) = self.0.state.try_lock()
            && state
                .current
                .as_ref()
                .is_some_and(|(_, client)| client.get_connection_info().addr() == addr)
        {
            state.current = None;
        }
    }
}
