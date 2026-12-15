use std::fmt::Write as _;

use futures_util::TryStreamExt as _;
use sqlx::{Database, MySql, Postgres, SqlSafeStr, Sqlite};

use crate::database::{
    Bindings, Connection, DatabaseCursor, DatabaseError, DatabaseResult, Db, Row, Transaction,
    TypedConnection, Value,
    bindings::NativePostgresBindings,
    events::{QueryExecution, TypedQueryBinding},
};

use super::{Source, TypedQuery};

mod json;
mod parameter;
mod row;

#[doc(hidden)]
pub use json::__query_json;
pub use json::JsonElement;
#[doc(hidden)]
pub use parameter::__query_enum;
pub use parameter::{QueryParameter, QueryValue};
#[doc(hidden)]
pub use row::__decode_enum;
pub(in crate::database) use row::DriverRow;
pub use row::{ColumnIndex, FromRow, Json, QueryDecode};

const UNSUPPORTED_DRIVER: DatabaseError =
    DatabaseError::UnsupportedOperation("SQL 模板需要 SQLx 驱动");

impl<DB: Database> TypedConnection<DB> {
    #[doc(hidden)]
    #[track_caller]
    pub fn __query_template(&self) -> TypedQuery<'static, DB> {
        self.query("")
    }
}

impl<DB: Database> TypedQuery<'_, DB> {
    fn append_placeholder(&self, sql: &mut String) {
        if DB::NAME == Postgres::NAME {
            write!(sql, "${}", self.bindings.len() + 1).expect("写入字符串不会失败");
        } else {
            sql.push('?');
        }
    }

    #[doc(hidden)]
    pub fn __bind_template<'v, T: sqlx::Encode<'v, DB> + sqlx::Type<DB>>(
        self,
        sql: &mut String,
        value: T,
    ) -> Self {
        self.append_placeholder(sql);
        self.bind(value)
    }

    #[doc(hidden)]
    pub fn __finish_template(mut self, sql: impl SqlSafeStr, empty: bool) -> Self {
        self.sql = sql.into_sql_str();
        if empty && self.arguments.is_ok() {
            self.arguments = Err(sqlx::Error::Encode(
                "SQL 模板的列表或行至少需要一个元素".into(),
            ));
        }
        self
    }
}

impl Connection {
    /// 在此连接上构造由运行时驱动决定参数和结果类型的框架查询。
    #[track_caller]
    pub fn query(&self, sql: impl SqlSafeStr) -> Query<'static> {
        Query::new(Source::Connection(self.clone()), sql)
    }

    #[doc(hidden)]
    #[track_caller]
    pub fn __query_template(&self) -> Query<'static> {
        self.query("")
    }
}

impl Transaction {
    /// 在当前事务上构造由运行时驱动执行的 SQL 查询。
    #[track_caller]
    pub fn query(&mut self, sql: impl SqlSafeStr) -> Query<'_> {
        Query::new(
            Source::Transaction(super::TransactionHandle::Borrowed(self)),
            sql,
        )
    }

    #[doc(hidden)]
    #[track_caller]
    pub fn __query_template(&mut self) -> Query<'_> {
        self.query("")
    }
}

#[doc(hidden)]
#[track_caller]
pub fn __query_default_connection() -> Query<'static> {
    match Db::connection(None) {
        Ok(connection) => connection.query(""),
        Err(error) => Query::failed(error.at_query(std::panic::Location::caller())),
    }
}

/// 在运行时确定驱动的 SQL 查询，使用连接所属的框架事务、读写路由及诊断。
#[derive(Debug)]
#[must_use = "查询在执行方法中才会运行"]
pub struct Query<'a>(QueryState<'a>);

