use std::{
    error::Error,
    fmt,
    future::{Future, IntoFuture},
    io,
    panic::Location,
    pin::Pin,
};

use serde::Serialize;
use serde_json::{Map, Value as Json};

use crate::{
    Application,
    database::{DatabaseManager, Value, eloquent::Model, query::Builder},
    support::ProviderResult,
};

use super::TestApp;

type AssertionResult = Result<(), Box<dyn Error + Send + Sync>>;

/// 在应用的测试事务和当前连接配置中查询数据库。
pub trait InteractsWithDatabase {
    /// 在当前测试事务中播种，失败时使测试失败。
    #[track_caller]
    fn seed<S, F>(&self, seeder: S) -> impl Future<Output = ()> + Send + 'static
    where
        S: FnOnce() -> F + Send + 'static,
        F: Future<Output = ProviderResult> + Send + 'static;

    #[track_caller]
    fn assert_database_has(&self, table: &str, columns: impl Serialize) -> DatabaseAssertion;

    #[track_caller]
    fn assert_database_missing(&self, table: &str, columns: impl Serialize) -> DatabaseAssertion;

    #[track_caller]
    fn assert_database_count(&self, table: &str, count: u64) -> DatabaseAssertion;

    #[track_caller]
    fn assert_database_empty(&self, table: &str) -> DatabaseAssertion {
        self.assert_database_count(table, 0)
    }

    #[track_caller]
    fn assert_model_exists(&self, model: &impl Model) -> DatabaseAssertion;

    #[track_caller]
    fn assert_model_missing(&self, model: &impl Model) -> DatabaseAssertion;
}

impl InteractsWithDatabase for Application {
    #[track_caller]
    fn seed<S, F>(&self, seeder: S) -> impl Future<Output = ()> + Send + 'static
    where
        S: FnOnce() -> F + Send + 'static,
        F: Future<Output = ProviderResult> + Send + 'static,
    {
        let app = self.share();
        let caller = Location::caller();
        async move {
            if let Err(error) = app.seed(seeder).await {
                panic!("测试数据库播种失败：{error:#}\n\n调用位置 {caller}");
            }
        }
    }

    #[track_caller]
    fn assert_database_has(&self, table: &str, columns: impl Serialize) -> DatabaseAssertion {
        DatabaseAssertion::new(
            self,
            table,
            Expectation::Columns(columns_map(columns), true),
        )
    }

    #[track_caller]
    fn assert_database_missing(&self, table: &str, columns: impl Serialize) -> DatabaseAssertion {
        DatabaseAssertion::new(
            self,
            table,
            Expectation::Columns(columns_map(columns), false),
        )
    }

    #[track_caller]
    fn assert_database_count(&self, table: &str, count: u64) -> DatabaseAssertion {
        DatabaseAssertion::new(self, table, Expectation::Count(count))
    }

    #[track_caller]
    fn assert_model_exists(&self, model: &impl Model) -> DatabaseAssertion {
        DatabaseAssertion::for_model(self, model, true)
    }

    #[track_caller]
    fn assert_model_missing(&self, model: &impl Model) -> DatabaseAssertion {
        DatabaseAssertion::for_model(self, model, false)
    }
}

/// 等待此对象即执行数据库查询，断言失败时显示调用位置。
#[must_use = "数据库断言需要等待执行"]
pub struct DatabaseAssertion {
    application: Application,
    connection: Option<String>,
    table: String,
    expectation: Expectation,
    caller: &'static Location<'static>,
}

impl fmt::Debug for DatabaseAssertion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DatabaseAssertion")
            .field("connection", &self.connection)
            .field("table", &self.table)
            .field("caller", &self.caller)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
