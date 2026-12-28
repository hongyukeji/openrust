//! Events emitted by database connections and transactions.

use std::{
    cell::RefCell,
    panic::Location,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
    },
    task::Poll,
    time::Duration,
};

use crate::{
    container::Container,
    contracts::events::{Dispatcher as _, Event, Listener},
    events::{Dispatcher, EventContext, EventError, EventFuture, EventResult, ListenerResponse},
    support::facades::application_scope,
};

use super::{
    Bindings, Connection, DatabaseError, DatabaseFuture, DatabaseResult, QueryLogEntry,
    Transaction, Value, bindings::render_query,
};

/// `db:monitor` 观测到服务端连接数达到指定阈值。
#[derive(Clone, Debug)]
pub struct DatabaseBusy {
    pub connection_name: String,
    pub connections: u64,
}

impl DatabaseBusy {
    pub const NAME: &'static str = r"OpenRust\Database\Events\DatabaseBusy";
}

impl Event for DatabaseBusy {
    fn name(&self) -> &str {
        Self::NAME
    }
}

pub struct ModelPruningStarting {
    pub models: Vec<&'static str>,
}

impl ModelPruningStarting {
    pub const NAME: &'static str = r"OpenRust\Database\Events\ModelPruningStarting";
}

impl Event for ModelPruningStarting {
    fn name(&self) -> &str {
        Self::NAME
    }
}

pub struct ModelsPruned {
    pub model: &'static str,
    pub count: u64,
}

impl ModelsPruned {
    pub const NAME: &'static str = r"OpenRust\Database\Events\ModelsPruned";
}

impl Event for ModelsPruned {
    fn name(&self) -> &str {
        Self::NAME
    }
}

pub struct ModelPruningFinished {
    pub models: Vec<&'static str>,
}

impl ModelPruningFinished {
    pub const NAME: &'static str = r"OpenRust\Database\Events\ModelPruningFinished";
}

impl Event for ModelPruningFinished {
    fn name(&self) -> &str {
        Self::NAME
    }
}

/// An application connection has been resolved for use.
pub struct ConnectionEstablished {
    pub connection: Connection,
}

impl ConnectionEstablished {
    pub const NAME: &'static str = r"OpenRust\Database\Events\ConnectionEstablished";
}

impl Event for ConnectionEstablished {
    fn name(&self) -> &str {
        Self::NAME
    }
}

/// The pool selected for an executed query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryRole {
    Read,
    Write,
    Direct,
}

/// The original bindings supplied by the caller.
#[derive(Clone)]
pub enum QueryBindings {
    Positional(Vec<Value>),
    Named(Vec<(String, Value)>),
    Typed(Vec<TypedQueryBinding>),
}

/// 查询监听器收到的类型化参数诊断。
#[derive(Clone, Debug)]
pub struct TypedQueryBinding {
    /// 调用绑定方法时传入的 Rust 类型。
    pub type_name: &'static str,
    /// Debug value only when the caller used `bind_visible`.
    pub value: Option<String>,
}

impl From<Bindings<'_>> for QueryBindings {
    fn from(bindings: Bindings<'_>) -> Self {
        match bindings.diagnostic() {
            Bindings::Positional(values) => Self::Positional(values.to_vec()),
            Bindings::Named(values) => Self::Named(
                values
                    .iter()
                    .map(|(name, value)| ((*name).into(), value.clone()))
                    .collect(),
            ),
            Bindings::Typed(values) => Self::Typed(values.to_vec()),
            Bindings::NativePostgres(_) | Bindings::NativeSqlite(..) | Bindings::Observed(..) => {
                unreachable!("诊断参数已转换")
            }
        }
    }
}

/// 托管查询的连接、参数和执行信息。
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct QueryInfo {
    pub connection: String,
    pub driver: super::Driver,
    pub sql: String,
    pub bindings: Vec<TypedQueryBinding>,
    /// 查询从读取方法执行，包括显式走写库的读取。
    pub read: bool,
    /// 查询经连接入口加入已有事务。
    pub joined_transaction: bool,
    /// 驱动执行耗时，排除连接池等待和游标调用方的处理时间。
    pub elapsed: crate::time::ExactDuration,
    /// 应用创建查询的位置。
    pub location: &'static Location<'static>,
}