#[derive(Debug)]
enum QueryState<'a> {
    Postgres(TypedQuery<'a, Postgres>),
    NativePostgres(TypedQuery<'a, Postgres>),
    MySql(TypedQuery<'a, MySql>),
    Sqlite(TypedQuery<'a, Sqlite>),
    NativePositional(TypedQuery<'a, Sqlite>),
    Failed(DatabaseError),
}

impl<'a> From<TypedQuery<'a, Postgres>> for Query<'a> {
    fn from(query: TypedQuery<'a, Postgres>) -> Self {
        Self(QueryState::Postgres(query))
    }
}

impl<'a> From<TypedQuery<'a, MySql>> for Query<'a> {
    fn from(query: TypedQuery<'a, MySql>) -> Self {
        Self(QueryState::MySql(query))
    }
}

impl<'a> From<TypedQuery<'a, Sqlite>> for Query<'a> {
    fn from(query: TypedQuery<'a, Sqlite>) -> Self {
        Self(QueryState::Sqlite(query))
    }
}

macro_rules! dispatch {
    ($source:expr, $query:ident => $run:expr, $error:ident => $failure:expr) => {
        match $source {
            QueryState::Postgres($query) | QueryState::NativePostgres($query) => $run,
            QueryState::MySql($query) => $run,
            QueryState::Sqlite($query) | QueryState::NativePositional($query) => $run,
            QueryState::Failed($error) => $failure,
        }
    };
}

impl<'a> Query<'a> {
    pub(in crate::database) fn failed(error: DatabaseError) -> Self {
        Self(QueryState::Failed(error))
    }

    #[track_caller]
    fn new(source: Source<'a>, sql: impl SqlSafeStr) -> Self {
        match source.connection().get_driver_name() {
            "pgsql" if source.connection().uses_native_postgres() => {
                let mut query = TypedQuery::<Postgres>::new(source, sql);
                query.positional = Some(Vec::new());
                Self(QueryState::NativePostgres(query))
            }
            "pgsql" => TypedQuery::<Postgres>::new(source, sql).into(),
            "sqlite" | "mysql" | "mariadb" if source.connection().uses_native_positional() => {
                let mut query = TypedQuery::<Sqlite>::new(source, sql);
                query.positional = Some(Vec::new());
                Self(QueryState::NativePositional(query))
            }
            "mysql" | "mariadb" => TypedQuery::<MySql>::new(source, sql).into(),
            "sqlite" => TypedQuery::<Sqlite>::new(source, sql).into(),
            _ => Self::failed(UNSUPPORTED_DRIVER.at_query(std::panic::Location::caller())),
        }
    }

    #[track_caller]
    pub(in crate::database) fn from_compiled_select(
        source: Source<'a>,
        sql: String,
        values: Vec<Value>,
    ) -> Self {
        let mut query = Self::new(source, sqlx::AssertSqlSafe(sql));
        if !matches!(
            query.0,
            QueryState::Postgres(_)
                | QueryState::NativePostgres(_)
                | QueryState::NativePositional(_)
        ) {
            for value in &values {
                query = query.bind(value);
            }
        }
        dispatch!(&mut query.0, query => {
            query.positional = Some(values);
            query.report_positional = true;
        }, _error => {});
        query
    }

    pub(in crate::database) fn row_mapper<T: FromRow>(
        &self,
    ) -> impl Fn(&Row) -> DatabaseResult<T> + use<T> {
        let connection = dispatch!(
            &self.0,
            query => Some(query.source.connection().clone()),
            _error => None
        );
        move |row| {
            let mut decoded = T::from_row(row)?;
            if let Some(connection) = &connection {
                decoded.__read_from(connection);
            }
            Ok(decoded)
        }
    }

    /// 绑定下一个位置参数，诊断中只记录参数类型。
    pub fn bind<T: QueryParameter>(self, value: T) -> Self {
        self.bind_parameter(value.query_value(), std::any::type_name::<T>(), None)
    }

    /// 绑定下一个位置参数，并在查询诊断中记录该值。
    pub fn bind_visible<T: QueryParameter + std::fmt::Debug>(self, value: T) -> Self {
        self.bind_parameter(
            value.query_value(),
            std::any::type_name::<T>(),
            Some(format!("{value:?}")),
        )
    }

    fn bind_parameter(
        mut self,
        value: QueryValue<'_>,
        type_name: &'static str,
        shown: Option<String>,
    ) -> Self {
        let (driver, precision) = dispatch!(&self.0, query => {
            let connection = query.source.connection();
            (connection.get_driver_name(), connection.time_precision)
        }, _error => ("", None));
        let value = match value {
            QueryValue::Unsigned(Some(value))
                if matches!(driver, "pgsql" | "sqlite") && i64::try_from(value).is_err() =>
            {
                QueryValue::Invalid(parameter::UNSIGNED_OVERFLOW.into())
            }
            value => match precision {
                Some(precision) => value.truncate_time(precision),
                None => value,
            },
        };
        let value = if driver == "sqlite" {
            value.sqlite_temporal()
        } else {
            value
        };
        dispatch!(&mut self.0, query => {
            if query.report_positional {
                if let Some(values) = &query.positional {
                    query.bindings.resize_with(values.len(), || TypedQueryBinding {
                        type_name: std::any::type_name::<Value>(),
                        value: None,
                    });
                }
                query.report_positional = false;
            }
            query.bindings.push(TypedQueryBinding {
                type_name,
                value: shown,
            });
        }, _error => {});
        let native = matches!(self.0, QueryState::NativePostgres(_));
        if let QueryState::NativePositional(query) = &mut self.0 {
            let values = query.positional.as_mut().expect("原生查询持有中立参数");
            let positional = match value {
                QueryValue::Invalid(error) => Err(error),
                QueryValue::Vector(value) => {
                    parameter::encode_mariadb_vector(query.source.connection().is_mariadb(), value)
                        .map(|bytes| bytes.map_or(Value::Null, Value::Bytes))
                }
                QueryValue::Timestamp(value) if matches!(driver, "mysql" | "mariadb") => {
                    QueryValue::DateTime(parameter::mysql_timestamp(value))
                        .into_positional()
                        .map_err(Into::into)
                }
                value => value.into_positional().map_err(Into::into),
            };
            match positional {
                Ok(value) => values.push(value),
                Err(error) if query.arguments.is_ok() => {
                    query.arguments = Err(sqlx::Error::Encode(error));
                }
                Err(_) => {}
            }
            return self;
        }
        if let QueryState::Postgres(query) | QueryState::NativePostgres(query) = &mut self.0
            && let Some(values) = &mut query.positional
        {
            let postgres_type = native.then(|| value.postgres_type()).flatten();
            let positional = match value {
                QueryValue::Invalid(error) => Err(error),
                QueryValue::Vector(value) if native => value
                    .map(parameter::postgres_vector)
                    .transpose()
                    .map(|bytes| bytes.map_or(Value::Null, Value::Bytes)),
                value => value.into_positional().map_err(Into::into),
            };
            match positional {
                Ok(value) => {
                    if native {
                        query.native_postgres_types.resize(values.len(), None);
                        query.native_postgres_types.push(postgres_type);
                    }
                    values.push(value);
                }
                Err(error) if query.arguments.is_ok() => {
                    query.arguments = Err(sqlx::Error::Encode(error));
                }
                Err(_) => {}
            }
            return self;
        }
        parameter::bind(self, value)
    }

    #[doc(hidden)]
    pub fn __bind_template(self, sql: &mut String, value: impl QueryParameter) -> Self {
        dispatch!(&self.0, query => query.append_placeholder(sql), _error => {});
        self.bind(value)
    }

    #[doc(hidden)]
    pub fn __finish_template(self, sql: impl SqlSafeStr, empty: bool) -> Self {
        match self.0 {
            QueryState::NativePositional(query) => Self(QueryState::NativePositional(
                query.__finish_template(sql, empty),
            )),
            QueryState::NativePostgres(query) => Self(QueryState::NativePostgres(
                query.__finish_template(sql, empty),
            )),
            state => {
                dispatch!(state, query => query.__finish_template(sql, empty).into(), error => Self::failed(error))
            }
        }
    }

    pub fn use_write_connection(self) -> Self {
        match self.0 {
            QueryState::NativePositional(query) => {
                Self(QueryState::NativePositional(query.use_write_connection()))
            }
            QueryState::NativePostgres(query) => {
                Self(QueryState::NativePostgres(query.use_write_connection()))
            }
            state => {
                dispatch!(state, query => query.use_write_connection().into(), error => Self::failed(error))
            }
        }
    }

    pub fn retry_on_lost_connection(self) -> Self {
        match self.0 {
            QueryState::NativePositional(query) => Self(QueryState::NativePositional(
                query.retry_on_lost_connection(),
            )),
            QueryState::NativePostgres(query) => {
                Self(QueryState::NativePostgres(query.retry_on_lost_connection()))
            }
            state => {
                dispatch!(state, query => query.retry_on_lost_connection().into(), error => Self::failed(error))
            }
        }
    }

    pub async fn select(self) -> DatabaseResult<Vec<Row>> {
        match self.0 {
            QueryState::NativePositional(query) => query.select_native_positional(false).await,
            QueryState::NativePostgres(query) => query.select_native_postgres(false).await,
            state => {
                dispatch!(state, query => Ok(query.select().await?.into_iter().map(Row::from_driver).collect()), error => Err(error))
            }
        }
    }

    pub(in crate::database) async fn column_names(self) -> DatabaseResult<Vec<String>> {
        match self.0 {
            QueryState::NativePositional(query) => query.column_names_native_positional().await,
            QueryState::NativePostgres(query) => query.column_names_native_postgres().await,
            state => dispatch!(state, query => query.column_names().await, error => Err(error)),
        }
    }

    pub async fn select_one(self) -> DatabaseResult<Option<Row>> {
        match self.0 {
            QueryState::NativePositional(query) => query.select_one_native_positional().await,
            QueryState::NativePostgres(query) => query.select_one_native_postgres().await,
            state => {
                dispatch!(state, query => Ok(query.select_one().await?.map(Row::from_driver)), error => Err(error))
            }
        }
    }

    pub async fn scalar<T: QueryDecode>(self) -> DatabaseResult<Option<T>> {
        self.select_one_as().await
    }

    pub async fn statement(self) -> DatabaseResult<QueryResult> {
        match self.0 {
            QueryState::NativePositional(query) => query.execute_native_positional(false).await,
            QueryState::NativePostgres(query) => query.execute_native_postgres(false).await,
            state => {
                dispatch!(state, query => query.statement().await.map(Into::into), error => Err(error))
            }
        }
    }

    pub async fn unprepared(self) -> DatabaseResult<QueryResult> {
        match self.0 {
            QueryState::NativePositional(query) => query.execute_native_positional(true).await,
            QueryState::NativePostgres(query) => query.execute_native_postgres(true).await,
            state => {
                dispatch!(state, query => query.unprepared().await.map(Into::into), error => Err(error))
            }
        }
    }

    pub async fn insert(self) -> DatabaseResult<QueryResult> {
        match self.0 {
            QueryState::NativePositional(query) => query.execute_native_positional(false).await,
            QueryState::NativePostgres(query) => query.execute_native_postgres(false).await,
            state => {
                dispatch!(state, query => query.insert().await.map(Into::into), error => Err(error))
            }
        }
    }

    /// 在写连接执行插入并读取整数 ID。SQLite 和 PostgreSQL 需要单列 `RETURNING`。
    pub async fn insert_returning_id(self) -> DatabaseResult<Option<i64>> {
        let driver = dispatch!(&self.0, query => query.source.connection().get_driver_name(),
            _error => "");
        if matches!(driver, "mysql" | "mariadb") {
            return self.insert().await?.last_insert_id();
        }
        self.insert_returning()
            .await?
            .map(|row| {
                if row.len() != 1 {
                    return Err(DatabaseError::InvalidScalar);
                }
                row.try_get(0_usize)
            })
            .transpose()
    }

    pub async fn update(self) -> DatabaseResult<u64> {
        match self.0 {
            QueryState::NativePositional(query) => Ok(query
                .execute_native_positional(false)
                .await?
                .rows_affected()),
            QueryState::NativePostgres(query) => {
                Ok(query.execute_native_postgres(false).await?.rows_affected())
            }
            state => dispatch!(state, query => query.update().await, error => Err(error)),
        }
    }

    pub async fn delete(self) -> DatabaseResult<u64> {
        match self.0 {
            QueryState::NativePositional(query) => Ok(query
                .execute_native_positional(false)
                .await?
                .rows_affected()),
            QueryState::NativePostgres(query) => {
                Ok(query.execute_native_postgres(false).await?.rows_affected())
            }
            state => dispatch!(state, query => query.delete().await, error => Err(error)),
        }
    }

    pub async fn select_result_sets(self) -> DatabaseResult<Vec<ResultSet>> {
        if let QueryState::NativePositional(query) = self.0 {
            return query.result_sets_native_positional().await;
        }
        if let QueryState::NativePostgres(query) = self.0 {
            let rows = query.select_native_postgres(false).await?;
            return Ok(vec![ResultSet {
                result: postgres_result(rows.len() as u64),
                rows,
            }]);
        }
        dispatch!(self.0, query => Ok(query.select_result_sets().await?.into_iter().map(|set| ResultSet {
            rows: set.rows.into_iter().map(Row::from_driver).collect(),
            result: set.result.into(),
        }).collect()), error => Err(error))
    }

    pub fn cursor(self) -> DatabaseCursor<'a, Row> {
        match self.0 {
            QueryState::NativePositional(query) => query.cursor_native_positional(),
            QueryState::NativePostgres(query) => query.cursor_native_postgres(),
            state => {
                dispatch!(state, query => Box::pin(query.cursor().map_ok(Row::from_driver)), error => Box::pin(futures_util::stream::once(async { Err(error) })))
            }
        }
    }

    pub fn cursor_as<T: FromRow + Send + 'a>(self) -> DatabaseCursor<'a, T> {
        let map = self.row_mapper::<T>();
        let mut cursor = self.cursor();
        Box::pin(async_stream::try_stream! {
            while let Some(row) = cursor.try_next().await? {
                yield map(&row)?;
            }
        })
    }

    pub async fn each<F, Fut>(self, mut callback: F) -> DatabaseResult<()>
    where
        F: FnMut(Row) -> Fut,
        Fut: Future<Output = DatabaseResult<()>>,
    {
        let mut rows = self.cursor();
        while let Some(row) = rows.try_next().await? {
            callback(row).await?;
        }
        Ok(())
    }

    pub async fn each_as<T, F, Fut>(self, mut callback: F) -> DatabaseResult<()>
    where
        T: FromRow + Send + 'a,
        F: FnMut(T) -> Fut,
        Fut: Future<Output = DatabaseResult<()>>,
    {
        let mut rows = self.cursor_as::<T>();
        while let Some(row) = rows.try_next().await? {
            callback(row).await?;
        }
        Ok(())
    }
}

