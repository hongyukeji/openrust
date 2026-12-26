use futures_util::TryStreamExt as _;
use std::{
    future::Future,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{
    contracts::{
        container::Container as _,
        events::{Dispatcher as _, Listener},
    },
    events::{Delivery, Dispatcher, EventContext},
    support::facades::application_scope,
};

use super::{
    Bindings, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult, QueryInfo,
    QueryLogEntry, RawQueryLogEntry, Row, Transaction, Value,
    bindings::{PreparedBindings, render_query},
    connection_pools::{ConnectionPools, PoolGeneration},
    events::{
        BeforeQueryCallback, ConnectionEstablished, QueryDuration, QueryDurationHandler,
        QueryExecuted, QueryExecution, QueryNotification, QueryRole, start_cursor_notification,
    },
    query_log::{PreviewScope, QueryLog},
    test_events,
    test_transaction::{self, QueryPhysical},
    transaction::{self, BeginCallback},
};

pub(super) type BeforeExecutingCallback = Arc<
    dyn for<'a> Fn(
            &'a str,
            Bindings<'a>,
            &'a Connection,
            Option<&'a mut Transaction>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + Sync,
>;

#[derive(Clone)]
pub(super) enum BeforeExecutingHook {
    Info(BeforeQueryCallback),
    Transaction(BeforeExecutingCallback),
}

#[derive(Clone)]
pub(super) enum Pool {
    NativeSqlite(super::sqlite_native::Pool),
    NativeMysql(Arc<[super::mysql_native::Pool]>),
    NativePostgres(super::postgres_native::Pool),
    SqlServer(super::sql_server::Pool),
}

// 配置和方言选项在连接创建后保持不变，查询快照只需克隆一个共享引用。
pub(super) struct ConnectionSettings {
    pub(super) config: Arc<serde_json::Value>,
    pub(super) configuration: Arc<crate::config::database::ConnectionConfig>,
    pub(super) table_options: Arc<super::schema::TableOptions>,
    pub(super) postgres_dont_drop: Arc<[String]>,
    pub(super) postgres_schemas: Arc<[String]>,
    pub(super) database: Arc<str>,
}

/// A named database connection sharing its application's pool.
#[derive(Clone)]
pub struct Connection {
    pub(super) settings: Arc<ConnectionSettings>,
    pub(super) name: Arc<str>,
    pub(super) time_precision: Option<u8>,
    pub(super) prefix_indexes: bool,
    pub(super) sqlite_json_types: super::schema::SqliteJsonTypes,
    pub(super) grammar: super::query::grammars::Grammar,
    pub(super) pools: Arc<ConnectionPools>,
    pub(super) sqlite: bool,
    pub(super) sticky: bool,
    pub(super) outside_transaction: bool,
    pub(super) has_direct_connection: bool,
    pub(super) model_timezone: jiff::tz::TimeZone,
    pub(super) model_container: std::sync::Weak<crate::container::Container>,
    pub(super) schema_defaults: Arc<std::sync::RwLock<super::schema::SchemaDefaults>>,
    pub(super) routing: Arc<ReadRouting>,
    pub(super) transaction_identity: Arc<()>,
    pub(super) track_modifications: bool,
    pub(super) query_duration: Arc<QueryDuration>,
    pub(super) query_role: Option<QueryRole>,
    pub(super) query_log: Arc<QueryLog>,
    pub(super) test_query_counts:
        Option<std::sync::Weak<super::test_query_counts::TestQueryCounts>>,
    pub(super) before_executing: Arc<Mutex<Vec<BeforeExecutingHook>>>,
    pub(super) manager_before_executing: Arc<Mutex<Vec<BeforeQueryCallback>>>,
    pub(super) manager_query_listeners: Arc<super::events::QueryListeners>,
    pub(super) query_listeners: Arc<super::events::QueryListeners>,
    pub(super) before_transaction: Arc<Mutex<Vec<BeginCallback>>>,
    pub(super) manager_before_transaction: Arc<Mutex<Vec<super::events::BeforeTransaction>>>,
}

tokio::task_local! {
    static ESTABLISHING_CONNECTIONS: Vec<usize>;
}

fn is_establishing(generation: &Arc<PoolGeneration>) -> bool {
    let identity = Arc::as_ptr(generation).addr();
    ESTABLISHING_CONNECTIONS
        .try_with(|connections| connections.contains(&identity))
        .unwrap_or(false)
}

#[derive(Default)]
pub(crate) struct ReadRouting {
    records_modified: AtomicBool,
    read_on_write: AtomicBool,
}

#[derive(Default)]
pub(crate) struct ConnectionScope {
    routing: Mutex<Vec<(Arc<ReadRouting>, Arc<ReadRouting>)>>,
}

impl ConnectionScope {
    pub(crate) fn state(&self, origin: &Arc<ReadRouting>) -> Arc<ReadRouting> {
        let mut routes = self
            .routing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((_, state)) = routes.iter().find(|(id, _)| Arc::ptr_eq(id, origin)) {
            return state.clone();
        }
        let state = Arc::new(ReadRouting::default());
        routes.push((origin.clone(), state.clone()));
        state
    }
}

pub(super) enum PhysicalConnection {
    NativeSqlite(Box<super::sqlite_native::Lease>),
    NativeMysql(Box<super::mysql_native::Lease>),
    NativePostgres(Box<super::postgres_native::Lease>),
    SqlServer(Box<super::sql_server::Lease>),
}

pub(super) struct QueryLease<T = QueryPhysical> {
    pub physical: T,
    pub generation: Option<Arc<PoolGeneration>>,
    pub(super) role: QueryRole,
    wait: Duration,
}

#[derive(Clone, Copy)]
pub(super) enum TransactionCommand {
    Begin,
    BeginImmediate,
    Commit,
    RollBack,
}

impl Pool {
    pub(super) fn drained(&self) -> bool {
        match self {
            Self::NativeSqlite(pool) => pool.drained(),
            Self::NativePostgres(pool) => pool.drained(),
            Self::SqlServer(pool) => pool.drained(),
            Self::NativeMysql(pools) => pools.iter().all(|pool| pool.drained()),
        }
    }

    pub(super) async fn wait_closed(&self) {
        match self {
            Self::NativeSqlite(pool) => pool.close().await,
            Self::NativePostgres(pool) => pool.wait_closed().await,
            Self::SqlServer(pool) => pool.wait_closed().await,
            Self::NativeMysql(pools) => {
                for pool in pools.iter() {
                    pool.wait_closed().await;
                }
            }
        }
    }

    pub(super) fn retire(&self) {
        match self {
            Self::NativeSqlite(pool) => pool.retire(),
            Self::NativePostgres(pool) => pool.retire(),
            Self::SqlServer(pool) => pool.retire(),
            Self::NativeMysql(pools) => pools.iter().for_each(super::mysql_native::Pool::retire),
        }
    }

    pub(super) async fn acquire(&self) -> DatabaseResult<PhysicalConnection> {
        match self {
            Self::NativeSqlite(pool) => Ok(PhysicalConnection::NativeSqlite(Box::new(
                Box::pin(pool.acquire()).await?,
            ))),
            Self::NativePostgres(pool) => Ok(PhysicalConnection::NativePostgres(Box::new(
                Box::pin(pool.acquire()).await?,
            ))),
            Self::SqlServer(pool) => Ok(PhysicalConnection::SqlServer(Box::new(
                Box::pin(pool.acquire()).await?,
            ))),
            Self::NativeMysql(pools) => {
                let (last, alternatives) = pools.split_last().expect("至少配置了一个写库池");
                for pool in alternatives {
                    if let Ok(lease) = Box::pin(pool.acquire()).await {
                        return Ok(PhysicalConnection::NativeMysql(Box::new(lease)));
                    }
                }
                Ok(PhysicalConnection::NativeMysql(Box::new(
                    Box::pin(last.acquire()).await?,
                )))
            }
        }
    }
}

macro_rules! query {
    ($self:ident, $sql:ident, $bindings:ident, $method:ident, $native_pg:expr, $tds:expr) => {{
        let prepared = $self.prepare($sql, $bindings.into())?;
        let $sql = prepared.sql.as_ref();
        let $bindings = prepared.values();
        match $self {
            Self::NativeSqlite(lease) => Box::pin(lease.$method($sql, $bindings)).await,
            Self::NativeMysql(lease) => Box::pin(lease.$method($sql, $bindings)).await,
            Self::NativePostgres(lease) => {
                Box::pin($native_pg(lease, $sql, $bindings, prepared.native_types)).await
            }
            Self::SqlServer(lease) => Box::pin($tds(lease, $sql, $bindings)).await,
        }
    }};
}

pub(super) struct StatementResult {
    pub(super) affected: u64,
    pub(super) insert_id: Value,
}

impl PhysicalConnection {
    pub(super) async fn clear_postgres_statements(&mut self) -> DatabaseResult<()> {
        if let Self::NativePostgres(lease) = self {
            return lease.clear_statements();
        }
        Ok(())
    }

    pub(super) fn prepare<'a>(
        &self,
        sql: &'a str,
        bindings: Bindings<'a>,
    ) -> DatabaseResult<PreparedBindings<'a>> {
        if matches!(self, Self::NativePostgres(_)) {
            return bindings.prepare_postgres(sql);
        }
        let prepared = bindings.prepare(sql, matches!(self, Self::NativeMysql(_)))?;
        Ok(if matches!(self, Self::SqlServer(_)) {
            prepared.sql_server()
        } else if matches!(self, Self::NativeMysql(_)) {
            prepared.mysql_binary()
        } else {
            prepared
        })
    }

    pub(super) async fn control(
        &mut self,
        operation: &'static str,
        command: TransactionCommand,
    ) -> DatabaseResult<()> {
        self.control_statement(operation, command).await.map(drop)
    }

    pub(super) async fn control_statement(
        &mut self,
        _operation: &'static str,
        command: TransactionCommand,
    ) -> DatabaseResult<Option<String>> {
        match self {
            Self::NativeSqlite(lease) => Box::pin(lease.control(command)).await,
            Self::NativeMysql(lease) => Box::pin(lease.control(command)).await,
            Self::NativePostgres(lease) => Box::pin(lease.control(command)).await,
            Self::SqlServer(lease) => Box::pin(lease.control(command)).await,
        }
    }

    pub(super) fn retire_on_drop(&mut self, retire: bool) {
        match self {
            Self::NativeSqlite(lease) => lease.retire = retire,
            Self::NativeMysql(lease) => lease.retire = retire,
            Self::NativePostgres(lease) => lease.retire = retire,
            Self::SqlServer(lease) => lease.retire = retire,
        }
    }

    pub(super) fn in_transaction(&self) -> bool {
        match self {
            Self::NativeSqlite(lease) => lease.depth > 0,
            Self::NativePostgres(lease) => lease.depth > 0,
            Self::NativeMysql(lease) => lease.depth > 0,
            Self::SqlServer(lease) => lease.depth > 0,
        }
    }

    pub(super) fn interrupted(&self) -> bool {
        match self {
            Self::NativeSqlite(lease) => lease.dirty,
            Self::NativeMysql(lease) => lease.dirty,
            Self::NativePostgres(lease) => lease.dirty,
            Self::SqlServer(lease) => lease.dirty,
        }
    }

    pub(super) fn cursor<'a>(
        &'a mut self,
        prepared: &'a PreparedBindings<'_>,
        resumable: bool,
    ) -> DatabaseCursor<'a, Row> {
        let sql = prepared.sql.as_ref();
        let bindings = prepared.values();
        match self {
            Self::NativePostgres(lease) => lease.cursor(sql, bindings, prepared.native_types),
            Self::NativeSqlite(lease) => lease.cursor(sql, bindings, resumable),
            Self::NativeMysql(lease) => lease.cursor(sql, bindings, resumable),
            Self::SqlServer(lease) => Box::pin(lease.cursor(sql, bindings)),
        }
    }

    pub(super) async fn try_declare_postgres_cursor(
        &mut self,
        name: &str,
        sql: &str,
        bindings: Bindings<'_>,
    ) -> DatabaseResult<bool> {
        if let Self::NativePostgres(lease) = self {
            let prepared = bindings.prepare_postgres(sql)?;
            let sql = format!("DECLARE {name} NO SCROLL CURSOR FOR {}", prepared.sql);
            lease.control(TransactionCommand::Begin).await?;
            let declared = lease
                .cursor_command(&sql, prepared.values(), prepared.native_types)
                .await;
            if lease.dirty {
                return declared.map(|_| true);
            }
            match declared {
                Ok(_) => {
                    lease.control(TransactionCommand::Commit).await?;
                    return Ok(true);
                }
                Err(DatabaseError::Postgres { source, .. }) if source.as_db_error().is_some() => {
                    lease.control(TransactionCommand::RollBack).await?;
                    return Ok(false);
                }
                Err(error) => {
                    lease.control(TransactionCommand::RollBack).await?;
                    return Err(error);
                }
            }
        }
        Ok(false)
    }

    pub(super) async fn postgres_cursor_rows(&mut self, sql: &str) -> DatabaseResult<Vec<Row>> {
        if let Self::NativePostgres(lease) = self {
            return lease.cursor_command(sql, std::iter::empty(), &[]).await;
        }
        Err(DatabaseError::InvalidQuery("需要 PostgreSQL 游标连接"))
    }

    pub(super) async fn select<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseResult<Vec<Row>> {
        query!(
            self,
            sql,
            bindings,
            fetch_all,
            super::postgres_native::Lease::fetch_all,
            super::sql_server::Lease::fetch_all
        )
    }

    pub(super) async fn mysql_projection_names(
        &mut self,
        sql: &str,
        bindings: &[Value],
    ) -> DatabaseResult<Vec<String>> {
        if let Self::NativeMysql(lease) = self {
            let prepared = Bindings::from(bindings).prepare(sql, true)?;
            return Box::pin(lease.column_names(&prepared.sql)).await;
        }
        Err(DatabaseError::InvalidQuery("需要 MySQL 投影元数据"))
    }

    pub(super) async fn postgres_projection_names<'a>(
        &mut self,
        sql: &str,
        bindings: Bindings<'a>,
    ) -> DatabaseResult<Vec<String>> {
        let prepared = bindings.prepare_postgres(sql)?;
        let sql = prepared.sql.as_ref();
        let values = prepared.values();
        match self {
            Self::NativePostgres(lease) => {
                Box::pin(lease.column_names(sql, values, prepared.native_types)).await
            }
            _ => Err(DatabaseError::InvalidQuery("需要 PostgreSQL 投影元数据")),
        }
    }

    pub(super) async fn positional_projection_names(
        &mut self,
        sql: &str,
        bindings: Bindings<'_>,
    ) -> DatabaseResult<Vec<String>> {
        if let Self::NativeMysql(lease) = self {
            let prepared = bindings.prepare(sql, true)?;
            return Box::pin(lease.column_names(&prepared.sql)).await;
        }
        let prepared = bindings.prepare(sql, false)?;
        match self {
            Self::NativeSqlite(lease) => lease.column_names(&prepared.sql).await,
            _ => Err(DatabaseError::InvalidQuery("需要 SQLite 投影元数据")),
        }
    }

    pub(super) async fn positional_result_sets(
        &mut self,
        sql: &str,
        bindings: Bindings<'_>,
    ) -> DatabaseResult<Vec<(StatementResult, Vec<Row>)>> {
        if let Self::NativeMysql(lease) = self {
            let prepared = bindings.prepare(sql, true)?;
            return Box::pin(lease.result_sets(&prepared.sql, prepared.values())).await;
        }
        let prepared = bindings.prepare(sql, false)?;
        let sql = prepared.sql.as_ref();
        let values = prepared.values();
        if let Self::NativeSqlite(lease) = self {
            return Box::pin(lease.result_sets(sql, values)).await;
        }
        Err(DatabaseError::InvalidQuery("需要 SQLite 查询连接"))
    }

    pub(super) async fn select_one<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseResult<Option<Row>> {
        query!(
            self,
            sql,
            bindings,
            fetch_optional,
            super::postgres_native::Lease::fetch_optional,
            super::sql_server::Lease::fetch_optional
        )
    }

    pub(super) async fn select_result_sets<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseResult<Vec<Vec<Row>>> {
        if let Self::SqlServer(lease) = self {
            let prepared = bindings.into().prepare(sql, false)?.sql_server();
            return Box::pin(lease.select(&prepared.sql, prepared.values())).await;
        }
        if let Self::NativeMysql(lease) = self {
            let prepared = bindings.into().prepare(sql, true)?;
            return Ok(
                Box::pin(lease.result_sets(&prepared.sql, prepared.values()))
                    .await?
                    .into_iter()
                    .map(|(_, rows)| rows)
                    .collect(),
            );
        }
        Err(DatabaseError::UnsupportedOperation("selectResultSets"))
    }

    pub(super) async fn affecting_statement<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseResult<u64> {
        self.execute_statement(sql, bindings)
            .await
            .map(|result| result.affected)
    }

    pub(super) async fn execute_statement<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseResult<StatementResult> {
        query!(
            self,
            sql,
            bindings,
            execute,
            super::postgres_native::Lease::statement,
            super::sql_server::Lease::statement
        )
    }

    pub(super) async fn unprepared(&mut self, sql: &str) -> DatabaseResult<bool> {
        match self {
            Self::NativeSqlite(lease) => Box::pin(lease.raw(sql)).await,
            Self::NativeMysql(lease) => Box::pin(lease.raw(sql)).await,
            Self::NativePostgres(lease) => Box::pin(lease.raw(sql)).await,
            Self::SqlServer(lease) => Box::pin(lease.raw(sql)).await,
        }
    }
}

