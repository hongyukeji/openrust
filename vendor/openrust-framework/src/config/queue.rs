//! 可写入配置缓存的队列连接与持久化设置。
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

use super::{__serialize_section, ConfigError, Environment};
use crate::time::ExactDuration;

mod sqs;
pub use sqs::{AwsCredentials, CloudQueue, SqsOverflow, SqsQueue};

#[derive(Clone, Debug, Serialize)]
pub struct Queue {
    pub default: String,
    pub connections: BTreeMap<String, ConnectionConfig>,
    pub failed: FailedJobs,
    #[serde(rename = "batching")]
    pub batches: DatabaseBatches,
}

impl Default for Queue {
    fn default() -> Self {
        let mut config = Self {
            default: "database".into(),
            connections: BTreeMap::new(),
            failed: FailedJobs::default(),
            batches: DatabaseBatches::default(),
        };
        config
            .add_connection("database", DatabaseQueue::new())
            .add_connection("redis", RedisQueue::new())
            .add_connection("sqs", SqsQueue::new())
            .add_connection("sync", ConnectionConfig::Sync)
            .add_connection("discard", ConnectionConfig::Discard);
        config
    }
}

impl Queue {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let mut config = Self {
            default: env
                .get_utf8("QUEUE_CONNECTION")?
                .unwrap_or("database")
                .into(),
            failed: DatabaseFailedJobs::from_env(env)?.into(),
            ..Self::default()
        };
        config
            .add_connection("database", DatabaseQueue::from_env(env)?)
            .add_connection("redis", RedisQueue::from_env(env)?)
            .add_connection("sqs", SqsQueue::from_env(env)?);
        if let Some(cloud) = CloudQueue::from_env(env)? {
            config.add_connection("cloud", cloud);
        }
        Ok(config)
    }

    pub fn add_connection(
        &mut self,
        name: impl Into<String>,
        connection: impl Into<ConnectionConfig>,
    ) -> &mut Self {
        self.connections.insert(name.into(), connection.into());
        self
    }

    pub fn into_value(self) -> Result<Value, ConfigError> {
        __serialize_section("queue", self)
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "driver", rename_all = "lowercase")]
#[non_exhaustive]
pub enum ConnectionConfig {
    Database(DatabaseQueue),
    Redis(RedisQueue),
    Sqs(SqsQueue),
    Cloud(CloudQueue),
    Sync,
    #[serde(rename = "null")]
    Discard,
    #[serde(untagged)]
    Custom(CustomConnection),
}

impl ConnectionConfig {
    pub fn custom(driver: impl Into<String>) -> CustomConnection {
        CustomConnection {
            driver: driver.into(),
            queue: "default".into(),
            settings: None,
            json: None,
        }
    }

    pub fn driver(&self) -> &str {
        match self {
            Self::Database(_) => "database",
            Self::Redis(_) => "redis",
            Self::Sqs(_) => "sqs",
            Self::Cloud(_) => "cloud",
            Self::Sync => "sync",
            Self::Discard => "discard",
            Self::Custom(connection) => &connection.driver,
        }
    }

    pub fn queue(&self) -> &str {
        match self {
            Self::Database(connection) => &connection.queue,
            Self::Redis(connection) => &connection.queue,
            Self::Sqs(connection) => &connection.queue,
            Self::Cloud(cloud) => &cloud.connection.queue,
            Self::Sync | Self::Discard => "default",
            Self::Custom(connection) => &connection.queue,
        }
    }
}

impl From<SqsQueue> for ConnectionConfig {
    fn from(connection: SqsQueue) -> Self {
        Self::Sqs(connection)
    }
}

impl From<CloudQueue> for ConnectionConfig {
    fn from(connection: CloudQueue) -> Self {
        Self::Cloud(connection)
    }
}

impl From<DatabaseQueue> for ConnectionConfig {
    fn from(connection: DatabaseQueue) -> Self {
        Self::Database(connection)
    }
}

impl From<RedisQueue> for ConnectionConfig {
    fn from(connection: RedisQueue) -> Self {
        Self::Redis(connection)
    }
}