macro_rules! rows {
    ($(($first:ident, $all:ident, $first_as:ident, $all_as:ident)),+ $(,)?) => {
        impl Query<'_> {
            $(
                pub async fn $first(self) -> DatabaseResult<Option<Row>> {
                    match self.0 {
                        QueryState::NativePositional(query) => Ok(query.select_native_positional(true).await?.into_iter().next()),
                        QueryState::NativePostgres(query) => Ok(query.select_native_postgres(true).await?.into_iter().next()),
                        state => dispatch!(state, query => Ok(query.$first().await?.map(Row::from_driver)), error => Err(error)),
                    }
                }

                pub async fn $all(self) -> DatabaseResult<Vec<Row>> {
                    match self.0 {
                        QueryState::NativePositional(query) => query.select_native_positional(true).await,
                        QueryState::NativePostgres(query) => query.select_native_postgres(true).await,
                        state => dispatch!(state, query => Ok(query.$all().await?.into_iter().map(Row::from_driver).collect()), error => Err(error)),
                    }
                }

                pub async fn $first_as<T: FromRow>(self) -> DatabaseResult<Option<T>> {
                    let map = self.row_mapper::<T>();
                    self.$first().await?.as_ref().map(map).transpose()
                }

                pub async fn $all_as<T: FromRow>(self) -> DatabaseResult<Vec<T>> {
                    let map = self.row_mapper::<T>();
                    self.$all().await?.iter().map(map).collect()
                }
            )+
        }
    };
}

