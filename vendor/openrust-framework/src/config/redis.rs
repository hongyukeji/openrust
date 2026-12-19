//! Redis 命名连接。读取配置时不创建客户端或打开网络连接。
use std::{collections::BTreeMap, fmt, time::Duration};

use serde_json::{Value, json};

use super::{__read_section_env, ConfigError, Environment, typed::invalid};
use crate::time::ExactDuration;

const LOCAL: &str = "redis://127.0.0.1:6379";

#[derive(Clone, Debug)]
pub struct Redis {
    pub default: String,
    pub connections: BTreeMap<String, ConnectionConfig>,
}

impl Default for Redis {
    fn default() -> Self {
        Self::on_server(LOCAL, Some(0), Some(1))
    }
}

pub(crate) fn selects_database(url: &url::Url) -> bool {
    if url.scheme().ends_with("unix") {
        url.query_pairs().any(|(key, _)| key == "db")
    } else {
        !url.path().trim_matches('/').is_empty()
    }
}

impl Redis {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let url = env.get_utf8("REDIS_URL")?.unwrap_or(LOCAL);
        let mut redis = if url::Url::parse(url).is_ok_and(|parsed| selects_database(&parsed)) {
            Self::on_server(url, None, None)
        } else {
            let database = __read_section_env(env, &["REDIS_DB"])?.unwrap_or(0);
            let cache = __read_section_env(env, &["REDIS_CACHE_DB"])?.unwrap_or(1);
            Self::on_server(url, Some(database), Some(cache))
        };
        if let Some((service, urls)) = Self::sentinel_from_env(env)? {
            for connection in redis.connections.values_mut() {
                connection.source = Source::Sentinel {
                    url: url.into(),
                    service: service.clone(),
                    urls: urls.clone(),
                };
            }
        }
        Ok(redis)
    }

    /// 骨架与类型化配置共用哨兵环境变量，部分配置不能静默回退到静态主机。
    pub fn sentinel_from_env(
        env: &Environment,
    ) -> Result<Option<(String, Vec<String>)>, ConfigError> {
        let service = env.get_utf8("REDIS_SENTINEL_SERVICE")?;
        let urls = env.get_utf8("REDIS_SENTINEL_URLS")?;
        if service.is_none() && urls.is_none() {
            return Ok(None);
        }
        let service = service.unwrap_or_default().trim();
        let urls: Vec<_> = urls
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        if service.is_empty() || urls.is_empty() {
            return Err(invalid("redis.sentinel", "非空服务名和哨兵地址列表"));
        }
        Ok(Some((service.into(), urls)))
    }

    fn on_server(url: &str, database: Option<u32>, cache: Option<u32>) -> Self {
        let mut redis = Self {
            default: "default".into(),
            connections: BTreeMap::new(),
        };
        for (name, database) in [("default", database), ("cache", cache)] {
            redis.add_connection(
                name,
                ConnectionConfig {
                    database,
                    ..ConnectionConfig::new(url)
                },
            );
        }
        redis
    }

    pub fn add_connection(
        &mut self,
        name: impl Into<String>,
        connection: ConnectionConfig,
    ) -> &mut Self {
        self.connections.insert(name.into(), connection);
        self
    }

    /// 转换为骨架中 database.redis 使用的结构。
    pub fn into_value(self) -> Result<Value, ConfigError> {
        if !self.connections.contains_key(&self.default) {
            return Err(invalid("redis.default", "已注册的连接名"));
        }
        let mut config = json!({"options": {"default_connection": self.default}});
        for (name, connection) in self.connections {
            if name.is_empty() || matches!(name.as_str(), "client" | "options" | "clusters") {
                return Err(invalid("redis.connections", "非保留连接名"));
            }
            let definition = connection.definition()?;
            if definition.is_array() {
                config["clusters"][&name] = definition;
            } else {
                config[&name] = definition;
            }
        }
        Ok(config)
    }
}

#[derive(Clone, Debug)]
pub struct ConnectionConfig {
    pub source: Source,
    pub database: Option<u32>,
    pub connect_timeout: ExactDuration,
    pub response_timeout: Option<ExactDuration>,
}

impl ConnectionConfig {
    pub(crate) fn definition(&self) -> Result<Value, ConfigError> {
        let node = |url: &String| {
            if url.trim().is_empty() {
                return Err(invalid("redis.url", "非空 Redis 地址"));
            }
            Ok(json!({
                "url": url,
                "database_override": self.database,
                "connect_timeout": self.connect_timeout,
                "response_timeout": self.response_timeout,
            }))
        };
        match &self.source {
            Source::Url(url) => node(url),
            Source::Sentinel { url, service, urls } => {
                if service.trim().is_empty() || urls.is_empty() {
                    return Err(invalid("redis.sentinel", "非空服务名和哨兵地址列表"));
                }
                let mut config = node(url)?;
                config["sentinel"] = json!({"service":service,"urls":urls});
                Ok(config)
            }
            Source::Cluster(nodes) => {
                if nodes.is_empty() || self.database.unwrap_or(0) != 0 {
                    return Err(invalid("redis.clusters", "非空节点列表和数据库 0"));
                }
                nodes
                    .iter()
                    .map(node)
                    .collect::<Result<Vec<_>, _>>()
                    .map(Value::Array)
            }
        }
    }

    pub fn new(url: impl Into<String>) -> Self {
        Self::from_source(Source::Url(url.into()))
    }

    pub fn sentinel(
        url: impl Into<String>,
        service: impl Into<String>,
        urls: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self::from_source(Source::Sentinel {
            url: url.into(),
            service: service.into(),
            urls: urls.into_iter().map(Into::into).collect(),
        })
    }

    pub fn cluster(nodes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::from_source(Source::Cluster(nodes.into_iter().map(Into::into).collect()))
    }

    fn from_source(source: Source) -> Self {
        Self {
            source,
            database: None,
            connect_timeout: Duration::from_secs(1).into(),
            response_timeout: Some(Duration::from_secs(5).into()),
        }
    }

    #[must_use]
    pub const fn database(mut self, database: u32) -> Self {
        self.database = Some(database);
        self
    }

    #[must_use]
    pub fn connect_timeout(mut self, timeout: impl Into<ExactDuration>) -> Self {
        self.connect_timeout = timeout.into();
        self
    }

    #[must_use]
    pub fn response_timeout(mut self, timeout: impl Into<ExactDuration>) -> Self {
        self.response_timeout = Some(timeout.into());
        self
    }
}

#[derive(Clone)]
#[non_exhaustive]
pub enum Source {
    Url(String),
    Sentinel {
        url: String,
        service: String,
        urls: Vec<String>,
    },
    Cluster(Vec<String>),
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Url(_) => "Url([redacted])",
            Self::Sentinel { .. } => "Sentinel([redacted])",
            Self::Cluster(_) => "Cluster([redacted])",
        })
    }
}
