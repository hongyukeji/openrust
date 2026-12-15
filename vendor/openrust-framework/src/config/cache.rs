use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::{self, File},
    io::{self, BufReader, ErrorKind},
    path::{Path, PathBuf},
};

use crate::foundation::bootstrap::LoadEnvironmentVariables;

use super::{ConfigError, Environment, EnvironmentOptions, EnvironmentSource, Value};

use crate::time::ExactDuration;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cache {
    pub default: String,
    pub prefix: String,
    pub stores: BTreeMap<String, StoreConfig>,
}

impl super::ConfigSection for Cache {
    const KEY: &'static str = "cache";
}

impl Default for Cache {
    fn default() -> Self {
        let mut cache = Self {
            default: "memory".into(),
            prefix: "app_cache_".into(),
            stores: BTreeMap::new(),
        };
        cache
            .add_store("memory", StoreConfig::Memory)
            .add_store("database", DatabaseStore::new())
            .add_store("redis", RedisStore::new())
            .add_store("discard", StoreConfig::Discard)
            .add_store("failover", StoreConfig::failover(["database", "memory"]));
        cache
    }
}

impl Cache {
    pub fn from_env(env: &Environment) -> Self {
        let mut cache = Self::default();
        if let Some(name) = env.get("CACHE_STORE") {
            cache.default = name.into();
        }
        if let Some(prefix) = env.get("CACHE_PREFIX") {
            cache.prefix = prefix.into();
        } else if let Some(name) = env.get("APP_NAME") {
            let ascii: String = name.chars().filter(char::is_ascii).collect();
            let slug = crate::support::Str::slug_with(&ascii, "_", None, &[]);
            cache.prefix = format!("{slug}_cache_");
        }
        cache
            .add_store("database", DatabaseStore::from_env(env))
            .add_store("redis", RedisStore::from_env(env));
        cache
    }

    pub fn add_store(
        &mut self,
        name: impl Into<String>,
        store: impl Into<StoreConfig>,
    ) -> &mut Self {
        self.stores.insert(name.into(), store.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "driver", rename_all = "snake_case")]
#[non_exhaustive]
pub enum StoreConfig {
    Memory,
    Database(DatabaseStore),
    Redis(RedisStore),
    Discard,
    Failover(FailoverStore),
    #[serde(untagged)]
    Custom(CustomStore),
}

impl StoreConfig {
    pub fn custom(driver: impl Into<String>) -> CustomStore {
        CustomStore {
            driver: driver.into(),
            settings: None,
            json: None,
            options: BTreeMap::new(),
        }
    }

    pub fn failover(stores: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Failover(FailoverStore {
            stores: stores.into_iter().map(Into::into).collect(),
        })
    }

    pub fn driver(&self) -> &str {
        match self {
            Self::Memory => "memory",
            Self::Database(_) => "database",
            Self::Redis(_) => "redis",
            Self::Discard => "discard",
            Self::Failover(_) => "failover",
            Self::Custom(store) => &store.driver,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailoverStore {
    pub stores: Vec<String>,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomStore {
    pub driver: String,
    #[serde(
        skip_deserializing,
        skip_serializing_if = "Option::is_none",
        serialize_with = "super::driver_settings::reject_runtime"
    )]
    pub settings: Option<super::DriverSettings>,
    #[serde(rename = "settings", skip_serializing_if = "Option::is_none")]
    pub(crate) json: Option<Value>,
    #[serde(flatten)]
    options: BTreeMap<String, Value>,
}

impl std::fmt::Debug for CustomStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CustomStore")
            .field("driver", &self.driver)
            .finish_non_exhaustive()
    }
}

impl CustomStore {
    pub fn settings(mut self, settings: impl std::fmt::Debug + Send + Sync + 'static) -> Self {
        self.settings = Some(super::DriverSettings::new(settings));
        self.json = None;
        self
    }

    pub fn json_settings(mut self, settings: impl Serialize) -> Result<Self, ConfigError> {
        self.json = Some(super::__serialize_section(
            "cache.stores.settings",
            settings,
        )?);
        self.settings = None;
        Ok(self)
    }
}

impl From<CustomStore> for StoreConfig {
    fn from(store: CustomStore) -> Self {
        Self::Custom(store)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RedisStore {
    pub connection: String,
    pub lock_connection: String,
}

impl Default for RedisStore {
    fn default() -> Self {
        Self::new()
    }
}

impl RedisStore {
    pub fn new() -> Self {
        Self {
            connection: "cache".into(),
            lock_connection: "default".into(),
        }
    }

    pub fn from_env(env: &Environment) -> Self {
        Self::new()
            .connection(env.get("REDIS_CACHE_CONNECTION").unwrap_or("cache"))
            .lock_connection(env.get("REDIS_CACHE_LOCK_CONNECTION").unwrap_or("default"))
    }

    pub fn connection(mut self, name: impl Into<String>) -> Self {
        self.connection = name.into();
        self
    }

    pub fn lock_connection(mut self, name: impl Into<String>) -> Self {
        self.lock_connection = name.into();
        self
    }
}

impl From<RedisStore> for StoreConfig {
    fn from(store: RedisStore) -> Self {
        Self::Redis(store)
    }
}

impl From<DatabaseStore> for StoreConfig {
    fn from(store: DatabaseStore) -> Self {
        Self::Database(store)
    }
}

/// 数据库缓存配置。锁连接缺省时继承数据连接。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DatabaseStore {
    pub connection: Option<String>,
    #[serde(deserialize_with = "data_table")]
    pub table: String,
    pub lock_connection: Option<String>,
    #[serde(deserialize_with = "lock_table")]
    pub lock_table: String,
    #[serde(with = "prune_interval")]
    pub prune_every: Option<ExactDuration>,
}

fn data_table<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(input)?.unwrap_or_else(|| "cache".into()))
}

