//! 应用数据库连接的类型化配置。

use std::{
    borrow::Cow,
    collections::BTreeMap,
    convert::Infallible,
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::database::{SqlSafeStr, SqlStr};
use serde::{Serialize, Serializer, ser::Error as _};
use serde_json::{Value, json};

use crate::time::{ExactDuration, ZonedDateTimeArithmetic};

use super::{__read_section_env, ConfigError, Environment};

/// 应用的默认数据库和具名连接配置。
#[derive(Clone, Debug, Serialize)]
pub struct Database {
    pub default: String,
    pub connections: BTreeMap<String, ConnectionConfig>,
}

impl Default for Database {
    fn default() -> Self {
        Self {
            default: "postgres".into(),
            connections: BTreeMap::new(),
        }
    }
}

impl Database {
    /// 从应用的环境快照读取配置。建立连接仍由消费者触发。
    pub fn from_env(env: &Environment) -> Result<Self, ConfigError> {
        let mut database = Self::default();
        if let Some(name) = env.get_utf8("DB_CONNECTION")? {
            database.default = name.into();
        }
        database.apply_env(env)?;
        Ok(database)
    }

    /// 覆盖默认连接中由环境显式提供的设置。
    pub fn apply_env(&mut self, env: &Environment) -> Result<&mut Self, ConfigError> {
        let managed_cloud = env.managed_cloud()?;
        let url = env.get_utf8("DATABASE_URL")?.map(|url| {
            if managed_cloud {
                normalize_cloud_credentials(url)
            } else {
                Cow::Borrowed(url)
            }
        });
        let max_connections = __read_section_env::<u32>(env, &["DB_MAX_CONNECTIONS"])?;
        if max_connections == Some(0) {
            return Err(super::typed::invalid(
                "DB_MAX_CONNECTIONS",
                "a positive integer",
            ));
        }
        let time_precision = __read_section_env::<u8>(env, &["DB_TIME_PRECISION"])?;
        if time_precision.is_some_and(|value| value > 6) {
            return Err(super::typed::invalid(
                "DB_TIME_PRECISION",
                "an integer from 0 to 6",
            ));
        }
        let sticky = __read_section_env::<bool>(env, &["DB_STICKY"])?;
        let read = __read_section_env::<Endpoint>(env, &["DB_READ_HOSTS"])?;
        let write = env.get_utf8("DB_WRITE_URL")?.map(Endpoint::new);

        match (self.connections.get_mut(&self.default), url) {
            (Some(connection), Some(url)) => connection.source = Source::Url(url.into_owned()),
            (None, Some(url)) => {
                self.add_connection(
                    self.default.clone(),
                    ConnectionConfig::new(url.into_owned()),
                );
            }
            (_, None) => {}
        }
        if let Some(connection) = self.connections.get_mut(&self.default) {
            if let Some(maximum) = max_connections {
                connection.max_connections = maximum;
            }
            if let Some(precision) = time_precision {
                connection.time_precision = precision;
            }
            if let Some(sticky) = sticky {
                connection.sticky = sticky;
            }
            if let Some(read) = read {
                connection.read = Some(read);
            }
            if let Some(write) = write {
                connection.write = Some(write);
            }
        }
        Ok(self)
    }

    /// 添加连接，已有同名连接时替换其配置。
    pub fn add_connection(
        &mut self,
        name: impl Into<String>,
        connection: ConnectionConfig,
    ) -> &mut Self {
        self.connections.insert(name.into(), connection);
        self
    }
}

fn normalize_cloud_credentials(url: &str) -> Cow<'_, str> {
    let Some((scheme, rest)) = url.split_once("://") else {
        return Cow::Borrowed(url);
    };
    if !matches!(scheme, "postgres" | "postgresql" | "mysql" | "mariadb") {
        return Cow::Borrowed(url);
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let Some((credentials, _)) = authority.rsplit_once('@') else {
        return Cow::Borrowed(url);
    };
    if !credentials.contains('+') {
        return Cow::Borrowed(url);
    }
    let start = scheme.len() + "://".len();
    let mut normalized = url.to_owned();
    normalized.replace_range(
        start..start + credentials.len(),
        &credentials.replace('+', "%20"),
    );
    Cow::Owned(normalized)
}

/// 数据库连接的来源。调试输出隐藏 URL 中的凭据。
#[derive(Clone)]
#[non_exhaustive]
pub enum Source {
    /// 保留配置仓库中驱动专用的连接参数。
    Configured(serde_json::Map<String, Value>),
    Url(String),
    Sqlite(SqliteOptions),
    Postgres(PostgresOptions),
    MySql(MySqlOptions),
    MariaDb(MySqlOptions),
}

impl fmt::Debug for Source {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(_) => formatter.write_str("Url([redacted])"),
            Self::Configured(_) => formatter.write_str("Configured([redacted])"),
            Self::Sqlite(options) => formatter.debug_tuple("Sqlite").field(options).finish(),
            Self::Postgres(options) => formatter.debug_tuple("Postgres").field(options).finish(),
            Self::MySql(options) => formatter.debug_tuple("MySql").field(options).finish(),
            Self::MariaDb(options) => formatter.debug_tuple("MariaDb").field(options).finish(),
        }
    }
}