rows!(
    (
        insert_returning,
        insert_returning_all,
        insert_returning_as,
        insert_returning_all_as
    ),
    (
        update_returning,
        update_returning_all,
        update_returning_as,
        update_returning_all_as
    ),
    (
        delete_returning,
        delete_returning_all,
        delete_returning_as,
        delete_returning_all_as
    ),
);

impl Query<'_> {
    pub async fn select_as<T: FromRow>(self) -> DatabaseResult<Vec<T>> {
        let map = self.row_mapper::<T>();
        self.select().await?.iter().map(map).collect()
    }

    pub async fn select_one_as<T: FromRow>(self) -> DatabaseResult<Option<T>> {
        let map = self.row_mapper::<T>();
        self.select_one().await?.as_ref().map(map).transpose()
    }
}

struct NativeParameters {
    values: Vec<Value>,
    types: Vec<Option<tokio_postgres::types::Type>>,
    diagnostics: Vec<TypedQueryBinding>,
    report_positional: bool,
    execution: QueryExecution,
}

impl NativeParameters {
    fn positional_bindings(&self) -> Bindings<'_> {
        if self.report_positional {
            Bindings::Positional(&self.values)
        } else {
            Bindings::NativeSqlite(&self.values, &self.diagnostics)
        }
    }
    fn arguments(&self) -> NativePostgresBindings<'_> {
        NativePostgresBindings::new(&self.values, &self.types, &self.diagnostics)
    }

    fn bindings<'a>(&'a self, arguments: &'a NativePostgresBindings<'a>) -> Bindings<'a> {
        if self.report_positional {
            Bindings::Positional(&self.values)
        } else {
            Bindings::NativePostgres(arguments)
        }
    }
}

