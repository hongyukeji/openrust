use std::fmt::Write as _;

use futures_util::TryStreamExt as _;
use sqlx::{Database, MySql, Postgres, SqlSafeStr, Sqlite};

use crate::database::{
    Connection, DatabaseCursor, DatabaseError, DatabaseResult, Db, Transaction, TypedConnection,
    Value, events::TypedQueryBinding,
};

use super::{Source, TypedQuery, TypedQueryBackend};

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
pub use row::{AnyRow, FromRow, Json, QueryColumn, QueryDecode};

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
    pub fn query(&self, sql: impl SqlSafeStr) -> AnyQuery<'static> {
        AnyQuery::new(Source::Connection(self.clone()), sql)
    }

    #[doc(hidden)]
    #[track_caller]
    pub fn __query_template(&self) -> AnyQuery<'static> {
        self.query("")
    }
}

impl Transaction {
    #[doc(hidden)]
    #[track_caller]
    pub fn __query_template(&mut self) -> AnyQuery<'_> {
        AnyQuery::new(Source::Transaction(self), "")
    }
}

#[doc(hidden)]
#[track_caller]
pub fn __query_default_connection() -> AnyQuery<'static> {
    match Db::connection(None) {
        Ok(connection) => connection.query(""),
        Err(error) => AnyQuery::Failed(error),
    }
}

/// 在运行时确定驱动的 SQL 查询，使用连接所属的框架事务、读写路由及诊断。
#[derive(Debug)]
#[must_use = "查询在执行方法中才会运行"]
#[non_exhaustive]
pub enum AnyQuery<'a> {
    Postgres(TypedQuery<'a, Postgres>),
    MySql(TypedQuery<'a, MySql>),
    Sqlite(TypedQuery<'a, Sqlite>),
    #[doc(hidden)]
    Failed(DatabaseError),
}

macro_rules! from_driver_variants {
    ($target:ty; $($variant:ident($value:ty)),+ $(,)?) => {
        $(impl From<$value> for $target {
            fn from(value: $value) -> Self {
                Self::$variant(value)
            }
        })+
    };
}

impl<'a> From<TypedQuery<'a, Postgres>> for AnyQuery<'a> {
    fn from(query: TypedQuery<'a, Postgres>) -> Self {
        Self::Postgres(query)
    }
}

impl<'a> From<TypedQuery<'a, MySql>> for AnyQuery<'a> {
    fn from(query: TypedQuery<'a, MySql>) -> Self {
        Self::MySql(query)
    }
}

impl<'a> From<TypedQuery<'a, Sqlite>> for AnyQuery<'a> {
    fn from(query: TypedQuery<'a, Sqlite>) -> Self {
        Self::Sqlite(query)
    }
}

macro_rules! dispatch {
    ($source:expr, $query:ident => $run:expr, $error:ident => $failure:expr) => {
        match $source {
            AnyQuery::Postgres($query) => $run,
            AnyQuery::MySql($query) => $run,
            AnyQuery::Sqlite($query) => $run,
            AnyQuery::Failed($error) => $failure,
        }
    };
}

impl<'a> AnyQuery<'a> {
    #[track_caller]
    fn new(source: Source<'a>, sql: impl SqlSafeStr) -> Self {
        match source.connection().get_driver_name() {
            "pgsql" => Self::Postgres(TypedQuery::new(source, sql)),
            "mysql" | "mariadb" => Self::MySql(TypedQuery::new(source, sql)),
            "sqlite" => Self::Sqlite(TypedQuery::new(source, sql)),
            _ => Self::Failed(UNSUPPORTED_DRIVER),
        }
    }

    #[track_caller]
    pub(in crate::database) fn from_compiled_select(
        source: Source<'a>,
        sql: String,
        values: Vec<Value>,
    ) -> Self {
        let mut query = Self::new(source, sqlx::AssertSqlSafe(sql));
        if !matches!(query, Self::Postgres(_)) {
            for value in &values {
                query = query.bind(value);
            }
        }
        dispatch!(&mut query, query => {
            query.positional = Some(values);
            query.report_positional = true;
        }, _error => {});
        query
    }

