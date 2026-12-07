//! 浏览器第三方登录的类型化客户端配置。

use std::{collections::BTreeMap, fmt};

use serde::{Deserialize, Serialize};

use super::{ConfigSection, Environment};

/// 可注入为 `Section<Social>` 的 OAuth 客户端配置。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct Social {
    pub clients: BTreeMap<String, Credentials>,
    pub github_url: String,
    pub microsoft_tenant: String,
}

impl Default for Social {
    fn default() -> Self {
        Self {
            clients: BTreeMap::new(),
            github_url: "https://github.com".into(),
            microsoft_tenant: "common".into(),
        }
    }
}

impl ConfigSection for Social {
    const KEY: &'static str = "social";
}

impl Social {
    pub fn from_env(environment: &Environment) -> Self {
        let defaults = Self::default();
        let clients = environment
            .keys()
            .filter_map(|key| key.strip_suffix("_CLIENT_ID"))
            .filter(|prefix| !prefix.is_empty())
            .filter_map(|prefix| {
                let credentials = Credentials::from_env(environment, prefix)?;
                Some((prefix.to_ascii_lowercase(), credentials))
            })
            .collect();
        Self {
            clients,
            github_url: environment
                .get("GITHUB_URL")
                .map_or(defaults.github_url, str::to_owned),
            microsoft_tenant: environment
                .get("MICROSOFT_TENANT")
                .map_or(defaults.microsoft_tenant, str::to_owned),
        }
    }

    #[must_use]
    pub fn client(&self, provider: &str) -> Option<&Credentials> {
        self.clients
            .get(&provider.to_ascii_lowercase().replace('-', "_"))
    }

    #[must_use]
    pub fn env_prefix(provider: &str) -> String {
        provider.to_ascii_uppercase().replace('-', "_")
    }
}

/// 单个 OAuth 客户端的应用凭据。
#[derive(Clone, Deserialize, Serialize)]
pub struct Credentials {
    pub client_id: String,
    pub client_secret: String,
    pub redirect: Option<String>,
}

impl Credentials {
    pub fn from_env(environment: &Environment, prefix: &str) -> Option<Self> {
        Some(Self {
            client_id: environment.get(&format!("{prefix}_CLIENT_ID"))?.into(),
            client_secret: environment.get(&format!("{prefix}_CLIENT_SECRET"))?.into(),
            redirect: environment
                .get(&format!("{prefix}_REDIRECT_URI"))
                .map(str::to_owned),
        })
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Credentials")
            .field("client_id", &self.client_id)
            .field("client_secret", &"[redacted]")
            .field("redirect", &self.redirect)
            .finish()
    }
}
