use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use crate::{
    contracts::{container::Container as _, events::Dispatcher as _},
    events::{Dispatcher, EventContext},
    support::facades::application_scope,
};

use futures_util::TryStreamExt as _;

pub(super) mod cursor;
mod observer;
mod session;

pub use observer::{TransactionObserver, TransactionOutcome};

/// 观察当前作用域中普通查询加入的事务或保存点。
pub fn observe_transaction() -> Option<TransactionObserver> {
    session::observe()
}

pub(super) use session::Lease as TransactionLease;
use session::{Level, Session};
pub(crate) use session::{Scope, capture as capture_scope, restore as restore_scope};

use super::{
    Bindings, Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult,
    DatabaseTransactionsManager, Row, Value,
    connection::{PhysicalConnection, TransactionCommand},
    events::{
        QueryExecution, QueryNotification, TransactionBeginning, TransactionCommitted,
        TransactionCommitting, TransactionEvent, TransactionRolledBack,
    },
    test_events,
    test_transaction::{self, QueryPhysical},
};

pub(super) type BeginCallback = Arc<
    dyn for<'a> Fn(
            &'a Connection,
            Option<&'a mut Transaction>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + Sync,
>;

/// 写连接上的事务。通过 `scope` 运行的普通查询会加入当前事务。
/// 丢弃活动事务会回滚尚未提交的修改。
pub struct Transaction {
    connection: Connection,
    session: Arc<Session>,
    levels: Vec<Arc<Level>>,
    floor: usize,
    sqlite_schema_session: Option<SqliteSchemaSession>,
}

impl Drop for Transaction {
    fn drop(&mut self) {
        self.discard_to(self.floor);
    }
}

/// 在默认连接开启事务；已加入事务时创建保存点。
pub fn begin() -> impl Future<Output = DatabaseResult<Transaction>> {
    let connection = super::default_connection();
    async move { connection?.begin().await }
}

/// 在调用时选定默认连接，将异步闭包置于事务作用域内。
#[track_caller]
pub fn transaction<T, F>(callback: F) -> impl Future<Output = crate::Result<T>>
where
    F: AsyncFnOnce(&mut Transaction) -> crate::Result<T>,
{
    let connection = super::default_connection();
    super::events::with_query_caller(std::panic::Location::caller(), async move {
        connection?.run_once(callback).await
    })
}

#[track_caller]
pub fn transaction_with_attempts<T, F>(
    attempts: u32,
    callback: F,
) -> impl Future<Output = crate::Result<T>>
where
    F: AsyncFnOnce(&mut Transaction) -> crate::Result<T> + Clone,
{
    let connection = super::default_connection();
    super::events::with_query_caller(std::panic::Location::caller(), async move {
        connection?.retry_transaction(attempts, callback).await
    })
}

/// 借用父事务的保存点。未显式结束时由内部事务丢弃当前层。
pub struct NestedTransaction<'a> {
    transaction: Transaction,
    parent: std::marker::PhantomData<&'a mut Transaction>,
}

impl std::ops::Deref for NestedTransaction<'_> {
    type Target = Transaction;

    fn deref(&self) -> &Transaction {
        &self.transaction
    }
}

impl std::ops::DerefMut for NestedTransaction<'_> {
    fn deref_mut(&mut self) -> &mut Transaction {
        &mut self.transaction
    }
}

impl NestedTransaction<'_> {
    pub async fn commit(mut self) -> DatabaseResult<()> {
        if self.transaction.level() != self.transaction.floor + 1 {
            return Err(DatabaseError::TransactionSavepointConflict);
        }
        self.transaction.commit().await
    }

    pub async fn rollback(mut self) -> DatabaseResult<()> {
        self.transaction.roll_back(Some(0)).await
    }
}

pub(super) fn joined(connection: Option<&Connection>) -> DatabaseResult<Option<Transaction>> {
    if connection.is_some_and(|connection| connection.outside_transaction) {
        return Ok(None);
    }
    Ok(session::joined(connection)?.map(
        |session::Joined {
             session,
             levels,
             connection,
         }| Transaction {
            connection,
            session,
            floor: levels.len(),
            levels,
            sqlite_schema_session: None,
        },
    ))
}

struct SqliteSchemaSession {
    foreign_keys: bool,
    legacy_alter: bool,
}

struct PostgresConstraintScope<'a> {
    transaction: &'a mut Transaction,
    finished: bool,
}

impl Drop for PostgresConstraintScope<'_> {
    fn drop(&mut self) {
        if !self.finished {
            // 约束切换可能已经到达服务器。释放活跃租约会关闭连接并回滚事务。
            self.transaction.session.interrupt();
            self.transaction.discard_to(self.transaction.floor);
        }
    }
}

struct Savepoint<'a> {
    transaction: &'a mut Transaction,
    depth: usize,
}

impl Drop for Savepoint<'_> {
    fn drop(&mut self) {
        self.transaction.discard_to(self.depth);
    }
}

pub(super) fn mysql_aborts_transaction(code: u16, mariadb: bool) -> bool {
    // MariaDB 的 ER_CHECKREAD 与死锁一样回滚整个事务。
    code == 1213 || (mariadb && code == 1020)
}

// 应用入口允许业务错误穿过事务。只识别直接的数据库错误，不沿来源链
// 搜索，避免把提交后回调中的并发失败误判为可以重放整个事务。
pub(super) trait TransactionFailure: From<DatabaseError> {
    fn database_error(&self) -> Option<&DatabaseError>;
}

impl TransactionFailure for DatabaseError {
    fn database_error(&self) -> Option<&DatabaseError> {
        Some(self)
    }
}

impl TransactionFailure for crate::Error {
    fn database_error(&self) -> Option<&DatabaseError> {
        self.downcast_ref()
    }
}

