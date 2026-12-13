use std::{
    any::Any,
    fmt::{self, Write as _},
    ops::Deref as _,
    panic::Location,
    task::Poll,
    time::{Duration, Instant},
};

use futures_util::TryStreamExt as _;
use sqlx::{
    Arguments, Column as _, ColumnIndex, Database, Decode, Either, Encode, Execute as _, Executor,
    IntoArguments, Row, SqlSafeStr, SqlStr, Statement as _, Type, ValueRef as _,
    database::HasStatementCache,
};

use crate::{
    events::EventContext,
    foundation::observability::{self, Execution, Outcome},
};

use super::{
    Bindings, Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult,
    Transaction, TypedConnection, Value,
    connection::{PhysicalConnection, QueryLease},
    events::{
        QueryExecution, QueryNotification, TypedQueryBinding, stream_in_query_scope,
        stream_with_query_caller, with_query_caller,
    },
    test_transaction::QueryPhysical,
    transaction::{
        self,
        cursor::{BATCH_SIZE, CursorBindings, PostgresCursor},
    },
};

pub(super) mod template;

pub(super) enum Source<'a> {
    Connection(Connection),
    Transaction(&'a mut Transaction),
}

impl Source<'_> {
    fn connection(&self) -> &Connection {
        match self {
            Self::Connection(connection) => connection,
            Self::Transaction(transaction) => transaction.get_connection(),
        }
    }
}

/// 使用 SQLx 原生参数和结果的框架查询。
#[must_use = "查询在执行方法中才会运行"]
pub struct TypedQuery<'a, DB: Database> {
    source: Source<'a>,
    sql: SqlStr,
    arguments: sqlx::Result<DB::Arguments>,
    bindings: Vec<TypedQueryBinding>,
    positional: Option<Vec<Value>>,
    report_positional: bool,
    postgres_parameter_types: Vec<DB::TypeInfo>,
    native_postgres_types: Vec<Option<tokio_postgres::types::Type>>,
    caller: &'static Location<'static>,
    force_writer: bool,
    replay: bool,
    prepared: bool,
}

impl<DB: Database> fmt::Debug for TypedQuery<'_, DB> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TypedQuery")
            .field("driver", &DB::NAME)
            .field("sql", &self.sql.as_str())
            .field("bindings", &self.bindings)
            .finish()
    }
}

impl<DB: Database> TypedConnection<DB> {
    /// 构造使用此驱动占位符的查询。
    #[track_caller]
    pub fn query(&self, sql: impl SqlSafeStr) -> TypedQuery<'static, DB> {
        TypedQuery::new(Source::Connection(self.deref().clone()), sql)
    }
}

impl Transaction {
    /// 在当前事务上构造使用指定驱动的原生参数查询。
    #[track_caller]
    pub fn typed_query<DB: Database>(&mut self, sql: impl SqlSafeStr) -> TypedQuery<'_, DB> {
        TypedQuery::new(Source::Transaction(self), sql)
    }
}

impl<'a, DB: Database> TypedQuery<'a, DB> {
    #[track_caller]
    fn new(source: Source<'a>, sql: impl SqlSafeStr) -> Self {
        Self {
            source,
            sql: sql.into_sql_str(),
            arguments: Ok(DB::Arguments::default()),
            bindings: Vec::new(),
            positional: None,
            report_positional: false,
            postgres_parameter_types: Vec::new(),
            native_postgres_types: Vec::new(),
            caller: Location::caller(),
            force_writer: false,
            replay: false,
            prepared: true,
        }
    }

    /// 按 SQLx 类型编码下一个参数。诊断记录其类型。
    pub fn bind<'value, T: Encode<'value, DB> + Type<DB>>(self, value: T) -> Self {
        self.push(value, None)
    }

    /// 允许诊断记录此参数的调试文本。敏感参数使用 `bind`。
    pub fn bind_visible<'value, T: Encode<'value, DB> + Type<DB> + fmt::Debug>(
        self,
        value: T,
    ) -> Self {
        let shown = format!("{value:?}");
        self.push(value, Some(shown))
    }