    pub(in crate::database) fn row_mapper<T: FromRow>(
        &self,
    ) -> impl Fn(&AnyRow) -> DatabaseResult<T> + use<T> {
        let connection = dispatch!(
            self,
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
        if let Self::Postgres(query) = &mut self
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
        dispatch!(&mut self, query => query.report_positional = false, _error => {});
        parameter::bind(self, value, visible)
    }

    #[doc(hidden)]
    pub fn __bind_template(self, sql: &mut String, value: impl QueryParameter) -> Self {
        dispatch!(&self, query => query.append_placeholder(sql), _error => {});
        self.bind(value)
    }

    #[doc(hidden)]
    pub fn __finish_template(self, sql: impl SqlSafeStr, empty: bool) -> Self {
        dispatch!(self, query => query.__finish_template(sql, empty).into(), error => Self::Failed(error))
    }

    pub fn use_write_connection(self) -> Self {
        dispatch!(self, query => query.use_write_connection().into(), error => Self::Failed(error))
    }

    pub fn retry_on_lost_connection(self) -> Self {
        dispatch!(self, query => query.retry_on_lost_connection().into(), error => Self::Failed(error))
    }

    pub async fn select(self) -> DatabaseResult<Vec<AnyRow>> {
        dispatch!(self, query => Ok(query.select().await?.into_iter().map(AnyRow::from).collect()), error => Err(error))
    }

    pub(in crate::database) async fn column_names(self) -> DatabaseResult<Vec<String>> {
        dispatch!(self, query => query.column_names().await, error => Err(error))
    }

    pub async fn select_one(self) -> DatabaseResult<Option<AnyRow>> {
        dispatch!(self, query => Ok(query.select_one().await?.map(AnyRow::from)), error => Err(error))
    }

    pub async fn scalar<T: QueryDecode>(self) -> DatabaseResult<Option<T>> {
        self.select_one_as().await
    }

    pub async fn statement(self) -> DatabaseResult<AnyQueryResult> {
        dispatch!(self, query => query.statement().await.map(Into::into), error => Err(error))
    }

    pub async fn unprepared(self) -> DatabaseResult<AnyQueryResult> {
        dispatch!(self, query => query.unprepared().await.map(Into::into), error => Err(error))
    }

    pub async fn insert(self) -> DatabaseResult<AnyQueryResult> {
        dispatch!(self, query => query.insert().await.map(Into::into), error => Err(error))
    }

    pub async fn insert_returning_id(self) -> DatabaseResult<Option<i64>> {
        dispatch!(self, query => query.insert_returning_id().await, error => Err(error))
    }

    pub async fn update(self) -> DatabaseResult<u64> {
        dispatch!(self, query => query.update().await, error => Err(error))
    }

    pub async fn delete(self) -> DatabaseResult<u64> {
        dispatch!(self, query => query.delete().await, error => Err(error))
    }

    pub async fn select_result_sets(self) -> DatabaseResult<Vec<AnyResultSet>> {
        dispatch!(self, query => Ok(query.select_result_sets().await?.into_iter().map(|set| AnyResultSet {
            rows: set.rows.into_iter().map(Into::into).collect(),
            result: set.result.into(),
        }).collect()), error => Err(error))
    }

    pub fn cursor(self) -> DatabaseCursor<'a, AnyRow> {
        dispatch!(self, query => Box::pin(query.cursor().map_ok(AnyRow::from)), error => Box::pin(futures_util::stream::once(async { Err(error) })))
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
        F: FnMut(AnyRow) -> Fut,
        Fut: Future<Output = DatabaseResult<()>>,
    {
        let mut rows = self.cursor();
        while let Some(row) = rows.try_next().await? {
            callback(row).await?;
        }
        Ok(())
    }
}

macro_rules! rows {
    ($(($first:ident, $all:ident, $first_as:ident, $all_as:ident)),+ $(,)?) => {
        impl AnyQuery<'_> {
            $(
                pub async fn $first(self) -> DatabaseResult<Option<AnyRow>> {
                    dispatch!(self, query => Ok(query.$first().await?.map(AnyRow::from)), error => Err(error))
                }

                pub async fn $all(self) -> DatabaseResult<Vec<AnyRow>> {
                    dispatch!(self, query => Ok(query.$all().await?.into_iter().map(AnyRow::from).collect()), error => Err(error))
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

impl AnyQuery<'_> {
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
#[derive(Debug)]
#[non_exhaustive]
pub enum AnyQueryResult {
    Postgres(sqlx::postgres::PgQueryResult),
    MySql(sqlx::mysql::MySqlQueryResult),
    Sqlite(sqlx::sqlite::SqliteQueryResult),
}

from_driver_variants!(AnyQueryResult;
    Postgres(sqlx::postgres::PgQueryResult),
    MySql(sqlx::mysql::MySqlQueryResult),
    Sqlite(sqlx::sqlite::SqliteQueryResult),
);

impl AnyQueryResult {
    pub fn rows_affected(&self) -> u64 {
        match self {
            Self::Postgres(result) => result.rows_affected(),
            Self::MySql(result) => result.rows_affected(),
            Self::Sqlite(result) => result.rows_affected(),
        }
    }

    pub fn last_insert_id(&self) -> DatabaseResult<Option<i64>> {
        match self {
            Self::Postgres(_) => Ok(None),
            Self::MySql(result) => MySql::last_insert_id(result),
            Self::Sqlite(result) => Ok(Some(result.last_insert_rowid())),
        }
    }
}

/// 查询返回的一组行及其命令结果，包括空结果集。
#[derive(Debug)]
#[non_exhaustive]
pub struct AnyResultSet {
    pub rows: Vec<AnyRow>,
    pub result: AnyQueryResult,
}