pub(super) type BeforeQueryCallback = Arc<dyn Fn(&QueryInfo) -> DatabaseResult<()> + Send + Sync>;
pub(super) type BeforeTransaction = Arc<dyn Fn(&str, usize) -> DatabaseResult<()> + Send + Sync>;

type QueryListener = Arc<dyn Fn(&QueryInfo) + Send + Sync>;

#[derive(Default)]
pub(super) struct QueryListeners(Mutex<Vec<QueryListener>>);

impl QueryListeners {
    pub(super) fn push(&self, callback: impl Fn(&QueryInfo) + Send + Sync + 'static) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(Arc::new(callback));
    }

    fn snapshot(&self) -> Vec<QueryListener> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

impl Connection {
    /// 监听此连接成功执行的查询。克隆的连接共享监听器。
    pub fn listen(&self, callback: impl Fn(&QueryInfo) + Send + Sync + 'static) {
        self.query_listeners.push(callback);
    }

    pub(super) fn notify_listeners(&self, info: impl FnOnce() -> QueryInfo) {
        // 在用户代码运行前释放两级锁；回调中新登记的监听器从下一次查询生效。
        let global = self.manager_query_listeners.snapshot();
        let local = self.query_listeners.snapshot();
        if global.is_empty() && local.is_empty() {
            return;
        }
        let info = info();
        for callback in global.into_iter().chain(local) {
            callback(&info);
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ExecutionInfo {
    pub read: bool,
    pub joined_transaction: bool,
    pub elapsed: Duration,
    pub location: &'static Location<'static>,
}

impl ExecutionInfo {
    pub(super) fn query(
        self,
        connection: &Connection,
        sql: &str,
        bindings: Vec<TypedQueryBinding>,
    ) -> QueryInfo {
        QueryInfo {
            connection: connection.get_name().into(),
            driver: connection.driver(),
            sql: sql.into(),
            bindings,
            read: self.read,
            joined_transaction: self.joined_transaction,
            elapsed: self.elapsed.into(),
            location: self.location,
        }
    }
}

#[doc(hidden)]
#[derive(Debug)]
pub struct QueryExecution {
    pub(super) replay: bool,
    location: &'static Location<'static>,
    read: bool,
    joined_transaction: bool,
    elapsed: AtomicU64,
}

impl QueryExecution {
    #[track_caller]
    pub(super) fn at_entry(read: bool, joined_transaction: bool) -> Self {
        let location = QUERY_CALLERS.with_borrow(|callers| query_caller_locations(callers).next());
        Self::new(
            location.unwrap_or(Location::caller()),
            read,
            joined_transaction,
        )
    }

    pub(super) fn new(
        location: &'static Location<'static>,
        read: bool,
        joined_transaction: bool,
    ) -> Self {
        Self {
            location,
            read,
            joined_transaction,
            replay: true,
            elapsed: AtomicU64::new(0),
        }
    }

    pub(super) fn record(&self, time: Duration) {
        let nanos = u64::try_from(time.as_nanos()).unwrap_or(u64::MAX);
        let _ = self
            .elapsed
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |elapsed| {
                Some(elapsed.saturating_add(nanos))
            });
    }

    pub(super) fn info(&self) -> ExecutionInfo {
        ExecutionInfo {
            read: self.read,
            joined_transaction: self.joined_transaction,
            elapsed: Duration::from_nanos(self.elapsed.load(Ordering::Relaxed)),
            location: self.location,
        }
    }
}

/// A successful database query and its execution duration.
pub struct QueryExecuted {
    pub connection: Connection,
    pub sql: String,
    pub bindings: QueryBindings,
    pub time: Duration,
    pub read_write_type: QueryRole,
    /// 已捕获的查询入口调用位置，最近的入口在前。
    pub callers: Vec<&'static Location<'static>>,
    pub(super) execution: Option<ExecutionInfo>,
}

#[derive(Clone, Copy)]
enum QueryCaller {
    Operation(&'static Location<'static>),
    Forwarded(&'static Location<'static>),
    StreamCreation(&'static Location<'static>),
    StreamConsumption(&'static Location<'static>),
}

thread_local! {
    static QUERY_CALLERS: RefCell<Vec<QueryCaller>> = const { RefCell::new(Vec::new()) };
}

pub(super) fn query_callers() -> Vec<&'static Location<'static>> {
    QUERY_CALLERS.with_borrow(|callers| query_caller_locations(callers).collect())
}

fn query_caller_locations(
    callers: &[QueryCaller],
) -> impl Iterator<Item = &'static Location<'static>> + '_ {
    // 有明确消费位置时，流内部的创建帧不属于本次读取。
    let consumer = callers
        .iter()
        .position(|caller| matches!(caller, QueryCaller::StreamConsumption(_)));
    callers
        .iter()
        .enumerate()
        .rev()
        .filter_map(move |(index, caller)| match *caller {
            // 门面延迟解析连接后立即调用查询入口，这个内部调用位置由门面的位置代替。
            QueryCaller::Operation(_)
                if index > 0 && matches!(callers[index - 1], QueryCaller::Forwarded(_)) =>
            {
                None
            }
            QueryCaller::StreamCreation(_) if consumer.is_some_and(|start| start < index) => None,
            QueryCaller::Operation(location)
            | QueryCaller::Forwarded(location)
            | QueryCaller::StreamCreation(location)
            | QueryCaller::StreamConsumption(location) => Some(location),
        })
}

fn poll_query_callers<T>(
    callers: impl IntoIterator<Item = QueryCaller>,
    poll: impl FnOnce() -> T,
) -> T {
    struct RestoreCaller(usize);
    impl Drop for RestoreCaller {
        fn drop(&mut self) {
            QUERY_CALLERS.with_borrow_mut(|callers| {
                callers.truncate(self.0);
            });
        }
    }
    // 只在 poll 期间登记，挂起、跨线程恢复和取消都不会留下位置。
    let depth = QUERY_CALLERS.with_borrow_mut(|stack| {
        let depth = stack.len();
        stack.extend(callers);
        depth
    });
    let _restore = RestoreCaller(depth);
    poll()
}

pub(in crate::database) fn with_query_caller<F: Future>(
    caller: &'static Location<'static>,
    future: F,
) -> impl Future<Output = F::Output> {
    with_caller(QueryCaller::Operation(caller), future)
}

pub(super) fn with_forwarded_query_caller<F: Future>(
    caller: &'static Location<'static>,
    future: F,
) -> impl Future<Output = F::Output> {
    with_caller(QueryCaller::Forwarded(caller), future)
}

pub(super) fn with_stream_consumer<F: Future>(
    caller: &'static Location<'static>,
    future: F,
) -> impl Future<Output = F::Output> {
    with_caller(QueryCaller::StreamConsumption(caller), future)
}

fn with_caller<F: Future>(caller: QueryCaller, future: F) -> impl Future<Output = F::Output> {
    let mut future = Box::pin(future);
    std::future::poll_fn(move |context| {
        poll_query_callers([caller], || future.as_mut().poll(context))
    })
}

/// 将 SQLite 重建任务的查询位置和仍有效的应用作用域传给新任务。
pub(super) fn with_inherited_query_scope<F: Future>(future: F) -> impl Future<Output = F::Output> {
    let callers = QUERY_CALLERS.with_borrow(Clone::clone);
    let facade = crate::support::facades::context_snapshot();
    let scope = crate::container::ScopeSnapshot::capture();
    let mut future = Box::pin(future);
    std::future::poll_fn(move |context| {
        poll_query_callers(callers.iter().copied(), || {
            if facade.is_closed() {
                // 请求取消后仍须完成重建与会话恢复。
                future.as_mut().poll(context)
            } else {
                facade.run(|| scope.run(|| future.as_mut().poll(context)))
            }
        })
    })
}

pub(in crate::database) fn stream_with_query_caller<S: futures_util::Stream>(
    caller: &'static Location<'static>,
    stream: S,
) -> impl futures_util::Stream<Item = S::Item> {
    let mut stream = Box::pin(stream);
    futures_util::stream::poll_fn(move |context| {
        poll_query_callers([QueryCaller::StreamCreation(caller)], || {
            stream.as_mut().poll_next(context)
        })
    })
}

pub(in crate::database) fn stream_in_query_scope<S: futures_util::Stream>(
    stream: S,
) -> impl futures_util::Stream<Item = S::Item> {
    let facade = crate::support::facades::context_snapshot();
    let mut scopes = crate::container::ScopeSnapshot::capture();
    let transactions = super::transaction::capture_scope();
    let mut stream = Box::pin(stream);
    futures_util::stream::poll_fn(move |context| {
        facade.run(|| {
            scopes.run_active(|| {
                super::transaction::restore_scope(&transactions, || {
                    stream.as_mut().poll_next(context)
                })
            })
        })
    })
}

impl QueryExecuted {
    pub const NAME: &'static str = r"OpenRust\Database\Events\QueryExecuted";