    fn push<'value, T: Encode<'value, DB> + Type<DB>>(
        mut self,
        value: T,
        shown: Option<String>,
    ) -> Self {
        if DB::NAME == sqlx::Postgres::NAME && self.positional.is_some() {
            if self.arguments.is_ok() {
                self.arguments = Err(sqlx::Error::Encode(
                    "请通过转换所得的 Query 追加 PostgreSQL 参数".into(),
                ));
            }
            return self;
        }
        self.report_positional = false;
        self.bindings.push(TypedQueryBinding {
            type_name: std::any::type_name::<T>(),
            value: shown,
        });
        self.encode(value)
    }

    fn encode<'value, T: Encode<'value, DB> + Type<DB>>(mut self, value: T) -> Self {
        if let Ok(arguments) = &mut self.arguments {
            let result = if DB::NAME == sqlx::Postgres::NAME {
                let ty = value.produces().unwrap_or_else(T::type_info);
                self.postgres_parameter_types.push(ty.clone());
                arguments.add(ResolvedArgument { value, ty })
            } else {
                arguments.add(value)
            };
            if let Err(error) = result {
                self.arguments = Err(sqlx::Error::Encode(error));
            }
        }
        self
    }

    fn execution_sql(&self) -> SqlStr {
        if self.postgres_parameter_types.is_empty() {
            return self.sql.clone();
        }
        // SQLx 通过 SQL 文本命中 PostgreSQL 的物理语句缓存。类型签名用十六进制
        // 写入尾部注释，避免同一 SQL 的不同二进制参数复用同一预备语句。
        let mut sql = self.sql.as_str().to_owned();
        sql.push_str("\n/* parameter types: ");
        for byte in format!("{:?}", self.postgres_parameter_types).bytes() {
            write!(sql, "{byte:02x}").expect("写入字符串不会失败");
        }
        sql.push_str(" */");
        sqlx::AssertSqlSafe(sql).into_sql_str()
    }

    /// 从写连接执行当前读取。
    pub fn use_write_connection(mut self) -> Self {
        self.force_writer = true;
        self
    }

    /// 连接中断后使用新连接重放一次。只对可安全重复执行的查询使用。
    pub fn retry_on_lost_connection(mut self) -> Self {
        self.replay = true;
        self
    }
}

struct ResolvedArgument<T, I> {
    value: T,
    ty: I,
}

impl<'value, DB, T> Encode<'value, DB> for ResolvedArgument<T, DB::TypeInfo>
where
    DB: Database,
    T: Encode<'value, DB>,
{
    fn encode(
        self,
        buffer: &mut DB::ArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        self.value.encode(buffer)
    }

    fn encode_by_ref(
        &self,
        buffer: &mut DB::ArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        self.value.encode_by_ref(buffer)
    }

    fn produces(&self) -> Option<DB::TypeInfo> {
        Some(self.ty.clone())
    }

    fn size_hint(&self) -> usize {
        self.value.size_hint()
    }
}

impl<DB, T> Type<DB> for ResolvedArgument<T, DB::TypeInfo>
where
    DB: Database,
    T: Type<DB>,
{
    fn type_info() -> DB::TypeInfo {
        T::type_info()
    }
}

type DriverQuery<DB> = sqlx::query::Query<'static, DB, <DB as Database>::Arguments>;

mod sealed {
    pub trait Backend {}
}

/// A SQLx driver supported by framework typed queries.
pub trait TypedQueryBackend: Database + HasStatementCache + sealed::Backend {
    #[doc(hidden)]
    fn rows_affected(result: &Self::QueryResult) -> u64;

    #[doc(hidden)]
    const INSERT_ID_FROM_RESULT: bool = false;

    #[doc(hidden)]
    fn last_insert_id(_: &Self::QueryResult) -> DatabaseResult<Option<i64>> {
        Ok(None)
    }
}

macro_rules! backend {
    ($($driver:ty),+) => {
        $(
            impl sealed::Backend for $driver {}

            impl TypedQueryBackend for $driver {
                fn rows_affected(result: &Self::QueryResult) -> u64 {
                    result.rows_affected()
                }
            }
        )+
    };
}

backend!(sqlx::Sqlite, sqlx::Postgres);

impl sealed::Backend for sqlx::MySql {}

impl TypedQueryBackend for sqlx::MySql {
    const INSERT_ID_FROM_RESULT: bool = true;