/// 可放入应用配置仓库的具名连接设置。
#[derive(Clone)]
#[non_exhaustive]
pub struct ConnectionConfig {
    pub source: Source,
    pub init_sql: Vec<SqlStr>,
    pub max_connections: u32,
    pub time_precision: u8,
    pub acquire_timeout: ExactDuration,
    pub idle_timeout: Option<ExactDuration>,
    pub max_lifetime: Option<ExactDuration>,
    pub read: Option<Endpoint>,
    pub write: Option<Endpoint>,
    pub sticky: bool,
}

impl ConnectionConfig {
    pub fn new(url: impl Into<String>) -> Self {
        Self::from_source(Source::Url(url.into()))
    }

    pub const fn sqlite(options: SqliteOptions) -> Self {
        Self::from_source(Source::Sqlite(options))
    }

    pub const fn postgres(options: PostgresOptions) -> Self {
        Self::from_source(Source::Postgres(options))
    }

    pub const fn mysql(options: MySqlOptions) -> Self {
        Self::from_source(Source::MySql(options))
    }

    pub const fn mariadb(options: MySqlOptions) -> Self {
        Self::from_source(Source::MariaDb(options))
    }

    const fn from_source(source: Source) -> Self {
        Self {
            source,
            init_sql: Vec::new(),
            max_connections: 10,
            time_precision: 6,
            acquire_timeout: ExactDuration::new(Duration::from_secs(30)),
            idle_timeout: Some(ExactDuration::new(Duration::from_secs(600))),
            max_lifetime: Some(ExactDuration::new(Duration::from_secs(1800))),
            read: None,
            write: None,
            sticky: true,
        }
    }

    /// 在每次建立物理连接后按配置顺序执行可信 SQL。
    #[must_use]
    pub fn initialize(mut self, sql: impl SqlSafeStr) -> Self {
        self.init_sql.push(sql.into_sql_str());
        self
    }

    #[must_use]
    pub fn acquire_timeout(mut self, timeout: impl Into<ZonedDateTimeArithmetic>) -> Self {
        self.acquire_timeout = crate::task::exact_duration(timeout).into();
        self
    }

    #[must_use]
    pub fn idle_timeout(mut self, timeout: impl Into<ZonedDateTimeArithmetic>) -> Self {
        self.idle_timeout = Some(crate::task::exact_duration(timeout).into());
        self
    }

    #[must_use]
    pub fn max_lifetime(mut self, lifetime: impl Into<ZonedDateTimeArithmetic>) -> Self {
        self.max_lifetime = Some(crate::task::exact_duration(lifetime).into());
        self
    }

    #[must_use]
    pub const fn max_connections(mut self, maximum: u32) -> Self {
        self.max_connections = maximum;
        self
    }

    #[must_use]
    pub const fn time_precision(mut self, precision: u8) -> Self {
        self.time_precision = precision;
        self
    }

    #[must_use]
    pub fn read(mut self, endpoint: Endpoint) -> Self {
        self.read = Some(endpoint);
        self
    }

    #[must_use]
    pub fn write(mut self, endpoint: Endpoint) -> Self {
        self.write = Some(endpoint);
        self
    }

    #[must_use]
    pub const fn sticky(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }
}