    /// Renders a diagnostic SQL string with the original bindings embedded.
    pub fn to_raw_sql(&self) -> DatabaseResult<String> {
        render_query(&self.sql, &self.bindings, !self.connection.is_sqlite())
    }

    /// 读取 SQL 查询的执行信息。普通绑定只提供诊断类型，隐藏原始值。
    pub fn query_info(&self) -> Option<QueryInfo> {
        let execution = self.execution?;
        let bindings = match &self.bindings {
            QueryBindings::Typed(bindings) => bindings.clone(),
            QueryBindings::Positional(values) => hidden_bindings(values.len()),
            QueryBindings::Named(values) => hidden_bindings(values.len()),
        };
        Some(execution.query(&self.connection, &self.sql, bindings))
    }
}

pub(super) fn hidden_bindings(count: usize) -> Vec<TypedQueryBinding> {
    (0..count)
        .map(|_| TypedQueryBinding {
            type_name: std::any::type_name::<Value>(),
            value: None,
        })
        .collect()
}

impl Event for QueryExecuted {
    fn name(&self) -> &str {
        Self::NAME
    }
}

pub(super) struct QueryNotification {
    pub owner: Arc<Container>,
    pub dispatcher: Arc<Dispatcher>,
    pub event: Arc<QueryExecuted>,
    pub(super) record_after_dispatch: bool,
}

impl QueryNotification {
    pub async fn dispatch(self, context: &mut EventContext<'_>) -> DatabaseResult<()> {
        application_scope(
            self.owner,
            self.dispatcher.dispatch(self.event.clone(), context),
        )
        .await
        .map_err(|source| DatabaseError::ConnectionEvent(Box::new(source)))?;
        if self.record_after_dispatch {
            Self::record_query(&self.event);
        }
        Ok(())
    }

