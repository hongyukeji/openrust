use ::redis::{
    Client, ConnectionAddr, RedisResult, TlsMode,
    sentinel::{Sentinel, SentinelNodeConnectionInfo},
};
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
    sentinel: Sentinel,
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
        let sentinel = Sentinel::build(urls).map_err(|_| invalid())?;
        Ok(Self(Arc::new(Config {
            service,
            node,
            timeout,
            state: Mutex::new(State {
                sentinel,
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
            let client = state
                .sentinel
                .async_master_for(&self.0.service, Some(&self.0.node))
                .await?;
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