impl fmt::Debug for ConnectionConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConnectionConfig")
            .field("source", &self.source)
            .field("init_sql", &"[redacted]")
            .field("max_connections", &self.max_connections)
            .field("time_precision", &self.time_precision)
            .field("acquire_timeout", &self.acquire_timeout)
            .field("idle_timeout", &self.idle_timeout)
            .field("max_lifetime", &self.max_lifetime)
            .field("read", &self.read)
            .field("write", &self.write)
            .field("sticky", &self.sticky)
            .finish()
    }
}

impl Serialize for ConnectionConfig {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Value::try_from(self.clone())
            .map_err(S::Error::custom)?
            .serialize(serializer)
    }
}

impl TryFrom<ConnectionConfig> for Value {
    type Error = ConfigError;

    fn try_from(connection: ConnectionConfig) -> Result<Self, Self::Error> {
        if connection.time_precision > 6 {
            return Err(super::typed::invalid(
                "database.connections.*.time_precision",
                "an integer from 0 to 6",
            ));
        }
        let mut config = match connection.source {
            Source::Configured(settings) => Value::Object(settings),
            Source::Url(url) => json!({"url": url}),
            Source::Postgres(options) => options.into_config()?,
            Source::MySql(options) => options.into_config("mysql")?,
            Source::MariaDb(options) => options.into_config("mariadb")?,
            Source::Sqlite(options) => {
                let filename = if options.in_memory {
                    ":memory:"
                } else {
                    options
                        .filename
                        .to_str()
                        .ok_or_else(|| ConfigError::InvalidType {
                            key: "database.connections.*.database".into(),
                            expected: "a UTF-8 path",
                        })?
                };
                let millis = options.busy_timeout.as_millis();
                if millis > i32::MAX as u128 || options.busy_timeout.subsec_nanos() % 1_000_000 != 0
                {
                    return Err(ConfigError::InvalidType {
                        key: "database.connections.*.busy_timeout".into(),
                        expected: "a whole number of milliseconds up to 2147483647",
                    });
                }
                json!({
                    "driver": "sqlite",
                    "database": filename,
                    "create_if_missing": options.create_if_missing,
                    "read_only": options.read_only,
                    "shared_cache": options.shared_cache,
                    "journal_mode": options.journal_mode.map(SqliteJournalMode::as_str),
                    "synchronous": options.synchronous.map(SqliteSynchronous::as_str),
                    "busy_timeout": millis as u64,
                    "foreign_key_constraints": options.foreign_keys,
                    "statement_cache_capacity": options.statement_cache_capacity,
                })
            }
        };
        config["init_sql"] = json!(
            connection
                .init_sql
                .iter()
                .map(SqlStr::as_str)
                .collect::<Vec<_>>()
        );
        config["max_connections"] = connection.max_connections.into();
        config["time_precision"] = connection.time_precision.into();
        config["acquire_timeout"] = pool_duration(connection.acquire_timeout);
        config["idle_timeout"] = connection
            .idle_timeout
            .map(pool_duration)
            .unwrap_or(Value::Null);
        config["max_lifetime"] = connection
            .max_lifetime
            .map(pool_duration)
            .unwrap_or(Value::Null);
        if let Some(endpoint) = connection.read {
            config["read"] = json!(endpoint);
        }
        if let Some(endpoint) = connection.write {
            config["write"] = json!(endpoint);
        }
        config["sticky"] = connection.sticky.into();
        Ok(config)
    }
}

/// 供读库或写库使用的一组候选地址。
#[derive(Clone, Debug, Default, Serialize, serde::Deserialize)]
pub struct Endpoint {
    pub hosts: Vec<Host>,
}

impl Endpoint {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            hosts: vec![Host::Url(url.into())],
        }
    }

    pub fn hosts(addresses: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            hosts: addresses
                .into_iter()
                .map(|address| Host::Address(address.into()))
                .collect(),
        }
    }
}

impl std::str::FromStr for Endpoint {
    type Err = Infallible;

    fn from_str(list: &str) -> Result<Self, Self::Err> {
        Ok(Self {
            hosts: list
                .split(',')
                .map(str::trim)
                .filter(|entry| !entry.is_empty())
                .map(|entry| {
                    if entry.contains("://") {
                        Host::Url(entry.into())
                    } else {
                        Host::Address(entry.into())
                    }
                })
                .collect(),
        })
    }
}

