//! 广播连接与投递队列。序列化后可直接用作 broadcasting 配置段。
use std::{collections::BTreeMap, fmt, time::Duration};

use super::Environment;
use crate::time::ExactDuration;

#[derive(Clone, Debug, serde::Serialize)]
pub struct Broadcasting {
    pub default: String,
    pub connections: BTreeMap<String, ConnectionConfig>,
    pub queue_connection: Option<String>,
    pub queue: Option<String>,
}

impl Default for Broadcasting {
    fn default() -> Self {
        Self {
            default: "discard".into(),
            connections: BTreeMap::from([
                ("discard".into(), ConnectionConfig::Discard),
                ("log".into(), ConnectionConfig::Log),
                ("reverb".into(), Reverb::default().into()),
            ]),
            queue_connection: None,
            queue: None,
        }
    }
}

impl Broadcasting {
    pub fn from_env(env: &Environment) -> Self {
        let setting = |key: &str| env.get(key).filter(|s| !s.is_empty()).map(str::to_owned);
        let mut config = Self {
            default: setting("BROADCAST_CONNECTION").unwrap_or_else(|| "discard".into()),
            queue_connection: setting("BROADCAST_QUEUE_CONNECTION"),
            queue: setting("BROADCAST_QUEUE"),
            ..Self::default()
        };
        config.add_connection("reverb", Reverb::from_env(env));
        config
    }

    pub fn add_connection(
        &mut self,
        name: impl Into<String>,
        connection: impl Into<ConnectionConfig>,
    ) -> &mut Self {
        self.connections.insert(name.into(), connection.into());
        self
    }

    pub fn connection(&self, name: &str) -> Result<&ConnectionConfig, String> {
        let connection = self
            .connections
            .get(name)
            .ok_or_else(|| format!("广播连接 {name} 未定义"))?;
        if let ConnectionConfig::Reverb(settings) = connection {
            settings.origin()?;
        }
        Ok(connection)
    }
}

#[derive(Clone, Debug, serde::Serialize)]
#[serde(tag = "driver", rename_all = "lowercase")]
#[non_exhaustive]
pub enum ConnectionConfig {
    Reverb(Reverb),
    Log,
    Discard,
}

impl From<Reverb> for ConnectionConfig {
    fn from(settings: Reverb) -> Self {
        Self::Reverb(settings)
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Reverb {
    pub app_id: String,
    pub key: String,
    pub secret: String,
    pub endpoint: String,
    pub timeout: ExactDuration,
}

impl fmt::Debug for Reverb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Reverb")
            .field("timeout", &self.timeout)
            .finish_non_exhaustive()
    }
}

impl Default for Reverb {
    fn default() -> Self {
        Self::new("", "", "")
    }
}

impl Reverb {
    pub fn new(
        app_id: impl Into<String>,
        key: impl Into<String>,
        secret: impl Into<String>,
    ) -> Self {
        Self {
            app_id: app_id.into(),
            key: key.into(),
            secret: secret.into(),
            endpoint: "http://localhost:8080".into(),
            timeout: Duration::from_secs(10).into(),
        }
    }

    pub fn from_env(env: &Environment) -> Self {
        let host = env.get("REVERB_HOST").unwrap_or("localhost");
        let host = match host.parse::<std::net::Ipv6Addr>() {
            Ok(ip) => format!("[{ip}]"),
            Err(_) => host.to_owned(),
        };
        let scheme = env.get("REVERB_SCHEME").unwrap_or("http");
        let port = env.get("REVERB_PORT").unwrap_or("8080");
        Self::new(
            env.get("REVERB_APP_ID").unwrap_or_default(),
            env.get("REVERB_APP_KEY").unwrap_or_default(),
            env.get("REVERB_APP_SECRET").unwrap_or_default(),
        )
        .endpoint(format!("{scheme}://{host}:{port}"))
    }

    #[must_use]
    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = endpoint.into();
        self
    }

    pub fn origin(&self) -> Result<url::Url, String> {
        if self.app_id.is_empty()
            || !self
                .app_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
            || self.key.is_empty()
            || self.key.contains(':')
            || self.secret.is_empty()
        {
            return Err("Reverb 应用凭据无效".into());
        }
        if self.timeout.is_zero()
            || std::time::Instant::now()
                .checked_add(*self.timeout)
                .is_none()
        {
            return Err("Reverb 请求超时必须为有限的正时长".into());
        }
        url::Url::parse(&self.endpoint)
            .ok()
            .filter(|url| {
                matches!(url.scheme(), "http" | "https")
                    && url.host().is_some()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.path() == "/"
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            .ok_or_else(|| "Reverb 端点必须是无凭据和路径的 HTTP 或 HTTPS 源地址".into())
    }
}