    pub(super) fn record_query(event: &QueryExecuted) {
        event.connection.record_query(|| QueryLogEntry {
            query: event.sql.clone(),
            bindings: event.bindings.clone(),
            time: event.time,
            read_write_type: event.read_write_type,
        });
    }
}

pub(super) async fn start_cursor_notification(
    notification: QueryNotification,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<Option<PendingCursorNotification>> {
    if let Some(transaction) = transaction {
        transaction
            .dispatch_query_notification(notification)
            .await?;
        return Ok(None);
    }
    let mut delivery: DatabaseFuture<'static, DatabaseResult<()>> =
        Box::pin(async move { notification.dispatch(&mut EventContext::new()).await });
    // 连接池监听器可能执行查询。让需要等待的回调在游标归还租约后继续。
    let first_poll =
        std::future::poll_fn(|context| Poll::Ready(delivery.as_mut().poll(context))).await;
    match first_poll {
        Poll::Ready(result) => result.map(|()| None),
        Poll::Pending => {
            let delivery = match crate::task::CapturedScope::capture() {
                Some(scope) => Box::pin(scope.bind(delivery)),
                None => delivery,
            };
            Ok(Some(PendingCursorNotification {
                delivery: Some(delivery),
                runtime: tokio::runtime::Handle::current(),
            }))
        }
    }
}

pub(super) struct PendingCursorNotification {
    delivery: Option<DatabaseFuture<'static, DatabaseResult<()>>>,
    runtime: tokio::runtime::Handle,
}

impl PendingCursorNotification {
    pub(super) async fn finish(mut self) -> DatabaseResult<()> {
        let result = self.delivery.as_mut().expect("监听任务尚未完成").await;
        self.delivery = None;
        result
    }
}

impl Drop for PendingCursorNotification {
    fn drop(&mut self) {
        if let Some(delivery) = self.delivery.take() {
            // 首个响应已经发生。游标即使提前停止，已开始的监听任务仍需完成。
            self.runtime.spawn(async move {
                if let Err(error) = delivery.await {
                    tracing::warn!(%error, "游标的查询监听失败");
                }
            });
        }
    }
}

#[derive(Default)]
pub(super) struct QueryDuration {
    nanos: AtomicU64,
    generation: AtomicU64,
}

impl QueryDuration {
    pub(super) fn total(&self) -> Duration {
        Duration::from_nanos(self.nanos.load(Ordering::Relaxed))
    }

    pub(super) fn add(&self, duration: Duration) {
        let nanos = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
        let mut total = self.nanos.load(Ordering::Relaxed);
        loop {
            match self.nanos.compare_exchange_weak(
                total,
                total.saturating_add(nanos),
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(current) => total = current,
            }
        }
    }

    pub(super) fn reset(&self) {
        self.nanos.store(0, Ordering::Relaxed);
    }

    pub(super) fn rearm(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }
}

pub(super) struct QueryDurationHandler {
    connection: Weak<QueryDuration>,
    threshold: Duration,
    listener: Arc<dyn Listener>,
    claimed: Mutex<Option<u64>>,
}

impl QueryDurationHandler {
    pub(super) fn new(
        connection: &Arc<QueryDuration>,
        threshold: Duration,
        listener: Arc<dyn Listener>,
    ) -> Self {
        Self {
            connection: Arc::downgrade(connection),
            threshold,
            listener,
            claimed: Mutex::default(),
        }
    }
}

struct DurationClaim<'a> {
    claimed: &'a Mutex<Option<u64>>,
    generation: u64,
    completed: bool,
}

impl Drop for DurationClaim<'_> {
    fn drop(&mut self) {
        if !self.completed {
            let mut claimed = self
                .claimed
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if *claimed == Some(self.generation) {
                *claimed = None;
            }
        }
    }
}

impl Listener for QueryDurationHandler {
    fn handle<'a>(
        &'a self,
        payload: &'a dyn Event,
        context: &'a mut EventContext<'_>,
    ) -> EventFuture<'a, EventResult<Option<ListenerResponse>>> {
        Box::pin(async move {
            let event = payload
                .downcast_ref::<QueryExecuted>()
                .ok_or(EventError::InvalidPayload)?;
            let duration = &event.connection.query_duration;
            if !std::ptr::eq(self.connection.as_ptr(), Arc::as_ptr(duration))
                || duration.total() <= self.threshold
            {
                return Ok(None);
            }
            let generation = duration.generation.load(Ordering::Relaxed);
            {
                let mut claimed = self
                    .claimed
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if claimed.is_some_and(|claimed| claimed >= generation) {
                    return Ok(None);
                }
                *claimed = Some(generation);
            }
            let mut claim = DurationClaim {
                claimed: &self.claimed,
                generation,
                completed: false,
            };
            let result = self.listener.handle(payload, context).await;
            claim.completed = result.is_ok();
            result
        })
    }
}