fn lock_table<'de, D: serde::Deserializer<'de>>(input: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(input)?.unwrap_or_else(|| "cache_locks".into()))
}

impl Default for DatabaseStore {
    fn default() -> Self {
        Self::new()
    }
}

impl DatabaseStore {
    pub fn new() -> Self {
        Self {
            connection: None,
            table: "cache".into(),
            lock_connection: None,
            lock_table: "cache_locks".into(),
            prune_every: Some(Duration::from_secs(3600).into()),
        }
    }

    pub fn from_env(env: &Environment) -> Self {
        Self {
            connection: env.get("DB_CACHE_CONNECTION").map(str::to_owned),
            table: env.get("DB_CACHE_TABLE").unwrap_or("cache").into(),
            lock_connection: env.get("DB_CACHE_LOCK_CONNECTION").map(str::to_owned),
            lock_table: env
                .get("DB_CACHE_LOCK_TABLE")
                .unwrap_or("cache_locks")
                .into(),
            ..Self::new()
        }
    }

    pub fn connection(mut self, name: impl Into<String>) -> Self {
        self.connection = Some(name.into());
        self
    }

    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.table = table.into();
        self
    }

    pub fn lock_connection(mut self, name: impl Into<String>) -> Self {
        self.lock_connection = Some(name.into());
        self
    }

    pub fn lock_table(mut self, table: impl Into<String>) -> Self {
        self.lock_table = table.into();
        self
    }

    pub fn prune_every(mut self, interval: impl Into<ExactDuration>) -> Self {
        self.prune_every = Some(interval.into()).filter(|interval| !interval.is_zero());
        self
    }

    pub const fn without_pruning(mut self) -> Self {
        self.prune_every = None;
        self
    }
}

impl From<DatabaseStore> for Value {
    fn from(store: DatabaseStore) -> Self {
        serde_json::json!(StoreConfig::Database(store))
    }
}

pub(crate) mod prune_interval {
    use super::*;

    pub fn serialize<S: serde::Serializer>(
        interval: &Option<ExactDuration>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let duration = interval.map_or(Duration::ZERO, Duration::from);
        if duration.subsec_nanos() == 0 {
            serializer.serialize_u64(duration.as_secs())
        } else {
            duration.serialize(serializer)
        }
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> Result<Option<ExactDuration>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Interval {
            Seconds(u64),
            Exact(Duration),
        }
        let duration = match Option::<Interval>::deserialize(deserializer)? {
            Some(Interval::Seconds(seconds)) => Duration::from_secs(seconds),
            Some(Interval::Exact(duration)) => duration,
            None => Duration::from_secs(3600),
        };
        Ok((!duration.is_zero()).then(|| duration.into()))
    }
}

pub(crate) struct ConfigurationCache {
    pub(crate) path: PathBuf,
    pub(crate) environment: Environment,
    pub(crate) values: Option<BTreeMap<String, Value>>,
}

impl ConfigurationCache {
    pub(crate) fn bootstrap(
        base: &Path,
        selected: Option<&str>,
        use_cache: bool,
        testing: bool,
        options: EnvironmentOptions,
    ) -> Result<Self, ConfigError> {
        if !matches!(options.source, EnvironmentSource::Inherited) || !options.overrides.is_empty()
        {
            let environment =
                LoadEnvironmentVariables::with_options(base, selected, testing, options)?;
            return Ok(Self {
                path: Self::path(base, &environment),
                environment,
                values: None,
            });
        }
        let mut environment = LoadEnvironmentVariables::snapshot(base, selected, testing)?;
        let mut path = Self::path(base, &environment);
        let mut values = if use_cache { Self::read(&path)? } else { None };
        if values.is_none() {
            environment = LoadEnvironmentVariables::load(environment)?;
            let resolved = Self::path(base, &environment);
            if use_cache && resolved != path {
                values = Self::read(&resolved)?;
            }
            path = resolved;
        }
        Ok(Self {
            path,
            environment,
            values,
        })
    }

    fn path(base: &Path, environment: &Environment) -> PathBuf {
        match environment
            .values
            .get("APP_CONFIG_CACHE")
            .map(OsString::as_os_str)
            .filter(|path| !path.is_empty())
        {
            Some(path) => base.join(path),
            None => base.join("storage/framework/config.json"),
        }
    }

    pub(crate) fn read(path: &Path) -> Result<Option<BTreeMap<String, Value>>, ConfigError> {
        let read_failed = |source| ConfigError::ReadFailed {
            path: path.to_owned(),
            source,
        };
        if !regular_file_exists(path).map_err(read_failed)? {
            return Ok(None);
        }
        let file = match File::open(path) {
            Ok(file) => file,
            Err(source) if source.kind() == ErrorKind::NotFound => return Ok(None),
            Err(source) => return Err(read_failed(source)),
        };
        serde_json::from_reader(BufReader::new(file))
            .map(Some)
            .map_err(|_| ConfigError::InvalidCache {
                path: path.to_owned(),
            })
    }

    pub(crate) fn clear(path: &Path) -> std::io::Result<()> {
        if !regular_file_exists(path)? {
            return Ok(());
        }
        match fs::remove_file(path) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

fn regular_file_exists(path: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Ok(_) => Err(io::Error::new(
            ErrorKind::InvalidInput,
            "configuration cache is not a regular file",
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}