enum Expectation {
    Columns(Map<String, Json>, bool),
    ModelKey([(&'static str, Value); 1], bool),
    Count(u64),
}

impl DatabaseAssertion {
    #[track_caller]
    fn new(application: &Application, table: &str, expectation: Expectation) -> Self {
        let valid_table = table.split_once('.').map_or_else(
            || identifier(table),
            |(schema, table)| identifier(schema) && identifier(table),
        );
        assert!(valid_table, "无效的断言表名 {table:?}");
        Self {
            application: application.share(),
            connection: None,
            table: table.into(),
            expectation,
            caller: Location::caller(),
        }
    }

    #[track_caller]
    fn for_model(application: &Application, model: &impl Model, exists: bool) -> Self {
        let mut assertion = Self::new(
            application,
            model.get_table(),
            Expectation::ModelKey(model_key(model), exists),
        );
        assertion.connection = model.get_connection_name().map(str::to_owned);
        assertion
    }

    /// 在指定名称的连接上执行断言。
    pub fn connection(mut self, name: impl Into<String>) -> Self {
        self.connection = Some(name.into());
        self
    }

    async fn check(self) {
        let manager = self.require(self.application.make::<DatabaseManager>().await);
        let connection = self.require(manager.connection(self.connection.as_deref()));
        let query = connection.table(self.table.as_str()).use_write_connection();
        match &self.expectation {
            Expectation::Count(expected) => {
                let actual = self.require(query.count_column("*").await);
                if actual != *expected {
                    self.fail(format_args!("预期有 {expected} 行，实际有 {actual} 行"));
                }
            }
            Expectation::ModelKey(key, expected) => {
                let found = self.require(matching_rows(query, key).exists().await);
                if found != *expected {
                    self.fail(format_args!("主键 {key:?} 的存在状态应为 {expected}"));
                }
            }
            Expectation::Columns(columns, expected) => {
                self.check_columns(query, connection.get_driver_name(), columns, *expected)
                    .await;
            }
        }
    }

    async fn check_columns(
        &self,
        query: Builder<'static>,
        driver: &str,
        columns: &Map<String, Json>,
        expected: bool,
    ) {
        let grammar = self.require(query.get_grammar());
        let text_type = match driver {
            "mysql" | "mariadb" => "CHAR",
            "sqlsrv" => "NVARCHAR(MAX)",
            _ => "TEXT",
        };
        // 统一驱动的行值表示，以便比较 JSON、布尔值和定点小数。
        let columns_sql = if columns.is_empty() {
            "1".to_owned()
        } else {
            let table = self.require(grammar.table(&self.table));
            columns
                .keys()
                .map(|name| {
                    let column = self.require(grammar.column(name));
                    format!("CAST({table}.{column} AS {text_type})")
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let rows = self.require(query.select_raw(&columns_sql, vec![]).get_rows().await);
        let mut matches = 0;
        let mut nearest = None;
        for row in rows {
            let values = columns
                .keys()
                .enumerate()
                .map(|(index, name)| {
                    (
                        name.as_str(),
                        self.require(row.try_get::<Option<String>>(index)),
                    )
                })
                .collect::<Vec<_>>();
            let score = columns
                .values()
                .zip(&values)
                .filter(|(expected, (_, actual))| matches_column(expected, actual.as_deref()))
                .count();
            if score == columns.len() {
                if expected {
                    return;
                }
                matches += 1;
            }
            if expected && nearest.as_ref().is_none_or(|(prior, _)| score > *prior) {
                nearest = Some((score, values));
            }
        }
        if expected {
            let nearest = nearest.map(|(_, values)| values);
            self.fail(format_args!(
                "未找到匹配 {columns:?} 的行，最接近的行：{nearest:?}"
            ));
        }
        if matches > 0 {
            self.fail(format_args!(
                "预期没有匹配 {columns:?} 的行，实际有 {matches} 行"
            ));
        }
    }

    fn require<T>(&self, result: Result<T, impl fmt::Display>) -> T {
        result.unwrap_or_else(|error| self.fail(format_args!("读取失败：{error}")))
    }

    fn fail(&self, details: fmt::Arguments<'_>) -> ! {
        let connection = self.connection.as_deref().unwrap_or("默认");
        panic!(
            "连接 {connection} 的表 {}：{details}\n\n调用位置 {}",
            self.table, self.caller
        );
    }
}

impl IntoFuture for DatabaseAssertion {
    type Output = ();
    type IntoFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(self.check())
    }
}

#[track_caller]
fn columns_map(columns: impl Serialize) -> Map<String, Json> {
    let value = serde_json::to_value(columns).expect("无法序列化断言数据");
    let Json::Object(columns) = value else {
        panic!("数据库列断言需要一个 JSON 对象");
    };
    for column in columns.keys() {
        assert!(identifier(column), "无效的断言列名 {column:?}");
    }
    columns
}

fn identifier(value: &str) -> bool {
    value.starts_with(|character: char| character.is_ascii_alphabetic() || character == '_')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

fn matches_column(expected: &Json, actual: Option<&str>) -> bool {
    let Some(actual) = actual else {
        return expected.is_null();
    };
    match expected {
        Json::Null => false,
        Json::String(expected) => expected == actual,
        Json::Bool(true) => matches!(actual, "1" | "t" | "true"),
        Json::Bool(false) => matches!(actual, "0" | "f" | "false"),
        Json::Number(expected) => matches!(
            (expected.to_string().parse::<bigdecimal::BigDecimal>(), actual.parse::<bigdecimal::BigDecimal>()),
            (Ok(expected), Ok(actual)) if expected == actual
        ),
        Json::Array(_) | Json::Object(_) => {
            serde_json::from_str::<Json>(actual).is_ok_and(|actual| actual == *expected)
        }
    }
}

impl TestApp {
    /// Expects exactly this many queries from this point until fixture teardown.
    /// With no connection name, all connections of this application count.
    pub async fn expects_database_query_count(
        &mut self,
        expected: u64,
        connection: Option<&str>,
    ) -> AssertionResult {
        let selected = self.database_on(connection).await?;
        let label = connection.unwrap_or_else(|| selected.get_name()).to_owned();
        self.query_counts
            .expect(expected, label, connection.map(|_| selected));
        Ok(())
    }

    /// Asserts that the default connection has a matching row.
    pub async fn assert_database_has(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
    ) -> AssertionResult {
        self.assert_database_has_on(table, columns, None).await
    }

    /// Asserts that the selected connection has a matching row.
    pub async fn assert_database_has_on(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
        connection: Option<&str>,
    ) -> AssertionResult {
        let query = self.matching_rows(table, columns, connection).await?;
        assert!(query.exists().await?, "no matching row in {table}");
        Ok(())
    }

    /// Asserts that the default connection has no matching row.
    pub async fn assert_database_missing(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
    ) -> AssertionResult {
        self.assert_database_missing_on(table, columns, None).await
    }

    /// Asserts that the selected connection has no matching row.
    pub async fn assert_database_missing_on(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
        connection: Option<&str>,
    ) -> AssertionResult {
        let query = self.matching_rows(table, columns, connection).await?;
        assert!(!query.exists().await?, "matching row found in {table}");
        Ok(())
    }

    /// Asserts that the table contains the expected number of rows.
    pub async fn assert_database_count(&mut self, table: &str, expected: u64) -> AssertionResult {
        self.assert_database_count_on(table, expected, None).await
    }

    /// Asserts the row count on a selected connection.
    pub async fn assert_database_count_on(
        &mut self,
        table: &str,
        expected: u64,
        connection: Option<&str>,
    ) -> AssertionResult {
        assert_eq!(
            self.database_on(connection)
                .await?
                .table(table)
                .count_column("*")
                .await?,
            expected,
            "row count for {table}"
        );
        Ok(())
    }

    /// Asserts that the table is empty on the default connection.
    pub async fn assert_database_empty(&mut self, table: &str) -> AssertionResult {
        self.assert_database_empty_on(table, None).await
    }

    /// Asserts that the table is empty on a selected connection.
    pub async fn assert_database_empty_on(
        &mut self,
        table: &str,
        connection: Option<&str>,
    ) -> AssertionResult {
        self.assert_database_count_on(table, 0, connection).await
    }

    /// Asserts that the table has a matching row with a non-null `deleted_at`.
    pub async fn assert_soft_deleted(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
    ) -> AssertionResult {
        self.assert_soft_deleted_on(table, columns, None, "deleted_at")
            .await
    }

    /// Asserts soft deletion with a selected connection and column.
    pub async fn assert_soft_deleted_on(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
        connection: Option<&str>,
        deleted_at: &str,
    ) -> AssertionResult {
        let query = self.matching_rows(table, columns, connection).await?;
        assert!(
            query.where_not_null(deleted_at).exists().await?,
            "no matching soft-deleted row in {table}"
        );
        Ok(())
    }

    /// Asserts that the table has a matching row with a null `deleted_at`.
    pub async fn assert_not_soft_deleted(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
    ) -> AssertionResult {
        self.assert_not_soft_deleted_on(table, columns, None, "deleted_at")
            .await
    }

    /// Asserts that a matching live row exists on a selected connection.
    pub async fn assert_not_soft_deleted_on(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
        connection: Option<&str>,
        deleted_at: &str,
    ) -> AssertionResult {
        let query = self.matching_rows(table, columns, connection).await?;
        assert!(
            query.where_null(deleted_at).exists().await?,
            "no matching row with a null {deleted_at} in {table}"
        );
        Ok(())
    }

    /// Checks a model's primary key in its table, including soft-deleted rows.
    pub async fn assert_model_exists(&mut self, model: &impl Model) -> AssertionResult {
        self.assert_database_has_on(
            model.get_table(),
            &model_key(model),
            model.get_connection_name(),
        )
        .await
    }

    /// Asserts that the model's primary key is absent from its table.
    pub async fn assert_model_missing(&mut self, model: &impl Model) -> AssertionResult {
        self.assert_database_missing_on(
            model.get_table(),
            &model_key(model),
            model.get_connection_name(),
        )
        .await
    }

    /// Checks the model's primary key and configured soft-deletion column.
    pub async fn assert_soft_deleted_model(&mut self, model: &impl Model) -> AssertionResult {
        self.assert_soft_deleted_on(
            model.get_table(),
            &model_key(model),
            model.get_connection_name(),
            model_deleted_at(model)?,
        )
        .await
    }

    /// Asserts that the model has a matching live row in its table.
    pub async fn assert_not_soft_deleted_model(&mut self, model: &impl Model) -> AssertionResult {
        self.assert_not_soft_deleted_on(
            model.get_table(),
            &model_key(model),
            model.get_connection_name(),
            model_deleted_at(model)?,
        )
        .await
    }

    async fn matching_rows(
        &mut self,
        table: &str,
        columns: &[(&str, Value)],
        connection: Option<&str>,
    ) -> Result<Builder<'static>, Box<dyn Error + Send + Sync>> {
        let query = self.database_on(connection).await?.table(table);
        Ok(matching_rows(query, columns))
    }
}

fn matching_rows<'a>(query: Builder<'a>, columns: &[(&str, Value)]) -> Builder<'a> {
    columns.iter().fold(query, |query, (column, value)| {
        query.where_null_safe_equals(column, value.clone())
    })
}

fn model_key(model: &impl Model) -> [(&'static str, Value); 1] {
    [(
        model.get_key_name(),
        model.get_key().cloned().unwrap_or(Value::Null),
    )]
}

fn model_deleted_at<M: Model>(model: &M) -> io::Result<&'static str> {
    M::metadata().deleted_at_column().ok_or_else(|| {
        io::Error::other(format!(
            "model table {} has no soft-deletion column",
            model.get_table()
        ))
    })
}