pub(super) trait TransactionEvent: Event {
    const NAME: &'static str;

    fn new(connection: Connection, level: u32) -> Self;
}

macro_rules! transaction_event {
    ($event:ident, $description:literal) => {
        #[doc = $description]
        pub struct $event {
            pub connection: Connection,
            pub level: u32,
        }

        impl $event {
            pub const NAME: &'static str =
                concat!(r"OpenRust\Database\Events\", stringify!($event));
        }

        impl Event for $event {
            fn name(&self) -> &str {
                Self::NAME
            }
        }

        impl TransactionEvent for $event {
            const NAME: &'static str = Self::NAME;

            fn new(connection: Connection, level: u32) -> Self {
                Self { connection, level }
            }
        }
    };
}

transaction_event!(
    TransactionBeginning,
    "A transaction or savepoint has started."
);
transaction_event!(
    TransactionCommitting,
    "The outer transaction is about to commit."
);
transaction_event!(TransactionCommitted, "The transaction level has committed.");
transaction_event!(
    TransactionRolledBack,
    "A rollback has restored the indicated transaction level."
);

/// The direction of a migration operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MigrationMethod {
    Up,
    Down,
}

/// The options passed to one migration batch.
#[derive(Clone, Copy, Debug)]
pub enum MigrationOptions {
    Up(super::migrations::RunOptions),
    Down(super::migrations::RollbackOptions),
}