fn concurrency_error(error: &DatabaseError, driver: super::Driver) -> bool {
    use super::{Driver, ErrorKind};

    // 仅解开查询定位包装，不穿透提交或回滚后的回调错误。
    if let (Driver::SqlServer, DatabaseError::SqlServer { source, .. }) = (driver, error.original())
    {
        return source.is_deadlock();
    }
    error.as_server_error().is_some_and(|server| match driver {
        Driver::MySql | Driver::MariaDb => matches!(server.mysql_errno, Some(1020 | 1205 | 1213)),
        Driver::Postgres => {
            matches!(
                server.kind,
                ErrorKind::Deadlock | ErrorKind::SerializationFailure
            ) && server.mysql_errno.is_none()
        }
        Driver::Sqlite => matches!(server.kind, ErrorKind::Busy | ErrorKind::Locked),
        Driver::SqlServer => false,
    })
}

/// 为业务服务复用指定连接上的事务执行。实现者负责选择连接及业务规则。
pub trait TransactionalService: Sync {
    fn connection(&self) -> DatabaseResult<Connection>;

    #[track_caller]
    fn transaction<T: Send>(
        &self,
        callback: impl for<'a> FnMut(&'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<T>>
        + Send,
        attempts: u32,
    ) -> impl std::future::Future<Output = DatabaseResult<T>> + Send {
        super::events::with_query_caller(std::panic::Location::caller(), async move {
            self.connection()?
                .transaction_boxed(callback, attempts)
                .await
        })
    }
}

impl Connection {
    /// 开启事务或保存点前传入连接名称和当前嵌套层级。
    pub fn before_starting_transaction(
        &self,
        callback: impl Fn(&str, usize) -> DatabaseResult<()> + Send + Sync + 'static,
    ) {
        self.before_starting_transaction_with_context(move |connection, active| {
            let result = callback(connection.name(), active.map_or(0, |tx| tx.level()));
            Box::pin(std::future::ready(result))
        });
    }

    /// 异步钩子可借用当前活动事务。
    pub fn before_starting_transaction_with_context(
        &self,
        callback: impl for<'a> Fn(
            &'a Connection,
            Option<&'a mut Transaction>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + Sync
        + 'static,
    ) -> &Self {
        self.before_transaction
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(callback));
        self
    }

    async fn run_before_transaction(
        &self,
        mut active: Option<&mut Transaction>,
    ) -> DatabaseResult<()> {
        let global = self
            .manager_before_transaction
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let callbacks = self
            .before_transaction
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if global.is_empty() && callbacks.is_empty() {
            return Ok(());
        }
        let work = async {
            let level = active.as_deref().map_or(0, Transaction::level);
            for callback in global {
                callback(self.name(), level)?;
            }
            for callback in callbacks {
                callback(self, active.as_deref_mut()).await?;
            }
            Ok(())
        };
        match Self::model_container(Some(self)) {
            Some(owner) => application_scope(owner, work).await,
            None => work.await,
        }
    }

    pub async fn begin(&self) -> DatabaseResult<Transaction> {
        self.begin_transaction().await
    }

    /// 运行一次异步闭包；同一连接已有活动事务时使用保存点。
    #[track_caller]
    pub fn transaction<T, F>(&self, callback: F) -> impl Future<Output = DatabaseResult<T>>
    where
        F: AsyncFnOnce(&mut Transaction) -> DatabaseResult<T>,
    {
        super::events::with_query_caller(std::panic::Location::caller(), self.run_once(callback))
    }

    async fn run_once<T, F, E>(&self, callback: F) -> Result<T, E>
    where
        F: AsyncFnOnce(&mut Transaction) -> Result<T, E>,
        E: TransactionFailure,
    {
        let mut tx = self.begin_transaction_inner(false, false).await?;
        let level = tx.transaction_level();
        let result = tx.scope_work(move |tx| callback(tx)).await;
        tx.finish(level, result).await
    }

    #[track_caller]
    pub fn transaction_with_attempts<T, F>(
        &self,
        attempts: u32,
        callback: F,
    ) -> impl Future<Output = DatabaseResult<T>>
    where
        F: AsyncFnOnce(&mut Transaction) -> DatabaseResult<T> + Clone,
    {
        super::events::with_query_caller(
            std::panic::Location::caller(),
            self.retry_transaction(attempts, callback),
        )
    }

    async fn retry_transaction<T, F, E>(&self, attempts: u32, callback: F) -> Result<T, E>
    where
        F: AsyncFnOnce(&mut Transaction) -> Result<T, E> + Clone,
        E: TransactionFailure,
    {
        if attempts == 0 {
            return Err(DatabaseError::InvalidTransactionAttempts.into());
        }
        let mut remaining = if joined(Some(self))?.is_some() {
            1
        } else {
            attempts
        };
        loop {
            let result = self.run_once(callback.clone()).await;
            remaining -= 1;
            match result {
                Err(ref error)
                    if remaining > 0
                        && error
                            .database_error()
                            .is_some_and(|error| concurrency_error(error, self.driver())) => {}
                result => return result,
            }
        }
    }

    pub async fn begin_transaction(&self) -> DatabaseResult<Transaction> {
        self.begin_transaction_inner(true, false).await
    }

    pub(super) async fn begin_migration_transaction(&self) -> DatabaseResult<Transaction> {
        self.begin_transaction_inner(true, true).await
    }

    async fn begin_transaction_inner(
        &self,
        inline: bool,
        migration_schema: bool,
    ) -> DatabaseResult<Transaction> {
        self.ensure_real_operation()?;
        if let Some(mut transaction) = joined(Some(self))? {
            transaction.begin_savepoint(inline).await?;
            return Ok(transaction);
        }
        self.run_before_transaction(None).await?;
        let mut replayed = false;
        loop {
            let mut lease = self.acquire_unjoined_query(false).await?;
            lease.physical.begin_nested();
            let mut transaction = Transaction {
                connection: self.clone(),
                session: Session::new(Some(lease.physical), migration_schema),
                levels: Vec::new(),
                floor: 0,
                sqlite_schema_session: None,
            };
            match transaction
                .begin_level("begin transaction", TransactionCommand::Begin, false)
                .await
            {
                Ok(()) => return Ok(transaction),
                Err(error)
                    if transaction.levels.is_empty()
                        && self.retry_lost_connection(
                            lease.generation.as_ref(),
                            &error,
                            &mut replayed,
                        ) => {}
                Err(error) => return Err(error),
            }
        }
    }

    pub(super) async fn sqlite_schema_transaction(
        &self,
        callback: impl for<'a> FnOnce(
            &'a mut Transaction,
            bool,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + 'static,
    ) -> DatabaseResult<()> {
        self.run_before_transaction(None).await?;
        let mut physical = self.acquire(false).await?;
        let connection = self.clone();
        // Let the owning task restore its session state even when the caller is cancelled.
        let result = tokio::spawn(super::events::with_inherited_query_scope(async move {
            let foreign_keys = sqlite_pragma(&mut physical, "pragma foreign_keys").await?;
            let legacy_alter = sqlite_pragma(&mut physical, "pragma legacy_alter_table").await?;
            physical.retire_on_drop(true);
            physical.unprepared("pragma foreign_keys = off").await?;
            physical
                .unprepared("pragma legacy_alter_table = on")
                .await?;
            let mut transaction = Transaction {
                connection,
                session: Session::new(Some(QueryPhysical::Pooled(physical)), false),
                levels: Vec::new(),
                floor: 0,
                sqlite_schema_session: Some(SqliteSchemaSession {
                    foreign_keys,
                    legacy_alter,
                }),
            };
            match transaction
                .begin_level(
                    "begin schema transaction",
                    TransactionCommand::BeginImmediate,
                    false,
                )
                .await
            {
                Ok(()) => {
                    transaction
                        .run(|transaction| callback(transaction, foreign_keys))
                        .await
                }
                Err(error) if !transaction.levels.is_empty() => transaction.abort(1, error).await,
                Err(error) => Err(error),
            }
        }))
        .await
        .map_err(|_| DatabaseError::InvalidSchema("SQLite schema task interrupted"))?;
        if result.is_ok() {
            self.set_record_modification_state(true);
        }
        result
    }

    #[track_caller]
    pub fn transaction_boxed<T>(
        &self,
        mut callback: impl for<'a> FnMut(&'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<T>>
        + Send,
        attempts: u32,
    ) -> impl std::future::Future<Output = DatabaseResult<T>>
    where
        T: Send,
    {
        super::events::with_query_caller(std::panic::Location::caller(), async move {
            if attempts == 0 {
                return Err(DatabaseError::InvalidTransactionAttempts);
            }
            let mut remaining = if joined(Some(self))?.is_some() {
                1
            } else {
                attempts
            };
            loop {
                let result = match self.begin_transaction_inner(false, false).await {
                    Ok(mut transaction) => transaction.run(&mut callback).await,
                    Err(error) => Err(error),
                };
                remaining -= 1;
                match result {
                    Err(ref error) if remaining > 0 && concurrency_error(error, self.driver()) => {
                        continue;
                    }
                    result => return result,
                }
            }
        })
    }
}

