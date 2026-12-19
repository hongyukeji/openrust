use std::{
    collections::HashMap,
    sync::{
        Arc, Condvar, Mutex, RwLock,
        atomic::{AtomicBool, Ordering},
    },
    thread::ThreadId,
    time::Duration,
};

use ::redis::{
    Client, ClientTlsConfig, ConnectionAddr, ConnectionInfo, IntoConnectionInfo, ProtocolVersion,
    TlsCertificates, aio::ConnectionManagerConfig, cluster::ClusterClient,
};
use serde::Deserialize;

use crate::contracts::{config::Repository, redis::Factory};

use super::{RedisError, RedisResult, connections::Connection};

type Connector = dyn Fn(&serde_json::Value, &str) -> RedisResult<Connection> + Send + Sync;

/// Resolves named Redis connections and manages their lifecycle.
pub struct RedisManager {
    config: Arc<dyn Repository>,
    registry: Mutex<Registry>,
    ready: Condvar,
    pub(crate) events: Arc<CommandEvents>,
    custom_creators: RwLock<HashMap<String, Arc<Connector>>>,
}

type ConnectionKey = (String, bool);

#[derive(Default)]
struct Registry {
    connections: HashMap<ConnectionKey, Arc<Connection>>,
    building: HashMap<ConnectionKey, Arc<ThreadId>>,
    waiting: HashMap<ThreadId, ConnectionKey>,
    // None 遮蔽应用配置中的同名定义，直到再次注册。
    overrides: HashMap<String, Option<crate::config::redis::ConnectionConfig>>,
}

impl Registry {
    fn purge(&mut self, name: &str) {
        self.connections.retain(|(cached, _), _| cached != name);
        self.building.retain(|(cached, _), _| cached != name);
        self.waiting.retain(|_, (cached, _)| cached != name);
    }
}

// 清理失败、提前返回或 panic 的初始化；替换配置后旧工厂不能发布结果。
struct Building<'a> {
    manager: &'a RedisManager,
    key: ConnectionKey,
    owner: Arc<ThreadId>,
    result: Option<Arc<Connection>>,
}

impl Drop for Building<'_> {
    fn drop(&mut self) {
        let mut registry = self
            .manager
            .registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if registry
            .building
            .get(&self.key)
            .is_some_and(|owner| Arc::ptr_eq(owner, &self.owner))
        {
            registry.building.remove(&self.key);
            registry.waiting.retain(|_, key| *key != self.key);
            if let Some(connection) = self.result.take() {
                registry.connections.insert(self.key.clone(), connection);
            }
            self.manager.ready.notify_all();
        }
    }
}

#[derive(Default)]
pub(crate) struct CommandEvents {
    pub(crate) dispatcher: RwLock<Option<Arc<crate::events::Dispatcher>>>,
    pub(crate) enabled: AtomicBool,
}

#[derive(Deserialize)]
#[serde(default)]
struct Settings {
    url: Option<String>,
    host: String,
    port: u16,
    username: Option<String>,
    password: Option<String>,
    database: i64,
    database_override: Option<u32>,
    connect_timeout: Duration,
    response_timeout: Option<Duration>,
    max_retries: usize,
    backoff_base: u64,
    backoff_cap: u64,
}

#[derive(Deserialize)]
struct TlsFiles {
    ca: Option<std::path::PathBuf>,
    cert: Option<std::path::PathBuf>,
    key: Option<std::path::PathBuf>,
}

fn tls_certificates(config: &serde_json::Value) -> RedisResult<Option<TlsCertificates>> {
    let Some(files) = config
        .pointer("/options/tls")
        .filter(|value| !value.is_null())
    else {
        return Ok(None);
    };
    let files: TlsFiles =
        serde_json::from_value(files.clone()).map_err(|_| RedisError::InvalidConfiguration)?;
    let read = |path| std::fs::read(path).map_err(|_| RedisError::InvalidConfiguration);
    let client_tls = match (files.cert, files.key) {
        (Some(cert), Some(key)) => Some(ClientTlsConfig {
            client_cert: read(cert)?,
            client_key: read(key)?,
        }),
        (None, None) => None,
        _ => return Err(RedisError::InvalidConfiguration),
    };
    Ok(Some(TlsCertificates {
        client_tls,
        root_cert: files.ca.map(read).transpose()?,
    }))
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            url: None,
            host: "127.0.0.1".into(),
            port: 6379,
            username: None,
            password: None,
            database: 0,
            database_override: None,
            connect_timeout: Duration::from_secs(1),
            response_timeout: Some(Duration::from_secs(5)),
            max_retries: 3,
            backoff_base: 100,
            backoff_cap: 1000,
        }
    }
}