impl<'a, DB: Database> TypedQuery<'a, DB> {
    fn into_native_parts(
        self,
        read: bool,
    ) -> DatabaseResult<(Source<'a>, sqlx::SqlStr, NativeParameters, bool)> {
        let joined = matches!(&self.source, Source::Connection(connection)
            if super::transaction::joined(Some(connection)).is_ok_and(|transaction| transaction.is_some()));
        let execution = QueryExecution::new(self.caller, read, joined);
        self.arguments.map_err(|error| {
            let bindings = super::diagnostic_bindings(
                self.report_positional,
                self.positional.as_deref(),
                &self.bindings,
            );
            DatabaseError::driver("bind typed query")(error).with_query(
                self.source.connection(),
                self.sql.as_str(),
                Bindings::Observed(&bindings, &execution),
            )
        })?;
        Ok((
            self.source,
            self.sql,
            NativeParameters {
                values: self.positional.expect("原生查询持有中立参数"),
                types: self.native_postgres_types,
                diagnostics: self.bindings,
                report_positional: self.report_positional,
                execution,
            },
            self.force_writer,
        ))
    }
}

impl<'a> TypedQuery<'a, Sqlite> {
    async fn select_native_positional(self, returning: bool) -> DatabaseResult<Vec<Row>> {
        let (source, sql, parameters, force_writer) = self.into_native_parts(!returning)?;
        let bindings = parameters.positional_bindings();
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let sql = sql.as_str();
        let connection = source.connection().clone();
        match source {
            Source::Connection(connection) if returning => {
                connection.insert_returning(sql, values).await
            }
            Source::Connection(connection) if force_writer => {
                connection.select_from_write_connection(sql, values).await
            }
            Source::Connection(connection) => connection.select(sql, values).await,
            Source::Transaction(mut transaction) if returning => {
                transaction.insert_returning(sql, values).await
            }
            Source::Transaction(mut transaction) => transaction.select(sql, values).await,
        }
        .map_err(|error| error.with_query(&connection, sql, values))
    }