macro_rules! observed_transaction_query {
    ($transaction:ident, $sql:ident, $bindings:expr, $read:expr, $operation:ident, $preview:expr, $before:expr, $after:expr) => {{
        let bindings: Bindings<'_> = $bindings.into();
        let locate = |error| bindings.locate_error(error);
        let execution = QueryExecution::at_entry($read, false);
        let bindings = bindings.with_execution(&execution);
        $transaction
            .run_before_executing($sql, bindings, $read, false)
            .await
            .map_err(locate)?;
        if $transaction.connection.pretending() {
            $transaction
                .dispatch_query($sql, bindings, Duration::ZERO)
                .await
                .map_err(locate)?;
            return Ok($preview);
        }
        use crate::foundation::observability::{self, Outcome};
        observability::begin_sql(
            Connection::model_container(Some(&$transaction.connection)),
            $transaction.connection.get_driver_name(),
            $sql,
        )
        .run_boxed(
            async {
                let start = Instant::now();
                let result = {
                    let mut physical = $transaction.physical().await.map_err(locate)?;
                    physical.validate($sql, true).map_err(locate)?;
                    $before();
                    let started = Instant::now();
                    let result = physical.$operation($sql, bindings).await;
                    bindings.record_execution(started.elapsed());
                    result.map_err(|error| {
                        error.execution_error(&$transaction.connection, $sql, bindings)
                    })?
                };
                let elapsed = start.elapsed();
                $after(&result);
                $transaction
                    .dispatch_query($sql, bindings, elapsed)
                    .await
                    .map_err(locate)?;
                Ok::<_, DatabaseError>(result)
            },
            |result| Outcome::Sql {
                failed: result.is_err(),
            },
        )
        .await
    }};
}

impl Transaction {
    pub(super) fn migration_preview(connection: Connection) -> Self {
        Self {
            connection,
            session: Session::new(None, true),
            levels: Vec::new(),
            floor: 0,
            sqlite_schema_session: None,
        }
    }

    pub(super) fn allows_mysql_migration_ddl(&self) -> bool {
        self.session.migration_schema && self.transaction_level() == 1
    }