/// 完整连接 URL 或从来源连接继承凭据与设置的地址。
#[derive(Clone, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Host {
    Address(String),
    Url(String),
}

impl fmt::Debug for Host {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address(address) => formatter.debug_tuple("Address").field(address).finish(),
            Self::Url(_) => formatter.write_str("Url([redacted])"),
        }
    }
}

fn pool_duration(duration: ExactDuration) -> Value {
    if duration.subsec_nanos() == 0 {
        duration.as_secs().into()
    } else {
        json!(duration)
    }
}

/// PostgreSQL 和 MySQL 连接的 TLS 策略。
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum SslMode {
    Disable,
    /// PostgreSQL 先尝试明文，服务端拒绝后再尝试 TLS。
    Allow,
    #[default]
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl SslMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Disable => "disable",
            Self::Allow => "allow",
            Self::Prefer => "prefer",
            Self::Require => "require",
            Self::VerifyCa => "verify-ca",
            Self::VerifyFull => "verify-full",
        }
    }
}

impl fmt::Display for SslMode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl std::str::FromStr for SslMode {
    type Err = ConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "disable" | "disabled" => Ok(Self::Disable),
            "allow" => Ok(Self::Allow),
            "prefer" | "preferred" => Ok(Self::Prefer),
            "require" | "required" => Ok(Self::Require),
            "verify-ca" | "verify_ca" => Ok(Self::VerifyCa),
            "verify-full" | "verify_full" | "verify-identity" | "verify_identity" => {
                Ok(Self::VerifyFull)
            }
            _ => Err(ConfigError::InvalidType {
                key: "database.connections.*.sslmode".into(),
                expected: "a PostgreSQL TLS mode",
            }),
        }
    }
}

/// PostgreSQL 的驱动无关连接选项。
#[derive(Clone)]
#[non_exhaustive]
pub struct PostgresOptions {
    pub host: String,
    pub port: u16,
    pub socket: Option<PathBuf>,
    pub username: String,
    pub password: Option<String>,
    pub database: Option<String>,
    pub ssl_mode: SslMode,
    pub ssl_root_cert: Option<PathBuf>,
    pub ssl_client_cert: Option<PathBuf>,
    pub ssl_client_key: Option<PathBuf>,
    pub application_name: Option<String>,
    pub options: Option<String>,
    pub statement_cache_capacity: usize,
}

impl Default for PostgresOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for PostgresOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PostgresOptions")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("socket", &self.socket)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[redacted]"))
            .field("database", &self.database)
            .field("ssl_mode", &self.ssl_mode)
            .field("statement_cache_capacity", &self.statement_cache_capacity)
            .finish_non_exhaustive()
    }
}

impl PostgresOptions {
    pub fn new() -> Self {
        Self {
            host: "localhost".into(),
            port: 5432,
            socket: None,
            username: "postgres".into(),
            password: None,
            database: None,
            ssl_mode: SslMode::Prefer,
            ssl_root_cert: None,
            ssl_client_cert: None,
            ssl_client_key: None,
            application_name: None,
            options: None,
            statement_cache_capacity: 100,
        }
    }

    #[must_use]
    pub fn host(mut self, host: impl Into<String>) -> Self {
        self.host = host.into();
        self
    }

    #[must_use]
    pub const fn port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    #[must_use]
    pub fn socket(mut self, path: impl AsRef<Path>) -> Self {
        self.socket = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.username = username.into();
        self
    }