    async fn select_one_native_positional(self) -> DatabaseResult<Option<Row>> {
        let (source, sql, parameters, force_writer) = self.into_native_parts(true)?;
        let bindings = parameters.positional_bindings();
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let connection = source.connection().clone();
        match source {
            Source::Connection(connection) => {
                connection
                    .select_one_with_role(sql.as_str(), values, !force_writer)
                    .await
            }
            Source::Transaction(mut transaction) => {
                transaction.select_one(sql.as_str(), values).await
            }
        }
        .map_err(|error| error.with_query(&connection, sql.as_str(), values))
    }

    async fn column_names_native_positional(self) -> DatabaseResult<Vec<String>> {
        let (source, sql, parameters, force_writer) = self.into_native_parts(true)?;
        let bindings = parameters.positional_bindings();
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let connection = source.connection().clone();
        match source {
            Source::Connection(connection) => {
                connection
                    .positional_projection_names(sql.as_str(), values, !force_writer)
                    .await
            }
            Source::Transaction(mut transaction) => {
                transaction
                    .positional_projection_names(sql.as_str(), values)
                    .await
            }
        }
        .map_err(|error| error.with_query(&connection, sql.as_str(), values))
    }

    async fn execute_native_positional(self, unprepared: bool) -> DatabaseResult<QueryResult> {
        let (source, sql, parameters, _) = self.into_native_parts(false)?;
        let sql = sql.as_str();
        let connection = source.connection().clone();
        let bindings = parameters.positional_bindings();
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let context = |error: DatabaseError| error.with_query(&connection, sql, values);
        if unprepared {
            if !parameters.values.is_empty() {
                return Err(context(DatabaseError::InvalidQuery(
                    "非预备查询不接受绑定参数",
                )));
            }
            match source {
                Source::Connection(connection) => {
                    connection.unprepared_with_bindings(sql, values).await
                }
                Source::Transaction(mut transaction) => {
                    transaction.unprepared_with_bindings(sql, values).await
                }
            }
            .map_err(context)?;
            return Ok(QueryResult::default());
        }
        let result = match source {
            Source::Connection(connection) => connection.positional_query_result(sql, values).await,
            Source::Transaction(mut transaction) => {
                transaction.positional_query_result(sql, values).await
            }
        }
        .map_err(context)?;
        Ok(positional_result(result))
    }