    pub fn get_schema_builder(&mut self) -> super::schema::Builder<'_> {
        self.schema()
    }

    /// 返回绑定到当前事务的 Schema 构建器。
    pub fn schema(&mut self) -> super::schema::Builder<'_> {
        if self.connection.pretending() {
            return self.connection.get_schema_builder();
        }
        super::schema::Builder::transaction(self)
    }

    /// 在当前 PostgreSQL 事务中延迟可延迟约束，并在回调结束时立即校验。
    /// 取消已开始的包装会关闭事务并回滚未提交写入。
    #[track_caller]
    pub fn without_foreign_key_constraints<T>(
        &mut self,
        callback: impl for<'a> FnOnce(&'a mut Self) -> DatabaseFuture<'a, DatabaseResult<T>> + Send,
    ) -> impl std::future::Future<Output = DatabaseResult<T>>
    where
        T: Send,
    {
        super::events::with_query_caller(std::panic::Location::caller(), async move {
            if !self.connection.is_postgres() {
                return Err(DatabaseError::UnsupportedSchema(
                    "此事务约束包装仅支持 PostgreSQL",
                ));
            }
            let mut scope = PostgresConstraintScope {
                transaction: self,
                finished: false,
            };
            let result = async {
                let transaction = &mut *scope.transaction;
                transaction
                    .statement(super::schema::postgres_foreign_key_sql(false), &[])
                    .await?;
                let result = callback(transaction).await;
                let restore = transaction
                    .statement(super::schema::postgres_foreign_key_sql(true), &[])
                    .await;
                let output = result?;
                restore?;
                Ok(output)
            }
            .await;
            scope.finished = true;
            result
        })
    }

    pub fn table(&mut self, source: impl Into<super::query::Source>) -> super::query::Builder<'_> {
        super::query::Builder::transaction(self, source)
    }

    /// Returns the connection whose transaction this handle borrows.
    pub fn get_connection(&self) -> &Connection {
        &self.connection
    }

    pub(crate) fn query_connection(&self) -> &Connection {
        &self.connection
    }

    /// 借用活动事务的查询执行权，保留调用者对事务层级和回滚的所有权。
    pub(super) fn query_view(&self) -> Self {
        Self {
            connection: self.connection.clone(),
            session: self.session.clone(),
            levels: self.levels.clone(),
            floor: self.levels.len(),
            sqlite_schema_session: None,
        }
    }

    /// 核对事务的实际查询来源，包含相同名称下不同作用域的连接。
    pub fn belongs_to(&self, connection: &Connection) -> bool {
        self.connection.same_query_source(connection)
    }

    pub(crate) async fn insert_get_id(
        &mut self,
        sql: &str,
        bindings: &[Value],
    ) -> DatabaseResult<Value> {
        if self.connection.grammar.is_postgres() || self.connection.grammar.is_sql_server() {
            return observed_transaction_query!(
                self,
                sql,
                bindings,
                false,
                select_one,
                Value::Null,
                || self.connection.set_record_modification_state(true),
                |_| ()
            )
            .and_then(|row| row.map_or(Ok(Value::Null), Row::scalar));
        }
        observed_transaction_query!(
            self,
            sql,
            bindings,
            false,
            execute_statement,
            Value::Null,
            || self.connection.set_record_modification_state(true),
            |_| ()
        )
        .map(|result| result.insert_id)
    }

    pub(super) async fn physical(&self) -> DatabaseResult<TransactionLease> {
        if self.levels.is_empty() {
            return Err(DatabaseError::TransactionClosed);
        }
        self.session.lock(&self.levels).await
    }

    fn discard_to(&mut self, depth: usize) {
        if self.levels.len() > depth {
            for level in &self.levels[depth..] {
                level.close();
            }
            self.session.abandon(depth);
            for level in self.levels.drain(depth..) {
                level.observers.finish(TransactionOutcome::RolledBack);
            }
        }
    }

    /// 观察当前层。释放保存点后，结果取决于外层事务。
    pub fn observe(&self) -> TransactionObserver {
        self.levels
            .last()
            .map_or_else(TransactionObserver::unknown, |level| {
                level.observers.observe()
            })
    }

    async fn release_session(&mut self, mut physical: QueryPhysical) -> DatabaseResult<()> {
        physical.end_nested();
        if let Some(settings) = self.sqlite_schema_session.take() {
            physical
                .unprepared(if settings.legacy_alter {
                    "pragma legacy_alter_table = on"
                } else {
                    "pragma legacy_alter_table = off"
                })
                .await?;
            physical
                .unprepared(if settings.foreign_keys {
                    "pragma foreign_keys = on"
                } else {
                    "pragma foreign_keys = off"
                })
                .await?;
            physical.retire_on_drop(false);
        }
        Ok(())
    }

    async fn run_rollback_callbacks(&mut self) -> DatabaseResult<()> {
        let callbacks = self.session.callbacks.rollback(self.transaction_level());
        match Connection::model_container(Some(&self.connection)) {
            Some(owner) => application_scope(owner, callbacks).await,
            None => callbacks.await,
        }
    }

    pub fn transaction_level(&self) -> u32 {
        self.levels.len() as u32
    }

    pub fn level(&self) -> usize {
        self.levels.len()
    }

    pub fn driver(&self) -> super::Driver {
        self.connection.driver()
    }

    pub async fn begin(&mut self) -> DatabaseResult<NestedTransaction<'_>> {
        let mut transaction = self.query_view();
        transaction.begin_savepoint(true).await?;
        Ok(NestedTransaction {
            transaction,
            parent: std::marker::PhantomData,
        })
    }

    pub async fn rollback(mut self) -> DatabaseResult<()> {
        self.roll_back(Some(0)).await
    }

    pub async fn begin_transaction(&mut self) -> DatabaseResult<()> {
        self.begin_savepoint(true).await
    }

    async fn begin_savepoint(&mut self, inline: bool) -> DatabaseResult<()> {
        self.connection.ensure_real_operation()?;
        drop(self.physical().await?);
        self.connection
            .clone()
            .run_before_transaction(Some(self))
            .await?;
        self.begin_level("begin transaction", TransactionCommand::Begin, inline)
            .await
    }

    async fn begin_level(
        &mut self,
        operation: &'static str,
        command: TransactionCommand,
        inline: bool,
    ) -> DatabaseResult<()> {
        let mut physical = self.session.lock(&self.levels).await?;
        let started = Instant::now();
        let sql = physical.control_statement(operation, command).await?;
        let elapsed = started.elapsed();
        self.levels.push(physical.push(inline));
        drop(physical);
        self.notify_control(sql, elapsed);
        self.fire::<TransactionBeginning>().await
    }

    // 仅在释放事务锁后通知，避免在用户回调里持有会话锁。
    fn notify_control(&self, sql: Option<String>, elapsed: Duration) {
        let Some(sql) = sql else { return };
        if test_events::muted(&self.connection) {
            return;
        }
        self.connection.notify_listeners(|| super::QueryInfo {
            connection: self.connection.name().to_owned(),
            driver: self.connection.driver(),
            sql,
            bindings: Vec::new(),
            read: false,
            joined_transaction: false,
            elapsed: elapsed.into(),
            location: std::panic::Location::caller(),
        });
    }

    async fn fire<E: TransactionEvent>(&mut self) -> DatabaseResult<()> {
        if test_events::muted(&self.connection) {
            return Ok(());
        }
        let Some(owner) =
            Connection::model_container(Some(&self.connection)).filter(|owner| owner.has("events"))
        else {
            return Ok(());
        };
        let dispatcher = owner.get::<Dispatcher>("events")?;
        if dispatcher.observes(E::NAME) {
            let event = Arc::new(E::new(self.connection.clone(), self.transaction_level()));
            let connection = self.connection.clone();
            let session = self.session.clone();
            let levels = self.levels.clone();
            let active = !levels.is_empty();
            let dispatch = async {
                let mut context = if active {
                    EventContext::in_transaction(self)
                } else {
                    EventContext::new()
                };
                application_scope(owner, dispatcher.dispatch(event, &mut context)).await
            };
            let result = if active {
                session::enter(connection, &session, levels, dispatch).await
            } else {
                dispatch.await
            };
            result.map_err(|source| DatabaseError::ConnectionEvent(Box::new(source)))?;
        }
        Ok(())
    }

    /// 仅在最外层事务提交后执行，回滚至登记层级之前会丢弃回调。
    pub async fn after_commit<F, Work>(&self, callback: F) -> DatabaseResult<()>
    where
        F: FnOnce() -> Work + Send + 'static,
        Work: Future<Output = DatabaseResult<()>> + Send + 'static,
    {
        self.after_commit_boxed(move || Box::pin(callback()))
    }

    /// 同步登记已装箱的异步回调。
    pub fn after_commit_boxed(
        &self,
        callback: impl FnOnce() -> DatabaseFuture<'static, DatabaseResult<()>> + Send + 'static,
    ) -> DatabaseResult<()> {
        let level = self.transaction_level();
        self.ensure_callback_level(level)?;
        self.session.callbacks.add(level, Box::new(callback))
    }

    fn ensure_callback_level(&self, level: u32) -> DatabaseResult<()> {
        if level == 0
            || level > self.transaction_level()
            || self.levels.iter().any(|level| !level.is_open())
        {
            return Err(DatabaseError::TransactionClosed);
        }
        if self.session.interrupted() {
            return Err(DatabaseError::TransactionInterrupted);
        }
        Ok(())
    }

    /// Registers a callback on an active ancestor transaction level.
    ///
    /// A callback registered on level 1 retains registration order with other
    /// level-1 callbacks. Pair it with a current-level commit marker when work
    /// must be discarded on savepoint rollback but saved in its original order.
    pub fn after_commit_at_level(
        &mut self,
        level: u32,
        callback: impl FnOnce() -> DatabaseFuture<'static, DatabaseResult<()>> + Send + 'static,
    ) -> DatabaseResult<()> {
        self.ensure_callback_level(level)?;
        self.session.callbacks.add(level, Box::new(callback))
    }

    /// Runs an owned callback if the current transaction level is rolled back.
    pub fn after_roll_back(
        &mut self,
        callback: impl FnOnce() -> DatabaseFuture<'static, DatabaseResult<()>> + Send + 'static,
    ) -> DatabaseResult<()> {
        let level = self.transaction_level();
        self.ensure_callback_level(level)?;
        self.session
            .callbacks
            .add_rollback(level, Box::new(callback))
    }

    pub async fn commit(&mut self) -> DatabaseResult<()> {
        self.connection.ensure_real_operation()?;
        if self.levels.len() <= self.floor {
            return Err(DatabaseError::TransactionClosed);
        }
        if self.transaction_level() > 1 {
            return self.commit_current_level().await;
        }
        self.fire::<TransactionCommitting>().await?;
        let mut transaction = Self {
            connection: self.connection.clone(),
            session: self.session.clone(),
            levels: std::mem::take(&mut self.levels),
            floor: 0,
            sqlite_schema_session: self.sqlite_schema_session.take(),
        };
        // 提交请求一旦发出，即使原调用方停止等待，也要确认结果并执行提交回调。
        let work =
            super::events::with_inherited_query_scope(test_events::with_inherited_suppression(
                test_transaction::with_inherited_sessions(async move {
                    let result = transaction.commit_current_level().await;
                    (transaction, result)
                }),
            ));
        let work = super::commit_scope::inherit(work);
        let task = match crate::task::CapturedScope::capture() {
            Some(scope) => tokio::spawn(scope.bind(work)),
            None => tokio::spawn(work),
        };
        let (mut transaction, result) = task
            .await
            .map_err(|_| DatabaseError::TransactionInterrupted)?;
        self.levels = std::mem::take(&mut transaction.levels);
        self.sqlite_schema_session = transaction.sqlite_schema_session.take();
        result
    }

    async fn commit_current_level(&mut self) -> DatabaseResult<()> {
        let level = self.transaction_level();
        let (finished, release, sql, elapsed) = {
            let mut physical = self.physical().await?;
            let started = Instant::now();
            let sql = match physical
                .control_statement("commit", TransactionCommand::Commit)
                .await
            {
                Ok(sql) => sql,
                Err(error) => {
                    if level == 1 && !self.commit_rejected(&error) {
                        drop(physical);
                        self.session.interrupt();
                        self.levels[0].observers.finish(TransactionOutcome::Unknown);
                    }
                    return Err(error);
                }
            };
            let elapsed = started.elapsed();
            physical.pop();
            let finished = self.levels.pop().expect("提交前已确认当前事务层");
            (
                finished,
                self.levels.is_empty().then(|| physical.take()),
                sql,
                elapsed,
            )
        };
        self.notify_control(sql, elapsed);
        let release = if let Some(physical) = release {
            self.release_session(physical).await
        } else {
            Ok(())
        };
        if let Some(parent) = self.levels.last() {
            finished.observers.release_into(&parent.observers);
        } else {
            finished.observers.finish(TransactionOutcome::Committed);
        }
        self.session.callbacks.commit(level).await?;
        release.map_err(|source| DatabaseError::AfterCommit {
            source: Box::new(source),
        })?;
        self.fire::<TransactionCommitted>().await.map_err(|source| {
            if self.levels.is_empty() {
                DatabaseError::AfterCommit {
                    source: Box::new(source),
                }
            } else {
                source
            }
        })
    }

    fn commit_rejected(&self, error: &DatabaseError) -> bool {
        let Some(server) = error.as_server_error() else {
            return false;
        };
        if server.is_lost_connection() || server.code.as_deref() == Some("40003") {
            return false;
        }
        if let Some(code) = server.mysql_errno {
            return code == 1205 || mysql_aborts_transaction(code, self.connection.is_mariadb());
        }
        // SQLite 删除回滚日志之后仍可能报告 SQLITE_IOERR。
        server.sqlite_code.is_none_or(|code| code & 0xff != 10)
    }

    pub async fn roll_back(&mut self, to_level: Option<u32>) -> DatabaseResult<()> {
        self.connection.ensure_real_operation()?;
        let to_level = to_level
            .map(|level| level as usize)
            .unwrap_or_else(|| self.levels.len().saturating_sub(1));
        let to_level = to_level.max(self.floor);
        if self.levels.len() <= to_level {
            return Ok(());
        }
        let sql_server = self.connection.grammar.is_sql_server();
        let mut statements = Vec::new();
        let mut rolled_back = Vec::new();
        let (release, lost) = {
            let mut physical = match self.physical().await {
                Err(error @ DatabaseError::TransactionCursorActive) => {
                    self.session.interrupt();
                    return Err(error);
                }
                result => result?,
            };
            let mut lost = false;
            while self.levels.len() > to_level {
                let started = Instant::now();
                let result = physical
                    .control_statement("roll back", TransactionCommand::RollBack)
                    .await;
                match result {
                    Ok(sql) => statements.push((sql, started.elapsed())),
                    Err(error) => {
                        drop(physical);
                        for (sql, elapsed) in statements {
                            self.notify_control(sql, elapsed);
                        }
                        return Err(error);
                    }
                }
                if sql_server && !physical.in_transaction() {
                    lost = true;
                    break;
                }
                physical.pop();
                let finished = self.levels.pop().expect("回滚前已确认当前事务层");
                if self.levels.is_empty() {
                    rolled_back.push(finished);
                } else {
                    finished.observers.finish(TransactionOutcome::RolledBack);
                }
            }
            (self.levels.is_empty().then(|| physical.take()), lost)
        };
        for (sql, elapsed) in statements {
            self.notify_control(sql, elapsed);
        }
        if lost {
            self.session.interrupt();
            for level in self.levels.drain(..) {
                level.close();
                rolled_back.push(level);
            }
        }
        let release = if let Some(physical) = release {
            self.release_session(physical).await
        } else {
            Ok(())
        };
        for level in rolled_back {
            level.observers.finish(TransactionOutcome::RolledBack);
        }
        let callbacks = self.run_rollback_callbacks().await;
        release.map_err(|source| DatabaseError::AfterRollback {
            source: Box::new(source),
        })?;
        callbacks?;
        self.fire::<TransactionRolledBack>().await
    }

    async fn run<T>(
        &mut self,
        callback: impl for<'a> FnOnce(&'a mut Self) -> DatabaseFuture<'a, DatabaseResult<T>>,
    ) -> DatabaseResult<T> {
        let level = self.transaction_level();
        let result = self.scope_boxed(callback).await;
        self.finish(level, result).await
    }

    /// 在此事务中运行代码。同一连接上的普通查询共享当前会话。
    pub async fn scope<T, F>(&mut self, callback: F) -> DatabaseResult<T>
    where
        F: AsyncFnOnce(&mut Self) -> DatabaseResult<T>,
    {
        self.scope_work(move |tx| callback(tx)).await
    }

    /// 复用返回装箱 Future 的事务回调。
    pub async fn scope_boxed<T>(
        &mut self,
        callback: impl for<'a> FnOnce(&'a mut Self) -> DatabaseFuture<'a, DatabaseResult<T>>,
    ) -> DatabaseResult<T> {
        self.scope_work(callback).await
    }

    pub(super) async fn scope_work<'a, T, Work, E>(
        &'a mut self,
        callback: impl FnOnce(&'a mut Self) -> Work,
    ) -> Result<T, E>
    where
        Work: Future<Output = Result<T, E>>,
        E: From<DatabaseError>,
    {
        if self.levels.is_empty() && self.connection.pretending() {
            return callback(self).await;
        }
        let connection = self.connection.clone();
        let session = self.session.clone();
        let levels = self.levels.clone();
        session::enter(connection, &session, levels, async {
            drop(self.physical().await?);
            callback(self).await
        })
        .await
    }

    pub(super) async fn finish<T, E: TransactionFailure>(
        &mut self,
        level: u32,
        result: Result<T, E>,
    ) -> Result<T, E> {
        match result {
            Ok(result) if self.transaction_level() == level => match self.commit().await {
                Ok(()) => Ok(result),
                Err(error @ DatabaseError::AfterCommit { .. }) => Err(error.into()),
                Err(error) => self.abort(level, error.into()).await,
            },
            Ok(_) => {
                self.session.interrupt();
                self.discard_to(self.floor);
                Err(DatabaseError::TransactionLevelChanged.into())
            }
            Err(error) => self.abort(level, error).await,
        }
    }

    async fn abort<T, E: TransactionFailure>(&mut self, level: u32, error: E) -> Result<T, E> {
        if self.session.interrupted() {
            self.session.interrupt();
            if self.levels.len() > self.floor {
                for active in self.levels.drain(self.floor..) {
                    active.close();
                    active.observers.finish(TransactionOutcome::RolledBack);
                }
            }
            let mariadb = self.connection.is_mariadb();
            if error
                .database_error()
                .and_then(DatabaseError::as_server_error)
                .and_then(|server| server.mysql_errno)
                .is_some_and(|code| mysql_aborts_transaction(code, mariadb))
            {
                self.session.callbacks.rollback(0).await?;
            } else {
                self.session.callbacks.discard_after(0);
            }
        } else {
            self.roll_back(Some(level - 1)).await?;
        }
        Err(error)
    }

    /// Executes a nested callback within a savepoint on the same session.
    #[track_caller]
    pub fn transaction<T>(
        &mut self,
        callback: impl for<'a> FnOnce(&'a mut Self) -> DatabaseFuture<'a, DatabaseResult<T>> + Send,
    ) -> impl std::future::Future<Output = DatabaseResult<T>>
    where
        T: Send,
    {
        super::events::with_query_caller(std::panic::Location::caller(), async move {
            let depth = self.levels.len();
            let savepoint = Savepoint {
                transaction: self,
                depth,
            };
            savepoint.transaction.begin_savepoint(false).await?;
            savepoint.transaction.run(callback).await
        })
    }

    pub(super) async fn run_before_executing(
        &mut self,
        sql: &str,
        bindings: Bindings<'_>,
        read: bool,
        joined_transaction: bool,
    ) -> DatabaseResult<()> {
        if self.levels.is_empty() && self.connection.pretending() {
            return self
                .connection
                .run_before_executing(sql, bindings, read, joined_transaction, None)
                .await;
        }
        drop(self.physical().await?);
        self.connection
            .clone()
            .run_before_executing(sql, bindings, read, joined_transaction, Some(self))
            .await
    }

    pub(super) async fn dispatch_query(
        &mut self,
        sql: &str,
        bindings: Bindings<'_>,
        time: Duration,
    ) -> DatabaseResult<()> {
        if self.levels.is_empty() && self.connection.pretending() {
            return self.connection.preview_query(sql, bindings, false).await;
        }
        if let Some(notification) = self.connection.observe_query(
            sql,
            bindings,
            time,
            self.connection.write_query_role(),
        )? {
            self.dispatch_query_notification(notification).await?;
        }
        Ok(())
    }

    pub(super) async fn dispatch_query_notification(
        &mut self,
        notification: QueryNotification,
    ) -> DatabaseResult<()> {
        let connection = self.connection.clone();
        let session = self.session.clone();
        let levels = self.levels.clone();
        session::enter(connection, &session, levels, async {
            notification
                .dispatch(&mut EventContext::in_transaction(self))
                .await
        })
        .await
    }

    async fn dispatch_cursor_response(
        &mut self,
        sql: &str,
        bindings: Bindings<'_>,
        elapsed: Duration,
    ) -> DatabaseResult<()> {
        if let Some(notification) = self.connection.observe_cursor_response(
            sql,
            bindings,
            elapsed,
            self.connection.write_query_role(),
        )? {
            self.dispatch_query_notification(notification).await?;
        }
        Ok(())
    }

    /// 在事务连接上读取结果。PostgreSQL 支持声明为游标的查询逐批读取并释放批次之间的租约。
    #[track_caller]
    pub fn cursor<'a>(
        &'a mut self,
        sql: &'a str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseCursor<'a> {
        Box::pin(super::events::stream_with_query_caller(
            std::panic::Location::caller(),
            self.cursor_inner(sql, bindings.into(), false),
        ))
    }

    pub(super) fn cursor_inner<'a>(
        &'a mut self,
        sql: &'a str,
        bindings: Bindings<'a>,
        joined_transaction: bool,
    ) -> DatabaseCursor<'a> {
        use crate::foundation::observability::{self, Execution};
        let connection = self.connection.clone();
        let start = move || {
            if connection.pretending() {
                return Execution::default();
            }
            observability::begin_sql(
                Connection::model_container(Some(&connection)),
                connection.get_driver_name(),
                sql,
            )
        };
        Box::pin(observability::sql_stream(
            start,
            async_stream::try_stream! {
                let locate = |error| bindings.locate_error(error);
                let execution = QueryExecution::at_entry(true, joined_transaction);
                let bindings = bindings.with_execution(&execution);
                let owner = self.connection.clone();
                let context = |error: DatabaseError| error.execution_error(&owner, sql, bindings);
                self.run_before_executing(sql, bindings, true, joined_transaction).await.map_err(locate)?;
                if self.connection.pretending() {
                    self.dispatch_query(sql, bindings, Duration::ZERO).await.map_err(locate)?;
                    return;
                }
                let mut physical = self.physical().await.map_err(locate)?;
                physical.validate(sql, true).map_err(locate)?;
                let started = Instant::now();
                let declared = cursor::PostgresCursor::declare(
                    self, &mut physical, sql, bindings,
                ).await;
                if declared.is_err() {
                    bindings.record_execution(started.elapsed());
                }
                if let Some(cursor) = declared.map_err(context)? {
                    drop(physical);
                    let first = cursor.fetch().await;
                    let elapsed = started.elapsed();
                    bindings.record_execution(elapsed);
                    let mut rows = first.map_err(context)?;
                    self.dispatch_cursor_response(sql, bindings, elapsed).await?;
                    loop {
                        let last = rows.len() < cursor::BATCH_SIZE;
                        for row in rows {
                            yield row;
                        }
                        if last {
                            break;
                        }
                        let started = Instant::now();
                        let next = cursor.fetch().await;
                        bindings.record_execution(started.elapsed());
                        rows = next.map_err(context)?;
                    }
                    let started = Instant::now();
                    let closed = cursor.close().await;
                    bindings.record_execution(started.elapsed());
                    closed.map_err(context)?;
                    return;
                }
                self.hold_cursor(&mut physical);
                let prepared = physical.prepare(sql, bindings).map_err(locate)?;
                let mut rows = std::pin::pin!(physical.cursor(&prepared, true));
                let mut observed = false;
                loop {
                    let started = Instant::now();
                    let next = rows.try_next().await;
                    let elapsed = started.elapsed();
                    bindings.record_execution(elapsed);
                    let next = next.map_err(context)?;
                    if !observed {
                        observed = true;
                        self.dispatch_cursor_response(sql, bindings, elapsed).await?;
                    }
                    let Some(row) = next else { break };
                    yield row;
                }
            },
        ))
    }

    pub(super) fn hold_cursor(&self, lease: &mut TransactionLease) {
        lease.hold_cursor(&self.session);
    }

    #[track_caller]
    pub fn select<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_transaction_query!(
                self,
                sql,
                bindings,
                true,
                select,
                Vec::new(),
                || (),
                |_| ()
            )
        })
    }

    pub(super) async fn insert_returning<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> DatabaseResult<Vec<Row>> {
        observed_transaction_query!(
            self,
            sql,
            bindings,
            false,
            select,
            Vec::new(),
            || (),
            |rows: &Vec<Row>| {
                if !rows.is_empty() {
                    self.connection.set_record_modification_state(true);
                }
            }
        )
    }

    pub(super) async fn positional_projection_names<'a>(
        &mut self,
        sql: &str,
        bindings: Bindings<'a>,
    ) -> DatabaseResult<Vec<String>> {
        observed_transaction_query!(
            self,
            sql,
            bindings,
            true,
            positional_projection_names,
            Vec::new(),
            || (),
            |_| ()
        )
    }

    pub(super) async fn positional_query_result<'a>(
        &mut self,
        sql: &str,
        bindings: Bindings<'a>,
    ) -> DatabaseResult<super::connection::StatementResult> {
        observed_transaction_query!(
            self,
            sql,
            bindings,
            false,
            execute_statement,
            super::connection::StatementResult {
                affected: 0,
                insert_id: Value::Null
            },
            || self.connection.set_record_modification_state(true),
            |_| ()
        )
    }

    pub(super) async fn positional_result_sets<'a>(
        &mut self,
        sql: &str,
        bindings: Bindings<'a>,
    ) -> DatabaseResult<Vec<(super::connection::StatementResult, Vec<Row>)>> {
        observed_transaction_query!(
            self,
            sql,
            bindings,
            true,
            positional_result_sets,
            Vec::new(),
            || (),
            |_| ()
        )
    }

    pub(super) async fn postgres_projection_names<'a>(
        &mut self,
        sql: &str,
        bindings: Bindings<'a>,
    ) -> DatabaseResult<Vec<String>> {
        observed_transaction_query!(
            self,
            sql,
            bindings,
            true,
            postgres_projection_names,
            Vec::new(),
            || (),
            |_| ()
        )
    }

    /// Returns all rowsets on the transaction's pinned connection.
    #[track_caller]
    pub fn select_result_sets<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Vec<Vec<Row>>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_transaction_query!(
                self,
                sql,
                bindings,
                true,
                select_result_sets,
                Vec::new(),
                || (),
                |_| ()
            )
        })
    }

    #[track_caller]
    pub fn select_one<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Option<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_transaction_query!(self, sql, bindings, true, select_one, None, || (), |_| ())
        })
    }

    #[track_caller]
    pub fn scalar<'a>(
        &mut self,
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
    pub fn insert<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<bool>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.statement(sql, bindings).await
        })
    }

    #[track_caller]
    pub fn update<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.affecting_statement(sql, bindings).await
        })
    }

    #[track_caller]
    pub fn delete<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.affecting_statement(sql, bindings).await
        })
    }

    #[track_caller]
    pub fn statement<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<bool>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_transaction_query!(
                self,
                sql,
                bindings,
                false,
                affecting_statement,
                true,
                || self.connection.set_record_modification_state(true),
                |_| ()
            )
            .map(|_| true)
        })
    }

    #[track_caller]
    pub fn affecting_statement<'a>(
        &mut self,
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            observed_transaction_query!(
                self,
                sql,
                bindings,
                false,
                affecting_statement,
                0,
                || (),
                |count: &u64| {
                    if *count > 0 {
                        self.connection.set_record_modification_state(true);
                    }
                }
            )
        })
    }

    #[track_caller]
    pub fn unprepared(&mut self, sql: &str) -> impl Future<Output = DatabaseResult<bool>> {
        super::events::with_query_caller(
            std::panic::Location::caller(),
            self.unprepared_with_bindings(sql, (&[]).into()),
        )
    }

    pub(super) async fn unprepared_with_bindings(
        &mut self,
        sql: &str,
        bindings: Bindings<'_>,
    ) -> DatabaseResult<bool> {
        let locate = |error| bindings.locate_error(error);
        let execution = QueryExecution::at_entry(false, false);
        let bindings = bindings.with_execution(&execution);
        self.run_before_executing(sql, bindings, false, false)
            .await
            .map_err(locate)?;
        if self.connection.pretending() {
            self.dispatch_query(sql, bindings, Duration::ZERO).await?;
            return Ok(true);
        }
        use crate::foundation::observability::{self, Outcome};
        observability::begin_sql(
            Connection::model_container(Some(&self.connection)),
            self.connection.get_driver_name(),
            sql,
        )
        .run_boxed(
            async {
                let start = Instant::now();
                let result = {
                    let mut physical = self.physical().await.map_err(locate)?;
                    physical.validate(sql, false).map_err(locate)?;
                    let started = Instant::now();
                    let result = physical.unprepared(sql).await;
                    bindings.record_execution(started.elapsed());
                    result
                        .map_err(|error| error.execution_error(&self.connection, sql, bindings))?
                };
                let elapsed = start.elapsed();
                self.connection.set_record_modification_state(true);
                self.dispatch_query(sql, bindings, elapsed).await?;
                Ok(result)
            },
            |result: &DatabaseResult<bool>| Outcome::Sql {
                failed: result.is_err(),
            },
        )
        .await
    }
}

async fn sqlite_pragma(physical: &mut PhysicalConnection, sql: &str) -> DatabaseResult<bool> {
    let row = physical
        .select_one(sql, &[])
        .await?
        .ok_or(DatabaseError::InvalidSchema("SQLite session setting"))?;
    Ok(matches!(
        row.get_at(0),
        Some(Value::Integer(1) | Value::Bool(true))
    ))
}