macro_rules! database_event {
    ($(#[$meta:meta])* $name:ident { $($field:ident: $ty:ty),+ } $(, $contract:expr)?) => {
        $(#[$meta])*
        pub struct $name {
            $(pub $field: $ty),+
        }

        impl $name {
            pub const NAME: &'static str = concat!("OpenRust\\Database\\Events\\", stringify!($name));
        }

        impl Event for $name {
            fn name(&self) -> &str {
                Self::NAME
            }

            $(
                fn interfaces(&self) -> &[&str] {
                    &[$contract]
                }
            )?
        }
    };
}

use super::migrations::Migration;
use crate::contracts::database::events::MigrationEvent;

database_event!(
    /// A nonempty batch is about to run.
    MigrationsStarted {
        method: MigrationMethod,
        options: MigrationOptions
    },
    MigrationEvent::NAME
);
database_event!(
    /// All migrations in the batch have been processed.
    MigrationsEnded {
        method: MigrationMethod,
        options: MigrationOptions
    },
    MigrationEvent::NAME
);
database_event!(
    /// A compiled migration is about to execute.
    MigrationStarted { migration: &'static dyn Migration, method: MigrationMethod, name: String },
    MigrationEvent::NAME
);
database_event!(
    /// A migration method succeeded, before its ledger is updated.
    MigrationEnded { migration: &'static dyn Migration, method: MigrationMethod, name: String },
    MigrationEvent::NAME
);
database_event!(
    /// The command found no pending migrations in this direction.
    NoPendingMigrations {
        method: MigrationMethod
    },
    MigrationEvent::NAME
);
database_event!(
    /// 迁移通过 `should_run` 钩子选择不执行。
    MigrationSkipped {
        migration_name: String
    },
    MigrationEvent::NAME
);
database_event!(
    /// A schema snapshot was persisted at the given path.
    SchemaDumped {
        connection: Connection,
        connection_name: String,
        path: std::path::PathBuf
    }
);
database_event!(
    /// A schema snapshot was loaded before remaining migrations.
    SchemaLoaded {
        connection: Connection,
        connection_name: String,
        path: std::path::PathBuf
    }
);
database_event!(
    /// Application migration sources were pruned after a dump.
    MigrationsPruned {
        connection: Connection,
        connection_name: String,
        path: std::path::PathBuf
    }
);
database_event!(
    /// A fresh or refreshed schema is ready, before optional seeding.
    DatabaseRefreshed { database: Option<String>, seeding: bool },
    MigrationEvent::NAME
);