    #[must_use]
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(password.into());
        self
    }

    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.database = Some(database.into());
        self
    }

    #[must_use]
    pub const fn ssl_mode(mut self, mode: SslMode) -> Self {
        self.ssl_mode = mode;
        self
    }

    #[must_use]
    pub fn ssl_root_cert(mut self, path: impl AsRef<Path>) -> Self {
        self.ssl_root_cert = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn ssl_client_cert(mut self, path: impl AsRef<Path>) -> Self {
        self.ssl_client_cert = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn ssl_client_key(mut self, path: impl AsRef<Path>) -> Self {
        self.ssl_client_key = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn application_name(mut self, name: impl Into<String>) -> Self {
        self.application_name = Some(name.into());
        self
    }

    #[must_use]
    pub fn options(mut self, options: impl Into<String>) -> Self {
        self.options = Some(options.into());
        self
    }

    #[must_use]
    pub const fn statement_cache_capacity(mut self, capacity: usize) -> Self {
        self.statement_cache_capacity = capacity;
        self
    }

    fn into_config(self) -> Result<Value, ConfigError> {
        Ok(json!({
            "driver": "pgsql",
            "host": self.host,
            "port": self.port,
            "unix_socket": config_path(self.socket.as_deref(), "unix_socket")?,
            "username": self.username,
            "password": self.password,
            "database": self.database.as_deref().unwrap_or(&self.username),
            "sslmode": self.ssl_mode.as_str(),
            "sslrootcert": config_path(self.ssl_root_cert.as_deref(), "sslrootcert")?,
            "sslcert": config_path(self.ssl_client_cert.as_deref(), "sslcert")?,
            "sslkey": config_path(self.ssl_client_key.as_deref(), "sslkey")?,
            "application_name": self.application_name,
            "startup_options": self.options,
            "statement_cache_capacity": self.statement_cache_capacity,
        }))
    }
}

/// MySQL 和 MariaDB 的驱动无关连接选项。
#[derive(Clone)]
#[non_exhaustive]
pub struct MySqlOptions {
    pub host: String,
    pub port: u16,
    pub socket: Option<PathBuf>,
    pub username: String,
    pub password: Option<String>,
    pub database: Option<String>,
    pub ssl_mode: SslMode,
    pub ssl_root_cert: Option<PathBuf>,
    pub ssl_client_cert: Option<PathBuf>,
    pub ssl_client_key: Option<PathBuf>,
    pub charset: String,
    pub statement_cache_capacity: usize,
}

impl Default for MySqlOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for MySqlOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MySqlOptions")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("socket", &self.socket)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "[redacted]"))
            .field("database", &self.database)
            .field("ssl_mode", &self.ssl_mode)
            .field("charset", &self.charset)
            .field("statement_cache_capacity", &self.statement_cache_capacity)
            .finish_non_exhaustive()
    }
}

impl MySqlOptions {
    #[must_use]
    pub fn new() -> Self {
        Self {
            host: "localhost".into(),
            port: 3306,
            socket: None,
            username: "root".into(),
            password: None,
            database: None,
            ssl_mode: SslMode::Prefer,
            ssl_root_cert: None,
            ssl_client_cert: None,
            ssl_client_key: None,
            charset: "utf8mb4".into(),
            statement_cache_capacity: 100,
        }
    }

    #[must_use]
    pub fn host(mut self, host: impl Into<String>) -> Self {
        self.host = host.into();
        self
    }

    #[must_use]
    pub const fn port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    #[must_use]
    pub fn socket(mut self, path: impl AsRef<Path>) -> Self {
        self.socket = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn username(mut self, username: impl Into<String>) -> Self {
        self.username = username.into();
        self
    }

    #[must_use]
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(password.into());
        self
    }

    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.database = Some(database.into());
        self
    }

    #[must_use]
    pub const fn ssl_mode(mut self, mode: SslMode) -> Self {
        self.ssl_mode = mode;
        self
    }

    #[must_use]
    pub fn ssl_root_cert(mut self, path: impl AsRef<Path>) -> Self {
        self.ssl_root_cert = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn ssl_client_cert(mut self, path: impl AsRef<Path>) -> Self {
        self.ssl_client_cert = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn ssl_client_key(mut self, path: impl AsRef<Path>) -> Self {
        self.ssl_client_key = Some(path.as_ref().into());
        self
    }

    #[must_use]
    pub fn charset(mut self, charset: impl Into<String>) -> Self {
        self.charset = charset.into();
        self
    }

    #[must_use]
    pub const fn statement_cache_capacity(mut self, capacity: usize) -> Self {
        self.statement_cache_capacity = capacity;
        self
    }

    fn into_config(self, driver: &str) -> Result<Value, ConfigError> {
        Ok(json!({
            "driver": driver,
            "host": self.host,
            "port": self.port,
            "unix_socket": config_path(self.socket.as_deref(), "unix_socket")?,
            "username": self.username,
            "password": self.password,
            "database": self.database,
            "ssl_mode": match self.ssl_mode {
                SslMode::Allow => SslMode::Prefer.as_str(),
                mode => mode.as_str(),
            },
            "ssl_ca": config_path(self.ssl_root_cert.as_deref(), "ssl_ca")?,
            "ssl_cert": config_path(self.ssl_client_cert.as_deref(), "ssl_cert")?,
            "ssl_key": config_path(self.ssl_client_key.as_deref(), "ssl_key")?,
            "charset": self.charset,
            "statement_cache_capacity": self.statement_cache_capacity,
        }))
    }
}

fn config_path<'a>(value: Option<&'a Path>, key: &str) -> Result<Option<&'a str>, ConfigError> {
    value
        .map(|value| {
            value.to_str().ok_or_else(|| ConfigError::InvalidType {
                key: format!("database.connections.*.{key}"),
                expected: "a UTF-8 path",
            })
        })
        .transpose()
}