impl RedisManager {
    /// 只保存定义；单条连接配置错误在解析该名称时返回。
    pub fn new(config: &crate::config::redis::Redis) -> Self {
        let repository = crate::config::Repository::new(std::collections::BTreeMap::from([(
            "database".into(),
            serde_json::json!({"redis": {"options": {"default_connection": config.default}}}),
        )]));
        let mut manager = Self::from_repository(Arc::new(repository));
        let registry = manager.registry.get_mut().unwrap();
        for (name, connection) in &config.connections {
            registry
                .overrides
                .insert(name.clone(), Some(connection.clone()));
        }
        manager
    }

    pub fn from_repository(config: Arc<dyn Repository>) -> Self {
        Self {
            config,
            registry: Mutex::default(),
            ready: Condvar::new(),
            events: Arc::default(),
            custom_creators: RwLock::default(),
        }
    }

    pub fn set_event_dispatcher(&self, dispatcher: Arc<crate::events::Dispatcher>) {
        *self
            .events
            .dispatcher
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Some(dispatcher);
    }

    pub fn enable_events(&self) {
        self.events.enabled.store(true, Ordering::Release);
    }

    pub fn disable_events(&self) {
        self.events.enabled.store(false, Ordering::Release);
    }

    /// 清除后续解析的缓存；已交给消费者的连接仍有效。
    pub fn purge(&self, name: &str) {
        self.registry.lock().unwrap().purge(name);
        self.ready.notify_all();
    }

    pub fn purge_raw(&self, name: Option<&str>) {
        self.purge(&self.connection_name(name));
    }

    pub fn add_connection(
        &self,
        name: impl Into<String>,
        connection: crate::config::redis::ConnectionConfig,
    ) {
        let name = name.into();
        let mut registry = self.registry.lock().unwrap();
        registry.purge(&name);
        registry.overrides.insert(name, Some(connection));
        self.ready.notify_all();
    }

    pub fn remove_connection(&self, name: &str) {
        let mut registry = self.registry.lock().unwrap();
        registry.purge(name);
        registry.overrides.insert(name.into(), None);
        self.ready.notify_all();
    }

    pub fn default_connection(&self) -> RedisResult<super::Connection> {
        self.connection(&self.connection_name(None))
    }

    pub fn connection(&self, name: &str) -> RedisResult<super::Connection> {
        self.resolve_connection(name, false).map(super::Connection)
    }

    pub fn extend(
        &self,
        driver: impl Into<String>,
        callback: impl Fn(&serde_json::Value, &str) -> RedisResult<Connection> + Send + Sync + 'static,
    ) -> &Self {
        self.custom_creators
            .write()
            .unwrap()
            .insert(driver.into(), Arc::new(callback));
        self
    }

