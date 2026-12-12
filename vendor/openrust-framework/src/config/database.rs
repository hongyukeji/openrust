//! 应用数据库连接的类型化配置。

use std::{
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};

use super::ConfigError;

/// 数据库连接的来源。调试输出隐藏 URL 中的凭据。
#[derive(Clone)]
#[non_exhaustive]
pub enum Source {
    Url(String),
    Sqlite(SqliteOptions),
}

impl fmt::Debug for Source {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(_) => formatter.write_str("Url([redacted])"),
            Self::Sqlite(options) => formatter.debug_tuple("Sqlite").field(options).finish(),
        }
    }
}

/// 可放入应用配置仓库的具名连接设置。
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ConnectionConfig {
    pub source: Source,
    pub max_connections: u32,
    pub sticky: bool,
}

impl ConnectionConfig {
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            source: Source::Url(url.into()),
            max_connections: 10,
            sticky: true,
        }
    }

    pub const fn sqlite(options: SqliteOptions) -> Self {
        Self {
            source: Source::Sqlite(options),
            max_connections: 10,
            sticky: true,
        }
    }

    #[must_use]
    pub const fn max_connections(mut self, maximum: u32) -> Self {
        self.max_connections = maximum;
        self
    }

    #[must_use]
    pub const fn sticky(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }
}

impl TryFrom<ConnectionConfig> for Value {
    type Error = ConfigError;

    fn try_from(connection: ConnectionConfig) -> Result<Self, Self::Error> {
        let mut config = match connection.source {
            Source::Url(url) => json!({"url": url}),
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
        config["max_connections"] = connection.max_connections.into();
        config["sticky"] = connection.sticky.into();
        Ok(config)
    }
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