    fn rows_affected(result: &Self::QueryResult) -> u64 {
        result.rows_affected()
    }

    fn last_insert_id(result: &Self::QueryResult) -> DatabaseResult<Option<i64>> {
        let id = result.last_insert_id();
        if id == 0 {
            return Ok(None);
        }
        i64::try_from(id)
            .map(Some)
            .map_err(|_| DatabaseError::InvalidScalar)
    }
}

enum Access<T> {
    Read,
    Write,
    WriteIf(fn(&T) -> bool),
}

/// A result set paired with the driver's command result, including an empty row set.
#[non_exhaustive]
pub struct TypedResultSet<DB: Database> {
    pub rows: Vec<DB::Row>,
    pub result: DB::QueryResult,
}

impl<'a, DB> TypedQuery<'a, DB>
where
    DB: TypedQueryBackend,
    DB::Arguments: Clone + IntoArguments<DB>,
    for<'c> &'c mut DB::Connection: Executor<'c, Database = DB>,
{
    pub async fn select(self) -> DatabaseResult<Vec<DB::Row>> {
        self.run(Access::Read, Vec::new(), |connection, query| {
            Box::pin(query.fetch_all(connection))
        })
        .await
    }

    async fn column_names(self) -> DatabaseResult<Vec<String>> {
        self.run(Access::Read, Vec::new(), |connection, query| {
            Box::pin(async move {
                let statement = connection.prepare(query.sql()).await?;
                Ok(statement
                    .columns()
                    .iter()
                    .map(|column| column.name().to_owned())
                    .collect())
            })
        })
        .await
    }

    pub async fn select_one(self) -> DatabaseResult<Option<DB::Row>> {
        self.run(Access::Read, None, |connection, query| {
            Box::pin(query.fetch_optional(connection))
        })
        .await
    }

    pub async fn scalar<T>(self) -> DatabaseResult<Option<T>>
    where
        T: for<'row> Decode<'row, DB> + Type<DB> + Send,
        usize: ColumnIndex<DB::Row>,
    {
        let Some(row) = self.select_one().await? else {
            return Ok(None);
        };
        if row.len() != 1 {
            return Err(DatabaseError::InvalidScalar);
        }
        row.try_get(0usize)
            .map(Some)
            .map_err(DatabaseError::driver("decode typed scalar"))
    }

    pub async fn select_result_sets(self) -> DatabaseResult<Vec<TypedResultSet<DB>>> {
        self.run(Access::Read, Vec::new(), |connection, query| {
            Box::pin(async move {
                let mut stream = connection.fetch_many(query);
                let mut sets = Vec::new();
                let mut rows = Vec::new();
                while let Some(item) = stream.try_next().await? {
                    match item {
                        Either::Right(row) => rows.push(row),
                        Either::Left(result) => sets.push(TypedResultSet {
                            rows: std::mem::take(&mut rows),
                            result,
                        }),
                    }
                }
                Ok(sets)
            })
        })
        .await
    }

    pub async fn statement(self) -> DatabaseResult<DB::QueryResult>
    where
        DB::QueryResult: Default,
    {
        self.run(
            Access::Write,
            DB::QueryResult::default(),
            |connection, query| Box::pin(query.execute(connection)),
        )
        .await
    }

    pub async fn insert(self) -> DatabaseResult<DB::QueryResult>
    where
        DB::QueryResult: Default,
    {
        self.statement().await
    }

    pub async fn unprepared(mut self) -> DatabaseResult<DB::QueryResult>
    where
        DB::QueryResult: Default,
    {
        if !self.bindings.is_empty()
            || self
                .positional
                .as_ref()
                .is_some_and(|values| !values.is_empty())
        {
            return Err(DatabaseError::InvalidQuery("非预备查询不接受绑定参数"));
        }
        self.prepared = false;
        self.run(
            Access::WriteIf(|_| true),
            DB::QueryResult::default(),
            |connection, query| {
                Box::pin(async move { sqlx::raw_sql(query.sql()).execute(connection).await })
            },
        )
        .await
    }

    pub async fn insert_returning(self) -> DatabaseResult<Option<DB::Row>> {
        self.returning(true, 1)
            .await
            .map(|rows| rows.into_iter().next())
    }

    pub async fn insert_returning_all(self) -> DatabaseResult<Vec<DB::Row>> {
        self.returning(true, usize::MAX).await
    }

    pub async fn update_returning(self) -> DatabaseResult<Option<DB::Row>> {
        self.returning(false, 1)
            .await
            .map(|rows| rows.into_iter().next())
    }

    pub async fn update_returning_all(self) -> DatabaseResult<Vec<DB::Row>> {
        self.returning(false, usize::MAX).await
    }

    pub async fn delete_returning(self) -> DatabaseResult<Option<DB::Row>> {
        self.returning(false, 1)
            .await
            .map(|rows| rows.into_iter().next())
    }

    pub async fn delete_returning_all(self) -> DatabaseResult<Vec<DB::Row>> {
        self.returning(false, usize::MAX).await
    }

    async fn returning(self, insert: bool, limit: usize) -> DatabaseResult<Vec<DB::Row>> {
        let access = if insert {
            Access::Write
        } else {
            Access::WriteIf(|(_, modified)| *modified)
        };
        self.run(access, (Vec::new(), false), move |connection, query| {
            Box::pin(async move {
                let mut stream = connection.fetch_many(query);
                let mut rows = Vec::new();
                let mut modified = false;
                while let Some(item) = stream.try_next().await? {
                    match item {
                        Either::Left(result) => modified |= DB::rows_affected(&result) > 0,
                        Either::Right(row) if rows.len() < limit => rows.push(row),
                        Either::Right(_) => {}
                    }
                }
                Ok((rows, modified))
            })
        })
        .await
        .map(|(rows, _)| rows)
    }

    pub async fn insert_returning_id(self) -> DatabaseResult<Option<i64>>
    where
        i64: for<'row> Decode<'row, DB> + Type<DB>,
        i32: for<'row> Decode<'row, DB> + Type<DB>,
        i16: for<'row> Decode<'row, DB> + Type<DB>,
        usize: ColumnIndex<DB::Row>,
        DB::QueryResult: Default,
    {
        if DB::INSERT_ID_FROM_RESULT {
            return DB::last_insert_id(&self.insert().await?);
        }
        let Some(row) = self.insert_returning().await? else {
            return Ok(None);
        };
        if row.len() != 1 {
            return Err(DatabaseError::InvalidScalar);
        }
        let raw = row
            .try_get_raw(0usize)
            .map_err(DatabaseError::driver("decode typed insert ID"))?;
        if raw.is_null() {
            return Err(DatabaseError::InvalidScalar);
        }
        let ty = row.columns()[0].type_info();
        let id = if <i64 as Type<DB>>::compatible(ty) {
            row.try_get::<i64, _>(0usize)
        } else if <i32 as Type<DB>>::compatible(ty) {
            row.try_get::<i32, _>(0usize).map(i64::from)
        } else {
            row.try_get::<i16, _>(0usize).map(i64::from)
        };
        id.map(Some)
            .map_err(DatabaseError::driver("decode typed insert ID"))
    }

    pub async fn update(self) -> DatabaseResult<u64> {
        self.affecting_statement().await
    }

    pub async fn delete(self) -> DatabaseResult<u64> {
        self.affecting_statement().await
    }

    /// 逐行执行回调，遇到数据库或回调错误时结束读取。
    pub async fn each<F, Fut>(self, mut callback: F) -> DatabaseResult<()>
    where
        F: FnMut(DB::Row) -> Fut,
        Fut: Future<Output = DatabaseResult<()>>,
    {
        let mut cursor = self.cursor();
        while let Some(row) = cursor.try_next().await? {
            callback(row).await?;
        }
        Ok(())
    }

    /// 按需读取原生驱动行。PostgreSQL 事务优先使用服务端游标。
    pub fn cursor(self) -> DatabaseCursor<'a, DB::Row> {
        let connection = self.source.connection().clone();
        let sql = self.sql.clone();
        let start = move || {
            if connection.pretending() {
                return Execution::default();
            }
            observability::begin_sql(
                Connection::model_container(Some(&connection)),
                connection.get_driver_name(),
                sql.as_str(),
            )
        };
        let caller = self.caller;
        let stream = self.cursor_rows();
        Box::pin(stream_in_query_scope(stream_with_query_caller(
            caller,
            observability::sql_stream(start, stream),
        )))
    }

    fn cursor_rows(self) -> DatabaseCursor<'a, DB::Row> {
        Box::pin(async_stream::try_stream! {
            let execution_sql = self.execution_sql();
            let connection = self.source.connection().clone();
            let implicit = matches!(&self.source, Source::Connection(_));
            let mut joined;
            let mut transaction = match self.source {
                Source::Connection(_) => {
                    joined = transaction::joined(Some(&connection))?;
                    joined.as_mut()
                }
                Source::Transaction(transaction) => Some(transaction),
            };
            let sql = self.sql.as_str();
            let parameters = diagnostic_bindings(self.report_positional, self.positional.as_deref(), &self.bindings);
            let execution = QueryExecution::new(self.caller, true, implicit && transaction.is_some());
            let bindings = Bindings::Observed(&parameters, &execution);
            let context = |error: DatabaseError| error.with_query(&connection, sql, bindings);
            let postgres_values = (DB::NAME == sqlx::Postgres::NAME).then_some(self.positional.as_deref()).flatten();
            let read = !self.force_writer;
            connection.run_before_executing(sql, bindings, true, implicit && transaction.is_some(), transaction.as_deref_mut()).await?;
            let arguments = self.arguments.map_err(DatabaseError::driver("bind typed cursor")).map_err(context)?;
            if connection.pretending() {
                if let Some(transaction) = transaction {
                    transaction.dispatch_query(sql, bindings, Duration::ZERO).await?;
                } else {
                    connection.preview_query(sql, bindings, read).await?;
                }
                return;
            }

            // 先声明监听任务，丢弃游标时先释放物理租约。
            let mut pending_notification = None;
            let QueryLease { mut physical, generation, role, .. } = connection.acquire_query(read, transaction.as_deref()).await.map_err(context)?;
            physical.validate(sql, true)?;
            let started = Instant::now();
            if let QueryPhysical::Joined(lease) = &mut physical {
                let transaction = transaction.as_deref_mut().expect("游标已加入事务");
                let cursor_bindings = if let Some(values) = postgres_values {
                    Some(CursorBindings::Dynamic(Bindings::Positional(values)))
                } else {
                    (&arguments as &dyn Any).downcast_ref::<sqlx::postgres::PgArguments>()
                        .map(|arguments| CursorBindings::Native(arguments.clone()))
                };
                let cursor = match cursor_bindings {
                    Some(bindings) if matches!(&***lease, PhysicalConnection::Postgres(..)) =>
                        PostgresCursor::declare(transaction, lease, sql, bindings).await,
                    _ => Ok(None),
                };
                if cursor.is_err() {
                    execution.record(started.elapsed());
                }
                let cursor = cursor.map_err(context)?;
                if let Some(cursor) = cursor {
                    drop(physical);
                    let first = cursor.fetch_native().await;
                    execution.record(started.elapsed());
                    let mut rows = first.map_err(context)?;
                    transaction.dispatch_query(sql, bindings, started.elapsed()).await?;
                    loop {
                        let last = rows.len() < BATCH_SIZE;
                        let typed = (&mut rows as &mut dyn Any).downcast_mut::<Vec<DB::Row>>().expect("游标使用 PostgreSQL 驱动");
                        for row in std::mem::take(typed) {
                            yield row;
                        }
                        if last {
                            break;
                        }
                        let started = Instant::now();
                        let next = cursor.fetch_native().await;
                        execution.record(started.elapsed());
                        rows = next.map_err(context)?;
                    }
                    cursor.close().await.map_err(context)?;
                    return;
                }
                transaction.hold_cursor(lease);
            }

            let persistent = !matches!(&*physical, PhysicalConnection::Postgres(_, true));
            let resumable = transaction.is_some();
            let savepoint = physical.begin_postgres_test_statement().await?;
            let prepared = prepare_compiled_postgres::<DB>(
                &mut physical, execution_sql, sql, postgres_values, arguments, true,
            ).await;
            execution.record(started.elapsed());
            let result = match prepared {
                Ok((execution_sql, arguments)) => {
                    let lease = physical.sqlx_lease::<DB>().ok_or(DatabaseError::UnsupportedOperation("连接与类型化游标的 SQLx 驱动不匹配"))?;
                    lease.start()?;
                    let mut observed = false;
                    let result = {
                        let (driver_connection, dirty) = lease.cursor_parts();
                        let query = sqlx::query_with(execution_sql, arguments).persistent(persistent);
                        let mut rows = query.fetch(driver_connection);
                        loop {
                            let started = Instant::now();
                            let next = rows.try_next().await;
                            execution.record(started.elapsed());
                            if !observed && next.is_ok() {
                                observed = true;
                                if resumable {
                                    *dirty = false;
                                }
                                if let Some(notification) = connection.observe_cursor_response(sql, bindings, started.elapsed(), role)? {
                                    pending_notification = start_cursor_notification(notification, transaction.as_deref_mut()).await?;
                                }
                            }
                            match next {
                                Ok(Some(row)) => {
                                    yield row;
                                }
                                Ok(None) => break Ok(()),
                                Err(error) => break Err(error),
                            }
                        }
                    };
                    lease.finish(result).map_err(DatabaseError::driver("read typed cursor"))
                }
                Err(error) => Err(error),
            };
            let result = physical.finish_postgres_test_statement(savepoint, result).await;
            drop(physical);
            if let Err(error) = &result {
                connection.retry_lost_connection(generation.as_ref(), error, &mut false);
            }
            let dispatch = match pending_notification {
                Some(pending) => pending.finish().await,
                None => Ok(()),
            };
            result.map_err(context)?;
            dispatch?;
        })
    }

    async fn affecting_statement(self) -> DatabaseResult<u64> {
        self.run(Access::WriteIf(|rows| *rows > 0), 0, |connection, query| {
            Box::pin(async move {
                query
                    .execute(connection)
                    .await
                    .map(|result| DB::rows_affected(&result))
            })
        })
        .await
    }

    async fn run<T: Send>(
        self,
        access: Access<T>,
        preview: T,
        operation: impl for<'c> Fn(
            &'c mut DB::Connection,
            DriverQuery<DB>,
        ) -> DatabaseFuture<'c, sqlx::Result<T>>
        + Send
        + Sync,
    ) -> DatabaseResult<T> {
        let caller = self.caller;
        with_query_caller(caller, self.run_query(access, preview, operation)).await
    }

    async fn run_query<T: Send>(
        self,
        access: Access<T>,
        preview: T,
        operation: impl for<'c> Fn(
            &'c mut DB::Connection,
            DriverQuery<DB>,
        ) -> DatabaseFuture<'c, sqlx::Result<T>>
        + Send
        + Sync,
    ) -> DatabaseResult<T> {
        let execution_sql = self.execution_sql();
        let connection = self.source.connection().clone();
        let implicit = matches!(&self.source, Source::Connection(_));
        let mut joined;
        let mut transaction = match self.source {
            Source::Connection(_) => {
                joined = transaction::joined(Some(&connection))?;
                joined.as_mut()
            }
            Source::Transaction(transaction) => Some(transaction),
        };
        let sql = self.sql.as_str();
        let parameters = diagnostic_bindings(
            self.report_positional,
            self.positional.as_deref(),
            &self.bindings,
        );
        let read = matches!(access, Access::Read);
        let execution = QueryExecution::new(self.caller, read, implicit && transaction.is_some());
        let bindings = Bindings::Observed(&parameters, &execution);
        let context = |error: DatabaseError| error.with_query(&connection, sql, bindings);
        let postgres_values = (DB::NAME == sqlx::Postgres::NAME)
            .then_some(self.positional.as_deref())
            .flatten();
        connection
            .run_before_executing(
                sql,
                bindings,
                read,
                implicit && transaction.is_some(),
                transaction.as_deref_mut(),
            )
            .await?;

        let mut arguments = self
            .arguments
            .map_err(DatabaseError::driver("bind typed query"))
            .map_err(context)?;
        let read = read && !self.force_writer;
        if connection.pretending() {
            if let Some(transaction) = transaction {
                transaction
                    .dispatch_query(sql, bindings, Duration::ZERO)
                    .await?;
            } else {
                connection.preview_query(sql, bindings, read).await?;
            }
            return Ok(preview);
        }
        let mut retry = (self.replay && transaction.is_none()).then(|| arguments.clone());
        observability::begin_sql(
            Connection::model_container(Some(&connection)),
            connection.get_driver_name(),
            sql,
        )
        .run_boxed(
            async {
                let mut replayed = false;
                let mut elapsed = Duration::ZERO;
                loop {
                    let QueryLease {
                        mut physical,
                        generation,
                        role,
                        ..
                    } = connection
                        .acquire_query(read, transaction.as_deref())
                        .await?;
                    physical.validate(sql, self.prepared)?;
                    let savepoint = physical.begin_postgres_test_statement().await?;
                    let persistent = !matches!(&*physical, PhysicalConnection::Postgres(_, true));
                    let started = Instant::now();
                    let result = async {
                        let prepared = prepare_compiled_postgres::<DB>(
                            &mut physical,
                            execution_sql.clone(),
                            sql,
                            postgres_values,
                            arguments,
                            self.prepared,
                        )
                        .await;
                        match prepared {
                            Ok((execution_sql, query_arguments)) => {
                                let lease = physical.sqlx_lease::<DB>().ok_or(
                                    DatabaseError::UnsupportedOperation(
                                        "连接与类型化查询的 SQLx 驱动不匹配",
                                    ),
                                )?;
                                if matches!(access, Access::Write) {
                                    connection.set_record_modification_state(true);
                                }
                                lease.start()?;
                                let query = sqlx::query_with(execution_sql, query_arguments)
                                    .persistent(persistent);
                                let result = operation(&mut lease.connection, query).await;
                                lease
                                    .finish(result)
                                    .map_err(DatabaseError::driver("execute typed query"))
                            }
                            Err(error) => Err(error),
                        }
                    }
                    .await;
                    let result = physical
                        .finish_postgres_test_statement(savepoint, result)
                        .await;
                    let executed = started.elapsed();
                    execution.record(executed);
                    elapsed += executed;
                    drop(physical);
                    match result {
                        Ok(value) => {
                            if let Access::WriteIf(modified) = access
                                && modified(&value)
                            {
                                connection.set_record_modification_state(true);
                            }
                            connection
                                .dispatch_observed(
                                    sql,
                                    bindings,
                                    elapsed,
                                    role,
                                    transaction.as_deref_mut(),
                                )
                                .await?;
                            return Ok(value);
                        }
                        Err(error) => {
                            if connection.retry_lost_connection(
                                generation.as_ref(),
                                &error,
                                &mut replayed,
                            ) && let Some(retry_arguments) = retry.take()
                            {
                                arguments = retry_arguments;
                                continue;
                            }
                            return Err(error);
                        }
                    }
                }
            },
            |result| Outcome::Sql {
                failed: result.is_err(),
            },
        )
        .await
        .map_err(context)
    }
}