macro_rules! observed_query {
    ($connection:ident, $sql:ident, $bindings:expr, $read:expr,
      |$physical:ident, $values:ident| $operation:expr, $preview:expr, $before:expr, $after:expr) => {
        observed_query!(
            $connection,
            $sql,
            $bindings,
            $read,
            $read,
            true,
            |$physical, $values| $operation,
            $preview,
            $before,
            $after
        )
    };
    ($connection:ident, $sql:ident, $bindings:expr, $read:expr, $pool_read:expr, $retry:expr,
      |$physical:ident, $values:ident| $operation:expr, $preview:expr, $before:expr, $after:expr) => {{
        let bindings: Bindings<'_> = $bindings.into();
        let locate = |error| bindings.locate_error(error);
        let mut joined = transaction::joined(Some($connection)).map_err(locate)?;
        let execution = QueryExecution::at_entry($read, joined.is_some());
        let $values = bindings.with_execution(&execution);
        $connection
            .run_before_executing($sql, $values, $read, joined.is_some(), joined.as_mut())
            .await
            .map_err(locate)?;
        if $connection.pretending() {
            match joined.as_mut() {
                Some(transaction) => transaction
                    .dispatch_query($sql, $values, Duration::ZERO)
                    .await
                    .map_err(locate)?,
                None => $connection
                    .preview_query($sql, $values, $pool_read)
                    .await
                    .map_err(locate)?,
            }
            return Ok($preview);
        }
        use crate::foundation::observability::{self, Outcome};
        observability::begin_sql(
            Connection::model_container(Some($connection)),
            $connection.get_driver_name(),
            $sql,
        )
        .run_boxed(
            async {
                let mut replayed = false;
                let mut elapsed = Duration::ZERO;
                loop {
                    let QueryLease {
                        physical: mut $physical,
                        role,
                        wait,
                        generation,
                    } = $connection
                        .acquire_query($pool_read, joined.as_ref())
                        .await
                        .map_err(locate)?;
                    let start = Instant::now();
                    $physical.validate($sql, true).map_err(locate)?;
                    let savepoint = $physical
                        .begin_postgres_test_statement()
                        .await
                        .map_err(locate)?;
                    $before();
                    let result = $operation.await;
                    let result = $physical
                        .finish_postgres_test_statement(savepoint, result)
                        .await;
                    let executed = start.elapsed();
                    $values.record_execution(executed);
                    elapsed += wait + executed;
                    drop($physical);
                    match result {
                        Ok(result) => {
                            $after(&result);
                            $connection
                                .dispatch_observed($sql, $values, elapsed, role, joined.as_mut())
                                .await
                                .map_err(locate)?;
                            break Ok::<_, DatabaseError>(result);
                        }
                        Err(error)
                            if $retry
                                && $connection.retry_lost_connection(
                                    generation.as_ref(),
                                    &error,
                                    &mut replayed,
                                )
                                && $values.allows_replay() => {}
                        Err(error) => break Err(error.execution_error($connection, $sql, $values)),
                    }
                }
            },
            |result| Outcome::Sql {
                failed: result.is_err(),
            },
        )
        .await
    }};
}

