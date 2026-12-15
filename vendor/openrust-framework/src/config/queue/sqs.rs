use std::{fmt, path::PathBuf, str::FromStr};

use serde::{Deserialize, Serialize, Serializer};
use serde_json::json;

use crate::config::{ConfigError, Environment, typed::invalid};

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AwsCredentials {
    pub key: String,
    pub secret: String,
    pub token: Option<String>,
}

impl fmt::Debug for AwsCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AwsCredentials")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct SqsOverflow {
    pub store: Option<String>,
    pub always: bool,
}

impl SqsOverflow {
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn store(mut self, store: impl Into<String>) -> Self {
        self.store = Some(store.into());
        self
    }

    #[must_use]
    pub const fn always(mut self) -> Self {
        self.always = true;
        self
    }
}

impl Serialize for SqsOverflow {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        json!({"enabled": true, "store": self.store, "always": self.always}).serialize(serializer)
    }
}

fn flag(env: &Environment, name: &str) -> Result<bool, ConfigError> {
    match env.get_utf8(name)?.map(str::to_ascii_lowercase).as_deref() {
        None | Some("false" | "(false)" | "0") => Ok(false),
        Some("true" | "(true)" | "1") => Ok(true),
        _ => Err(invalid(name, "布尔值")),
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SqsQueue {
    pub region: Option<String>,
    pub prefix: String,
    pub suffix: String,
    pub queue: String,
    pub endpoint: Option<String>,
    #[serde(flatten)]
    pub credentials: Option<AwsCredentials>,
    pub overflow: Option<SqsOverflow>,
}

impl Default for SqsQueue {
    fn default() -> Self {
        Self {
            region: None,
            prefix: String::new(),
            suffix: String::new(),
            queue: "default".into(),
            endpoint: None,
            credentials: None,
            overflow: None,
        }
    }
}

impl SqsQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let mut config = Self {
            region: env.get_utf8("AWS_DEFAULT_REGION")?.map(str::to_owned),
            prefix: env.get_utf8("SQS_PREFIX")?.unwrap_or_default().into(),
            suffix: env.get_utf8("SQS_SUFFIX")?.unwrap_or_default().into(),
            queue: env.get_utf8("SQS_QUEUE")?.unwrap_or("default").into(),
            endpoint: env
                .get_utf8("AWS_ENDPOINT_URL_SQS")?
                .or(env.get_utf8("SQS_ENDPOINT")?)
                .map(str::to_owned),
            ..Self::new()
        };
        if let (Some(key), Some(secret)) = (
            env.get_utf8("AWS_ACCESS_KEY_ID")?,
            env.get_utf8("AWS_SECRET_ACCESS_KEY")?,
        ) {
            config.credentials = Some(AwsCredentials {
                key: key.into(),
                secret: secret.into(),
                token: env.get_utf8("AWS_SESSION_TOKEN")?.map(str::to_owned),
            });
        }
        if flag(env, "SQS_OVERFLOW_ENABLED")? {
            config.overflow = Some(SqsOverflow {
                store: env.get_utf8("SQS_OVERFLOW_STORE")?.map(str::to_owned),
                always: flag(env, "SQS_OVERFLOW_ALWAYS")?,
            });
        }
        Ok(config)
    }

    #[must_use]
    pub fn region(mut self, region: impl Into<String>) -> Self {
        self.region = Some(region.into());
        self
    }

    #[must_use]
    pub fn prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    #[must_use]
    pub fn suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self
    }

    #[must_use]
    pub fn endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.endpoint = Some(endpoint.into());
        self
    }

    #[must_use]
    pub fn queue(mut self, queue: impl Into<String>) -> Self {
        self.queue = queue.into();
        self
    }

    #[must_use]
    pub fn credentials(mut self, key: impl Into<String>, secret: impl Into<String>) -> Self {
        self.credentials = Some(AwsCredentials {
            key: key.into(),
            secret: secret.into(),
            token: None,
        });
        self
    }

    #[must_use]
    pub fn overflow(mut self, overflow: SqsOverflow) -> Self {
        self.overflow = Some(overflow);
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloudQueue {
    pub connection: SqsQueue,
    #[serde(
        default,
        serialize_with = "serialize_agent",
        deserialize_with = "deserialize_agent"
    )]
    pub agent: Option<PathBuf>,
    pub events: String,
}