fn diagnostic_bindings<'a>(
    report_positional: bool,
    positional: Option<&'a [Value]>,
    typed: &'a [TypedQueryBinding],
) -> Bindings<'a> {
    if report_positional && let Some(values) = positional {
        Bindings::Positional(values)
    } else {
        Bindings::Typed(typed)
    }
}

async fn prepare_compiled_postgres<DB: Database>(
    physical: &mut PhysicalConnection,
    execution_sql: SqlStr,
    sql: &str,
    values: Option<&[Value]>,
    mut arguments: DB::Arguments,
    prepared: bool,
) -> DatabaseResult<(SqlStr, DB::Arguments)> {
    let Some(values) = values else {
        return Ok((execution_sql, arguments));
    };
    let (sql, positional) = physical
        .compile_postgres_arguments(sql, values, prepared)
        .await?;
    *(&mut arguments as &mut dyn Any)
        .downcast_mut::<sqlx::postgres::PgArguments>()
        .expect("已编译的绑定使用 PostgreSQL 驱动") = positional;
    Ok((sqlx::AssertSqlSafe(sql).into_sql_str(), arguments))
}

async fn start_cursor_notification(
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

struct PendingCursorNotification {
    delivery: Option<DatabaseFuture<'static, DatabaseResult<()>>>,
    runtime: tokio::runtime::Handle,
}

impl PendingCursorNotification {
    async fn finish(mut self) -> DatabaseResult<()> {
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
                    tracing::warn!(%error, "类型化游标的查询监听失败");
                }
            });
        }
    }
}
