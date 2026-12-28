use std::future::Future;

use crate::{container::ServiceKey, support::facades::Facade};

use super::{
    Bindings, Connection, DatabaseError, DatabaseFuture, DatabaseManager, DatabaseResult,
    QueryInfo, QueryLogEntry, RawQueryLogEntry, Row, Transaction, Value,
};

/// Executes queries on the current application's database connections.
pub struct Db;

/// 可在合并后保留查询类型的构造器。
pub trait UnionQuery: Sized {
    #[doc(hidden)]
    fn combine(queries: impl IntoIterator<Item = Self>, all: bool) -> DatabaseResult<Self>;
}

/// 创建延迟解析默认连接的表查询。
pub fn table(source: impl Into<super::query::Source>) -> super::query::Builder<'static> {
    super::query::Builder::on_default(source)
}

#[doc(hidden)]
pub trait DeferredUnionQuery: UnionQuery {
    fn failed_union(error: DatabaseError) -> Self;
}

/// 合并查询并去重。构造错误在预览或执行时返回。
pub fn union<Q: DeferredUnionQuery>(queries: impl IntoIterator<Item = Q>) -> Q {
    Q::combine(queries, false).unwrap_or_else(Q::failed_union)
}

/// 合并查询并保留重复行。
pub fn union_all<Q: DeferredUnionQuery>(queries: impl IntoIterator<Item = Q>) -> Q {
    Q::combine(queries, true).unwrap_or_else(Q::failed_union)
}

impl UnionQuery for super::query::Builder<'static> {
    fn combine(queries: impl IntoIterator<Item = Self>, all: bool) -> DatabaseResult<Self> {
        let mut queries = queries.into_iter();
        let first = queries
            .next()
            .ok_or(DatabaseError::InvalidQuery("UNION 至少需要一个查询"))?;
        let alias = first.source_qualifier().unwrap_or("union_rows");
        let alias = alias.rsplit('.').next().unwrap_or(alias).to_owned();
        first.combine_union(queries.map(Ok), &alias, all)
    }
}

impl Facade for Db {
    type Service = DatabaseManager;

    fn get_facade_accessor() -> ServiceKey {
        "db".into()
    }
}

macro_rules! statements {
    ($($method:ident -> $result:ty;)+) => {
        $(#[track_caller]
        pub fn $method<'a>(sql: &str, bindings: impl Into<Bindings<'a>>) -> impl Future<Output = DatabaseResult<$result>> {
            super::events::with_forwarded_query_caller(std::panic::Location::caller(), async move {
                Self::connection(None)?.$method(sql, bindings).await
            })
        })+
    };
}

impl Db {
    /// 将当前调用位置作为此 Future 内查询的备选来源。
    #[track_caller]
    pub fn with_caller<F: Future>(future: F) -> impl Future<Output = F::Output> {
        super::events::with_query_caller(std::panic::Location::caller(), future)
    }