    async fn result_sets_native_positional(self) -> DatabaseResult<Vec<ResultSet>> {
        let (source, sql, parameters, force_writer) = self.into_native_parts(true)?;
        let bindings = parameters.positional_bindings();
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let connection = source.connection().clone();
        let sets = match source {
            Source::Connection(connection) => {
                connection
                    .positional_result_sets(sql.as_str(), values, !force_writer)
                    .await
            }
            Source::Transaction(mut transaction) => {
                transaction
                    .positional_result_sets(sql.as_str(), values)
                    .await
            }
        }
        .map_err(|error| error.with_query(&connection, sql.as_str(), values))?;
        Ok(sets
            .into_iter()
            .map(|(result, rows)| ResultSet {
                result: positional_result(result),
                rows,
            })
            .collect())
    }

    fn cursor_native_positional(self) -> DatabaseCursor<'a, Row> {
        Box::pin(async_stream::try_stream! {
            let (mut source, sql, parameters, force_writer) = self.into_native_parts(true)?;
            let bindings = parameters.positional_bindings();
            let values = Bindings::Observed(&bindings, &parameters.execution);
            let connection = source.connection().clone();
            let mut cursor = match &mut source {
                Source::Connection(connection) => connection.cursor_with_mode(sql.as_str(), values, force_writer),
                Source::Transaction(transaction) => transaction.cursor(sql.as_str(), values),
            };
            while let Some(row) = cursor.try_next().await
                .map_err(|error| error.with_query(&connection, sql.as_str(), values))? {
                yield row;
            }
        })
    }
}

impl<'a> TypedQuery<'a, Postgres> {
    async fn select_native_postgres(self, returning: bool) -> DatabaseResult<Vec<Row>> {
        let (source, sql, parameters, force_writer) = self.into_native_parts(!returning)?;
        let arguments = parameters.arguments();
        let bindings = parameters.bindings(&arguments);
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let sql = sql.as_str();
        let connection = source.connection().clone();
        match source {
            Source::Connection(connection) if returning => {
                connection.insert_returning(sql, values).await
            }
            Source::Connection(connection) if force_writer => {
                connection.select_from_write_connection(sql, values).await
            }
            Source::Connection(connection) => connection.select(sql, values).await,
            Source::Transaction(mut transaction) if returning => {
                transaction.insert_returning(sql, values).await
            }
            Source::Transaction(mut transaction) => transaction.select(sql, values).await,
        }
        .map_err(|error| error.with_query(&connection, sql, values))
    }

    async fn select_one_native_postgres(self) -> DatabaseResult<Option<Row>> {
        let (source, sql, parameters, force_writer) = self.into_native_parts(true)?;
        let arguments = parameters.arguments();
        let bindings = parameters.bindings(&arguments);
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let sql = sql.as_str();
        let connection = source.connection().clone();
        match source {
            Source::Connection(connection) => {
                connection
                    .select_one_with_role(sql, values, !force_writer)
                    .await
            }
            Source::Transaction(mut transaction) => transaction.select_one(sql, values).await,
        }
        .map_err(|error| error.with_query(&connection, sql, values))
    }

    async fn column_names_native_postgres(self) -> DatabaseResult<Vec<String>> {
        let (source, sql, parameters, force_writer) = self.into_native_parts(true)?;
        let arguments = parameters.arguments();
        let bindings = parameters.bindings(&arguments);
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let sql = sql.as_str();
        let connection = source.connection().clone();
        match source {
            Source::Connection(connection) => {
                connection
                    .postgres_projection_names(sql, values, !force_writer)
                    .await
            }
            Source::Transaction(mut transaction) => {
                transaction.postgres_projection_names(sql, values).await
            }
        }
        .map_err(|error| error.with_query(&connection, sql, values))
    }