    fn connection_name(&self, name: Option<&str>) -> String {
        if let Some(name) = name.filter(|name| !name.is_empty()) {
            return name.to_owned();
        }
        self.config
            .get("database.redis.options.default_connection")
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "default".into())
    }

    pub fn raw_connection(&self, name: Option<&str>) -> RedisResult<Arc<Connection>> {
        self.resolve_connection(&self.connection_name(name), false)
    }

    /// 按名称选择集群配置，即使存在同名的单节点连接。
    pub fn cluster_connection(&self, name: &str) -> RedisResult<Arc<Connection>> {
        self.resolve_connection(name, true)
    }

    fn resolve_connection(&self, name: &str, cluster_only: bool) -> RedisResult<Arc<Connection>> {
        let cache_key = (name.to_owned(), cluster_only);
        let mut registry = self
            .registry
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let caller = std::thread::current().id();
        while let Some(owner) = registry.building.get(&cache_key) {
            // 同步工厂每个线程最多等待一个名称，沿等待链检查跨线程循环。
            let mut next = **owner;
            loop {
                if next == caller {
                    return Err(RedisError::InvalidConfiguration);
                }
                let Some(parent) = registry
                    .waiting
                    .get(&next)
                    .and_then(|key| registry.building.get(key))
                else {
                    break;
                };
                next = **parent;
            }
            registry.waiting.insert(caller, cache_key.clone());
            registry = self
                .ready
                .wait(registry)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            registry.waiting.remove(&caller);
        }
        if let Some(connection) = registry.connections.get(&cache_key) {
            return Ok(connection.clone());
        }
        let definition = match registry.overrides.get(name) {
            Some(None) => return Err(RedisError::UnknownConnection { name: name.into() }),
            Some(Some(connection)) => Some(
                connection
                    .definition()
                    .map_err(|_| RedisError::InvalidConfiguration)?,
            ),
            None => None,
        };
        let owner = Arc::new(caller);
        registry.building.insert(cache_key.clone(), owner.clone());
        drop(registry);
        let mut building = Building {
            manager: self,
            key: cache_key,
            owner,
            result: None,
        };
        let config = self.config.get("database.redis").unwrap_or_default();
        let prefix = match config.pointer("/options/prefix") {
            None | Some(serde_json::Value::Null) => String::new(),
            Some(serde_json::Value::String(prefix)) => prefix.clone(),
            _ => return Err(RedisError::InvalidConfiguration),
        };
        // 类型化定义独立存放，不把连接名解释为骨架配置中的保留字段。
        let (direct, seeds) = match definition.as_ref() {
            Some(nodes) if nodes.is_array() => (None, Some(nodes)),
            Some(node) => (Some(node), None),
            None => (
                config.get(name).filter(|value| {
                    !value.is_null() && !matches!(name, "options" | "clusters" | "client")
                }),
                config
                    .get("clusters")
                    .and_then(|clusters| clusters.get(name))
                    .filter(|_| name != "options"),
            ),
        };
        let direct = direct.filter(|_| !cluster_only);
        let driver = config
            .get("client")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("redis");
        let creator = self.custom_creators.read().unwrap().get(driver).cloned();
        let connection = if let Some(creator) = creator {
            creator(
                direct.ok_or_else(|| RedisError::UnknownConnection { name: name.into() })?,
                &prefix,
            )?
        } else if driver != "redis" {
            return Err(RedisError::InvalidConfiguration);
        } else if let Some(value) = direct {
            let settings: Settings = serde_json::from_value(value.clone())
                .map_err(|_| RedisError::InvalidConfiguration)?;
            settings.connect(&config, value.get("sentinel"), prefix)?
        } else if let Some(seeds) = seeds {
            cluster_connection(&config, seeds, prefix)?
        } else {
            return Err(RedisError::UnknownConnection { name: name.into() });
        };
        let connection = Arc::new(connection.with_events(name, self.events.clone()));
        building.result = Some(connection.clone());
        Ok(connection)
    }
}

impl Factory for RedisManager {
    fn connection(
        &self,
        name: Option<&str>,
    ) -> RedisResult<Arc<dyn crate::contracts::redis::Connection>> {
        Ok(self.raw_connection(name)?)
    }
}

impl Settings {
    fn connect(
        self,
        settings: &serde_json::Value,
        sentinel: Option<&serde_json::Value>,
        prefix: String,
    ) -> RedisResult<Connection> {
        let config = ConnectionManagerConfig::new()
            .set_number_of_retries(self.max_retries)
            .set_min_delay(Duration::from_millis(self.backoff_base))
            .set_max_delay(Duration::from_millis(self.backoff_cap))
            .set_connection_timeout(Some(self.connect_timeout))
            .set_response_timeout(self.response_timeout);
        let connect_timeout = self.connect_timeout;
        let info = self.connection_info()?;
        let client = match info.addr() {
            ConnectionAddr::TcpTls { .. } => match tls_certificates(settings)? {
                Some(certs) => Client::build_with_tls(info, certs),
                None => Client::open(info),
            },
            _ => Client::open(info),
        }
        .map_err(|_| RedisError::InvalidConfiguration)?;
        let connection =
            Connection::new(client, config, prefix).with_connect_timeout(connect_timeout);
        match sentinel.filter(|v| !v.is_null()) {
            None => Ok(connection),
            Some(value) => {
                if settings
                    .pointer("/options/tls")
                    .is_some_and(|v| !v.is_null())
                {
                    return Err(RedisError::InvalidConfiguration);
                }
                #[derive(Deserialize)]
                struct Discovery {
                    service: String,
                    urls: Vec<String>,
                }
                let discovery: Discovery = serde_json::from_value(value.clone())
                    .map_err(|_| RedisError::InvalidConfiguration)?;
                connection.with_sentinel(discovery.service, discovery.urls)
            }
        }
    }