    /// 创建查询，在预览或执行时解析当前应用的默认连接。
    pub fn table(
        source: impl Into<super::query::Source>,
    ) -> DatabaseResult<super::query::Builder<'static>> {
        Ok(table(source))
    }

    /// 捕获表查询或模型查询作为具名来源。
    pub fn sub(
        query: impl super::query::IntoDerivedSource,
        alias: impl Into<String>,
    ) -> super::query::Source {
        super::query::sub(query, alias)
    }

    /// 合并表查询或同一模型的查询，并去重。后续条件应用于合并结果。
    pub fn union<Q: UnionQuery>(queries: impl IntoIterator<Item = Q>) -> DatabaseResult<Q> {
        Q::combine(queries, false)
    }

    /// 合并表查询或同一模型的查询，保留重复记录。
    pub fn union_all<Q: UnionQuery>(queries: impl IntoIterator<Item = Q>) -> DatabaseResult<Q> {
        Q::combine(queries, true)
    }

    pub fn raw(sql: impl Into<String>) -> super::query::Expression {
        super::query::Expression::new(sql)
    }

    /// 将一个数据库值或查询用作表达式。
    pub fn expr(value: impl super::query::IntoExpr) -> super::query::Expr {
        super::query::expr(value)
    }

    /// 构造单精度向量表达式。
    pub fn vector(embedding: &[f32]) -> super::query::Expr {
        super::query::vector(embedding)
    }

    /// 引用 upsert 冲突时尝试插入的行中的列。
    pub fn excluded(column: impl Into<String>) -> super::query::Expr {
        super::query::excluded(column)
    }

    /// 创建全文检索条件和相关度排序表达式。
    pub fn search(
        columns: impl IntoIterator<Item: Into<super::query::Column>>,
        terms: impl Into<String>,
    ) -> super::query::Search {
        super::query::search(columns, terms)
    }

    /// 创建子查询的存在条件。
    pub fn exists(query: impl super::query::IntoExists) -> super::query::Condition {
        super::query::exists(query)
    }

    /// 创建任一条件成立的谓词。
    pub fn any(
        conditions: impl IntoIterator<Item: super::query::IntoCondition>,
    ) -> super::query::Condition {
        super::query::any(conditions)
    }

    /// 创建全部条件成立的谓词。
    pub fn all(
        conditions: impl IntoIterator<Item: super::query::IntoCondition>,
    ) -> super::query::Condition {
        super::query::all(conditions)
    }

    pub fn connection(name: Option<&str>) -> DatabaseResult<Connection> {
        Self::get_facade_root()?.connection(name)
    }

    /// 返回当前应用作用域内的默认数据库连接。
    pub fn default_connection() -> DatabaseResult<Connection> {
        Self::connection(None)
    }

    /// 返回当前执行作用域中应用的默认连接名称。
    pub fn default_connection_name() -> DatabaseResult<String> {
        Self::get_facade_root()?.get_default_connection()
    }

    /// 为此 Future 及其框架任务选择默认连接。
    pub async fn using_connection<T>(
        name: impl Into<String>,
        future: impl Future<Output = DatabaseResult<T>>,
    ) -> DatabaseResult<T> {
        Self::get_facade_root()?
            .using_connection(name, future)
            .await
    }

    /// Controls destructive database Artisan commands for the current application.
    pub fn prohibit_destructive_commands(prohibit: bool) -> DatabaseResult<()> {
        Self::get_facade_root()?.set_destructive_commands_prohibited(prohibit);
        Ok(())
    }

    /// Returns the configured prefix of the current application's default connection.
    pub fn get_table_prefix() -> DatabaseResult<String> {
        Ok(Self::connection(None)?.get_table_prefix().to_owned())
    }

    pub fn disconnect(name: Option<&str>) -> DatabaseResult<()> {
        Self::get_facade_root()?.disconnect(name)
    }

    pub fn purge(name: Option<&str>) -> DatabaseResult<()> {
        Self::get_facade_root()?.purge(name)
    }

    pub async fn reconnect(name: Option<&str>) -> DatabaseResult<Connection> {
        Self::get_facade_root()?.reconnect(name).await
    }

    pub fn listen(
        listener: std::sync::Arc<dyn crate::contracts::events::Listener>,
    ) -> DatabaseResult<()> {
        Self::connection(None)?.listen_event(listener)
    }

    pub fn when_querying_for_longer_than(
        threshold: std::time::Duration,
        listener: std::sync::Arc<dyn crate::contracts::events::Listener>,
    ) -> DatabaseResult<()> {
        Self::connection(None)?.when_querying_for_longer_than(threshold, listener)
    }

    pub fn enable_query_log() -> DatabaseResult<()> {
        Self::connection(None)?.enable_query_log();
        Ok(())
    }

    pub fn disable_query_log() -> DatabaseResult<()> {
        Self::connection(None)?.disable_query_log();
        Ok(())
    }

    pub fn logging() -> DatabaseResult<bool> {
        Ok(Self::connection(None)?.logging())
    }

    pub fn flush_query_log() -> DatabaseResult<()> {
        Self::connection(None)?.flush_query_log();
        Ok(())
    }

    pub fn get_query_log() -> DatabaseResult<Vec<QueryLogEntry>> {
        Ok(Self::connection(None)?.get_query_log())
    }

    pub fn get_raw_query_log() -> DatabaseResult<Vec<RawQueryLogEntry>> {
        Self::connection(None)?.get_raw_query_log()
    }

    #[track_caller]
    pub fn select_from_write_connection<'a>(
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
    ) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        super::events::with_forwarded_query_caller(std::panic::Location::caller(), async move {
            Self::connection(None)?
                .select_from_write_connection(sql, bindings)
                .await
        })
    }

    #[track_caller]
    pub fn select_result_sets<'a>(
        sql: &str,
        bindings: impl Into<Bindings<'a>>,
        use_read: bool,
    ) -> impl Future<Output = DatabaseResult<Vec<Vec<Row>>>> {
        super::events::with_forwarded_query_caller(std::panic::Location::caller(), async move {
            Self::connection(None)?
                .select_result_sets(sql, bindings, use_read)
                .await
        })
    }

    pub async fn pretend(
        callback: impl for<'a> FnOnce(&'a Connection) -> DatabaseFuture<'a, DatabaseResult<()>> + Send,
    ) -> DatabaseResult<Vec<QueryLogEntry>> {
        Self::connection(None)?.pretend(callback).await
    }

    pub async fn without_pretending<T>(
        callback: impl Future<Output = DatabaseResult<T>>,
    ) -> DatabaseResult<T> {
        Self::connection(None)?.without_pretending(callback).await
    }

    pub fn pretending() -> DatabaseResult<bool> {
        Ok(Self::connection(None)?.pretending())
    }

    /// 在当前应用的所有数据库连接上注册查询前回调。
    pub fn before_executing(
        callback: impl Fn(&QueryInfo) -> DatabaseResult<()> + Send + Sync + 'static,
    ) -> DatabaseResult<()> {
        Self::get_facade_root()?.before_executing(callback);
        Ok(())
    }

    /// 在默认连接上注册可访问活动事务的查询前回调。
    pub fn before_executing_with_transaction(
        callback: impl for<'a> Fn(
            &'a str,
            Bindings<'a>,
            &'a Connection,
            Option<&'a mut Transaction>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + Sync
        + 'static,
    ) -> DatabaseResult<()> {
        Self::connection(None)?.before_executing_with_transaction(callback);
        Ok(())
    }

    pub fn before_starting_transaction(
        callback: impl for<'a> Fn(
            &'a Connection,
            Option<&'a mut Transaction>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + Sync
        + 'static,
    ) -> DatabaseResult<()> {
        Self::connection(None)?.before_starting_transaction_with_context(callback);
        Ok(())
    }

    pub async fn begin_transaction() -> DatabaseResult<Transaction> {
        Self::connection(None)?.begin_transaction().await
    }

    /// 在当前事务提交后运行回调。没有活动事务时立即运行。
    pub async fn after_commit<F, Work>(callback: F) -> DatabaseResult<()>
    where
        F: FnOnce() -> Work + Send + 'static,
        Work: Future<Output = DatabaseResult<()>> + Send + 'static,
    {
        Self::after_commit_on(None, callback).await
    }

    pub fn has_active_transaction() -> DatabaseResult<bool> {
        Ok(super::transaction::joined(None)?.is_some())
    }

    pub(crate) fn defer_after_commit<F>(callback: F) -> DatabaseResult<Option<F>>
    where
        F: FnOnce() -> DatabaseFuture<'static, DatabaseResult<()>> + Send + 'static,
    {
        match super::transaction::joined(None)? {
            Some(transaction) => {
                transaction.after_commit_boxed(callback)?;
                Ok(None)
            }
            None => Ok(Some(callback)),
        }
    }

    pub(crate) async fn after_commit_on<F, Work>(
        connection: Option<&Connection>,
        callback: F,
    ) -> DatabaseResult<()>
    where
        F: FnOnce() -> Work + Send + 'static,
        Work: Future<Output = DatabaseResult<()>> + Send + 'static,
    {
        match super::transaction::joined(connection)? {
            Some(transaction) => transaction.after_commit(callback).await,
            None => callback().await,
        }
    }

    #[track_caller]
    pub fn transaction<T>(
        callback: impl for<'a> FnMut(&'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<T>>
        + Send,
        attempts: u32,
    ) -> impl Future<Output = DatabaseResult<T>>
    where
        T: Send,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            Self::connection(None)?
                .transaction_boxed(callback, attempts)
                .await
        })
    }

    statements! {
        select -> Vec<Row>;
        select_one -> Option<Row>;
        scalar -> Value;
        insert -> bool;
        update -> u64;
        delete -> u64;
        statement -> bool;
        affecting_statement -> u64;
    }

    #[track_caller]
    pub fn unprepared(sql: &str) -> impl Future<Output = DatabaseResult<bool>> {
        super::events::with_forwarded_query_caller(std::panic::Location::caller(), async move {
            Self::connection(None)?.unprepared(sql).await
        })
    }
}