    async fn execute_native_postgres(self, unprepared: bool) -> DatabaseResult<QueryResult> {
        let (source, sql, parameters, _) = self.into_native_parts(false)?;
        if unprepared && !parameters.values.is_empty() {
            return Err(DatabaseError::InvalidQuery("非预备查询不接受绑定参数")
                .at_query(parameters.execution.info().location));
        }
        let arguments = parameters.arguments();
        let bindings = parameters.bindings(&arguments);
        let values = Bindings::Observed(&bindings, &parameters.execution);
        let sql = sql.as_str();
        let connection = source.connection().clone();
        let context = |error: DatabaseError| error.with_query(&connection, sql, values);
        let affected = match source {
            Source::Connection(connection) if unprepared => {
                connection
                    .unprepared_with_bindings(sql, values)
                    .await
                    .map_err(context)?;
                0
            }
            Source::Transaction(mut transaction) if unprepared => {
                transaction
                    .unprepared_with_bindings(sql, values)
                    .await
                    .map_err(context)?;
                0
            }
            Source::Connection(connection) => connection
                .affecting_statement(sql, values)
                .await
                .map_err(context)?,
            Source::Transaction(mut transaction) => transaction
                .affecting_statement(sql, values)
                .await
                .map_err(context)?,
        };
        Ok(postgres_result(affected))
    }

    fn cursor_native_postgres(self) -> DatabaseCursor<'a, Row> {
        Box::pin(async_stream::try_stream! {
            let (source, sql, parameters, force_writer) = self.into_native_parts(true)?;
            let arguments = parameters.arguments();
            let bindings = parameters.bindings(&arguments);
            let values = Bindings::Observed(&bindings, &parameters.execution);
            let sql = sql.as_str();
            let connection = source.connection().clone();
            let mut source = source;
            let mut cursor = match &mut source {
                Source::Connection(connection) => connection.cursor_with_mode(sql, values, force_writer),
                Source::Transaction(transaction) => transaction.cursor(sql, values),
            };
            while let Some(row) = cursor.try_next().await
                .map_err(|error| error.with_query(&connection, sql, values))? {
                yield row;
            }
        })
    }
}

fn positional_result(result: super::super::connection::StatementResult) -> QueryResult {
    QueryResult {
        rows_affected: result.affected,
        last_insert_id: match result.insert_id {
            Value::Integer(id) => Some(LastInsertId::Signed(id)),
            Value::Unsigned(id) => Some(LastInsertId::Unsigned(id)),
            _ => None,
        },
    }
}

fn postgres_result(rows_affected: u64) -> QueryResult {
    QueryResult {
        rows_affected,
        last_insert_id: None,
    }
}

/// 驱动返回的命令结果。
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct QueryResult {
    rows_affected: u64,
    last_insert_id: Option<LastInsertId>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum LastInsertId {
    Signed(i64),
    Unsigned(u64),
}

impl QueryResult {
    #[must_use]
    pub const fn rows_affected(&self) -> u64 {
        self.rows_affected
    }

    pub fn last_insert_id(&self) -> DatabaseResult<Option<i64>> {
        match self.last_insert_id {
            None => Ok(None),
            Some(LastInsertId::Signed(id)) => Ok(Some(id)),
            Some(LastInsertId::Unsigned(id)) => i64::try_from(id)
                .map(Some)
                .map_err(|_| DatabaseError::InvalidScalar),
        }
    }
}

impl From<sqlx::postgres::PgQueryResult> for QueryResult {
    fn from(result: sqlx::postgres::PgQueryResult) -> Self {
        Self {
            rows_affected: result.rows_affected(),
            last_insert_id: None,
        }
    }
}

impl From<sqlx::mysql::MySqlQueryResult> for QueryResult {
    fn from(result: sqlx::mysql::MySqlQueryResult) -> Self {
        let id = result.last_insert_id();
        Self {
            rows_affected: result.rows_affected(),
            last_insert_id: (id != 0).then_some(LastInsertId::Unsigned(id)),
        }
    }
}

impl From<sqlx::sqlite::SqliteQueryResult> for QueryResult {
    fn from(result: sqlx::sqlite::SqliteQueryResult) -> Self {
        Self {
            rows_affected: result.rows_affected(),
            last_insert_id: Some(LastInsertId::Signed(result.last_insert_rowid())),
        }
    }
}

/// 查询返回的一组行及其命令结果，包括空结果集。
#[derive(Debug)]
#[non_exhaustive]
pub struct ResultSet {
    pub rows: Vec<Row>,
    pub result: QueryResult,
}
