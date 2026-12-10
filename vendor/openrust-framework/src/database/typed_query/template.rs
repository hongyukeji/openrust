use std::fmt::Write as _;

use futures_util::TryStreamExt as _;
use sqlx::{Database, MySql, Postgres, SqlSafeStr, Sqlite};

use crate::database::{
    Connection, DatabaseCursor, DatabaseError, DatabaseResult, Db, Row, Transaction,
    TypedConnection, Value, events::TypedQueryBinding,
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
        Query::new(Source::Transaction(self), sql)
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
        Err(error) => Query::failed(error),
    }
}

/// 在运行时确定驱动的 SQL 查询，使用连接所属的框架事务、读写路由及诊断。
#[derive(Debug)]
#[must_use = "查询在执行方法中才会运行"]
pub struct Query<'a>(QueryState<'a>);

#[derive(Debug)]
enum QueryState<'a> {
    Postgres(TypedQuery<'a, Postgres>),
    MySql(TypedQuery<'a, MySql>),
    Sqlite(TypedQuery<'a, Sqlite>),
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
            QueryState::Postgres($query) => $run,
            QueryState::MySql($query) => $run,
            QueryState::Sqlite($query) => $run,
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
            "pgsql" => TypedQuery::<Postgres>::new(source, sql).into(),
            "mysql" | "mariadb" => TypedQuery::<MySql>::new(source, sql).into(),
            "sqlite" => TypedQuery::<Sqlite>::new(source, sql).into(),
            _ => Self::failed(UNSUPPORTED_DRIVER),
        }
    }

    #[track_caller]
    pub(in crate::database) fn from_compiled_select(
        source: Source<'a>,
        sql: String,
        values: Vec<Value>,
    ) -> Self {
        let mut query = Self::new(source, sqlx::AssertSqlSafe(sql));
        if !matches!(query.0, QueryState::Postgres(_)) {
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
    pub fn bind(self, value: impl QueryParameter) -> Self {
        self.bind_parameter(value.query_value(), false)
    }

    /// 绑定下一个位置参数，并在查询诊断中记录该值。
    pub fn bind_visible(self, value: impl QueryParameter) -> Self {
        self.bind_parameter(value.query_value(), true)
    }

    fn bind_parameter(mut self, value: QueryValue<'_>, visible: bool) -> Self {
        if let QueryState::Postgres(query) = &mut self.0
            && let Some(values) = &mut query.positional
        {
            if query.report_positional {
                query
                    .bindings
                    .extend(values.iter().map(|_| TypedQueryBinding {
                        type_name: std::any::type_name::<Value>(),
                        value: None,
                    }));
                query.report_positional = false;
            }
            match value.into_positional() {
                Ok(value) => {
                    query.bindings.push(TypedQueryBinding {
                        type_name: std::any::type_name::<Value>(),
                        value: visible.then(|| format!("{value:?}")),
                    });
                    values.push(value);
                }
                Err(error) if query.arguments.is_ok() => {
                    query.arguments = Err(sqlx::Error::Encode(Box::new(error)));
                }
                Err(_) => {}
            }
            return self;
        }
        dispatch!(&mut self.0, query => query.report_positional = false, _error => {});
        parameter::bind(self, value, visible)
    }

    #[doc(hidden)]
    pub fn __bind_template(self, sql: &mut String, value: impl QueryParameter) -> Self {
        dispatch!(&self.0, query => query.append_placeholder(sql), _error => {});
        self.bind(value)
    }

    #[doc(hidden)]
    pub fn __finish_template(self, sql: impl SqlSafeStr, empty: bool) -> Self {
        dispatch!(self.0, query => query.__finish_template(sql, empty).into(), error => Self::failed(error))
    }

    pub fn use_write_connection(self) -> Self {
        dispatch!(self.0, query => query.use_write_connection().into(), error => Self::failed(error))
    }

    pub fn retry_on_lost_connection(self) -> Self {
        dispatch!(self.0, query => query.retry_on_lost_connection().into(), error => Self::failed(error))
    }

    pub async fn select(self) -> DatabaseResult<Vec<Row>> {
        dispatch!(self.0, query => Ok(query.select().await?.into_iter().map(Row::from_driver).collect()), error => Err(error))
    }

    pub(in crate::database) async fn column_names(self) -> DatabaseResult<Vec<String>> {
        dispatch!(self.0, query => query.column_names().await, error => Err(error))
    }

    pub async fn select_one(self) -> DatabaseResult<Option<Row>> {
        dispatch!(self.0, query => Ok(query.select_one().await?.map(Row::from_driver)), error => Err(error))
    }

    pub async fn scalar<T: QueryDecode>(self) -> DatabaseResult<Option<T>> {
        self.select_one_as().await
    }

    pub async fn statement(self) -> DatabaseResult<QueryResult> {
        dispatch!(self.0, query => query.statement().await.map(Into::into), error => Err(error))
    }

    pub async fn unprepared(self) -> DatabaseResult<QueryResult> {
        dispatch!(self.0, query => query.unprepared().await.map(Into::into), error => Err(error))
    }

    pub async fn insert(self) -> DatabaseResult<QueryResult> {
        dispatch!(self.0, query => query.insert().await.map(Into::into), error => Err(error))
    }

    pub async fn insert_returning_id(self) -> DatabaseResult<Option<i64>> {
        dispatch!(self.0, query => query.insert_returning_id().await, error => Err(error))
    }

    pub async fn update(self) -> DatabaseResult<u64> {
        dispatch!(self.0, query => query.update().await, error => Err(error))
    }

    pub async fn delete(self) -> DatabaseResult<u64> {
        dispatch!(self.0, query => query.delete().await, error => Err(error))
    }

    pub async fn select_result_sets(self) -> DatabaseResult<Vec<ResultSet>> {
        dispatch!(self.0, query => Ok(query.select_result_sets().await?.into_iter().map(|set| ResultSet {
            rows: set.rows.into_iter().map(Row::from_driver).collect(),
            result: set.result.into(),
        }).collect()), error => Err(error))
    }

    pub fn cursor(self) -> DatabaseCursor<'a, Row> {
        dispatch!(self.0, query => Box::pin(query.cursor().map_ok(Row::from_driver)), error => Box::pin(futures_util::stream::once(async { Err(error) })))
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
                    dispatch!(self.0, query => Ok(query.$first().await?.map(Row::from_driver)), error => Err(error))
                }

                pub async fn $all(self) -> DatabaseResult<Vec<Row>> {
                    dispatch!(self.0, query => Ok(query.$all().await?.into_iter().map(Row::from_driver).collect()), error => Err(error))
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