impl Connection {
    /// 当前连接是否通过原生 SQLite、MySQL 或 PostgreSQL 连接池执行查询。
    pub fn uses_native_driver(&self) -> bool {
        self.pools.generation().is_ok_and(|pools| {
            std::iter::once(&pools.writer)
                .chain(&pools.reader)
                .flat_map(super::connection_pools::PoolGroup::pools)
                .any(|pool| {
                    matches!(
                        pool,
                        Pool::NativeSqlite(_) | Pool::NativeMysql(_) | Pool::NativePostgres(_)
                    )
                })
        })
    }

    pub(crate) fn model_container(
        connection: Option<&Self>,
    ) -> Option<Arc<crate::container::Container>> {
        match connection {
            Some(connection) => connection.model_container.upgrade(),
            None => crate::support::facades::current_container(),
        }
    }

    /// 在此连接上注册接收结构化查询信息的执行前回调。
    pub fn before_executing(
        &self,
        callback: impl Fn(&QueryInfo) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> &Self {
        self.before_executing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(BeforeExecutingHook::Info(Arc::new(callback)));
        self
    }

    /// 注册可访问原始绑定和活动事务的异步查询前回调。
    pub fn before_executing_with_transaction(
        &self,
        callback: impl for<'a> Fn(
            &'a str,
            Bindings<'a>,
            &'a Connection,
            Option<&'a mut Transaction>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + Sync
        + 'static,
    ) -> &Self {
        self.before_executing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(BeforeExecutingHook::Transaction(Arc::new(callback)));
        self
    }

    pub(super) async fn run_before_executing(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
        read: bool,
        joined_transaction: bool,
        mut transaction: Option<&mut Transaction>,
    ) -> DatabaseResult<()> {
        let callbacks = self
            .before_executing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let global = self
            .manager_before_executing
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if global.is_empty() && callbacks.is_empty() {
            return Ok(());
        }
        let work = async {
            let mut info = None;
            let make_info = || {
                let execution = bindings
                    .execution()
                    .unwrap_or_else(|| QueryExecution::at_entry(read, joined_transaction).info());
                execution.query(self, sql, bindings.diagnostic_parameters())
            };
            for callback in global {
                callback(info.get_or_insert_with(&make_info))?;
            }
            for callback in callbacks {
                match callback {
                    BeforeExecutingHook::Info(callback) => {
                        callback(info.get_or_insert_with(&make_info))?;
                    }
                    BeforeExecutingHook::Transaction(callback) => {
                        callback(sql, bindings.diagnostic(), self, transaction.as_deref_mut())
                            .await?;
                    }
                }
            }
            Ok(())
        };
        match Self::model_container(Some(self)) {
            Some(owner) => application_scope(owner, work).await,
            None => work.await,
        }
    }

    /// Retires the current pools while leaving the logical connection intact.
    pub fn disconnect(&self) {
        self.pools.disconnect();
    }

    /// 等待当前读写池的借用结束。所有克隆在 disconnect 前均不能重新借用。
    pub async fn close(&self) {
        self.pools.close().await;
    }

    /// 创建句柄时的配置快照，可能包含凭据。
    pub fn configuration(&self) -> &crate::config::database::ConnectionConfig {
        &self.settings.configuration
    }

    /// 底层驱动名称，MariaDB 使用 MySQL 驱动。
    pub fn driver_name(&self) -> &'static str {
        match self.driver() {
            super::Driver::MariaDb | super::Driver::MySql => "MySQL",
            super::Driver::Postgres => "PostgreSQL",
            super::Driver::Sqlite => "SQLite",
            super::Driver::SqlServer => "SQL Server",
        }
    }