fn deserialize_agent<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<PathBuf>, D::Error> {
    #[derive(Deserialize)]
    struct Agent {
        enabled: bool,
        socket: Option<PathBuf>,
    }
    let agent = Agent::deserialize(input)?;
    Ok(agent.socket.filter(|_| agent.enabled))
}

fn serialize_agent<S: Serializer>(
    agent: &Option<PathBuf>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    json!({"enabled": agent.is_some(), "socket": agent}).serialize(serializer)
}

impl CloudQueue {
    pub(super) fn from_env(env: &Environment) -> Result<Option<Self>, ConfigError> {
        let Some(raw) = env.get_utf8("MANAGED_CLOUD_QUEUES_CONFIG")? else {
            return Ok(None);
        };
        let mut cloud: Self = raw
            .parse()
            .map_err(|_| invalid("MANAGED_CLOUD_QUEUES_CONFIG", "托管队列 JSON 配置"))?;
        if let Some(address) = env.get_utf8("MANAGED_CLOUD_LOG_SOCKET")? {
            cloud.events = address.into();
        }
        if cloud.connection.overflow.is_none() && flag(env, "CLOUD_QUEUE_OVERFLOW_ENABLED")? {
            cloud.connection.overflow = Some(SqsOverflow {
                store: env
                    .get_utf8("CLOUD_QUEUE_OVERFLOW_STORE")?
                    .map(str::to_owned),
                always: flag(env, "CLOUD_QUEUE_OVERFLOW_ALWAYS")?,
            });
        }
        Ok(Some(cloud))
    }
}

impl FromStr for CloudQueue {
    type Err = serde_json::Error;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        #[derive(Deserialize)]
        struct Config {
            connection: Connection,
            agent: Option<Agent>,
        }
        #[derive(Deserialize)]
        struct Agent {
            #[serde(default)]
            enabled: bool,
            socket: Option<PathBuf>,
        }
        #[derive(Deserialize)]
        struct Connection {
            region: Option<String>,
            prefix: Option<String>,
            suffix: Option<String>,
            queue: Option<String>,
            key: Option<String>,
            secret: Option<String>,
            token: Option<String>,
            overflow: Option<Overflow>,
        }
        #[derive(Deserialize)]
        struct Overflow {
            #[serde(default)]
            enabled: bool,
            store: Option<String>,
            #[serde(default)]
            always: bool,
        }
        let config: Config = serde_json::from_str(raw)?;
        let source = config.connection;
        let credentials = source
            .key
            .filter(|s| !s.is_empty())
            .zip(source.secret.filter(|s| !s.is_empty()))
            .map(|(key, secret)| AwsCredentials {
                key,
                secret,
                token: source.token.filter(|s| !s.is_empty()),
            });
        Ok(Self {
            connection: SqsQueue {
                region: source.region,
                queue: source.queue.unwrap_or_else(|| "default".into()),
                prefix: source.prefix.unwrap_or_default(),
                suffix: source.suffix.unwrap_or_default(),
                endpoint: None,
                credentials,
                overflow: source.overflow.filter(|o| o.enabled).map(|o| SqsOverflow {
                    store: o.store.filter(|s| !s.is_empty()),
                    always: o.always,
                }),
            },
            agent: config.agent.filter(|agent| agent.enabled).map(|agent| {
                agent
                    .socket
                    .unwrap_or_else(|| "/tmp/cloud-agent.sock".into())
            }),
            events: "unix:///tmp/cloud-init.sock".into(),
        })
    }
}
