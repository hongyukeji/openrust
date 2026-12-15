//! Database connections, query construction, schema management, and migrations.

// 在调用入口捕获位置，异步工作仍在轮询时执行。
macro_rules! query_callers {
    ($( $(#[$attribute:meta])* pub async fn $name:ident $(<$generic:tt $(: $bound:path)?>)?
        ($($argument:tt)*) -> $result:ty $body:block )+) => {
        $(
            $(#[$attribute])*
            #[track_caller]
            pub fn $name $(<$generic $(: $bound)?>)? ($($argument)*)
                -> impl std::future::Future<Output = $result>
            {
                crate::database::events::with_query_caller(std::panic::Location::caller(), async move $body)
            }
        )+
    };
}

mod lost_connection_detector;
mod mysql_native;
pub use lost_connection_detector::LostConnectionDetector;
mod bindings;
pub(crate) mod configuration_url_parser;
mod connection;
mod connection_interface;
mod connection_pools;
mod connection_resolver_interface;
pub mod connectors;
pub(crate) mod console;
mod database_manager;
mod database_service_provider;
mod database_transactions_manager;
pub mod eloquent;
pub mod events;
mod facade;
mod literal;
mod migration_service_provider;
pub mod migrations;
pub use openrust_routing_macros::migrations;
mod native;
mod postgres_native;
mod sqlite_native;
pub(crate) use postgres_native::ConnectOptions as NativePostgresConnectOptions;
pub(crate) mod commit_scope;
pub mod query;
mod query_log;
pub mod schema;
mod server_error;
pub use server_error::{ErrorKind, ServerError};
pub mod seeder;
mod sql_server;
pub(crate) mod test_events;
pub(crate) mod test_mysql;
pub(crate) mod test_owners;
pub(crate) mod test_postgres;
pub(crate) mod test_query_counts;
pub(crate) mod test_transaction;
mod transaction;
mod typed_query;
mod value;

pub(crate) use connection::{ConnectionScope, ReadRouting};
pub(crate) use database_manager::ConnectionDefaults;
#[doc(hidden)]
pub use serde::{Serialize as __JsonSerialize, de::DeserializeOwned as __JsonDeserializeOwned};
pub use transaction::TransactionalService;
pub use transaction::{
    NestedTransaction, Transaction, begin, transaction, transaction_with_attempts,
};
pub(crate) use transaction::{Scope as TransactionScope, capture_scope, restore_scope};
#[doc(hidden)]
pub use typed_query::template::{__decode_enum, __query_enum, __query_json};
pub use typed_query::template::{
    __query_default_connection, ColumnIndex, FromRow, Json, JsonElement, PgTextArray, Query,
    QueryDecode, QueryParameter, QueryResult, QueryValue, ResultSet,
};

use std::{future::Future, pin::Pin};

pub use bindings::Bindings;

fn truncate_time_fraction(nanoseconds: u32, precision: u8) -> u32 {
    let unit = 10_u32.pow(9 - u32::from(precision));
    nanoseconds - nanoseconds % unit
}
pub use connection::Connection;
pub use literal::Literal;

/// 连接实际使用的 SQL 方言。MariaDB 和 MySQL 共享驱动但支持的语句不同。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Driver {
    Postgres,
    MySql,
    MariaDb,
    Sqlite,
    SqlServer,
}

impl Driver {
    /// 数据库配置使用的驱动名称。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MariaDb => "mariadb",
            Self::MySql => "mysql",
            Self::Postgres => "pgsql",
            Self::SqlServer => "sqlsrv",
            Self::Sqlite => "sqlite",
        }
    }
}

impl std::fmt::Display for Driver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Postgres => "PostgreSQL",
            Self::MySql => "MySQL",
            Self::MariaDb => "MariaDB",
            Self::Sqlite => "SQLite",
            Self::SqlServer => "SQL Server",
        })
    }
}