/// SQLite 的日志模式。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SqliteJournalMode {
    Delete,
    Truncate,
    Persist,
    Memory,
    Wal,
    Off,
}

impl SqliteJournalMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Delete => "DELETE",
            Self::Truncate => "TRUNCATE",
            Self::Persist => "PERSIST",
            Self::Memory => "MEMORY",
            Self::Wal => "WAL",
            Self::Off => "OFF",
        }
    }
}

/// SQLite 的同步模式。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SqliteSynchronous {
    Off,
    Normal,
    Full,
    Extra,
}

impl SqliteSynchronous {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "OFF",
            Self::Normal => "NORMAL",
            Self::Full => "FULL",
            Self::Extra => "EXTRA",
        }
    }
}

/// SQLite 的驱动无关选项。相对文件名由应用根目录解析。
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct SqliteOptions {
    pub filename: PathBuf,
    pub in_memory: bool,
    pub create_if_missing: bool,
    pub read_only: bool,
    pub shared_cache: bool,
    pub journal_mode: Option<SqliteJournalMode>,
    pub synchronous: Option<SqliteSynchronous>,
    pub busy_timeout: Duration,
    pub foreign_keys: bool,
    pub statement_cache_capacity: usize,
}

impl Default for SqliteOptions {
    fn default() -> Self {
        Self::new()
    }
}

impl SqliteOptions {
    pub fn new() -> Self {
        Self {
            filename: PathBuf::from(":memory:"),
            in_memory: true,
            create_if_missing: false,
            read_only: false,
            shared_cache: false,
            journal_mode: None,
            synchronous: None,
            busy_timeout: Duration::from_secs(5),
            foreign_keys: true,
            statement_cache_capacity: 100,
        }
    }

    #[must_use]
    pub fn filename(mut self, path: impl AsRef<Path>) -> Self {
        self.filename = path.as_ref().into();
        self.in_memory = self.filename == Path::new(":memory:");
        self
    }

    #[must_use]
    pub fn in_memory(mut self, in_memory: bool) -> Self {
        self.in_memory = in_memory;
        if in_memory {
            self.filename = PathBuf::from(":memory:");
        }
        self
    }

    #[must_use]
    pub const fn create_if_missing(mut self, create: bool) -> Self {
        self.create_if_missing = create;
        self
    }

    #[must_use]
    pub const fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    #[must_use]
    pub const fn shared_cache(mut self, shared: bool) -> Self {
        self.shared_cache = shared;
        self
    }

    #[must_use]
    pub const fn journal_mode(mut self, mode: SqliteJournalMode) -> Self {
        self.journal_mode = Some(mode);
        self
    }

    #[must_use]
    pub const fn synchronous(mut self, mode: SqliteSynchronous) -> Self {
        self.synchronous = Some(mode);
        self
    }

    #[must_use]
    pub const fn busy_timeout(mut self, timeout: Duration) -> Self {
        self.busy_timeout = timeout;
        self
    }

    #[must_use]
    pub const fn foreign_keys(mut self, enabled: bool) -> Self {
        self.foreign_keys = enabled;
        self
    }

    #[must_use]
    pub const fn statement_cache_capacity(mut self, capacity: usize) -> Self {
        self.statement_cache_capacity = capacity;
        self
    }
}