macro_rules! database_options {
    ($ty:ident, $table:literal, $($field:ident = $default:literal),*) => {
        impl $ty {
            pub fn new() -> Self {
                Self { connection: None, table: $table.into(), $($field: $default.into(),)* }
            }

            #[must_use]
            pub fn connection(mut self, name: impl Into<String>) -> Self {
                self.connection = Some(name.into());
                self
            }

            #[must_use]
            pub fn table(mut self, name: impl Into<String>) -> Self {
                self.table = name.into();
                self
            }

            $(
                #[must_use]
                pub fn $field(mut self, name: impl Into<String>) -> Self {
                    self.$field = name.into();
                    self
                }
            )*
        }

        impl Default for $ty {
            fn default() -> Self {
                Self::new()
            }
        }
    };
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(default)]
pub struct DatabaseQueue {
    pub connection: Option<String>,
    pub table: String,
    pub queue: String,
}

database_options!(DatabaseQueue, "jobs", queue = "default");

impl DatabaseQueue {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        Ok(Self {
            connection: env.get_utf8("DB_QUEUE_CONNECTION")?.map(str::to_owned),
            table: env.get_utf8("DB_QUEUE_TABLE")?.unwrap_or("jobs").into(),
            queue: env.get_utf8("DB_QUEUE")?.unwrap_or("default").into(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DatabaseBatches {
    #[serde(rename = "database")]
    pub connection: Option<String>,
    pub table: String,
    pub jobs_table: String,
}

database_options!(
    DatabaseBatches,
    "job_batches",
    jobs_table = "job_batch_jobs"
);

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DatabaseFailedJobs {
    #[serde(rename = "database")]
    pub connection: Option<String>,
    pub table: String,
}

database_options!(DatabaseFailedJobs, "failed_jobs",);

impl DatabaseFailedJobs {
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        Ok(Self {
            connection: env
                .get_utf8("DB_QUEUE_FAILED_CONNECTION")?
                .map(str::to_owned),
            table: env
                .get_utf8("DB_QUEUE_FAILED_TABLE")?
                .unwrap_or("failed_jobs")
                .into(),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "driver")]
pub enum FailedJobs {
    #[serde(rename = "database-uuids")]
    Database(DatabaseFailedJobs),
    #[serde(rename = "null")]
    Discard,
}

impl Default for FailedJobs {
    fn default() -> Self {
        Self::Database(DatabaseFailedJobs::new())
    }
}

impl From<DatabaseFailedJobs> for FailedJobs {
    fn from(settings: DatabaseFailedJobs) -> Self {
        Self::Database(settings)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(default)]
pub struct RedisQueue {
    pub connection: String,
    pub queue: String,
    pub block_for: Option<ExactDuration>,
}

impl Default for RedisQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl RedisQueue {
    pub fn new() -> Self {
        Self {
            connection: "default".into(),
            queue: "default".into(),
            block_for: None,
        }
    }

    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        Ok(Self {
            connection: env
                .get_utf8("REDIS_QUEUE_CONNECTION")?
                .unwrap_or("default")
                .into(),
            queue: env.get_utf8("REDIS_QUEUE")?.unwrap_or("default").into(),
            block_for: None,
        })
    }

    #[must_use]
    pub fn connection(mut self, name: impl Into<String>) -> Self {
        self.connection = name.into();
        self
    }

    #[must_use]
    pub fn queue(mut self, name: impl Into<String>) -> Self {
        self.queue = name.into();
        self
    }

    #[must_use]
    pub fn block_for(mut self, duration: impl Into<ExactDuration>) -> Self {
        self.block_for = Some(duration.into());
        self
    }
}

impl From<CustomConnection> for ConnectionConfig {
    fn from(connection: CustomConnection) -> Self {
        Self::Custom(connection)
    }
}

#[derive(Clone, Serialize)]
pub struct CustomConnection {
    pub driver: String,
    pub queue: String,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "super::driver_settings::reject_runtime"
    )]
    pub settings: Option<super::DriverSettings>,
    #[serde(rename = "settings", skip_serializing_if = "Option::is_none")]
    pub(crate) json: Option<Value>,
}

impl CustomConnection {
    #[must_use]
    pub fn queue(mut self, queue: impl Into<String>) -> Self {
        self.queue = queue.into();
        self
    }

    pub fn settings(mut self, settings: impl std::fmt::Debug + Send + Sync + 'static) -> Self {
        self.settings = Some(super::DriverSettings::new(settings));
        self.json = None;
        self
    }

    pub fn json_settings(mut self, settings: impl Serialize) -> Result<Self, ConfigError> {
        self.settings = None;
        self.json = Some(__serialize_section("queue.connections.settings", settings)?);
        Ok(self)
    }
}

impl std::fmt::Debug for CustomConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomConnection")
            .field("driver", &self.driver)
            .field("queue", &self.queue)
            .finish_non_exhaustive()
    }
}