    fn connection_info(self) -> RedisResult<ConnectionInfo> {
        if self.database < 0 || self.backoff_base > self.backoff_cap {
            return Err(RedisError::InvalidConfiguration);
        }
        let info = if let Some(url) = self.url.filter(|url| !url.is_empty()) {
            let parsed = url::Url::parse(&url).map_err(|_| RedisError::InvalidConfiguration)?;
            if !matches!(parsed.scheme(), "redis" | "rediss")
                && !(cfg!(unix) && matches!(parsed.scheme(), "unix" | "redis+unix"))
            {
                return Err(RedisError::InvalidConfiguration);
            }
            let info = url
                .into_connection_info()
                .map_err(|_| RedisError::InvalidConfiguration)?;
            let mut settings = info.redis_settings().clone();
            if let Some(database) = self.database_override {
                settings = settings.set_db(i64::from(database));
            } else if !crate::config::redis::selects_database(&parsed) {
                settings = settings.set_db(self.database);
            }
            if parsed.username().is_empty()
                && let Some(username) = self.username
            {
                settings = settings.set_username(username);
            }
            if parsed.password().is_none()
                && let Some(password) = self.password
            {
                settings = settings.set_password(password);
            }
            info.set_redis_settings(settings)
        } else {
            if self.host.is_empty() || self.port == 0 {
                return Err(RedisError::InvalidConfiguration);
            }
            let mut settings = ::redis::RedisConnectionInfo::default().set_db(self.database);
            if let Some(username) = self.username {
                settings = settings.set_username(username);
            }
            if let Some(password) = self.password {
                settings = settings.set_password(password);
            }
            "redis://127.0.0.1/"
                .into_connection_info()
                .expect("valid Redis address")
                .set_addr(ConnectionAddr::Tcp(self.host, self.port))
                .set_redis_settings(settings)
        };
        if matches!(info.addr(), ConnectionAddr::TcpTls { .. }) {
            crate::tls::install_crypto_provider();
        }
        Ok(info)
    }
}

fn cluster_connection(
    config: &serde_json::Value,
    seeds: &serde_json::Value,
    prefix: String,
) -> RedisResult<Connection> {
    if config
        .pointer("/options/cluster")
        .is_some_and(|mode| mode.as_str() != Some("redis"))
    {
        return Err(RedisError::InvalidConfiguration);
    }
    let settings: Vec<Settings> =
        serde_json::from_value(seeds.clone()).map_err(|_| RedisError::InvalidConfiguration)?;
    let first = settings.first().ok_or(RedisError::InvalidConfiguration)?;
    let connect_timeout = first.connect_timeout;
    let response_timeout = first.response_timeout;
    const EXPONENT_BASE: u64 = 2;
    const EXPONENT_FACTOR: u64 = 10;
    let retries = u32::try_from(first.max_retries).map_err(|_| RedisError::InvalidConfiguration)?;
    let min_wait = first.backoff_base;
    let max_wait = first.backoff_cap;
    // The native client computes its exponential delay before clamping it.
    if EXPONENT_BASE
        .checked_pow(retries.saturating_add(1))
        .and_then(|exponent| exponent.checked_mul(EXPONENT_FACTOR))
        .is_none()
        || min_wait == u64::MAX
    {
        return Err(RedisError::InvalidConfiguration);
    }
    let seeds = settings
        .into_iter()
        .map(|settings| {
            let info = settings.connection_info()?;
            if info.redis_settings().db() != 0 {
                return Err(RedisError::InvalidConfiguration);
            }
            let redis = info
                .redis_settings()
                .clone()
                .set_protocol(ProtocolVersion::RESP3);
            Ok(info.set_redis_settings(redis))
        })
        .collect::<RedisResult<Vec<_>>>()?;
    let mut seed = seeds[0].clone();
    let certs = if matches!(seed.addr(), ConnectionAddr::TcpTls { .. }) {
        tls_certificates(config)?
    } else {
        None
    };
    if let Some(certs) = &certs {
        seed = Client::build_with_tls(seed, certs.clone())
            .map_err(|_| RedisError::InvalidConfiguration)?
            .get_connection_info()
            .clone();
    }
    let build = |timeout| {
        // 写入后网络失败不能安全重试，只跟随显式重定向。
        let mut builder = ClusterClient::builder(seeds.clone())
            .retries(0)
            .retry_wait_formula(EXPONENT_FACTOR, EXPONENT_BASE)
            .min_retry_wait(min_wait)
            .max_retry_wait(max_wait)
            .connection_timeout(connect_timeout);
        if let Some(timeout) = timeout {
            builder = builder.response_timeout(timeout);
        }
        if let Some(certs) = &certs {
            builder = builder.certs(certs.clone());
        }
        builder
            .build()
            .map_err(|_| RedisError::InvalidConfiguration)
    };
    Ok(Connection::cluster(
        build(response_timeout)?,
        build(None)?,
        seed,
        retries,
        prefix,
        connect_timeout,
        response_timeout,
    ))
}