#[track_caller]
pub fn manager() -> crate::container::Inject<DatabaseManager> {
    use crate::contracts::container::Container as _;
    crate::support::facades::current_container()
        .expect("db::manager 需要活动的应用作用域")
        .make::<DatabaseManager>()
        .expect("数据库管理器未注册")
        .into()
}

/// 仅为当前异步任务及继承其上下文的框架任务切换默认连接。
pub async fn using_connection<F: Future>(name: impl Into<String>, future: F) -> F::Output {
    manager().using_connection(name, future).await
}

/// 在当前应用的数据库管理器上监听成功的查询。
pub fn listen(callback: impl Fn(&QueryInfo) + Send + Sync + 'static) {
    manager().listen(callback);
}

pub fn default_connection() -> DatabaseResult<Connection> {
    Db::default_connection()
}

pub fn connection(name: &str) -> DatabaseResult<Connection> {
    Db::connection(Some(name))
}

pub async fn after_commit<F, Work>(callback: F) -> DatabaseResult<()>
where
    F: FnOnce() -> Work + Send + 'static,
    Work: Future<Output = DatabaseResult<()>> + Send + 'static,
{
    Db::after_commit(callback).await
}

pub use connection_interface::ConnectionInterface;
pub use connection_resolver_interface::ConnectionResolverInterface;
pub use database_manager::DatabaseManager;
pub use database_service_provider::DatabaseServiceProvider;
pub use database_transactions_manager::DatabaseTransactionsManager;
pub use migration_service_provider::MigrationServiceProvider;

/// An asynchronous database operation that may borrow its connection.
pub type DatabaseFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// A fallible asynchronous database row stream.
pub type DatabaseCursor<'a, T = Row> =
    Pin<Box<dyn futures_util::Stream<Item = DatabaseResult<T>> + Send + 'a>>;

/// 为数据库游标提供带源码位置的消费入口。
pub trait DatabaseCursorExt<T> {
    /// 从当前位置读取下一项，并在本次读取触发 SQL 时记录此调用位置。
    #[track_caller]
    fn try_next_with_source(&mut self) -> impl Future<Output = DatabaseResult<Option<T>>> + Send;
}

impl<T> DatabaseCursorExt<T> for DatabaseCursor<'_, T> {
    #[track_caller]
    fn try_next_with_source(&mut self) -> impl Future<Output = DatabaseResult<Option<T>>> + Send {
        use futures_util::TryStreamExt as _;
        events::with_stream_consumer(std::panic::Location::caller(), self.try_next())
    }
}

/// The result of a database operation.
pub type DatabaseResult<T> = Result<T, DatabaseError>;

pub use crate::values;
pub use facade::{Db, DeferredUnionQuery, UnionQuery, table, union, union_all};
pub use migrations::{Migrations, SchemaDumps, SchemaFile};
pub use openrust_routing_macros::database_query as query;
pub use openrust_routing_macros::database_raw as raw;
pub use openrust_routing_macros::{FromRow, Json, schema, seeder};
pub use query::Expression as Raw;
pub use query::{
    Builder, Condition, Direction, Expr, InOrderOfColumn, IntoCondition, IntoExpr, IntoList,
    IntoRows, IntoSelections, IntoUpdates, Order, Search, Source, Sql, Values, Vector, all, any,
    col, excluded, exists, expr, random, search, sub, vector,
};
pub use query_log::{QueryLogEntry, RawQueryLogEntry};
pub use seeder::Seeders;
mod trusted_sql;
pub use trusted_sql::{AssertSqlSafe, SqlSafeStr, SqlStr};
pub(crate) use value::CursorValueKind;
#[doc(hidden)]
pub use value::RawJson;
#[doc(hidden)]
pub use value::{__NewtypeValue, __enum_value};
pub use value::{Row, Value};

/// 不依赖底层驱动的连接池失败原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoolError {
    Closed,
    TimedOut,
}