    /// 从写库读取服务端连接数。SQLite 没有服务端统计。
    #[track_caller]
    pub fn thread_count(&self) -> impl Future<Output = DatabaseResult<Option<u64>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let (sql, column) = match self.driver() {
                super::Driver::Sqlite => return Ok(None),
                super::Driver::MySql | super::Driver::MariaDb => {
                    ("SHOW GLOBAL STATUS LIKE 'Threads_connected'", 1)
                }
                super::Driver::Postgres => (
                    "SELECT count(*) FROM pg_catalog.pg_stat_activity WHERE backend_type = 'client backend'",
                    0,
                ),
                super::Driver::SqlServer => (
                    "SELECT COUNT_BIG(*) FROM sys.dm_exec_sessions WHERE is_user_process = 1",
                    0,
                ),
            };
            let rows = self.select_from_write_connection(sql, &[]).await?;
            let count = match rows.first().and_then(|row| row.get_at(column)) {
                Some(Value::Integer(n)) => u64::try_from(*n).ok(),
                Some(Value::Unsigned(n)) => Some(*n),
                Some(Value::Text(n)) => n.parse().ok(),
                _ => None,
            };
            count
                .map(Some)
                .ok_or(DatabaseError::InvalidQuery("数据库未返回有效连接数"))
        })
    }

    /// 每次从写库读取版本，不缓存结果。
    #[track_caller]
    pub fn server_version(&self) -> impl Future<Output = DatabaseResult<String>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let sql = match self.driver() {
                super::Driver::Sqlite => "SELECT sqlite_version()",
                super::Driver::SqlServer => {
                    "SELECT CAST(SERVERPROPERTY('ProductVersion') AS nvarchar(128))"
                }
                _ => "SELECT version()",
            };
            let rows = self.select_from_write_connection(sql, &[]).await?;
            match rows.first().and_then(|row| row.get_at(0)) {
                Some(Value::Text(version)) => Ok(version.clone()),
                _ => Err(DatabaseError::InvalidQuery("数据库未返回服务器版本")),
            }
        })
    }

    /// Delivers `ConnectionEstablished` once for the current pool generation.
    pub async fn establish(&self) -> DatabaseResult<()> {
        let generation = self.pools.generation()?;
        self.establish_generation(&generation).await
    }

    pub(super) async fn establish_generation(
        &self,
        generation: &Arc<PoolGeneration>,
    ) -> DatabaseResult<()> {
        if generation.established.initialized() {
            return Ok(());
        }

        if is_establishing(generation) {
            return Ok(());
        }

        let identity = Arc::as_ptr(generation).addr();
        let mut result = Ok(());
        generation
            .established
            .get_or_init(|| async {
                let mut connections = ESTABLISHING_CONNECTIONS
                    .try_with(Clone::clone)
                    .unwrap_or_default();
                connections.push(identity);
                result = ESTABLISHING_CONNECTIONS
                    .scope(connections, self.fire_established())
                    .await;
            })
            .await;
        result
    }

    async fn fire_established(&self) -> DatabaseResult<()> {
        if test_events::muted(self) {
            return Ok(());
        }
        let Some(owner) = Self::model_container(Some(self)).filter(|owner| owner.has("events"))
        else {
            return Ok(());
        };
        let dispatcher = owner.get::<Dispatcher>("events")?;
        if dispatcher.observes(ConnectionEstablished::NAME) {
            let event = Arc::new(ConnectionEstablished {
                connection: self.clone(),
            });
            let mut context = EventContext::new();
            application_scope(owner, dispatcher.dispatch(event, &mut context))
                .await
                .map_err(|source| DatabaseError::ConnectionEvent(Box::new(source)))?;
        }
        Ok(())
    }

    pub(super) async fn acquire(&self, read: bool) -> DatabaseResult<PhysicalConnection> {
        self.ensure_real_operation()?;
        if transaction::joined(Some(self))?.is_some() {
            return Err(DatabaseError::UnsupportedOperation(
                "当前操作需要事务之外的数据库连接",
            ));
        }
        if test_transaction::active(self) {
            return Err(DatabaseError::UnsupportedOperation(
                "this database operation requires a session outside the test transaction",
            ));
        }
        self.acquire_pooled_query(read)
            .await
            .map(|lease| lease.physical)
    }

    pub(super) fn ensure_real_operation(&self) -> DatabaseResult<()> {
        test_transaction::validate_seed_connection(self)?;
        if self.pretending() {
            return Err(DatabaseError::UnsupportedOperation(
                "this database operation requires a live session",
            ));
        }
        Ok(())
    }

    pub(super) fn write_query_role(&self) -> QueryRole {
        self.query_role.unwrap_or(QueryRole::Write)
    }

    pub(super) async fn acquire_query(
        &self,
        read: bool,
        joined: Option<&Transaction>,
    ) -> DatabaseResult<QueryLease> {
        if let Some(transaction) = joined {
            let start = Instant::now();
            let physical = transaction.physical().await?;
            return Ok(QueryLease {
                physical: QueryPhysical::Joined(physical),
                generation: None,
                role: self.write_query_role(),
                wait: start.elapsed(),
            });
        }
        self.acquire_unjoined_query(read).await
    }

    pub(super) async fn acquire_unjoined_query(&self, read: bool) -> DatabaseResult<QueryLease> {
        if let Some(physical) = test_transaction::checkout(self)? {
            return Ok(QueryLease {
                physical,
                generation: None,
                role: QueryRole::Write,
                wait: Duration::ZERO,
            });
        }
        let QueryLease {
            physical,
            generation,
            role,
            wait,
        } = self.acquire_pooled_query(read).await?;
        Ok(QueryLease {
            physical: QueryPhysical::Pooled(physical),
            generation,
            role,
            wait,
        })
    }

    async fn acquire_pooled_query(
        &self,
        read: bool,
    ) -> DatabaseResult<QueryLease<PhysicalConnection>> {
        let mut wait = Duration::ZERO;
        loop {
            let generation = self.pools.generation()?;
            self.establish_generation(&generation).await?;
            let (pool, role) = match &generation.reader {
                Some(reader)
                    if read
                        && self.query_role != Some(QueryRole::Write)
                        && !self.reads_from_writer() =>
                {
                    (reader, QueryRole::Read)
                }
                _ => (&generation.writer, self.write_query_role()),
            };
            let start = Instant::now();
            let result = pool.acquire().await;
            wait += start.elapsed();
            match result {
                Err(DatabaseError::Pool {
                    reason: super::PoolError::Closed,
                    ..
                }) if !Arc::ptr_eq(&generation, &self.pools.generation()?) => continue,
                result => {
                    return result.map(|mut physical| {
                        if self.is_mariadb()
                            && let PhysicalConnection::NativeMysql(lease) = &mut physical
                        {
                            lease.mariadb = true;
                        }
                        QueryLease {
                            physical,
                            role,
                            wait,
                            generation: Some(generation),
                        }
                    });
                }
            }
        }
    }

    pub(super) fn retry_lost_connection(
        &self,
        generation: Option<&Arc<PoolGeneration>>,
        error: &DatabaseError,
        replayed: &mut bool,
    ) -> bool {
        let Some(generation) = generation else {
            return false;
        };
        if *replayed || is_establishing(generation) {
            return false;
        }
        if !error.is_lost_connection() {
            return false;
        }
        self.pools.retire_if_current(generation);
        *replayed = true;
        true
    }

    /// Subscribes to queries on this application's database connections.
    pub fn listen_event(&self, listener: Arc<dyn Listener>) -> DatabaseResult<()> {
        let Some(owner) = Self::model_container(Some(self)).filter(|owner| owner.has("events"))
        else {
            return Ok(());
        };
        let dispatcher = owner.get::<Dispatcher>("events")?;
        dispatcher
            .listen(QueryExecuted::NAME, listener, Delivery::Sync)
            .map_err(|source| DatabaseError::ConnectionEvent(Box::new(source)))
    }

    pub fn total_query_duration(&self) -> Duration {
        self.query_duration.total()
    }

    pub fn reset_total_query_duration(&self) {
        self.query_duration.reset();
    }

    pub fn allow_query_duration_handlers_to_run_again(&self) {
        self.query_duration.rearm();
    }

    /// Runs the listener once when this connection's cumulative query time exceeds the threshold.
    pub fn when_querying_for_longer_than(
        &self,
        threshold: Duration,
        listener: Arc<dyn Listener>,
    ) -> DatabaseResult<()> {
        self.listen_event(Arc::new(QueryDurationHandler::new(
            &self.query_duration,
            threshold,
            listener,
        )))
    }

    pub fn enable_query_log(&self) {
        self.query_log.set_enabled(true);
    }

    pub fn disable_query_log(&self) {
        self.query_log.set_enabled(false);
    }

    pub fn logging(&self) -> bool {
        self.query_log.enabled()
    }

    pub fn flush_query_log(&self) {
        self.query_log.clear();
    }

    pub fn get_query_log(&self) -> Vec<QueryLogEntry> {
        self.query_log.snapshot()
    }

    pub fn get_raw_query_log(&self) -> DatabaseResult<Vec<RawQueryLogEntry>> {
        self.get_query_log()
            .iter()
            .map(|entry| {
                let raw_query = render_query(&entry.query, &entry.bindings, !self.is_sqlite())?;
                Ok(RawQueryLogEntry {
                    raw_query,
                    time: entry.time,
                })
            })
            .collect()
    }

    /// Collects queries within this future without executing them.
    pub async fn pretend(
        &self,
        callback: impl for<'a> FnOnce(&'a Self) -> DatabaseFuture<'a, DatabaseResult<()>> + Send,
    ) -> DatabaseResult<Vec<QueryLogEntry>> {
        let log = Arc::new(QueryLog::default());
        log.set_enabled(true);
        PreviewScope {
            connection: self.preview_identity(),
            dry: true,
            log: log.clone(),
        }
        .run(async { callback(self).await })
        .await?;
        Ok(log.snapshot())
    }

    /// Allows real queries in the given future while retaining the preview log.
    pub async fn without_pretending<T>(&self, callback: impl Future<Output = T>) -> T {
        match PreviewScope::current(self.preview_identity()) {
            Some(scope) if scope.dry => {
                PreviewScope {
                    dry: false,
                    ..scope
                }
                .run(callback)
                .await
            }
            _ => callback.await,
        }
    }

    pub fn pretending(&self) -> bool {
        PreviewScope::current(self.preview_identity()).is_some_and(|scope| scope.dry)
    }

    fn preview_identity(&self) -> usize {
        Arc::as_ptr(&self.routing).addr()
    }

    /// Records a completed query after its event has been delivered.
    pub(super) fn record_query(&self, entry: impl FnOnce() -> QueryLogEntry) {
        if let Some(scope) = PreviewScope::current(self.preview_identity()) {
            let mut entry = entry();
            if scope.dry {
                if let Ok(raw) = render_query(&entry.query, &entry.bindings, !self.is_sqlite()) {
                    entry.query = raw;
                }
                scope.log.push(|| entry);
            } else {
                self.query_log.push(|| entry.clone());
                scope.log.push(|| entry);
            }
        } else {
            self.query_log.push(entry);
        }
    }

    pub(super) async fn preview_query(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
        read: bool,
    ) -> DatabaseResult<()> {
        let role = if read && !self.reads_from_writer() && self.pools.has_reader() {
            QueryRole::Read
        } else {
            self.write_query_role()
        };
        self.dispatch_query(sql, bindings, Duration::ZERO, role)
            .await
    }

    pub(super) fn observe_query(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
        time: Duration,
        read_write_type: QueryRole,
    ) -> DatabaseResult<Option<QueryNotification>> {
        self.observe_query_with_logging(sql, bindings, time, read_write_type, false)
    }

    pub(super) fn observe_cursor_response(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
        time: Duration,
        role: QueryRole,
    ) -> DatabaseResult<Option<QueryNotification>> {
        self.observe_query_with_logging(sql, bindings, time, role, true)
    }

    fn observe_query_with_logging(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
        time: Duration,
        read_write_type: QueryRole,
        record_now: bool,
    ) -> DatabaseResult<Option<QueryNotification>> {
        self.query_duration.add(time);
        let muted = test_events::muted(self);
        if !muted
            && !self.pretending()
            && let Some(execution) = bindings.execution()
        {
            self.notify_listeners(|| execution.query(self, sql, bindings.diagnostic_parameters()));
        }
        if !muted
            && let Some(counts) = self
                .test_query_counts
                .as_ref()
                .and_then(std::sync::Weak::upgrade)
        {
            counts.record(self);
        }
        if !muted
            && let Some(owner) =
                Self::model_container(Some(self)).filter(|owner| owner.has("events"))
        {
            let dispatcher = owner.get::<Dispatcher>("events")?;
            if dispatcher.observes(QueryExecuted::NAME) {
                let notification = QueryNotification {
                    owner,
                    dispatcher,
                    event: Arc::new(QueryExecuted {
                        connection: self.clone(),
                        sql: sql.into(),
                        bindings: bindings.into(),
                        time,
                        read_write_type,
                        callers: super::events::query_callers(),
                        execution: bindings.execution(),
                    }),
                    record_after_dispatch: !record_now,
                };
                if record_now {
                    QueryNotification::record_query(&notification.event);
                }
                return Ok(Some(notification));
            }
        }
        self.record_query(|| QueryLogEntry {
            query: sql.into(),
            bindings: bindings.into(),
            time,
            read_write_type,
        });
        Ok(None)
    }

    async fn dispatch_query(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
        time: Duration,
        role: QueryRole,
    ) -> DatabaseResult<()> {
        if let Some(notification) = self.observe_query(sql, bindings, time, role)? {
            notification.dispatch(&mut EventContext::new()).await?;
        }
        Ok(())
    }

    pub(super) async fn dispatch_observed(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
        time: Duration,
        role: QueryRole,
        joined: Option<&mut Transaction>,
    ) -> DatabaseResult<()> {
        match joined {
            Some(transaction) => transaction.dispatch_query(sql, bindings, time).await,
            None => self.dispatch_query(sql, bindings, time, role).await,
        }
    }

    pub fn get_schema_builder(&self) -> super::schema::Builder<'static> {
        super::schema::Builder::connection(self.clone())
    }

    pub fn table(&self, source: impl Into<super::query::Source>) -> super::query::Builder<'static> {
        super::query::Builder::on_connection(self.clone(), source)
    }

    /// 通过此句柄从连接池执行查询，跳过当前事务。
    pub fn outside_transaction(mut self) -> Self {
        self.outside_transaction = true;
        self
    }

    pub(crate) fn same_query_source(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.routing, &other.routing)
    }

    pub(crate) fn is_sqlite(&self) -> bool {
        self.sqlite
    }

    pub(crate) fn is_postgres(&self) -> bool {
        self.grammar.is_postgres()
    }

    pub(crate) fn is_mariadb(&self) -> bool {
        self.grammar.is_mariadb()
    }

    pub(crate) fn is_sql_server(&self) -> bool {
        self.grammar.is_sql_server()
    }

    pub(crate) fn queue_table(&self, table: &str) -> DatabaseResult<String> {
        self.grammar.table(table)
    }

    pub(crate) async fn insert_get_id(
        &self,
        sql: &str,
        bindings: &[Value],
    ) -> DatabaseResult<Value> {
        if self.grammar.is_postgres() || self.grammar.is_sql_server() {
            return observed_query!(
                self,
                sql,
                bindings,
                false,
                |physical, values| physical.select_one(sql, values),
                Value::Null,
                || self.set_record_modification_state(true),
                |_| ()
            )
            .and_then(|row| row.map_or(Ok(Value::Null), Row::scalar));
        }
        observed_query!(
            self,
            sql,
            bindings,
            false,
            |physical, values| physical.execute_statement(sql, values),
            Value::Null,
            || self.set_record_modification_state(true),
            |_| ()
        )
        .map(|result| result.insert_id)
    }

    #[cfg(feature = "sanctum")]
    pub(crate) fn model_timezone(&self) -> jiff::tz::TimeZone {
        self.model_timezone.clone()
    }

    pub fn name(&self) -> &str {
        self.get_name()
    }

    pub fn get_name(&self) -> &str {
        &self.name
    }

    /// Returns a value from the configuration used to construct this connection.
    pub fn get_config(&self, key: &str) -> Option<serde_json::Value> {
        let mut value = self.settings.config.as_ref();
        for segment in key.split('.') {
            value = value.get(segment)?;
        }
        Some(value.clone())
    }

    pub fn driver(&self) -> super::Driver {
        self.grammar.driver()
    }

    pub fn get_driver_name(&self) -> &'static str {
        self.driver().as_str()
    }

    pub fn get_database_name(&self) -> &str {
        &self.settings.database
    }

    /// Reports whether PostgreSQL has a separate direct endpoint configured.
    pub fn has_direct_connection(&self) -> bool {
        self.has_direct_connection
    }

    /// Returns the prefix applied to logical table names on this connection.
    pub fn get_table_prefix(&self) -> &str {
        self.grammar.table_prefix()
    }

    fn routing(&self) -> Arc<ReadRouting> {
        crate::support::facades::database_routing(&self.routing)
            .unwrap_or_else(|| self.routing.clone())
    }

    /// Carries this scope's read-routing state into a separate database task.
    #[cfg(windows)]
    pub(crate) fn with_captured_routing(&self) -> Self {
        let mut connection = self.clone();
        connection.routing = self.routing();
        connection
    }

    pub fn has_modified_records(&self) -> bool {
        self.routing().records_modified.load(Ordering::Relaxed)
    }

    /// 会话维护共用连接池和事务，但不应改变业务请求的读库选择。
    pub(crate) fn without_modification_tracking(mut self) -> Self {
        self.track_modifications = false;
        self
    }

    pub fn set_record_modification_state(&self, value: bool) {
        if !self.track_modifications {
            return;
        }
        self.routing()
            .records_modified
            .store(value, Ordering::Relaxed);
    }

    pub fn forget_record_modification_state(&self) {
        self.set_record_modification_state(false);
    }

    pub fn use_write_connection_when_reading(&self, value: bool) -> &Self {
        self.routing().read_on_write.store(value, Ordering::Relaxed);
        self
    }

    fn reads_from_writer(&self) -> bool {
        let routing = self.routing();
        routing.read_on_write.load(Ordering::Relaxed)
            || (self.sticky && routing.records_modified.load(Ordering::Relaxed))
    }

    /// Executes the select on first poll and decodes one row at a time.
    #[track_caller]
    pub fn cursor<'a>(
        &'a self,
        sql: &'a str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseCursor<'a> {
        Box::pin(super::events::stream_with_query_caller(
            std::panic::Location::caller(),
            self.cursor_with_mode(sql, bindings, false),
        ))
    }

    pub(super) fn cursor_with_mode<'a>(
        &'a self,
        sql: &'a str,
        bindings: impl Into<Bindings<'a>>,
        write: bool,
    ) -> DatabaseCursor<'a> {
        let bindings = bindings.into();
        Box::pin(async_stream::try_stream! {
            let mut joined = transaction::joined(Some(self)).map_err(|error| bindings.locate_error(error))?;
            let mut rows = match joined.as_mut() {
                Some(transaction) => transaction.cursor_inner(sql, bindings, true),
                None => self.pooled_cursor(sql, bindings, write),
            };
            while let Some(row) = rows.try_next().await? {
                yield row;
            }
        })
    }

    fn pooled_cursor<'a>(
        &'a self,
        sql: &'a str,
        bindings: Bindings<'a>,
        write: bool,
    ) -> DatabaseCursor<'a> {
        use crate::foundation::observability::{self, Execution};
        let start = || {
            if self.pretending() {
                return Execution::default();
            }
            observability::begin_sql(
                Connection::model_container(Some(self)),
                self.get_driver_name(),
                sql,
            )
        };
        Box::pin(observability::sql_stream(
            start,
            async_stream::try_stream! {
                let locate = |error| bindings.locate_error(error);
                let execution = QueryExecution::at_entry(true, false);
                let bindings = bindings.with_execution(&execution);
                self.run_before_executing(sql, bindings, true, false, None).await.map_err(locate)?;
                if self.pretending() {
                    self.preview_query(sql, bindings, !write).await.map_err(locate)?;
                    return;
                }
                let mut replayed = false;
                let mut elapsed = Duration::ZERO;
                let mut observed = false;
                loop {
                    // 丢弃游标时先归还租约，再让等待连接的监听器继续。
                    let mut pending_notification = None;
                    let QueryLease { mut physical, role, wait, generation } = self.acquire_unjoined_query(!write).await.map_err(locate)?;
                    physical.validate(sql, true).map_err(locate)?;
                    let prepared = physical.prepare(sql, bindings).map_err(locate)?;
                    let savepoint = physical.begin_postgres_test_statement().await.map_err(locate)?;
                    elapsed += wait;
                    let result = {
                        let mut rows = std::pin::pin!(physical.cursor(&prepared, false));
                        loop {
                            let start = Instant::now();
                            let next = rows.try_next().await;
                            let executed = start.elapsed();
                            elapsed += executed;
                            bindings.record_execution(executed);
                            if !observed && next.is_ok() {
                                observed = true;
                                if let Some(notification) = self.observe_cursor_response(sql, bindings, elapsed, role)? {
                                    pending_notification = start_cursor_notification(notification, None).await?;
                                }
                            }
                            match next {
                                Ok(Some(row)) => yield row,
                                Ok(None) => break Ok(()),
                                Err(error) => break Err(error),
                            }
                        }
                    };
                    let result = physical.finish_postgres_test_statement(savepoint, result).await;
                    drop(physical);
                    if !observed && let Err(error) = &result
                        && self.retry_lost_connection(generation.as_ref(), error, &mut replayed)
                        && bindings.allows_replay()
                    {
                        continue;
                    }
                    let dispatch = match pending_notification {
                        Some(pending) => pending.finish().await,
                        None => Ok(()),
                    };
                    result.map_err(|error| error.execution_error(self, sql, bindings))?;
                    dispatch?;
                    break;
                }
            },
        ))
    }

    #[track_caller]
    pub fn select<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_query!(
                self,
                sql,
                bindings,
                true,
                |physical, values| physical.select(sql, values),
                Vec::new(),
                || (),
                |_| ()
            )
        })
    }

    #[track_caller]
    pub fn select_from_write_connection<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_query!(
                self,
                sql,
                bindings,
                true,
                false,
                true,
                |physical, values| physical.select(sql, values),
                Vec::new(),
                || (),
                |_| ()
            )
        })
    }

    pub(super) async fn insert_returning<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseResult<Vec<Row>> {
        observed_query!(
            self,
            sql,
            bindings,
            false,
            |physical, values| physical.select(sql, values),
            Vec::new(),
            || (),
            |rows: &Vec<Row>| {
                if !rows.is_empty() {
                    self.set_record_modification_state(true);
                }
            }
        )
    }

    pub(crate) async fn reserve_queue_job(
        &self,
        sql: &str,
        bindings: &[Value],
    ) -> DatabaseResult<Option<Row>> {
        observed_query!(
            self,
            sql,
            bindings,
            false,
            false,
            // 连接中断时，预约可能已在服务端提交。重放可能再领取一条任务。
            false,
            |physical, values| physical.select_one(sql, values),
            None,
            || (),
            |row: &Option<Row>| {
                if row.is_some() {
                    self.set_record_modification_state(true);
                }
            }
        )
    }

    pub(super) async fn positional_projection_names<'a>(
        &self,
        sql: &str,
        bindings: Bindings<'a>,
        read: bool,
    ) -> DatabaseResult<Vec<String>> {
        observed_query!(
            self,
            sql,
            bindings,
            true,
            read,
            true,
            |physical, values| physical.positional_projection_names(sql, values),
            Vec::new(),
            || (),
            |_| ()
        )
    }

    pub(super) async fn positional_query_result<'a>(
        &self,
        sql: &str,
        bindings: Bindings<'a>,
    ) -> DatabaseResult<StatementResult> {
        observed_query!(
            self,
            sql,
            bindings,
            false,
            |physical, values| physical.execute_statement(sql, values),
            StatementResult {
                affected: 0,
                insert_id: Value::Null
            },
            || self.set_record_modification_state(true),
            |_| ()
        )
    }

    pub(super) async fn positional_result_sets<'a>(
        &self,
        sql: &str,
        bindings: Bindings<'a>,
        read: bool,
    ) -> DatabaseResult<Vec<(StatementResult, Vec<Row>)>> {
        observed_query!(
            self,
            sql,
            bindings,
            true,
            read,
            true,
            |physical, values| physical.positional_result_sets(sql, values),
            Vec::new(),
            || (),
            |_| ()
        )
    }

    pub(super) async fn postgres_projection_names<'a>(
        &self,
        sql: &str,
        bindings: Bindings<'a>,
        read: bool,
    ) -> DatabaseResult<Vec<String>> {
        observed_query!(
            self,
            sql,
            bindings,
            true,
            read,
            true,
            |physical, values| physical.postgres_projection_names(sql, values),
            Vec::new(),
            || (),
            |_| ()
        )
    }

    /// Returns the ordered rowsets of a prepared MySQL-family or SQL Server statement.
    #[track_caller]
    pub fn select_result_sets<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
        use_read: bool,
    ) -> impl Future<Output = DatabaseResult<Vec<Vec<Row>>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_query!(
                self,
                sql,
                bindings,
                true,
                use_read,
                true,
                |physical, values| physical.select_result_sets(sql, values),
                Vec::new(),
                || (),
                |_| ()
            )
        })
    }

    #[track_caller]
    pub fn select_one<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Option<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.select_one_with_role(sql, bindings, true).await
        })
    }

    pub(super) async fn select_one_with_role<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
        use_read: bool,
    ) -> DatabaseResult<Option<Row>> {
        observed_query!(
            self,
            sql,
            bindings,
            true,
            use_read,
            true,
            |physical, values| physical.select_one(sql, values),
            None,
            || (),
            |_| ()
        )
    }

    #[track_caller]
    pub fn scalar<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.select_one(sql, bindings)
                .await?
                .map_or(Ok(Value::Null), Row::scalar)
        })
    }

    #[track_caller]
    pub fn statement<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<bool>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_query!(
                self,
                sql,
                bindings,
                false,
                |physical, values| physical.affecting_statement(sql, values),
                true,
                || self.set_record_modification_state(true),
                |_| ()
            )
            .map(|_| true)
        })
    }

    #[track_caller]
    pub fn insert<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<bool>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.statement(sql, bindings).await
        })
    }

    #[track_caller]
    pub fn update<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.affecting_statement(sql, bindings).await
        })
    }

    #[track_caller]
    pub fn delete<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.affecting_statement(sql, bindings).await
        })
    }

    #[track_caller]
    pub fn affecting_statement<'a>(
        &self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_query!(
                self,
                sql,
                bindings,
                false,
                |physical, values| physical.affecting_statement(sql, values),
                0,
                || (),
                |count: &u64| {
                    if *count > 0 {
                        self.set_record_modification_state(true);
                    }
                }
            )
        })
    }

    /// Executes raw SQL without parameter binding. Use only application-controlled SQL.
    #[track_caller]
    pub fn unprepared(&self, sql: &str) -> impl Future<Output = DatabaseResult<bool>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.unprepared_with_bindings(sql, (&[]).into()).await
        })
    }

    pub(super) async fn unprepared_with_bindings(
        &self,
        sql: &str,
        bindings: Bindings<'_>,
    ) -> DatabaseResult<bool> {
        if test_transaction::active(self) {
            return Err(DatabaseError::UnsupportedOperation(
                "test transaction requires a prepared transactional statement",
            ));
        }
        observed_query!(
            self,
            sql,
            bindings,
            false,
            |physical, _bindings| physical.unprepared(sql),
            true,
            || (),
            |_| self.set_record_modification_state(true)
        )
    }
}