/// A configuration, connection, or SQL execution failure.
#[non_exhaustive]
pub enum DatabaseError {
    UnknownConnection(String),
    UnsupportedDriver,
    UnsupportedOperation(&'static str),
    InvalidConfiguration(&'static str),
    TlsConfiguration(Box<dyn std::error::Error + Send + Sync>),
    ConnectionRefused {
        operation: &'static str,
        endpoint: String,
        source: Box<dyn std::error::Error + Send + Sync>,
        query: Option<Box<QueryError>>,
    },
    UnknownSeeder(String),
    CompiledSeederNotFound {
        requested: Option<String>,
        available: Vec<&'static str>,
    },
    UnknownFakerFormatter(String),
    UnknownFakerExtension(String),
    FakerIo(std::io::Error),
    InvalidSeeder(&'static str),
    SeederFailed {
        seeder: String,
        source: Box<DatabaseError>,
    },
    CompiledSeederFailed {
        seeder: String,
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    InvalidMigration(&'static str),
    MigrationEvent(Box<crate::events::EventError>),
    MigrationFailed {
        migration: String,
        source: Box<DatabaseError>,
    },
    InvalidScalar,
    RecordNotFound,
    MultipleRecordsFound {
        count: usize,
    },
    Pagination(crate::pagination::PaginationError),
    MassAssignment(String),
    MissingAttribute {
        model: &'static str,
        attribute: String,
    },
    MissingModelColumns {
        model: &'static str,
        columns: Vec<&'static str>,
    },
    ModelNotFound(&'static str),
    MultipleModelsFound {
        table: &'static str,
        count: usize,
    },
    ModelEvent(Box<crate::events::EventError>),
    ConnectionEvent(Box<crate::events::EventError>),
    LazyLoadingViolation {
        model: &'static str,
        relation: String,
    },
    InvalidQuery(&'static str),
    InvalidSearch(String),
    SearchEngine(crate::Error),
    ThroughCreation {
        relation: &'static str,
        via: &'static str,
    },
    RelationQuery(std::sync::Arc<DatabaseError>),
    Subquery(std::sync::Arc<DatabaseError>),
    QueryBinding(std::sync::Arc<DatabaseError>),
    QueryDiagnosticIo(std::io::Error),
    QueryDate(crate::support::DateError),
    DumpAndDie(String),
    Embedding(Box<dyn std::error::Error + Send + Sync>),
    AttributeEncryption(crate::encryption::EncryptException),
    AttributeDecryption(crate::encryption::DecryptException),
    EncryptedColumn {
        column: String,
        source: Box<DatabaseError>,
    },
    AttributeHashing(crate::hashing::HashError),
    InvalidSchema(&'static str),
    SchemaIo(std::io::Error),
    Translation(Box<crate::localization::TranslationError>),
    DatabaseCreationDeclined,
    SchemaProcess {
        program: &'static str,
        status: std::process::ExitStatus,
    },
    UnsupportedSchema(&'static str),
    TransactionClosed,
    AfterCommit {
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    AfterRollback {
        source: Box<dyn std::error::Error + Send + Sync>,
    },
    InvalidTransactionAttempts,
    TransactionInterrupted,
    TransactionLevelChanged,
    TransactionOtherTask,
    TransactionSavepointConflict,
    TransactionCursorActive,
    TransactionCursorClosed,
    InvalidBindings {
        expected: usize,
        actual: usize,
    },
    InvalidNamedBindings(&'static str),
    UnsupportedColumnType(String),
    ColumnDecode {
        column: String,
        source: Box<DatabaseError>,
    },
    RowDecode(std::sync::Arc<DatabaseError>),
    Unavailable(crate::contracts::container::BindingResolutionError),
    Pool {
        operation: &'static str,
        reason: PoolError,
        query: Option<Box<QueryError>>,
    },
    Encode {
        operation: &'static str,
        source: Box<dyn std::error::Error + Send + Sync>,
        query: Option<Box<QueryError>>,
    },
    Decode {
        operation: &'static str,
        source: Box<dyn std::error::Error + Send + Sync>,
        query: Option<Box<QueryError>>,
    },
    Io {
        operation: &'static str,
        source: std::io::Error,
        query: Option<Box<QueryError>>,
    },
    Driver {
        operation: &'static str,
        source: Box<dyn std::error::Error + Send + Sync>,
        server: Option<Box<ServerError>>,
        query: Option<Box<QueryError>>,
    },
    Postgres {
        operation: &'static str,
        source: tokio_postgres::Error,
        server: Option<Box<ServerError>>,
        query: Option<Box<QueryError>>,
    },
    Mysql {
        operation: &'static str,
        source: mysql_async::Error,
        server: Option<Box<ServerError>>,
        query: Option<Box<QueryError>>,
    },
    Sqlite {
        operation: &'static str,
        source: rusqlite::Error,
        server: Option<Box<ServerError>>,
        query: Option<Box<QueryError>>,
    },
    SqlServer {
        operation: &'static str,
        source: tiberius::error::Error,
        query: Option<Box<QueryError>>,
    },
    #[non_exhaustive]
    LocatedQuery {
        location: &'static std::panic::Location<'static>,
        source: Box<DatabaseError>,
    },
}

/// 执行失败的查询及其诊断参数。
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct QueryError {
    pub query: QueryInfo,
}

pub use events::{QueryInfo, TypedQueryBinding as Binding};

impl std::error::Error for QueryError {}

impl std::ops::Deref for QueryError {
    type Target = QueryInfo;

    fn deref(&self) -> &Self::Target {
        &self.query
    }
}

impl From<std::convert::Infallible> for DatabaseError {
    fn from(error: std::convert::Infallible) -> Self {
        match error {}
    }
}

/// 判断应用错误是否来自唯一约束冲突。
pub fn is_unique_violation(error: &crate::Error) -> bool {
    error
        .downcast_ref::<DatabaseError>()
        .is_some_and(DatabaseError::is_unique_violation)
}

/// 判断应用错误是否来自外键约束冲突。
pub fn is_foreign_key_violation(error: &crate::Error) -> bool {
    error
        .downcast_ref::<DatabaseError>()
        .is_some_and(DatabaseError::is_foreign_key_violation)
}

/// 判断应用错误是否来自CHECK约束冲突。
pub fn is_check_violation(error: &crate::Error) -> bool {
    error
        .downcast_ref::<DatabaseError>()
        .is_some_and(DatabaseError::is_check_violation)
}

/// 判断应用错误是否来自已断开或无法继续服务的数据库连接。
pub fn is_lost_connection(error: &crate::Error) -> bool {
    error
        .downcast_ref::<DatabaseError>()
        .is_some_and(DatabaseError::is_lost_connection)
}

impl DatabaseError {
    pub fn is_lost_connection(&self) -> bool {
        use crate::contracts::database::LostConnectionDetector as _;
        LostConnectionDetector.caused_by_lost_connection(self)
    }

    /// 非服务端错误（如连接池超时）不附带诊断。
    pub fn as_server_error(&self) -> Option<&ServerError> {
        match self.original() {
            Self::Driver { server, .. }
            | Self::Mysql { server, .. }
            | Self::Postgres { server, .. }
            | Self::Sqlite { server, .. } => server.as_deref(),
            _ => None,
        }
    }

    pub fn is_unique_violation(&self) -> bool {
        self.as_server_error()
            .is_some_and(|e| e.kind == ErrorKind::UniqueViolation)
            || matches!(self.original(), Self::SqlServer {source,..} if matches!(source.code(), Some(2601 | 2627)))
    }

    pub fn is_foreign_key_violation(&self) -> bool {
        self.as_server_error()
            .is_some_and(|e| e.kind == ErrorKind::ForeignKeyViolation)
    }

    pub fn is_check_violation(&self) -> bool {
        self.as_server_error()
            .is_some_and(|e| e.kind == ErrorKind::CheckViolation)
    }

    /// 返回查询定位所包装的原始数据库错误。
    pub fn original(&self) -> &Self {
        match self {
            Self::LocatedQuery { source, .. } => source.original(),
            error => error,
        }
    }

    /// 返回构造失败查询时的调用位置。
    pub fn query_location(&self) -> Option<&'static std::panic::Location<'static>> {
        match self {
            Self::LocatedQuery { location, .. } => Some(location),
            error => error.query_error().map(|context| context.location),
        }
    }

    fn at_query(self, location: &'static std::panic::Location<'static>) -> Self {
        if matches!(self, Self::DumpAndDie(_)) || self.query_location().is_some() {
            return self;
        }
        Self::LocatedQuery {
            location,
            source: Box::new(self),
        }
    }

    fn pool_closed() -> Self {
        Self::Pool {
            operation: "connect",
            reason: PoolError::Closed,
            query: None,
        }
    }

    fn pool_timeout(operation: &'static str) -> Self {
        Self::Pool {
            operation,
            reason: PoolError::TimedOut,
            query: None,
        }
    }

    fn driver(operation: &'static str) -> impl FnOnce(sqlx::Error) -> Self {
        move |source| match source {
            sqlx::Error::PoolClosed => Self::Pool {
                operation,
                reason: PoolError::Closed,
                query: None,
            },
            sqlx::Error::PoolTimedOut => Self::pool_timeout(operation),
            sqlx::Error::Io(source)
                if let Some(endpoint) = source
                    .get_ref()
                    .and_then(|source| source.downcast_ref::<native::RefusedEndpoint>())
                    .map(|refused| refused.endpoint.clone()) =>
            {
                Self::ConnectionRefused {
                    operation,
                    endpoint,
                    source: Box::new(source),
                    query: None,
                }
            }
            sqlx::Error::Encode(source) => Self::Encode {
                operation,
                source,
                query: None,
            },
            sqlx::Error::Decode(source) => Self::Decode {
                operation,
                source,
                query: None,
            },
            sqlx::Error::Io(source) => Self::Io {
                operation,
                source,
                query: None,
            },
            source => Self::Driver {
                server: ServerError::from_driver(&source),
                operation,
                source: Box::new(source),
                query: None,
            },
        }
    }

    /// 读取数据库操作附带的查询诊断。
    pub fn query_error(&self) -> Option<&QueryError> {
        match self {
            Self::ConnectionRefused { query, .. }
            | Self::Pool { query, .. }
            | Self::Encode { query, .. }
            | Self::Decode { query, .. }
            | Self::Io { query, .. }
            | Self::Driver { query, .. }
            | Self::Postgres { query, .. }
            | Self::Mysql { query, .. }
            | Self::Sqlite { query, .. }
            | Self::SqlServer { query, .. } => query.as_deref(),
            Self::LocatedQuery { source, .. } => source.query_error(),
            _ => None,
        }
    }

    // 普通 SQL 仅在驱动执行失败时添加诊断，保留其他错误的原始变体。
    fn execution_error(self, connection: &Connection, sql: &str, bindings: Bindings<'_>) -> Self {
        match self {
            Self::ConnectionRefused { .. }
            | Self::Pool { .. }
            | Self::Encode { .. }
            | Self::Decode { .. }
            | Self::Io { .. }
            | Self::Driver { .. }
            | Self::Postgres { .. }
            | Self::Mysql { .. }
            | Self::Sqlite { .. }
            | Self::SqlServer { .. } => self.with_query(connection, sql, bindings),
            _ => self,
        }
    }

    fn with_query(mut self, connection: &Connection, sql: &str, bindings: Bindings<'_>) -> Self {
        let Some(info) = bindings.execution() else {
            return self;
        };
        match &mut self {
            Self::ConnectionRefused { query, .. }
            | Self::Pool { query, .. }
            | Self::Encode { query, .. }
            | Self::Decode { query, .. }
            | Self::Io { query, .. }
            | Self::Driver { query, .. }
            | Self::Postgres { query, .. }
            | Self::Mysql { query, .. }
            | Self::Sqlite { query, .. }
            | Self::SqlServer { query, .. }
                if query.is_none() =>
            {
                *query = Some(Box::new(QueryError {
                    query: info.query(connection, sql, bindings.diagnostic_parameters()),
                }));
                self
            }
            _ => self.at_query(info.location),
        }
    }
}

impl std::fmt::Debug for DatabaseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 调试日志只输出错误原因，查询文本可能包含敏感字面量。
        self.original().fmt_reason(formatter)
    }
}

impl std::fmt::Display for DatabaseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.original().fmt_reason(formatter)?;
        if let Some(query) = self.query_error() {
            write!(formatter, " ({query})")?;
        }
        Ok(())
    }
}

impl std::fmt::Display for QueryError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "连接：{}，驱动：{}，SQL：{}",
            self.connection, self.driver, self.sql,
        )
    }
}

impl DatabaseError {
    fn fmt_reason(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::LocatedQuery { source, .. } => source.fmt_reason(formatter),
            Self::UnknownConnection(name) => {
                write!(formatter, "database connection {name:?} is not configured")
            }
            Self::UnsupportedDriver => formatter.write_str("database driver is unavailable"),
            Self::UnsupportedOperation(operation) => {
                write!(
                    formatter,
                    "operation is not supported by this database driver: {operation}"
                )
            }
            Self::InvalidConfiguration(key) => write!(formatter, "invalid database option {key}"),
            Self::TlsConfiguration(_) => formatter.write_str("数据库 TLS 配置失败"),
            Self::SchemaIo(_) => formatter.write_str("database schema file operation failed"),
            Self::QueryDiagnosticIo(_) => formatter.write_str("写入查询诊断失败"),
            Self::QueryDate(_) => formatter.write_str("无法取得查询使用的日期"),
            Self::DumpAndDie(_) => formatter.write_str("查询诊断已终止当前操作"),
            Self::DatabaseCreationDeclined => {
                formatter.write_str("Database was not created. Aborting migration.")
            }
            Self::SchemaProcess { program, status } => {
                write!(
                    formatter,
                    "database schema command {program} failed ({status})"
                )
            }
            Self::InvalidSchema(part) => write!(formatter, "invalid schema {part}"),
            Self::UnsupportedSchema(operation) => {
                write!(formatter, "unsupported schema operation: {operation}")
            }
            Self::UnknownFakerExtension(id) => {
                write!(formatter, "No Faker extension with id {id:?} was loaded.")
            }
            Self::FakerIo(error) => write!(formatter, "Faker file operation failed: {error}"),
            Self::UnknownFakerFormatter(name) => write!(formatter, "Unknown format {name:?}"),
            Self::InvalidQuery(part) => write!(formatter, "invalid query {part}"),
            Self::InvalidSearch(message) => formatter.write_str(message),
            Self::SearchEngine(error) => write!(formatter, "搜索引擎执行失败：{error}"),
            Self::RelationQuery(source) => write!(formatter, "无法构建关联查询：{source}"),
            Self::Subquery(source) => write!(formatter, "无法构建子查询：{source}"),
            Self::QueryBinding(source) => write!(formatter, "无法绑定查询条件：{source}"),
            Self::ThroughCreation { relation, via } => {
                write!(
                    formatter,
                    "无法通过穿越关系 {relation} 创建记录，请使用 {via}"
                )
            }
            Self::Embedding(_) => formatter.write_str("could not resolve a text embedding"),
            Self::AttributeEncryption(_) => {
                formatter.write_str("could not encrypt model attribute")
            }
            Self::AttributeDecryption(_) => {
                formatter.write_str("could not decrypt model attribute")
            }
            Self::EncryptedColumn { column, source } => {
                write!(formatter, "加密列 {column:?} 处理失败（{source}）")
            }
            Self::AttributeHashing(_) => formatter.write_str("could not hash model attribute"),
            Self::UnknownSeeder(name) => write!(formatter, "seeder {name:?} is not registered"),
            Self::CompiledSeederNotFound {
                requested,
                available,
            } => {
                if let Some(name) = requested {
                    write!(formatter, "未登记播种器 {name:?}。")?;
                } else {
                    formatter.write_str("未登记默认播种器。")?;
                }
                write!(formatter, "可用播种器：{}", available.join("、"))
            }
            Self::InvalidSeeder(part) => write!(formatter, "invalid seeder {part}"),
            Self::SeederFailed { seeder, source } => write!(formatter, "{seeder}: {source}"),
            Self::CompiledSeederFailed { seeder, source } => {
                write!(formatter, "播种函数 {seeder} 失败：{source}")
            }
            Self::InvalidMigration(part) => write!(formatter, "invalid migration {part}"),
            Self::MigrationEvent(_) => formatter.write_str("migration event listener failed"),
            Self::MigrationFailed { migration, source } => {
                write!(formatter, "{migration}: {source}")
            }
            Self::MassAssignment(name) => write!(formatter, "字段 {name:?} 不允许批量赋值"),
            Self::MissingAttribute { model, attribute } => {
                write!(formatter, "模型 {model} 未加载属性 {attribute:?}")
            }
            Self::MissingModelColumns { model, columns } => {
                write!(
                    formatter,
                    "创建模型 {model} 时缺少必填列 {}",
                    columns.join("、")
                )
            }
            Self::ModelNotFound(table) => {
                write!(formatter, "model for table {table:?} was not found")
            }
            Self::MultipleModelsFound { table, count } => {
                write!(
                    formatter,
                    "expected one model for table {table:?}, found {count}"
                )
            }
            Self::ConnectionEvent(_) => formatter.write_str("database event listener failed"),
            Self::ModelEvent(_) => formatter.write_str("model event dispatch failed"),
            Self::LazyLoadingViolation { model, relation } => {
                write!(
                    formatter,
                    "lazy loading {relation:?} on model {model} is prohibited"
                )
            }
            Self::Pagination(error) => std::fmt::Display::fmt(error, formatter),
            Self::Translation(error) => std::fmt::Display::fmt(error, formatter),
            Self::InvalidScalar => {
                formatter.write_str("a scalar query must return exactly one column")
            }
            Self::RecordNotFound => formatter.write_str("查询未返回记录"),
            Self::MultipleRecordsFound { count } => {
                write!(formatter, "查询预期返回一条记录，实际读取到 {count} 条")
            }
            Self::InvalidTransactionAttempts => {
                formatter.write_str("database transaction requires at least one attempt")
            }
            Self::AfterCommit { .. } => {
                formatter.write_str("database committed but a commit callback failed")
            }
            Self::AfterRollback { .. } => {
                formatter.write_str("database rolled back but a rollback callback failed")
            }
            Self::TransactionClosed => formatter.write_str("database transaction has ended"),
            Self::TransactionInterrupted => {
                formatter.write_str("database transaction was interrupted")
            }
            Self::TransactionLevelChanged => {
                formatter.write_str("database callback changed its transaction level")
            }
            Self::TransactionOtherTask => formatter
                .write_str("数据库事务正在其他任务中运行，请在事务内等待操作或在提交后启动任务"),
            Self::TransactionSavepointConflict => {
                formatter.write_str("同一事务的其他分支持有活动保存点，请依次执行保存点内的操作")
            }
            Self::TransactionCursorActive => {
                formatter.write_str("游标正在读取事务连接，请读完或释放游标后再运行其他操作")
            }
            Self::TransactionCursorClosed => formatter.write_str("打开游标的事务或保存点已经结束"),
            Self::InvalidBindings { expected, actual } => write!(
                formatter,
                "expected {expected} database bindings, received {actual}"
            ),
            Self::InvalidNamedBindings(reason) => {
                write!(formatter, "invalid named database bindings: {reason}")
            }
            Self::UnsupportedColumnType(kind) => {
                write!(formatter, "unsupported database column type {kind}")
            }
            Self::ColumnDecode { column, source } => {
                write!(formatter, "无法读取数据库列 {column:?}：{source}")
            }
            Self::RowDecode(source) => std::fmt::Display::fmt(source, formatter),
            Self::Unavailable(_) => {
                formatter.write_str("application database manager is unavailable")
            }
            Self::ConnectionRefused {
                operation,
                endpoint,
                ..
            } => write!(formatter, "database {operation} refused at {endpoint}"),
            Self::Pool { operation, .. }
            | Self::Encode { operation, .. }
            | Self::Decode { operation, .. }
            | Self::Io { operation, .. }
            | Self::Driver { operation, .. }
            | Self::Postgres { operation, .. }
            | Self::Mysql { operation, .. }
            | Self::Sqlite { operation, .. }
            | Self::SqlServer { operation, .. } => {
                write!(formatter, "database {operation} failed")
            }
        }
    }
}

impl std::error::Error for DatabaseError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::SchemaIo(source) => Some(source),
            Self::TlsConfiguration(source) => Some(source.as_ref()),
            Self::ConnectionRefused { source, .. } => Some(source.as_ref()),
            Self::QueryDiagnosticIo(source) => Some(source),
            Self::QueryDate(source) => Some(source),
            Self::SearchEngine(source) => Some(source.cause()),
            Self::RelationQuery(source) | Self::Subquery(source) => Some(source.as_ref()),
            Self::ColumnDecode { source, .. } => Some(source.as_ref()),
            Self::RowDecode(source) => Some(source.as_ref()),
            Self::QueryBinding(source) => Some(source.as_ref()),
            Self::Translation(source) => Some(source.as_ref()),
            Self::MigrationFailed { source, .. } | Self::SeederFailed { source, .. } => {
                Some(source.as_ref())
            }
            Self::CompiledSeederFailed { source, .. } => Some(source.as_ref()),
            Self::Encode { source, .. } | Self::Decode { source, .. } => Some(source.as_ref()),
            Self::Io { source, .. } => Some(source),
            Self::Driver { source, .. } => Some(source.as_ref()),
            Self::Postgres { source, .. } => Some(source),
            Self::Mysql { source, .. } => Some(source),
            Self::Sqlite { source, .. } => Some(source),
            Self::SqlServer { source, .. } => Some(source),
            Self::LocatedQuery { source, .. } => Some(source.as_ref()),
            Self::FakerIo(source) => Some(source),
            Self::AfterCommit { source } | Self::AfterRollback { source } => Some(source.as_ref()),
            Self::ModelEvent(source)
            | Self::ConnectionEvent(source)
            | Self::MigrationEvent(source) => Some(source.as_ref()),
            Self::Unavailable(source) => Some(source),
            Self::Embedding(source) => Some(source.as_ref()),
            Self::AttributeEncryption(source) => Some(source),
            Self::AttributeDecryption(source) => Some(source),
            Self::EncryptedColumn { source, .. } => Some(source.as_ref()),
            Self::AttributeHashing(source) => Some(source),
            Self::Pagination(source) => Some(source),
            _ => None,
        }
    }
}

impl From<crate::pagination::PaginationError> for DatabaseError {
    fn from(error: crate::pagination::PaginationError) -> Self {
        Self::Pagination(error)
    }
}

impl From<crate::localization::TranslationError> for DatabaseError {
    fn from(error: crate::localization::TranslationError) -> Self {
        Self::Translation(Box::new(error))
    }
}

impl From<crate::contracts::container::BindingResolutionError> for DatabaseError {
    fn from(source: crate::contracts::container::BindingResolutionError) -> Self {
        Self::Unavailable(source)
    }
}
