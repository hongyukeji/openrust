use std::{fmt::Write as _, sync::Arc};

use futures_util::{StreamExt as _, TryStreamExt as _};

use crate::database::{
    Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult, Db, FromRow, Query,
    Row, Transaction, Value, transaction::query_connection_override,
};
use crate::support::Collection;

use super::{
    Conditions, Expression, IntoSelections, QueryLock,
    conditions::{date_methods, predicate_methods},
    grammars::{DatePart, Grammar, IndexHintKind, TemporalValue},
};

pub(super) mod bindings;
mod chunks;
pub(in crate::database) mod dates;
pub(in crate::database) mod pagination;
mod row_count;
mod scalar_reads;
mod subqueries;
mod vectors;
mod writes;

pub use writes::{InsertInput, IntoRows, IntoUpdates, IntoUpsertRows, UpsertRows};

pub use bindings::{BindingValues, QueryProperty};
pub(in crate::database) use chunks::{
    ChunkKey, collection_chunk_index, flatten_batches, map_chunk_rows, visit_batches,
};
pub use subqueries::{IntoDerivedSource, Source, sub};
use subqueries::{Join, SourceKind};
pub(super) use subqueries::{SubqueryPredicate, Subselect};

type ScalarSnapshot = (Builder<'static>, Option<(Transaction, Option<Arc<str>>)>);

enum Executor<'connection> {
    Connection(Connection),
    Transaction(&'connection mut Transaction, Option<Arc<str>>),
    Deferred(DeferredConnection),
    // true 表示作为子查询时沿用外层连接，单独预览时仍可解析自身目标。
    Detached(QueryTarget, bool),
}

#[derive(Clone)]
enum QueryTarget {
    Connection(Connection),
    Deferred(DeferredConnection),
}

#[derive(Clone)]
enum DeferredConnection {
    Name(Option<Arc<str>>),
    Resolve(Arc<dyn Fn() -> DatabaseResult<Connection> + Send + Sync>),
}

impl DeferredConnection {
    fn resolve(&self) -> DatabaseResult<Connection> {
        let connection = match self {
            Self::Name(name) => Db::connection(name.as_deref()),
            Self::Resolve(resolve) => resolve(),
        }?;
        Ok(query_connection_override(&connection)?.unwrap_or(connection))
    }
}

/// 使用调用方提供的转换函数读取查询结果。
pub struct MappedQuery<'connection, F> {
    query: Builder<'connection>,
    mapper: F,
}

impl<'connection, F, T> MappedQuery<'connection, F>
where
    F: FnMut(Row) -> DatabaseResult<T>,
{
    #[track_caller]
    pub fn get(self) -> impl Future<Output = DatabaseResult<Vec<T>>> {
        let rows = self.query.get_rows();
        async move { rows.await?.into_iter().map(self.mapper).collect() }
    }

    #[track_caller]
    pub fn first(self) -> impl Future<Output = DatabaseResult<Option<T>>> {
        let row = self.query.first_row();
        async move { row.await?.map(self.mapper).transpose() }
    }

    #[track_caller]
    pub fn sole(mut self) -> impl Future<Output = DatabaseResult<T>> {
        let row = self.query.sole_row();
        async move { (self.mapper)(row.await?) }
    }

    #[track_caller]
    pub fn cursor(self) -> DatabaseCursor<'connection, T>
    where
        F: Send + 'connection,
        T: 'connection,
    {
        let mut mapper = self.mapper;
        Box::pin(
            self.query
                .cursor_rows()
                .map(move |row| row.and_then(&mut mapper)),
        )
    }
}

impl Executor<'_> {
    fn fixed(&self) -> Option<&Connection> {
        match self {
            Self::Connection(connection)
            | Self::Detached(QueryTarget::Connection(connection), _) => Some(connection),
            Self::Transaction(transaction, _) => Some(transaction.query_connection()),
            Self::Deferred(_) | Self::Detached(QueryTarget::Deferred(_), _) => None,
        }
    }

    fn target(&self) -> QueryTarget {
        match self {
            Self::Connection(connection) => QueryTarget::Connection(connection.clone()),
            Self::Transaction(transaction, _) => {
                QueryTarget::Connection(transaction.query_connection().clone())
            }
            Self::Deferred(name) => QueryTarget::Deferred(name.clone()),
            Self::Detached(target, _) => target.clone(),
        }
    }

    fn resolve(&self) -> DatabaseResult<Connection> {
        match self {
            Self::Deferred(source) | Self::Detached(QueryTarget::Deferred(source), _) => {
                source.resolve()
            }
            Self::Transaction(..) => Ok(self.compiler()?.clone()),
            Self::Connection(connection)
            | Self::Detached(QueryTarget::Connection(connection), _) => {
                Ok(query_connection_override(connection)?.unwrap_or_else(|| connection.clone()))
            }
        }
    }

    fn compiler(&self) -> DatabaseResult<&Connection> {
        if let Self::Transaction(transaction, Some(name)) = self
            && transaction.query_connection().get_name() != name.as_ref()
        {
            return Err(DatabaseError::InvalidQuery("query transaction connection"));
        }
        self.fixed()
            .ok_or(DatabaseError::InvalidQuery("查询连接尚未解析"))
    }

    fn bind(&mut self) -> DatabaseResult<()> {
        match self {
            Self::Deferred(source) => *self = Self::Connection(source.resolve()?),
            Self::Connection(connection)
            | Self::Detached(QueryTarget::Connection(connection), _) => {
                if let Some(active) = query_connection_override(connection)? {
                    *connection = active;
                }
            }
            Self::Detached(target, _) => {
                if let QueryTarget::Deferred(source) = target {
                    *target = QueryTarget::Connection(source.resolve()?);
                }
            }
            Self::Transaction(..) => {
                self.compiler()?;
            }
        }
        Ok(())
    }
}

/// A selected column name or an explicitly trusted expression.
#[derive(Clone)]
pub enum Column {
    Identifier(String),
    Raw(Expression),
    Computed(ComputedColumn),
}

/// 由执行查询时使用的 SQL 方言编译的表达式。
#[derive(Clone)]
pub struct ComputedColumn(Box<ColumnOperation>);

type ResolveCorrelated = dyn Fn(&Connection, &str) -> DatabaseResult<Column> + Send + Sync;

#[derive(Clone)]
enum ColumnOperation {
    Bound(Value),
    Excluded(String),
    TemporalValue(TemporalValue),
    DatePart(DatePart, Column),
    ClockOperand(Column),
    Condition(Conditions),
    Random(Option<i64>),
    VectorDistance(Column, Vec<f64>),
    VectorLiteral(super::Vector),
    CosineDistance(Column, Column),
    SearchRelevance(super::Search),
    JsonPath(String),
    JsonLength(Column),
    Arithmetic {
        left: Column,
        operator: &'static str,
        right: super::ValueOperand,
    },
    Parenthesized(Expression),
    Subselect {
        select: Subselect,
        exists: bool,
    },
    Correlated(Arc<ResolveCorrelated>),
    Aggregate {
        function: &'static str,
        distinct: bool,
        operand: Column,
    },
    Alias {
        name: String,
        operand: Column,
    },
}

/// 以列名创建可用于筛选条件的标识符。
pub fn col(name: impl Into<String>) -> Column {
    let name = name.into();
    if name.contains("->") {
        Column::Computed(ComputedColumn(Box::new(ColumnOperation::JsonPath(name))))
    } else {
        Column::Identifier(name)
    }
}

/// 引用 upsert 冲突时尝试插入的行中的列。
pub fn excluded(column: impl Into<String>) -> Column {
    Column::Computed(ComputedColumn(Box::new(ColumnOperation::Excluded(
        column.into(),
    ))))
}

/// 创建由查询最终采用的数据库方言编译的随机表达式。
pub fn random() -> Column {
    Column::random(None)
}

/// 构造可绑定到 SQL 向量列的单精度嵌入表达式。
pub fn vector(embedding: &[f32]) -> Column {
    Column::from(super::Vector::from(embedding.to_vec()))
}

impl From<super::Vector> for Column {
    fn from(vector: super::Vector) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::VectorLiteral(
            vector,
        ))))
    }
}

/// 从当前应用解析后保留原生数据库类型的参数。
#[doc(hidden)]
pub struct ColumnBinding(pub(crate) Value);

impl From<&str> for Column {
    fn from(value: &str) -> Self {
        Self::Identifier(value.to_owned())
    }
}

impl From<&&str> for Column {
    fn from(value: &&str) -> Self {
        Self::from(*value)
    }
}

impl From<&Column> for Column {
    fn from(value: &Column) -> Self {
        value.clone()
    }
}

impl From<String> for Column {
    fn from(value: String) -> Self {
        Self::Identifier(value)
    }
}

impl From<&String> for Column {
    fn from(value: &String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<Expression> for Column {
    fn from(value: Expression) -> Self {
        Self::Raw(value)
    }
}

impl From<&Expression> for Column {
    fn from(value: &Expression) -> Self {
        Self::from(value.clone())
    }
}

macro_rules! column_arithmetic {
    ($(($trait:ident, $method:ident, $operator:literal)),+ $(,)?) => {$(
        impl<R: super::IntoExpr> std::ops::$trait<R> for Column {
            type Output = Self;

            fn $method(self, right: R) -> Self::Output {
                Self::Computed(ComputedColumn(Box::new(ColumnOperation::Arithmetic {
                    left: self,
                    operator: $operator,
                    right: right.into_operand(),
                })))
            }
        }
    )+};
}

column_arithmetic! {
    (Add, add, "+"),
    (Sub, sub, "-"),
    (Mul, mul, "*"),
    (Div, div, "/"),
    (Rem, rem, "%"),
}

impl Column {
    pub(super) fn incoming_name(&self) -> Option<&str> {
        if let Self::Computed(ComputedColumn(operation)) = self
            && let ColumnOperation::Excluded(name) = operation.as_ref()
        {
            return Some(name);
        }
        None
    }

    pub(super) fn search_relevance(search: super::Search) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::SearchRelevance(
            search,
        ))))
    }

    pub(super) fn bound(value: Value) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Bound(value))))
    }

    pub(super) fn into_bound(self) -> Result<Value, Self> {
        match self {
            Self::Computed(ComputedColumn(operation)) => match *operation {
                ColumnOperation::Bound(value) => Ok(value),
                _ => Err(Self::Computed(ComputedColumn(operation))),
            },
            column => Err(column),
        }
    }

    pub(super) fn condition(conditions: Conditions) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Condition(
            conditions,
        ))))
    }

    pub(in crate::database) fn correlated(
        resolve: impl Fn(&Connection, &str) -> DatabaseResult<Column> + Send + Sync + 'static,
    ) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Correlated(
            Arc::new(resolve),
        ))))
    }

    /// 按此列或表达式升序排列。
    pub fn asc(self) -> Order {
        self.order(super::Direction::Asc)
    }

    /// 按此列或表达式降序排列。
    pub fn desc(self) -> Order {
        self.order(super::Direction::Desc)
    }

    pub fn order(self, direction: super::Direction) -> Order {
        Order::column(self, direction.as_str(), false)
    }

    fn random(seed: Option<i64>) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Random(seed))))
    }

    fn grouped(expression: Expression) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Parenthesized(
            expression,
        ))))
    }

    fn vector_distance(column: Self, values: &[f64]) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::VectorDistance(
            column,
            values.to_vec(),
        ))))
    }

    /// 计算列或向量表达式与给定嵌入之间的余弦距离。
    #[must_use]
    pub fn cosine_distance(self, embedding: &[f32]) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::CosineDistance(
            self,
            vector(embedding),
        ))))
    }

    fn sorts_null_distance_last(&self) -> bool {
        matches!(self, Self::Computed(ComputedColumn(operation)) if matches!(operation.as_ref(), ColumnOperation::CosineDistance(..)))
    }

    pub(super) fn subselect(select: Subselect, exists: bool) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Subselect {
            select,
            exists,
        })))
    }

    /// 比较列、表达式或绑定值。用绑定的空值匹配 SQL NULL。
    pub fn eq(self, value: impl super::IntoExpr) -> Conditions {
        let operand = value.into_operand();
        let super::ValueOperand::Value(value) = operand else {
            return Conditions::compare_operands(self, "=", operand);
        };
        match self {
            Self::Identifier(name) if value == Value::Null => {
                Conditions::default().where_null(&name)
            }
            Self::Identifier(name) => Conditions::default().r#where(&name, "=", value),
            expression if expression.uses_standard_equality() => expression.compare("=", value),
            expression => {
                Conditions::default().where_null_safe_equals_operands(expression, value, false)
            }
        }
    }

    pub fn is_null(self) -> Conditions {
        self.eq(Value::Null)
    }

    /// 判断表达式的结果是否为非空值。
    pub fn is_not_null(self) -> Conditions {
        self.ne(Value::Null)
    }

    /// 比较两个表达式是否相异，将 NULL 视为独立值。
    pub fn is_distinct_from(self, value: impl super::IntoExpr) -> Conditions {
        !Conditions::default().where_null_safe_equals_operands(self, value.into_operand(), false)
    }

    /// 比较列、查询表达式或绑定参数是否不等。
    pub fn ne(self, value: impl super::IntoExpr) -> Conditions {
        self.compare_operand("!=", value.into_operand())
    }

    pub fn gt(self, value: impl super::IntoExpr) -> Conditions {
        self.compare_operand(">", value.into_operand())
    }

    pub fn ge(self, value: impl super::IntoExpr) -> Conditions {
        self.compare_operand(">=", value.into_operand())
    }

    pub fn lt(self, value: impl super::IntoExpr) -> Conditions {
        self.compare_operand("<", value.into_operand())
    }

    pub fn le(self, value: impl super::IntoExpr) -> Conditions {
        self.compare_operand("<=", value.into_operand())
    }

    /// 判断表达式的结果是否落在含边界的范围内。
    pub fn between(self, low: impl super::IntoExpr, high: impl super::IntoExpr) -> Conditions {
        Conditions::between_operands(self, [low.into_operand(), high.into_operand()])
    }

    /// 匹配含 `%` 和 `_` 通配符的 SQL 模式，大小写规则遵循当前数据库。
    pub fn like(self, pattern: impl super::IntoExpr) -> Conditions {
        Conditions::text_pattern(super::grammars::TextPattern::like(self, pattern, false))
    }

    /// 匹配区分大小写的 SQL 模式。SQLite 要求模式为绑定的文本或 NULL。
    pub fn like_case_sensitive(self, pattern: impl super::IntoExpr) -> Conditions {
        Conditions::text_pattern(super::grammars::TextPattern::like(self, pattern, true))
    }

    /// 匹配字面前缀，自动转义输入中的通配符和反斜线。
    pub fn starts_with(self, text: impl AsRef<str>) -> Conditions {
        Conditions::text_pattern(super::grammars::TextPattern::literal(
            self,
            "",
            text.as_ref(),
            "%",
        ))
    }

    /// 匹配字面后缀，自动转义输入中的通配符和反斜线。
    pub fn ends_with(self, text: impl AsRef<str>) -> Conditions {
        Conditions::text_pattern(super::grammars::TextPattern::literal(
            self,
            "%",
            text.as_ref(),
            "",
        ))
    }

    /// 匹配包含指定字面文本的值，自动转义输入中的通配符和反斜线。
    pub fn contains(self, text: impl AsRef<str>) -> Conditions {
        Conditions::text_pattern(super::grammars::TextPattern::literal(
            self,
            "%",
            text.as_ref(),
            "%",
        ))
    }

    pub(super) fn search_literal(&self) -> Option<serde_json::Value> {
        let Self::Computed(ComputedColumn(operation)) = self else {
            return None;
        };
        match operation.as_ref() {
            ColumnOperation::Bound(value) => super::conditions::search_json(value),
            ColumnOperation::TemporalValue(TemporalValue::Timestamp(value)) => {
                Some(value.as_second().into())
            }
            ColumnOperation::TemporalValue(TemporalValue::Date(value)) => Some(
                value
                    .at(0, 0, 0, 0)
                    .to_zoned(jiff::tz::TimeZone::UTC)
                    .map_or(serde_json::Value::Null, |date| {
                        date.timestamp().as_second().into()
                    }),
            ),
            _ => None,
        }
    }

    pub(super) fn bound_value(&self) -> Option<&Value> {
        let Self::Computed(ComputedColumn(operation)) = self else {
            return None;
        };
        match operation.as_ref() {
            ColumnOperation::Bound(value) => Some(value),
            _ => None,
        }
    }

    /// 匹配列表或单列子查询中的值。空列表不匹配任何行。
    pub fn is_in(self, list: impl super::IntoList) -> Conditions {
        list.into_membership(self)
    }

    /// 匹配列表或单列子查询之外的值。空列表匹配所有行。
    pub fn is_not_in(self, list: impl super::IntoList) -> Conditions {
        !self.is_in(list)
    }

    fn uses_standard_equality(&self) -> bool {
        let Self::Computed(ComputedColumn(operation)) = self else {
            return false;
        };
        matches!(
            operation.as_ref(),
            ColumnOperation::Bound(_)
                | ColumnOperation::Condition(_)
                | ColumnOperation::DatePart(..)
                | ColumnOperation::VectorLiteral(_)
                | ColumnOperation::CosineDistance(..)
                | ColumnOperation::SearchRelevance(_)
                | ColumnOperation::JsonPath(_)
                | ColumnOperation::Subselect { exists: false, .. }
        )
    }

    fn compare_operand(self, operator: &'static str, operand: super::ValueOperand) -> Conditions {
        match operand {
            super::ValueOperand::Value(value) => self.compare(operator, value),
            operand => Conditions::compare_operands(self, operator, operand),
        }
    }

    fn compare(self, operator: &'static str, value: Value) -> Conditions {
        match self {
            Self::Identifier(name) => Conditions::default().r#where(&name, operator, value),
            expression => Conditions::compare_expression(expression, operator, value),
        }
    }

    /// 判断 JSON 列或路径是否包含给定值。
    pub fn json_contains(self, value: impl serde::Serialize) -> Conditions {
        Conditions::json_expression_contains(self, serde_json::to_value(value))
    }

    /// 检查 JSON 路径是否存在，包含值为 JSON null 的键。
    pub fn json_has_key(self) -> Conditions {
        match self.json_path() {
            Some(selector) => Conditions::default().where_json_contains_key(selector),
            None => Conditions::invalid_json_expression("JSON 键检查需要列路径"),
        }
    }

    /// 读取 JSON 数组长度，可用于筛选、投影或排序。
    #[must_use]
    pub fn json_length(self) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::JsonLength(self))))
    }

    pub(super) fn json_path(&self) -> Option<&str> {
        let Self::Computed(ComputedColumn(operation)) = self else {
            return None;
        };
        match operation.as_ref() {
            ColumnOperation::JsonPath(path) => Some(path),
            _ => None,
        }
    }

    pub(super) fn json_selector(&self) -> DatabaseResult<&str> {
        match self {
            Self::Identifier(name) => Ok(name),
            expression => expression.json_path().ok_or(DatabaseError::InvalidQuery(
                "JSON 表达式需要使用列名或列路径",
            )),
        }
    }

    /// 统计非空值。`col("*")` 统计行数。
    pub fn count(self) -> Self {
        self.aggregate("count", false)
    }

    /// 统计互不相同的非空值。
    pub fn count_distinct(self) -> Self {
        self.aggregate("count", true)
    }

    pub fn sum(self) -> Self {
        self.aggregate("sum", false)
    }

    pub fn avg(self) -> Self {
        self.aggregate("avg", false)
    }

    pub fn min(self) -> Self {
        self.aggregate("min", false)
    }

    pub fn max(self) -> Self {
        self.aggregate("max", false)
    }

    fn aggregate(self, function: &'static str, distinct: bool) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Aggregate {
            function,
            distinct,
            operand: self,
        })))
    }

    /// 为 SELECT 投影设置由当前方言引用的结果名称。
    pub fn alias(self, name: impl Into<String>) -> Self {
        Self::Computed(ComputedColumn(Box::new(ColumnOperation::Alias {
            name: name.into(),
            operand: self,
        })))
    }

    pub(in crate::database) fn map_identifiers(&mut self, map: &impl Fn(&mut String)) {
        match self {
            Self::Identifier(name) => map(name),
            Self::Raw(_) => {}
            Self::Computed(ComputedColumn(operation)) => match operation.as_mut() {
                ColumnOperation::Random(_)
                | ColumnOperation::Bound(_)
                | ColumnOperation::Excluded(_)
                | ColumnOperation::VectorLiteral(_)
                | ColumnOperation::TemporalValue(_)
                | ColumnOperation::Parenthesized(_)
                | ColumnOperation::Correlated(_)
                | ColumnOperation::Subselect { .. } => {}
                ColumnOperation::Condition(conditions) => conditions.map_columns(map),
                ColumnOperation::VectorDistance(column, _)
                | ColumnOperation::DatePart(_, column)
                | ColumnOperation::ClockOperand(column)
                | ColumnOperation::JsonLength(column) => {
                    column.map_identifiers(map);
                }
                ColumnOperation::JsonPath(path) => map(path),
                ColumnOperation::Arithmetic { left, right, .. } => {
                    left.map_identifiers(map);
                    right.map_identifiers(map);
                }
                ColumnOperation::CosineDistance(left, right) => {
                    left.map_identifiers(map);
                    right.map_identifiers(map);
                }
                ColumnOperation::SearchRelevance(search) => search.map_identifiers(map),
                ColumnOperation::Aggregate { operand, .. } if matches!(&*operand, Self::Identifier(name) if name.as_str() == "*") =>
                    {}
                ColumnOperation::Aggregate { operand, .. }
                | ColumnOperation::Alias { operand, .. } => {
                    operand.map_identifiers(map);
                }
            },
        }
    }

    pub(super) fn has_subquery(&self) -> bool {
        match self {
            Self::Identifier(_) => false,
            Self::Raw(_) => true,
            Self::Computed(ComputedColumn(operation)) => match operation.as_ref() {
                ColumnOperation::Subselect { .. }
                | ColumnOperation::Parenthesized(_)
                | ColumnOperation::Correlated(_) => true,
                ColumnOperation::Condition(conditions) => conditions.has_subquery(),
                ColumnOperation::VectorDistance(column, _)
                | ColumnOperation::DatePart(_, column)
                | ColumnOperation::ClockOperand(column)
                | ColumnOperation::JsonLength(column)
                | ColumnOperation::Aggregate {
                    operand: column, ..
                }
                | ColumnOperation::Alias {
                    operand: column, ..
                } => column.has_subquery(),
                ColumnOperation::Arithmetic { left, right, .. } => {
                    left.has_subquery() || right.has_subquery()
                }
                ColumnOperation::CosineDistance(left, right) => {
                    left.has_subquery() || right.has_subquery()
                }
                ColumnOperation::SearchRelevance(search) => search.has_subquery(),
                ColumnOperation::Bound(_)
                | ColumnOperation::Excluded(_)
                | ColumnOperation::TemporalValue(_)
                | ColumnOperation::VectorLiteral(_)
                | ColumnOperation::Random(_)
                | ColumnOperation::JsonPath(_) => false,
            },
        }
    }

    pub(in crate::database) fn is_scalar_subquery(&self) -> bool {
        let Self::Computed(ComputedColumn(operation)) = self else {
            return false;
        };
        match operation.as_ref() {
            ColumnOperation::Subselect { exists: false, .. } => true,
            ColumnOperation::Alias { operand, .. } => operand.is_scalar_subquery(),
            _ => false,
        }
    }

    pub(super) fn label(&self) -> &str {
        match self {
            Self::Identifier(column) => column,
            Self::Raw(expression) => &expression.sql,
            Self::Computed(ComputedColumn(operation)) => match operation.as_ref() {
                ColumnOperation::Bound(_) => "value",
                ColumnOperation::Excluded(column) => column,
                ColumnOperation::TemporalValue(_) => "temporal_value",
                ColumnOperation::DatePart(part, _) => part.name(),
                ColumnOperation::ClockOperand(operand) => operand.label(),
                ColumnOperation::Condition(_) => "condition",
                ColumnOperation::Random(_) => "random",
                ColumnOperation::VectorDistance(_, _) => "vector_distance",
                ColumnOperation::VectorLiteral(_) => "vector",
                ColumnOperation::CosineDistance(..) => "cosine_distance",
                ColumnOperation::SearchRelevance(_) => "relevance",
                ColumnOperation::JsonPath(path) => path,
                ColumnOperation::JsonLength(_) => "json_length",
                ColumnOperation::Arithmetic { operator, .. } => operator,
                ColumnOperation::Parenthesized(expression) => &expression.sql,
                ColumnOperation::Subselect { exists: true, .. } => "exists",
                ColumnOperation::Subselect { .. } | ColumnOperation::Correlated(_) => "subquery",
                ColumnOperation::Aggregate { function, .. } => function,
                ColumnOperation::Alias { name, .. } => name,
            },
        }
    }

    pub(in crate::database) fn pluck_output(&self) -> Option<&str> {
        match self {
            Self::Identifier(column) => Some(pluck_output(column)),
            Self::Raw(expression) => pluck_alias(&expression.sql),
            Self::Computed(ComputedColumn(operation)) => match operation.as_ref() {
                ColumnOperation::Alias { name, .. } => Some(name),
                ColumnOperation::Bound(_)
                | ColumnOperation::Excluded(_)
                | ColumnOperation::TemporalValue(_)
                | ColumnOperation::DatePart(..)
                | ColumnOperation::ClockOperand(_)
                | ColumnOperation::Condition(_)
                | ColumnOperation::JsonPath(_)
                | ColumnOperation::JsonLength(_)
                | ColumnOperation::Arithmetic { .. }
                | ColumnOperation::Random(_)
                | ColumnOperation::VectorDistance(_, _)
                | ColumnOperation::VectorLiteral(_)
                | ColumnOperation::CosineDistance(..)
                | ColumnOperation::SearchRelevance(_)
                | ColumnOperation::Parenthesized(_)
                | ColumnOperation::Correlated(_)
                | ColumnOperation::Subselect { .. }
                | ColumnOperation::Aggregate { .. } => None,
            },
        }
    }

    pub(super) fn compile_predicate(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        sql.push('(');
        match self {
            Self::Computed(ComputedColumn(operation)) => match operation.as_ref() {
                ColumnOperation::Condition(conditions) => {
                    Self::compile_condition(conditions, connection, qualifier, sql, bindings)?;
                }
                ColumnOperation::Bound(Value::Bool(value))
                    if connection.grammar.is_sql_server() =>
                {
                    sql.push_str("? = 1");
                    bindings.push(Value::Bool(*value));
                }
                _ => self.compile(connection, qualifier, sql, bindings, false)?,
            },
            _ => self.compile(connection, qualifier, sql, bindings, false)?,
        }
        sql.push(')');
        Ok(())
    }

    fn compile_condition(
        conditions: &Conditions,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        if conditions.is_empty() {
            sql.push_str("1 = 1");
            Ok(())
        } else {
            conditions.compile(connection, qualifier, sql, bindings)
        }
    }

    pub(super) fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
        projection: bool,
    ) -> DatabaseResult<()> {
        let grammar = &connection.grammar;
        match self {
            Self::Identifier(column) => {
                let name = if projection {
                    grammar.projection(column)?
                } else {
                    grammar.column(column)?
                };
                sql.push_str(&name);
            }
            Self::Raw(expression) => {
                expression.append(grammar, sql, bindings)?;
            }
            Self::Computed(ComputedColumn(operation)) => match operation.as_ref() {
                ColumnOperation::Bound(Value::Null) => sql.push_str("null"),
                ColumnOperation::Bound(value) => {
                    sql.push_str(grammar.bound_expression(value));
                    bindings.push(value.clone());
                }
                ColumnOperation::Excluded(column) => {
                    sql.push_str(&grammar.upsert_incoming_column(column)?);
                }
                ColumnOperation::TemporalValue(value) => {
                    grammar.bind_temporal(*value, sql, bindings)
                }
                ColumnOperation::DatePart(part, operand) => {
                    grammar.compile_date_expression(*part, sql, |sql| {
                        operand.compile(connection, qualifier, sql, bindings, false)
                    })?;
                }
                ColumnOperation::ClockOperand(operand) => {
                    grammar.compile_clock_operand(sql, |sql| {
                        operand.compile(connection, qualifier, sql, bindings, false)
                    })?;
                }
                ColumnOperation::Condition(conditions) if grammar.is_sql_server() => {
                    // T-SQL 的条件不是标量，用 CASE 保留 true、false 和 unknown。
                    sql.push_str("(case when (");
                    let start = sql.len();
                    let first = bindings.len();
                    Self::compile_condition(conditions, connection, qualifier, sql, bindings)?;
                    let predicate = sql[start..].to_owned();
                    sql.push_str(") then cast(1 as bit) when not (");
                    sql.push_str(&predicate);
                    bindings.extend_from_within(first..);
                    sql.push_str(") then cast(0 as bit) else null end)");
                }
                ColumnOperation::Condition(conditions) => {
                    sql.push('(');
                    Self::compile_condition(conditions, connection, qualifier, sql, bindings)?;
                    sql.push(')');
                }
                ColumnOperation::Random(seed) => sql.push_str(&grammar.random(*seed)),
                ColumnOperation::VectorDistance(column, values) => {
                    sql.push_str(&super::vector::distance(
                        connection, qualifier, column, values, bindings,
                    )?);
                }
                ColumnOperation::VectorLiteral(vector) => {
                    let value = super::vector::vector_text(vector)?;
                    sql.push_str(grammar.vector_literal()?);
                    bindings.push(value.into());
                }
                ColumnOperation::CosineDistance(left, right) => {
                    let mut left_sql = String::new();
                    let mut right_sql = String::new();
                    left.compile(connection, qualifier, &mut left_sql, bindings, false)?;
                    right.compile(connection, qualifier, &mut right_sql, bindings, false)?;
                    sql.push_str(&grammar.vector_distance(&left_sql, &right_sql)?);
                }
                ColumnOperation::SearchRelevance(search) => {
                    search.compile(connection, qualifier, sql, bindings, true)?
                }
                ColumnOperation::JsonPath(path) => {
                    sql.push_str(&grammar.json_read(path, false, bindings)?);
                }
                ColumnOperation::JsonLength(column) => {
                    sql.push_str(&grammar.json_length(column.json_selector()?, bindings)?);
                }
                ColumnOperation::Arithmetic {
                    left,
                    operator,
                    right,
                } => {
                    sql.push('(');
                    left.compile(connection, qualifier, sql, bindings, false)?;
                    sql.push(' ');
                    sql.push_str(operator);
                    sql.push(' ');
                    right.compile(connection, qualifier, sql, bindings)?;
                    sql.push(')');
                }
                ColumnOperation::Parenthesized(expression) => {
                    sql.push('(');
                    expression.append(grammar, sql, bindings)?;
                    sql.push(')');
                }
                ColumnOperation::Subselect { select, exists } => {
                    if *exists {
                        sql.push_str("exists ");
                    }
                    select.compile_parenthesized(connection, sql, bindings)?;
                }
                ColumnOperation::Correlated(resolve) => {
                    let qualifier = qualifier.ok_or(DatabaseError::InvalidQuery(
                        "相关查询表达式需要可引用的查询来源",
                    ))?;
                    resolve(connection, qualifier)?.compile(
                        connection,
                        Some(qualifier),
                        sql,
                        bindings,
                        projection,
                    )?;
                }
                ColumnOperation::Aggregate {
                    function,
                    distinct,
                    operand,
                } => {
                    if *function == "avg" {
                        sql.push_str("cast(");
                    }
                    sql.push_str(function);
                    sql.push('(');
                    if *distinct {
                        sql.push_str("distinct ");
                    }
                    operand.compile(connection, qualifier, sql, bindings, false)?;
                    sql.push(')');
                    if *function == "avg" {
                        sql.push_str(match connection.driver() {
                            crate::database::Driver::Postgres => " as double precision)",
                            crate::database::Driver::MySql | crate::database::Driver::MariaDb => {
                                " as double)"
                            }
                            crate::database::Driver::SqlServer => " as float)",
                            crate::database::Driver::Sqlite => " as real)",
                        });
                    }
                }
                ColumnOperation::Alias { name, operand } if projection => {
                    operand.compile(connection, qualifier, sql, bindings, false)?;
                    sql.push_str(" as ");
                    sql.push_str(&grammar.quote(name)?);
                }
                ColumnOperation::Alias { .. } => {
                    return Err(DatabaseError::InvalidQuery("查询别名只能用于 SELECT 投影"));
                }
            },
        }
        Ok(())
    }
}

/// 列或表达式及其排序方向。
#[derive(Clone)]
#[must_use]
pub struct Order(OrderClause);

impl Order {
    pub(in crate::database) fn column(column: Column, direction: &str, nullable: bool) -> Self {
        Self(OrderClause::Column {
            column,
            direction: direction.into(),
            nullable,
        })
    }

    pub(in crate::database) fn search_sort(&self) -> Option<(&str, bool)> {
        match &self.0 {
            OrderClause::Column {
                column: Column::Identifier(name),
                direction,
                ..
            } if matches!(direction.as_str(), "asc" | "desc") => Some((name, direction == "desc")),
            _ => None,
        }
    }
}

macro_rules! order_from_column {
    ($($column:ty),+ $(,)?) => {$(
        impl From<$column> for Order {
            fn from(column: $column) -> Self {
                Column::from(column).asc()
            }
        }
    )+};
}

order_from_column!(
    Column,
    &Column,
    &str,
    &&str,
    String,
    &String,
    Expression,
    &Expression,
    super::Vector,
    super::super::eloquent::RelationCount,
);

#[derive(Clone)]
enum OrderClause {
    Column {
        column: Column,
        direction: String,
        nullable: bool,
    },
    Expression(Column),
    Raw(Expression),
    InOrderOf(Vec<Conditions>),
    FullText(Vec<String>, String, super::FullTextOptions),
}

#[derive(Clone, Default)]
enum Distinct {
    #[default]
    None,
    All,
    Columns(Vec<Column>),
}

#[derive(Clone)]
struct GroupLimit {
    partition: String,
    limit: Option<u64>,
}

type BeforeQuery = dyn for<'a> Fn(Builder<'a>) -> DatabaseResult<Builder<'a>> + Send + Sync;
type AfterQuery = dyn Fn(Vec<Row>) -> DatabaseResult<Vec<Row>> + Send + Sync;
type AfterPluck = dyn Fn(Vec<Value>) -> DatabaseResult<Vec<Value>> + Send + Sync;
type AfterKeyedPluck = dyn Fn(Collection<Value>) -> DatabaseResult<Collection<Value>> + Send + Sync;

/// Builds and executes a query using the grammar of the selected connection.
pub struct Builder<'connection> {
    executor: Executor<'connection>,
    source: SourceKind,
    joins: Vec<Join>,
    unions: Vec<(bool, Subselect)>,
    retained_from: Vec<bindings::RetainedSource>,
    union_orders: Vec<OrderClause>,
    union_limit: Option<u64>,
    union_offset: Option<u64>,
    lock: Option<(QueryLock, super::LockWait)>,
    index_hint: Option<(IndexHintKind, String)>,
    columns: Vec<Column>,
    distinct: Distinct,
    predicates: Conditions,
    groups: Vec<Column>,
    havings: Conditions,
    orders: Vec<OrderClause>,
    limit: Option<u64>,
    offset: Option<u64>,
    group_limit: Option<Box<GroupLimit>>,
    timeout_millis: Option<u32>,
    use_write: bool,
    before_query: Vec<Arc<BeforeQuery>>,
    after_query: Vec<Arc<AfterQuery>>,
    after_pluck: Vec<Arc<AfterPluck>>,
    after_keyed_pluck: Vec<Arc<AfterKeyedPluck>>,
    binding_changes: Option<Box<bindings::Changes>>,
    binary_text_column: Option<String>,
}

impl<'connection> Builder<'connection> {
    pub(in crate::database) fn has_predicates(&self) -> bool {
        !self.predicates.is_empty()
    }

    pub(in crate::database) fn requalify_model_columns(mut self, model: &str, alias: &str) -> Self {
        let map = |column: &mut String| {
            if let Some(rest) = column
                .strip_prefix(model)
                .filter(|rest| rest.starts_with('.'))
            {
                *column = format!("{alias}{rest}");
            }
        };
        self.predicates.map_columns(&map);
        self.havings.map_columns(&map);
        for column in self.columns.iter_mut().chain(&mut self.groups) {
            column.map_identifiers(&map);
        }
        if let Distinct::Columns(columns) = &mut self.distinct {
            for column in columns {
                column.map_identifiers(&map);
            }
        }
        for order in self.orders.iter_mut().chain(&mut self.union_orders) {
            match order {
                OrderClause::Column { column, .. } | OrderClause::Expression(column) => {
                    column.map_identifiers(&map);
                }
                OrderClause::InOrderOf(matches) => {
                    matches
                        .iter_mut()
                        .for_each(|condition| condition.map_columns(&map));
                }
                OrderClause::FullText(columns, ..) => columns.iter_mut().for_each(&map),
                OrderClause::Raw(_) => {}
            }
        }
        self
    }

    pub(crate) fn on_connection(
        connection: Connection,
        source: impl Into<Source>,
    ) -> Builder<'static> {
        Builder::new(Executor::Connection(connection), source)
    }

    pub(crate) fn on_default(source: impl Into<Source>) -> Builder<'static> {
        Builder::new(Executor::Deferred(DeferredConnection::Name(None)), source)
    }

    pub(in crate::database) fn with_connection_resolver(
        table: &str,
        resolve: impl Fn() -> DatabaseResult<Connection> + Send + Sync + 'static,
    ) -> Builder<'static> {
        Builder::new(
            Executor::Deferred(DeferredConnection::Resolve(Arc::new(resolve))),
            table,
        )
    }

    pub(in crate::database) fn for_table(&self, table: &str) -> Builder<'static> {
        let executor = match self.executor.target() {
            QueryTarget::Connection(connection) => Executor::Connection(connection),
            QueryTarget::Deferred(name) => Executor::Deferred(name),
        };
        Builder::new(executor, table)
    }

    /// 在生成 SQL 或执行查询时，从当前应用解析指定连接。
    ///
    /// 通过 `Transaction::table` 创建的查询只能使用该事务的连接。
    pub fn connection(mut self, name: impl Into<String>) -> Self {
        let name = Arc::from(name.into());
        match &mut self.executor {
            Executor::Transaction(_, selected) => *selected = Some(name),
            Executor::Detached(target, inherited) => {
                *target = QueryTarget::Deferred(DeferredConnection::Name(Some(name)));
                *inherited = false;
            }
            _ => self.executor = Executor::Deferred(DeferredConnection::Name(Some(name))),
        }
        self
    }

    pub(crate) fn transaction(
        transaction: &'connection mut Transaction,
        source: impl Into<Source>,
    ) -> Self {
        Self::new(Executor::Transaction(transaction, None), source)
    }

    pub(crate) fn in_transaction<'a>(
        self,
        transaction: &'a mut Transaction,
    ) -> DatabaseResult<Builder<'a>>
    where
        'connection: 'a,
    {
        if !transaction.belongs_to(&self.get_connection()?) {
            return Err(DatabaseError::InvalidQuery("query transaction connection"));
        }
        let mut query: Builder<'a> = self;
        query.executor = Executor::Transaction(transaction, None);
        Ok(query)
    }

    fn new(executor: Executor<'connection>, source: impl Into<Source>) -> Self {
        Self {
            executor,
            source: source.into().0,
            joins: Vec::new(),
            unions: Vec::new(),
            retained_from: Vec::new(),
            union_orders: Vec::new(),
            union_limit: None,
            union_offset: None,
            lock: None,
            index_hint: None,
            columns: Vec::new(),
            distinct: Distinct::None,
            predicates: Conditions::default(),
            groups: Vec::new(),
            havings: Conditions::default(),
            orders: Vec::new(),
            limit: None,
            offset: None,
            group_limit: None,
            timeout_millis: None,
            use_write: false,
            before_query: Vec::new(),
            after_query: Vec::new(),
            after_pluck: Vec::new(),
            after_keyed_pluck: Vec::new(),
            binding_changes: None,
            binary_text_column: None,
        }
    }

    fn conditions(&mut self) -> &mut Conditions {
        &mut self.predicates
    }

    predicate_methods!();

    /// 为查询指定行转换函数，可用于一次性取数或逐行游标读取。
    pub fn fetch_using<F, T>(self, mapper: F) -> MappedQuery<'connection, F>
    where
        F: FnMut(Row) -> DatabaseResult<T>,
    {
        MappedQuery {
            query: self,
            mapper,
        }
    }

    /// 按动态方法名追加等值条件，保留 And 与 Or 的连接顺序。
    pub fn dynamic_where(mut self, method: &str, values: Vec<Value>) -> DatabaseResult<Self> {
        self.predicates.add_dynamic_where(method, values)?;
        Ok(self)
    }

    /// 解析当前连接，保留构造器原有的连接选择。
    pub fn get_connection(&self) -> DatabaseResult<Connection> {
        self.executor.resolve()
    }

    pub(in crate::database) fn connection_is_bound(&self) -> bool {
        self.executor.fixed().is_some()
    }

    /// 获取当前连接的查询语法。
    pub fn get_grammar(&self) -> DatabaseResult<Grammar> {
        Ok(self.get_connection()?.grammar.clone())
    }

    fn grammar(&self) -> DatabaseResult<&Grammar> {
        Ok(&self.executor.compiler()?.grammar)
    }

    pub(in crate::database) fn bind_connection(&mut self) -> DatabaseResult<Connection> {
        self.executor.bind()?;
        Ok(self.executor.compiler()?.clone())
    }

    fn preview<T>(&self, operation: impl FnOnce(&Self) -> DatabaseResult<T>) -> DatabaseResult<T> {
        if let Some(connection) = self.executor.fixed()
            && (matches!(self.executor, Executor::Transaction(..))
                || query_connection_override(connection)?.is_none())
        {
            return operation(self);
        }
        let mut query = self.snapshot();
        query.executor.bind()?;
        operation(&query)
    }

    fn prepare_execution(&mut self) -> DatabaseResult<()> {
        self.executor.bind()?;
        self.apply_before_query_callbacks()
    }

    /// 创建显式原始 SQL 表达式。
    pub fn raw(&self, sql: impl Into<String>) -> Expression {
        Expression::new(sql)
    }

    /// 加入由类型化条件或 SQL 表达式组成的筛选条件。
    pub fn filter(mut self, conditions: impl super::IntoCondition) -> Self {
        if let Some(conditions) = conditions.into_condition() {
            self.predicates = self.predicates.append_local_scope(conditions);
        }
        self
    }

    pub(in crate::database) fn validate_predicate_bindings(&self) -> DatabaseResult<()> {
        self.predicates.validate_bindings()?;
        self.havings.validate_bindings()
    }

    /// 在同一连接或事务上重新构造空查询。
    pub fn new_query(self) -> Self {
        Self::new(self.executor, "")
    }

    /// 为括号内的 WHERE 条件构造查询，并继承外层查询的 FROM 来源。
    pub fn for_nested_where(&self) -> Builder<'static> {
        let mut query = self.subquery("");
        query.source = self.source.clone();
        query
    }

    /// 将另一条查询的 WHERE 条件及其绑定作为一个括号组加入当前查询。
    pub fn add_nested_where_query(mut self, mut query: Builder<'_>, or: bool) -> Self {
        let change = query
            .binding_changes
            .as_mut()
            .and_then(|changes| changes[3].take());
        self.predicates
            .nested(or, |_| query.predicates.with_binding_change(change), false);
        self
    }

    /// 将已有 WHERE 条件作为一个括号组，避免其中的 OR 越过后续附加的范围限制。
    pub fn group_predicates(mut self) -> Self {
        self.predicates = Conditions::default().where_nested(|_| self.predicates);
        self
    }

    pub(in crate::database) fn take_predicates(&mut self) -> Conditions {
        if self.predicates.is_empty() {
            return Conditions::default();
        }
        let predicates = std::mem::take(&mut self.predicates);
        let change = self
            .binding_changes
            .as_mut()
            .and_then(|changes| changes[3].take());
        if change.is_some() {
            return Conditions::default().where_nested(|_| predicates.with_binding_change(change));
        }
        predicates
    }

    pub fn from(mut self, source: impl Into<Source>) -> Self {
        self.replace_source(source.into().0);
        self
    }

    pub(in crate::database) fn has_columns(&self) -> bool {
        !self.columns.is_empty()
    }

    pub(in crate::database) fn has_grouping(&self) -> bool {
        !self.groups.is_empty() || !self.havings.is_empty()
    }

    /// 返回显式选择的列名和原始表达式，顺序与投影一致。
    pub fn get_columns(&self) -> Vec<&str> {
        self.columns.iter().map(Column::label).collect()
    }

    /// 替换投影并清除原投影的绑定。列名与表达式可放在同一个元组中。
    pub fn select<Kind>(mut self, columns: impl IntoSelections<Kind>) -> Self {
        self.columns = columns.into_selections();
        self.clear_binding_changes(0);
        self
    }

    /// 按顺序追加投影，跳过已经选中的同名列。首次追加标量子查询时保留来源的全部列。
    pub fn add_select<Kind>(mut self, columns: impl IntoSelections<Kind>) -> Self {
        let columns = columns.into_selections();
        if self.columns.is_empty() && columns.iter().any(Column::is_scalar_subquery) {
            let wildcard = self
                .source_qualifier()
                .map_or_else(|| "*".to_owned(), |qualifier| format!("{qualifier}.*"));
            self.columns.push(wildcard.into());
        }
        self.append_select_columns(columns)
    }

    fn append_select_columns(mut self, columns: impl IntoIterator<Item = Column>) -> Self {
        for column in columns {
            if let Column::Identifier(name) = &column
                && self.columns.iter().any(
                    |selected| matches!(selected, Column::Identifier(existing) if existing == name),
                )
            {
                continue;
            }
            self.columns.push(column);
        }
        self
    }

    pub fn select_raw(self, sql: &str, bindings: Vec<Value>) -> Self {
        self.add_select([Expression::new(sql).with_bindings(bindings)])
    }

    /// 设置 MySQL 只读 SELECT 的服务端超时秒数。传入 None 恢复默认值。
    pub fn timeout(mut self, seconds: Option<u32>) -> DatabaseResult<Self> {
        self.timeout_millis = match seconds {
            None => None,
            Some(seconds) => Some(
                seconds
                    .checked_mul(1000)
                    .filter(|millis| *millis > 0)
                    .ok_or(DatabaseError::InvalidQuery("查询超时秒数超出范围"))?,
            ),
        };
        Ok(self)
    }

    /// 追加带别名的表达式，保留独立绑定。
    pub fn select_expression(self, expression: Expression, alias: &str) -> DatabaseResult<Self> {
        Grammar::validate_identifier(alias)?;
        Ok(self.add_select([Column::grouped(expression).alias(alias)]))
    }

    pub fn distinct(mut self) -> Self {
        self.distinct = Distinct::All;
        self
    }

    /// 指定聚合去重列。PostgreSQL 普通查询也用这些列执行 DISTINCT ON。
    pub fn distinct_columns(
        mut self,
        columns: impl IntoIterator<Item = impl Into<Column>>,
    ) -> Self {
        let columns: Vec<_> = columns.into_iter().map(Into::into).collect();
        self.distinct = if columns.is_empty() {
            Distinct::None
        } else {
            Distinct::Columns(columns)
        };
        self
    }

    /// 按列或查询表达式分组。
    pub fn group_by(mut self, columns: impl IntoIterator<Item = impl Into<Column>>) -> Self {
        self.groups.extend(columns.into_iter().map(Into::into));
        self
    }

    pub fn group_by_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.groups
            .push(Column::Raw(Expression::new(sql).with_bindings(bindings)));
        self
    }

    /// 将聚合表达式和组合谓词追加到 HAVING。
    pub fn having(mut self, condition: impl super::IntoCondition) -> Self {
        if let Some(condition) = condition.into_condition() {
            self.havings.nested(false, |_| condition, false);
        }
        self
    }

    /// 按列名、比较运算符和值追加 HAVING 条件。
    pub fn having_column(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
        self.havings.compare(false, column, operator, value.into());
        self
    }

    pub fn or_having(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
        self.havings.compare(true, column, operator, value.into());
        self
    }

    pub fn having_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.havings.between(false, column, bounds, false);
        self
    }

    pub fn having_null(mut self, columns: &[&str]) -> Self {
        for column in columns {
            self.havings.null(false, column, false);
        }
        self
    }

    pub fn or_having_null(mut self, columns: &[&str]) -> Self {
        for column in columns {
            self.havings.null(true, column, false);
        }
        self
    }

    pub fn having_not_null(mut self, columns: &[&str]) -> Self {
        for column in columns {
            self.havings.null(false, column, true);
        }
        self
    }

    pub fn or_having_not_null(mut self, columns: &[&str]) -> Self {
        for column in columns {
            self.havings.null(true, column, true);
        }
        self
    }

    pub fn having_not_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.havings.between(false, column, bounds, true);
        self
    }

    pub fn or_having_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.havings.between(true, column, bounds, false);
        self
    }

    pub fn or_having_not_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
        self.havings.between(true, column, bounds, true);
        self
    }

    pub fn having_nested(
        self,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
    ) -> Self {
        let query = configure(self.for_nested_where());
        self.add_nested_having_query(query, false)
    }

    pub fn or_having_nested(
        self,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
    ) -> Self {
        let query = configure(self.for_nested_where());
        self.add_nested_having_query(query, true)
    }

    /// 将子查询的 HAVING 条件和绑定作为一个条件组加入当前查询。
    pub fn add_nested_having_query(mut self, mut query: Builder<'_>, or: bool) -> Self {
        let change = query
            .binding_changes
            .as_mut()
            .and_then(|changes| changes[5].take());
        self.havings
            .nested(or, |_| query.havings.with_binding_change(change), false);
        self
    }

    pub fn having_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.havings
            .raw(false, Expression::new(sql).with_bindings(bindings));
        self
    }

    pub fn or_having_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.havings
            .raw(true, Expression::new(sql).with_bindings(bindings));
        self
    }

    /// 按列名升序排列，或追加一个带方向的表达式。
    pub fn order_by(mut self, order: impl Into<Order>) -> Self {
        self.active_orders().push(order.into().0);
        self
    }

    /// 按列或表达式排序，方向由调用方提供。
    pub fn order_by_column(mut self, column: impl Into<Column>, direction: &str) -> Self {
        self.active_orders()
            .push(Order::column(column.into(), direction, false).0);
        self
    }

    pub fn order_by_desc(self, column: &str) -> Self {
        self.order_by_column(column, "desc")
    }

    pub(crate) fn order_by_full_text(
        mut self,
        columns: Vec<String>,
        term: String,
        options: super::FullTextOptions,
    ) -> Self {
        self.active_orders()
            .push(OrderClause::FullText(columns, term, options));
        self
    }

    /// 按给出的值顺序排序，未列出的值排在最后。
    pub fn in_order_of<V>(
        mut self,
        column: impl super::InOrderOfColumn<V>,
        values: impl IntoIterator<Item = V>,
    ) -> Self {
        let matches = column.order_matches(values);
        if !matches.is_empty() {
            self.active_orders().push(OrderClause::InOrderOf(matches));
        }
        self
    }

    pub fn order_by_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
        self.active_orders().push(OrderClause::Raw(
            Expression::new(sql).with_bindings(bindings),
        ));
        self
    }

    /// 清除查询和 UNION 的所有排序及其参数绑定。
    pub fn unordered(mut self) -> Self {
        self.clear_orders();
        self
    }

    fn clear_orders(&mut self) {
        self.orders.clear();
        self.union_orders.clear();
        self.clear_binding_changes(6);
        self.clear_binding_changes(8);
    }

    pub fn reorder(self) -> Self {
        self.unordered()
    }

    pub(in crate::database) fn search_key_union(
        self,
        key: &str,
        text: Conditions,
        full_text: Conditions,
    ) -> DatabaseResult<Self> {
        if !self.unions.is_empty() || !self.groups.is_empty() || self.group_limit.is_some() {
            return Ok(self.filter(super::any([text, full_text])));
        }

        // 两个分支继承筛选和连接。分页及行锁由读取模型的外层查询处理。
        let mut candidates = self.snapshot().unordered().select([key]);
        candidates.before_query.clear();
        candidates.limit = None;
        candidates.offset = None;
        candidates.lock = None;
        let mut full_text_keys = candidates.snapshot().filter(full_text);
        let mut keys = candidates.filter(text).union(&mut full_text_keys)?;
        self.where_in_sub(key, &mut keys)
    }

    pub fn reorder_desc(self, column: &str) -> Self {
        self.reorder().order_by_desc(column)
    }

    pub fn in_random_order(mut self, seed: Option<i64>) -> Self {
        self.active_orders()
            .push(OrderClause::Expression(Column::random(seed)));
        self
    }

    pub fn for_page_before_id(
        mut self,
        per_page: u64,
        last_id: Option<Value>,
        column: &str,
    ) -> Self {
        self.orders.retain(
            |order| !matches!(order, OrderClause::Column { column: Column::Identifier(name), .. } if name == column),
        );
        let query = match last_id.filter(|value| !matches!(value, Value::Null)) {
            Some(id) => self.r#where(column, "<", id),
            None => self.where_not_null(column),
        };
        query.order_by_desc(column).limit(per_page)
    }

    pub fn for_page_after_id(
        mut self,
        per_page: u64,
        last_id: Option<Value>,
        column: &str,
    ) -> Self {
        self.orders.retain(
            |order| !matches!(order, OrderClause::Column { column: Column::Identifier(name), .. } if name == column),
        );
        let query = match last_id.filter(|value| !matches!(value, Value::Null)) {
            Some(id) => self.r#where(column, ">", id),
            None => self.where_not_null(column),
        };
        query.order_by_column(column, "asc").limit(per_page)
    }

    pub fn latest(self, column: impl Into<Column>) -> Self {
        self.order_by_column(column, "desc")
    }

    pub fn oldest(self, column: impl Into<Column>) -> Self {
        self.order_by_column(column, "asc")
    }

    pub(in crate::database) fn qualifies_default_timestamp(&self) -> bool {
        !self.joins.is_empty()
            && self.unions.is_empty()
            && matches!(self.source, SourceKind::Table(_))
    }

    /// Limits the rows returned for each value of the partition column.
    pub fn group_limit(mut self, limit: u64, column: &str) -> Self {
        self.group_limit = Some(Box::new(GroupLimit {
            partition: column.into(),
            limit: Some(limit),
        }));
        self
    }

    pub(in crate::database) fn configure_relation_group_limit(mut self, partition: &str) -> Self {
        if self.group_limit.is_none() && (self.limit.is_some() || self.offset.is_some()) {
            self.group_limit = Some(Box::new(GroupLimit {
                partition: partition.into(),
                limit: self.limit.take(),
            }));
        }
        self
    }

    pub(in crate::database) fn grouped_relation_aggregate(
        mut self,
        column: &str,
        aggregate: Column,
    ) -> Self {
        self.groups.clear();
        self.limit = None;
        self.offset = None;
        self.group_limit = None;
        self.reorder()
            .select([
                col(column).alias("orm_relation_key"),
                aggregate.alias("orm_relation_value"),
            ])
            .group_by([column])
    }

    pub(in crate::database) fn supports_correlated_aggregate(&self) -> bool {
        matches!(self.source, SourceKind::Table(_))
            && self.unions.is_empty()
            && self.groups.is_empty()
            && self.havings.is_empty()
            && matches!(self.distinct, Distinct::None)
            && self.group_limit.is_none()
    }

    pub(in crate::database) fn has_relation_aggregate_joins(&self) -> bool {
        !self.joins.is_empty()
    }

    pub(in crate::database) fn uses_relation_qualifier(&self, qualifier: &str) -> bool {
        self.source_qualifier() == Some(qualifier)
            || self
                .joins
                .iter()
                .any(|join| join.source.qualifier() == Some(qualifier))
    }

    pub(in crate::database) fn relation_aggregate_source(mut self) -> Self {
        self.limit = None;
        self.offset = None;
        self.reorder()
    }

    pub fn limit(mut self, rows: u64) -> Self {
        if self.unions.is_empty() {
            self.limit = Some(rows);
        } else {
            self.union_limit = Some(rows);
        }
        self
    }

    pub fn take(self, rows: u64) -> Self {
        self.limit(rows)
    }

    /// 返回当前查询层的行数限制，包括联合查询的外层限制。
    pub fn get_limit(&self) -> Option<u64> {
        if self.unions.is_empty() {
            self.limit
        } else {
            self.union_limit
        }
    }

    pub fn offset(mut self, rows: u64) -> Self {
        if self.unions.is_empty() {
            self.offset = Some(rows);
        } else {
            self.union_offset = Some(rows);
        }
        self
    }

    pub fn skip(self, rows: u64) -> Self {
        self.offset(rows)
    }

    /// 返回当前查询层的偏移，包括联合查询的外层偏移。
    pub fn get_offset(&self) -> Option<u64> {
        if self.unions.is_empty() {
            self.offset
        } else {
            self.union_offset
        }
    }

    pub fn for_page(self, page: u64, per_page: u64) -> Self {
        self.offset(page.saturating_sub(1).saturating_mul(per_page))
            .limit(per_page)
    }

    /// 应用可复用的查询子句，同时保留当前连接或事务。
    pub fn scope(self, clauses: impl FnOnce(Self) -> Self) -> Self {
        clauses(self)
    }

    /// 条件成立时应用查询子句。
    pub fn when(self, condition: bool, clauses: impl FnOnce(Self) -> Self) -> Self {
        if condition { clauses(self) } else { self }
    }

    /// 可选值存在时，将其传给查询子句。
    pub fn when_some<V>(self, value: Option<V>, clauses: impl FnOnce(Self, V) -> Self) -> Self {
        match value {
            Some(value) => clauses(self, value),
            None => self,
        }
    }

    /// 从写连接读取此查询，事务查询继续沿用其物理连接。
    pub const fn use_write_connection(mut self) -> Self {
        self.use_write = true;
        self
    }

    pub(crate) const fn uses_write_connection(&self) -> bool {
        self.use_write || self.lock.is_some()
    }

    /// `use_write_connection` 的兼容入口。
    pub fn use_write_pdo(self) -> Self {
        self.use_write_connection()
    }

    pub fn use_index(self, index: &str) -> Self {
        self.with_index_hint(IndexHintKind::Use, index)
    }

    pub fn force_index(self, index: &str) -> Self {
        self.with_index_hint(IndexHintKind::Force, index)
    }

    pub fn ignore_index(self, index: &str) -> Self {
        self.with_index_hint(IndexHintKind::Ignore, index)
    }

    fn with_index_hint(mut self, kind: IndexHintKind, index: &str) -> Self {
        self.index_hint = Some((kind, index.to_owned()));
        self
    }

    fn compile_table_hints(
        &self,
        sql: &mut String,
        lock: Option<&(QueryLock, super::LockWait)>,
    ) -> DatabaseResult<()> {
        let hint = self
            .index_hint
            .as_ref()
            .map(|(kind, name)| (*kind, name.as_str()));
        self.grammar()?.table_hints(hint, lock, sql)
    }

    /// Routes a pessimistic locking read through the write connection.
    pub fn lock(mut self, lock: impl Into<QueryLock>) -> Self {
        self.lock = Some((lock.into(), super::LockWait::Block));
        self.use_write_connection()
    }

    /// 跳过已锁定的行，未指定锁时使用更新锁。
    pub fn skip_locked(self) -> Self {
        self.wait_for_lock(super::LockWait::SkipLocked)
    }

    /// 无法立即取得锁时让数据库返回错误。
    pub fn no_wait(self) -> Self {
        self.wait_for_lock(super::LockWait::NoWait)
    }

    fn wait_for_lock(mut self, wait: super::LockWait) -> Self {
        self.lock.get_or_insert((QueryLock::Exclusive, wait)).1 = wait;
        self.use_write_connection()
    }

    pub fn lock_for_update(self) -> Self {
        self.lock(true)
    }

    pub fn shared_lock(self) -> Self {
        self.lock(false)
    }

    pub(in crate::database) fn shared_lock_if_unlocked(self) -> Self {
        if self.lock.is_none() {
            self.shared_lock()
        } else {
            self
        }
    }

    /// 回调返回修改后的查询，沿用 Builder 的所有权链式接口。
    pub fn before_query(
        mut self,
        callback: impl for<'a> Fn(Builder<'a>) -> DatabaseResult<Builder<'a>> + Send + Sync + 'static,
    ) -> Self {
        self.before_query.push(Arc::new(callback));
        self
    }
    pub fn after_query(
        mut self,
        callback: impl Fn(Vec<Row>) -> DatabaseResult<Vec<Row>> + Send + Sync + 'static,
    ) -> Self {
        self.after_query.push(Arc::new(callback));
        self
    }
    /// 复制查询结构，保留连接的独占借用；回调失败时原查询及事务仍有效。
    fn snapshot(&self) -> Builder<'static> {
        let inherited = matches!(&self.executor, Executor::Detached(_, true));
        Builder {
            executor: Executor::Detached(self.executor.target(), inherited),
            source: self.source.clone(),
            joins: self.joins.clone(),
            unions: self.unions.clone(),
            retained_from: self.retained_from.clone(),
            union_orders: self.union_orders.clone(),
            union_limit: self.union_limit,
            union_offset: self.union_offset,
            lock: self.lock.clone(),
            index_hint: self.index_hint.clone(),
            columns: self.columns.clone(),
            distinct: self.distinct.clone(),
            predicates: self.predicates.clone(),
            groups: self.groups.clone(),
            havings: self.havings.clone(),
            orders: self.orders.clone(),
            limit: self.limit,
            offset: self.offset,
            group_limit: self.group_limit.clone(),
            timeout_millis: self.timeout_millis,
            use_write: self.use_write,
            before_query: self.before_query.clone(),
            after_query: self.after_query.clone(),
            after_pluck: self.after_pluck.clone(),
            after_keyed_pluck: self.after_keyed_pluck.clone(),
            binding_changes: self.binding_changes.clone(),
            binary_text_column: self.binary_text_column.clone(),
        }
    }

    pub(in crate::database) fn eager_snapshot(
        &self,
        connection: Option<&Connection>,
    ) -> Builder<'static> {
        let mut query = self.snapshot();
        if let Some(connection) = connection {
            query.executor = Executor::Connection(connection.clone());
        }
        query
    }

    pub(in crate::database) fn specified_eager_connection(
        &self,
    ) -> DatabaseResult<Option<Connection>> {
        match self.executor.target() {
            QueryTarget::Connection(connection) => Ok(Some(connection)),
            QueryTarget::Deferred(source @ DeferredConnection::Name(Some(_))) => {
                source.resolve().map(Some)
            }
            QueryTarget::Deferred(_) => Ok(None),
        }
    }

    /// 复制查询并在原执行上下文中使用副本；事务查询的副本独占借用同一事务。
    pub fn clone_query(&mut self) -> Builder<'_> {
        let mut query = self.snapshot();
        query.executor = match &mut self.executor {
            Executor::Connection(connection) => Executor::Connection(connection.clone()),
            Executor::Transaction(transaction, name) => {
                Executor::Transaction(transaction, name.clone())
            }
            Executor::Deferred(name) => Executor::Deferred(name.clone()),
            Executor::Detached(target, inherited) => Executor::Detached(target.clone(), *inherited),
        };
        query
    }

    pub(in crate::database) fn clone_connection_query(&self) -> DatabaseResult<Builder<'static>> {
        let executor = match &self.executor {
            Executor::Connection(connection) => Executor::Connection(connection.clone()),
            Executor::Deferred(name) => Executor::Deferred(name.clone()),
            Executor::Detached(target, inherited) => Executor::Detached(target.clone(), *inherited),
            Executor::Transaction(..) => {
                return Err(DatabaseError::InvalidQuery(
                    "cannot clone a transaction query",
                ));
            }
        };
        let mut query = self.snapshot();
        query.executor = executor;
        Ok(query)
    }
    pub fn apply_before_query_callbacks(&mut self) -> DatabaseResult<()> {
        let callbacks = self.before_query.clone();
        for callback in callbacks {
            let mut changed = callback(self.snapshot())?;
            std::mem::swap(&mut self.executor, &mut changed.executor);
            *self = changed;
        }
        self.before_query.clear();
        Ok(())
    }
    pub fn apply_after_query_callbacks(&self, mut rows: Vec<Row>) -> DatabaseResult<Vec<Row>> {
        for callback in &self.after_query {
            rows = callback(rows)?;
        }
        Ok(rows)
    }
    pub fn to_raw_sql(&mut self) -> DatabaseResult<String> {
        self.apply_before_query_callbacks()?;
        self.preview(|query| {
            let (sql, bindings) = query.compile(None)?;
            let connection = query.executor.compiler()?;
            if connection.is_postgres() {
                return crate::database::bindings::render_postgres_builder_query(&sql, bindings);
            }
            crate::database::bindings::render_query(
                &sql,
                &crate::database::events::QueryBindings::Positional(bindings),
                !connection.is_sqlite(),
            )
        })
    }

    /// 向标准输出写入 SQL 模板和绑定值，保留查询用于后续执行。
    pub fn dump(&mut self) -> DatabaseResult<&mut Self> {
        self.dump_with(&[])
    }

    /// 在查询诊断后追加指定的调试值。
    pub fn dump_with(&mut self, context: &[&dyn std::fmt::Debug]) -> DatabaseResult<&mut Self> {
        self.dump_to(std::io::stdout().lock(), context)
    }

    /// 将查询和附加调试值写入调用方指定的输出。
    pub fn dump_to(
        &mut self,
        mut output: impl std::io::Write,
        context: &[&dyn std::fmt::Debug],
    ) -> DatabaseResult<&mut Self> {
        let dump = self.query_dump()?;
        writeln!(output, "{dump}").map_err(DatabaseError::QueryDiagnosticIo)?;
        for value in context {
            writeln!(output, "{value:#?}").map_err(DatabaseError::QueryDiagnosticIo)?;
        }
        Ok(self)
    }

    /// 通过诊断错误返回 SQL 模板和绑定值，传播后终止当前操作。
    pub fn dd(&mut self) -> DatabaseResult<std::convert::Infallible> {
        Err(DatabaseError::DumpAndDie(self.query_dump()?))
    }

    fn query_dump(&mut self) -> DatabaseResult<String> {
        self.apply_before_query_callbacks()?;
        let (sql, bindings) = self.compile(None)?;
        Ok(format!("{sql}\n{bindings:?}"))
    }

    /// 向标准输出写入嵌入绑定值的 SQL，保留查询用于后续执行。
    pub fn dump_raw_sql(&mut self) -> DatabaseResult<&mut Self> {
        self.dump_raw_sql_to(std::io::stdout().lock())
    }

    /// 向指定输出写入嵌入绑定值的 SQL。
    pub fn dump_raw_sql_to(
        &mut self,
        mut output: impl std::io::Write,
    ) -> DatabaseResult<&mut Self> {
        let sql = self.to_raw_sql()?;
        writeln!(output, "{sql}").map_err(DatabaseError::QueryDiagnosticIo)?;
        Ok(self)
    }

    /// 通过诊断错误返回嵌入绑定值的 SQL，以便调用方用 `?` 终止当前操作。
    pub fn dd_raw_sql(&mut self) -> DatabaseResult<std::convert::Infallible> {
        Err(DatabaseError::DumpAndDie(self.to_raw_sql()?))
    }

    /// 预览当前连接的 SQL 与同一次编译产生的绑定，不执行查询。
    pub fn to_sql(&self) -> DatabaseResult<super::Sql> {
        let mut query = self.snapshot();
        query.executor = Executor::Connection(self.executor.resolve()?);
        query.apply_before_query_callbacks()?;
        let (text, bindings) = query.compile_with_database(None, None)?;
        let grammar = query.grammar()?;
        let parameters = crate::database::Bindings::Positional(&bindings);
        let text = if grammar.is_postgres() {
            parameters.prepare_postgres(&text)?.sql.into_owned()
        } else if grammar.is_sql_server() {
            parameters
                .prepare(&text, false)?
                .sql_server()
                .sql
                .into_owned()
        } else {
            text
        };
        Ok(super::Sql { text, bindings })
    }

    pub fn get_bindings(&self) -> DatabaseResult<Vec<Value>> {
        self.compile(None).map(|(_, bindings)| bindings)
    }

    /// 将当前 SELECT 和绑定转换为可读取原生驱动结果的查询。
    /// 转换时解析连接和编译语句，失败会在运行返回的查询时报告。
    #[track_caller]
    pub fn into_query(mut self) -> Query<'connection> {
        let (sql, bindings) = match self.prepare_execution().and_then(|()| self.compile(None)) {
            Ok(compiled) => compiled,
            Err(error) => return Query::failed(error),
        };
        let source = match self.executor {
            Executor::Connection(connection) => {
                crate::database::typed_query::Source::Connection(connection)
            }
            Executor::Transaction(transaction, _) => {
                crate::database::typed_query::Source::Transaction(
                    crate::database::typed_query::TransactionHandle::Borrowed(transaction),
                )
            }
            Executor::Detached(..) => {
                return Query::failed(DatabaseError::InvalidQuery("detached subquery"));
            }
            Executor::Deferred(_) => {
                return Query::failed(DatabaseError::InvalidQuery("查询连接尚未解析"));
            }
        };
        let query = Query::from_compiled_select(source, sql, bindings);
        if self.use_write || self.lock.is_some() {
            query.use_write_connection()
        } else {
            query
        }
    }

    /// 返回数据库对当前查询生成的 EXPLAIN 行。
    #[track_caller]
    pub fn explain(mut self) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.executor.bind()?;
            if self.grammar()?.is_sql_server() {
                return Err(DatabaseError::UnsupportedOperation("SQL Server EXPLAIN"));
            }
            self.apply_before_query_callbacks()?;
            let (sql, bindings) = self.compile(None)?;
            self.execute(&format!("EXPLAIN {sql}"), &bindings).await
        })
    }

    /// 用非空页和从 1 开始的页码调用回调，回调返回 false 时停止。
    #[track_caller]
    pub fn chunk_with<Fut>(
        mut self,
        count: u64,
        mut callback: impl FnMut(Vec<Row>, u64) -> Fut,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let mut pages = self.chunk_pages(count, false);
            let mut page = 1;
            while let Some(rows) = pages.try_next().await? {
                if !callback(rows, page).await? {
                    return Ok(false);
                }
                page += 1;
            }
            Ok(true)
        })
    }

    fn chunk_pages(&mut self, count: u64, lazy: bool) -> DatabaseCursor<'_, Vec<Row>> {
        self.chunk_pages_with(count, lazy, None, |rows| {
            let length = rows.len();
            std::future::ready(Ok((rows, length)))
        })
    }

    pub(in crate::database) fn chunk_pages_with<'a, T, Fut>(
        &'a mut self,
        count: u64,
        lazy: bool,
        model_key: Option<&'a str>,
        mut map: impl FnMut(Vec<Row>) -> Fut + Send + 'a,
    ) -> DatabaseCursor<'a, T>
    where
        T: Send + 'a,
        Fut: Future<Output = DatabaseResult<(T, usize)>> + Send + 'a,
    {
        Box::pin(async_stream::try_stream! {
            if count == 0 {
                Err(DatabaseError::InvalidQuery("chunk size must be positive"))?;
            }
            self.prepare_execution()?;
            if let Some(key) = model_key {
                self.add_default_page_order(key);
            }
            if self.active_orders().is_empty() {
                Err(DatabaseError::InvalidQuery("chunk requires an order by clause"))?;
            }
            let (mut offset, mut remaining) = if self.unions.is_empty() {
                (self.offset.unwrap_or(0), self.limit.unwrap_or(u64::MAX))
            } else {
                (self.union_offset.unwrap_or(0), self.union_limit.unwrap_or(u64::MAX))
            };
            while remaining != 0 {
                let size = count.min(remaining);
                if self.unions.is_empty() {
                    self.limit = Some(size);
                    self.offset = Some(offset);
                } else {
                    self.union_limit = Some(size);
                    self.union_offset = Some(offset);
                }
                let (sql, bindings) = self.compile(None)?;
                let mut rows = self.execute(&sql, &bindings).await?;
                self.remove_group_rank(&mut rows)?;
                let rows = self.apply_after_query_callbacks(rows)?;
                let (batch, length) = map(rows).await?;
                let length = length as u64;
                if length == 0 {
                    break;
                }
                yield batch;
                if length < count || (!lazy && length != count) {
                    break;
                }
                remaining = remaining.saturating_sub(length);
                if remaining != 0 {
                    offset = offset.checked_add(count).ok_or(DatabaseError::InvalidQuery("chunk offset overflow"))?;
                }
            }
        })
    }

    /// 捕获当前查询和连接，把每一行解码为 `T`。
    #[track_caller]
    pub fn get<T: FromRow>(&self) -> impl Future<Output = DatabaseResult<Vec<T>>> + use<T> {
        let query = self.read_query(|query| query);
        async move { query.select_as::<T>().await }
    }

    /// 执行查询并将结果作为框架行交给已注册的回调。
    #[track_caller]
    pub fn get_rows(mut self) -> impl Future<Output = DatabaseResult<Vec<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.execute_rows().await
        })
    }

    pub(in crate::database) async fn execute_rows(&mut self) -> DatabaseResult<Vec<Row>> {
        self.prepare_execution()?;
        let (sql, bindings) = self.compile(None)?;
        let mut rows = self.execute(&sql, &bindings).await?;
        self.remove_group_rank(&mut rows)?;
        self.apply_after_query_callbacks(rows)
    }

    /// 捕获当前查询和连接，逐行解码为 `T`，遇到首个查询或解码错误时结束。
    #[track_caller]
    pub fn cursor<T: FromRow + Send + 'static>(&self) -> DatabaseCursor<'static, T> {
        self.read_query(|query| query).cursor_as::<T>()
    }

    #[track_caller]
    fn read_query(
        &self,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
    ) -> Query<'static> {
        match self.typed_snapshot() {
            Ok((query, tx)) => configure(query).into_read_query(tx),
            Err(error) => Query::failed(error),
        }
    }

    fn typed_snapshot(&self) -> DatabaseResult<(Builder<'static>, Option<&Transaction>)> {
        if let Executor::Transaction(transaction, _) = &self.executor {
            let mut query = self.snapshot();
            query.executor = Executor::Connection(self.executor.compiler()?.clone());
            Ok((query, Some(transaction)))
        } else {
            Ok((self.clone_connection_query()?, None))
        }
    }

    #[track_caller]
    fn into_read_query(mut self, transaction: Option<&Transaction>) -> Query<'connection> {
        use crate::database::typed_query::{Source, TransactionHandle};
        let Some(tx) = transaction else {
            return self.into_query();
        };
        // 捕获当前事务层级；即使延迟执行也不能改从连接池读取。
        let (sql, bindings) = match self.prepare_execution().and_then(|()| self.compile(None)) {
            Ok(compiled) => compiled,
            Err(error) => return Query::failed(error),
        };
        let source = Source::Transaction(TransactionHandle::View(Box::new(tx.query_view())));
        Query::from_compiled_select(source, sql, bindings)
    }

    /// 逐行读取框架 `Row`，并应用构建器注册的结果回调。
    #[track_caller]
    pub fn cursor_rows(mut self) -> DatabaseCursor<'connection> {
        Box::pin(crate::database::events::stream_with_query_caller(
            std::panic::Location::caller(),
            async_stream::try_stream! {
            self.prepare_execution()?;
            let grouped = self.group_limit.is_some();
            let (sql, bindings) = self.compile(None)?;
            let callbacks = self.after_query.clone();
            let mut rows = match &mut self.executor {
                Executor::Connection(connection) =>
                    connection.cursor_with_mode(&sql, &bindings, self.use_write),
                Executor::Transaction(transaction, _) => transaction.cursor(&sql, &bindings),
                Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery"))?,
                Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析"))?,
            };
            while let Some(mut row) = rows.try_next().await? {
                if grouped {
                    row.remove_last_column()?;
                }
                let mut mapped = vec![row];
                for callback in &callbacks { mapped = callback(mapped)?; }
                if let Some(row) = mapped.into_iter().next() { yield row; }
            }
            },
        ))
    }

    fn remove_group_rank(&self, rows: &mut [Row]) -> DatabaseResult<()> {
        if self.group_limit.is_some() {
            rows.iter_mut().try_for_each(Row::remove_last_column)?;
        }
        Ok(())
    }

    fn compile_group_limit(
        &self,
        group: &GroupLimit,
        database: Option<&str>,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        if !self.unions.is_empty() {
            return Err(DatabaseError::InvalidQuery("group limit with union"));
        }
        let partition = self.grammar()?.column(&group.partition)?;
        let rank = self.grammar()?.quote("orm_row")?;
        let alias = self.grammar()?.quote("orm_table")?;
        let mut window = format!("row_number() over (partition by {partition}");
        let mut window_bindings = Vec::new();
        self.compile_orders(&self.orders, &mut window, &mut window_bindings)?;
        self.change_bindings(6, &mut window_bindings, 0);
        write!(window, ") as {rank}").expect("writing to String");
        let rank_projection = Expression::new(window).with_bindings(window_bindings);
        let (sql, mut bindings) =
            self.compile_components(None, database, Some(&rank_projection))?;
        let mut wrapped = format!("select * from ({sql}) as {alias}");
        let bound = |value: u64| Value::Integer(i64::try_from(value).unwrap_or(i64::MAX));
        if let Some(limit) = group.limit {
            write!(wrapped, " where {rank} <= ?").expect("writing to String");
            bindings.push(bound(self.offset.unwrap_or(0).saturating_add(limit)));
        }
        if let Some(offset) = self.offset {
            let separator = if group.limit.is_some() {
                "and"
            } else {
                "where"
            };
            write!(wrapped, " {separator} {rank} > ?").expect("writing to String");
            bindings.push(bound(offset));
        }
        write!(wrapped, " order by {rank}").expect("writing to String");
        Ok((wrapped, bindings))
    }

    pub(crate) fn get_with_transaction<'a>(
        self,
        transaction: Option<&'a mut Transaction>,
    ) -> crate::database::DatabaseFuture<'a, DatabaseResult<Vec<Row>>>
    where
        'connection: 'a,
    {
        Box::pin(async move {
            let mut query = self;
            let connection = query.bind_connection()?;
            match transaction {
                Some(tx) if tx.belongs_to(&connection) => {
                    query.in_transaction(tx)?.get_rows().await
                }
                _ => query.get_rows().await,
            }
        })
    }

    /// 读取并解码首条匹配记录。没有匹配时返回 `None`。
    #[track_caller]
    pub fn first<T: FromRow>(&self) -> impl Future<Output = DatabaseResult<Option<T>>> + use<T> {
        let query = self.read_query(|query| query.limit(1));
        async move { query.select_one_as::<T>().await }
    }

    /// 读取首条框架行，并应用已注册的结果回调。
    #[track_caller]
    pub fn first_row(self) -> impl Future<Output = DatabaseResult<Option<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            Ok(self.limit(1).get_rows().await?.into_iter().next())
        })
    }

    #[track_caller]
    pub fn sole<T: FromRow>(&self) -> impl Future<Output = DatabaseResult<T>> + use<T> {
        let query = self.read_query(|query| query.limit(2));
        async move { sole_result(query.select_as::<T>().await?) }
    }

    #[track_caller]
    pub fn sole_row(self) -> impl Future<Output = DatabaseResult<Row>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            sole_result(self.limit(2).get_rows().await?)
        })
    }

    #[track_caller]
    pub fn sole_value(
        self,
        column: impl Into<Column>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let query = if self.has_columns() {
                self
            } else {
                self.select([column])
            };
            let row = query.sole_row().await?;
            row.get_at(0).cloned().ok_or(DatabaseError::InvalidScalar)
        })
    }

    pub(in crate::database) async fn pluck_projected_column(
        self,
        column: Column,
    ) -> DatabaseResult<Vec<Value>> {
        let Column::Identifier(source) = &column else {
            return Err(DatabaseError::InvalidScalar);
        };
        if !self.unions.is_empty() {
            // 联合的各分支必须保留同形投影，只读取最终结果中对应的列。
            let output = self
                .columns
                .iter()
                .filter_map(|selected| match selected {
                    Column::Identifier(name) => name.split_once(" as "),
                    _ => None,
                })
                .find_map(|(name, alias)| (name == source).then_some(alias))
                .unwrap_or_else(|| pluck_output(source))
                .to_owned();
            return projected_values(self.get_rows().await?, &output);
        }
        if self.columns.iter().any(|selected| {
            selected.pluck_output().is_some_and(|output| {
                self.orders.iter().any(|order| {
                    matches!(order, OrderClause::Column { column: Column::Identifier(name), .. } if name == output && name != source)
                })
            })
        }) {
            // 排序表达式的别名仍由原投影提供。
            let alias = "orm_pluck_value";
            let query = self.add_select([format!("{source} as {alias}")]);
            return projected_values(query.get_rows().await?, alias);
        }
        self.select([column])
            .get_rows()
            .await?
            .into_iter()
            .map(Row::scalar)
            .collect()
    }

    #[track_caller]
    pub fn find<T: FromRow + Send + 'static>(
        &self,
        id: impl super::IntoExpr,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        let query = self.read_query(|query| query.filter(col("id").eq(id)).limit(1));
        Box::pin(async move { query.select_one_as::<T>().await })
    }

    #[track_caller]
    pub fn find_row(
        self,
        id: impl Into<Value>,
    ) -> impl Future<Output = DatabaseResult<Option<Row>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.r#where("id", "=", id).first_row().await
        })
    }

    #[track_caller]
    pub fn find_or<T, Fut>(
        self,
        id: impl Into<Value>,
        callback: impl FnOnce() -> Fut,
    ) -> impl Future<Output = DatabaseResult<super::FindOr<T>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            match self.find_row(id).await? {
                Some(row) => Ok(super::FindOr::Found(row)),
                None => callback().await.map(super::FindOr::Callback),
            }
        })
    }

    /// 以框架值读取首行，保留现有投影及结果回调。
    #[track_caller]
    pub fn value_untyped(
        self,
        column: impl Into<Column>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        let column = column.into();
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let query = if self.has_columns() {
                self
            } else {
                self.select([column])
            };
            Ok(query
                .first_row()
                .await?
                .and_then(|row| row.get_at(0).cloned())
                .unwrap_or(Value::Null))
        })
    }

    #[track_caller]
    pub fn raw_value(
        self,
        expression: &str,
        bindings: Vec<Value>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            Ok(self
                .select_raw(expression, bindings)
                .first_row()
                .await?
                .and_then(|row| row.get_at(0).cloned())
                .unwrap_or(Value::Null))
        })
    }

    #[track_caller]
    pub fn exists_or<T, Fut>(
        self,
        callback: impl FnOnce() -> Fut,
    ) -> impl Future<Output = DatabaseResult<super::ExistsOr<T>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            if self.exists().await? {
                Ok(super::ExistsOr::Satisfied)
            } else {
                callback().await.map(super::ExistsOr::Callback)
            }
        })
    }

    #[track_caller]
    pub fn doesnt_exist_or<T, Fut>(
        self,
        callback: impl FnOnce() -> Fut,
    ) -> impl Future<Output = DatabaseResult<super::ExistsOr<T>>>
    where
        Fut: Future<Output = DatabaseResult<T>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            if self.doesnt_exist().await? {
                Ok(super::ExistsOr::Satisfied)
            } else {
                callback().await.map(super::ExistsOr::Callback)
            }
        })
    }

    /// 注册在取列完成后处理非空标量列表的回调。
    #[must_use]
    pub fn after_pluck(
        mut self,
        callback: impl Fn(Vec<Value>) -> DatabaseResult<Vec<Value>> + Send + Sync + 'static,
    ) -> Self {
        self.after_pluck.push(Arc::new(callback));
        self
    }

    /// 注册在取列和重复键覆盖完成后处理非空集合的回调。
    #[must_use]
    pub fn after_keyed_pluck(
        mut self,
        callback: impl Fn(Collection<Value>) -> DatabaseResult<Collection<Value>>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        self.after_keyed_pluck.push(Arc::new(callback));
        self
    }

    pub(in crate::database) fn apply_after_pluck(
        &self,
        mut values: Vec<Value>,
    ) -> DatabaseResult<Vec<Value>> {
        if !values.is_empty() {
            for callback in &self.after_pluck {
                values = callback(values)?;
            }
        }
        Ok(values)
    }

    pub(in crate::database) fn apply_after_keyed_pluck(
        &self,
        mut values: Collection<Value>,
    ) -> DatabaseResult<Collection<Value>> {
        if !values.is_empty() {
            for callback in &self.after_keyed_pluck {
                values = callback(values)?;
            }
        }
        Ok(values)
    }

    /// 读取一列框架值，保留行回调和取列回调。
    #[track_caller]
    pub fn pluck_values(self, column: &str) -> impl Future<Output = DatabaseResult<Vec<Value>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let output = pluck_output(column);
            let mut query = if self.has_columns() {
                self
            } else {
                self.select([column])
            };
            let values = query
                .execute_rows()
                .await?
                .into_iter()
                .map(|row| pluck_column(&row, output).cloned())
                .collect::<DatabaseResult<Vec<_>>>()?;
            query.apply_after_pluck(values)
        })
    }

    /// 以指定列为键取值，重复键使用最后一行的值。
    #[track_caller]
    pub fn pluck_keyed(
        self,
        column: &str,
        key: &str,
    ) -> impl Future<Output = DatabaseResult<Collection<Value>>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let mut query = if self.has_columns() {
                self
            } else if key == column {
                self.select([column])
            } else {
                self.select([column, key])
            };
            let (output, key_output) = (pluck_output(column), pluck_output(key));
            let mut values = Collection::new();
            for row in query.execute_rows().await? {
                let key = pluck_column(&row, key_output)?.clone();
                let value = pluck_column(&row, output)?.clone();
                values.put(crate::database::value::pluck_array_key(key)?, value);
            }
            query.apply_after_keyed_pluck(values)
        })
    }

    /// 按查询结果的顺序拼接指定列。
    #[track_caller]
    pub fn implode(self, column: &str, glue: &str) -> impl Future<Output = DatabaseResult<String>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let values = self.pluck_values(column).await?;
            let mut result = String::new();
            for (index, value) in values.into_iter().enumerate() {
                if index > 0 {
                    result.push_str(glue);
                }
                match value {
                    Value::Null | Value::Bool(false) => {}
                    Value::Bool(true) => result.push('1'),
                    Value::Integer(value) => write!(result, "{value}").expect("写入字符串"),
                    Value::Unsigned(value) => write!(result, "{value}").expect("写入字符串"),
                    Value::Real(value) => result.push_str(&crate::support::php_float_string(value)),
                    Value::Text(value) => result.push_str(&value),
                    Value::Bytes(bytes) => {
                        result.push_str(std::str::from_utf8(&bytes).map_err(|_| {
                            DatabaseError::InvalidQuery("无法拼接非 UTF-8 二进制列值")
                        })?)
                    }
                    Value::Json(value) => write!(result, "{value}").expect("写入字符串"),
                    Value::RawJson(value) => result.push_str(value.0.get()),
                    Value::InvalidJson(_) => {
                        return Err(DatabaseError::InvalidQuery("JSON 参数序列化失败"));
                    }
                }
            }
            Ok(result)
        })
    }

    fn scalar_snapshot(&self) -> DatabaseResult<ScalarSnapshot> {
        match &self.executor {
            Executor::Transaction(transaction, name) => Ok((
                self.snapshot(),
                Some((transaction.query_view(), name.clone())),
            )),
            _ => Ok((self.clone_connection_query()?, None)),
        }
    }

    #[track_caller]
    pub fn exists(&self) -> impl Future<Output = DatabaseResult<bool>> + use<'connection> {
        let snapshot = self.scalar_snapshot();
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let mut view;
            let (mut query, transaction) = snapshot?;
            if let Some((transaction, name)) = transaction {
                view = transaction;
                query.executor = Executor::Transaction(&mut view, name);
            }
            query.exists_query().await
        })
    }

    async fn exists_query(&mut self) -> DatabaseResult<bool> {
        self.prepare_execution()?;
        // 分组限额依赖窗口排序；加锁查询的排序可能决定锁定哪些记录。
        if self.group_limit.is_none() && self.lock.is_none() {
            self.clear_orders();
        }
        if (!self.groups.is_empty() || !self.havings.is_empty())
            && self.columns.is_empty()
            && self.unions.is_empty()
            && self.group_limit.is_none()
        {
            self.select_implicit_group_projection();
        }
        if self.grammar()?.is_sql_server() {
            let query = self
                .snapshot()
                .select([Expression::new("1 as [exists]")])
                .limit(1);
            let (sql, bindings) = query.compile_select(None, None)?;
            return Ok(!self.execute(&sql, &bindings).await?.is_empty());
        }
        let (sql, bindings) = self.compile_select(None, None)?;
        let alias = self.grammar()?.column("exists")?;
        let sql = self.apply_select_timeout(format!("select exists({sql}) as {alias}"))?;
        let rows = self.execute(&sql, &bindings).await?;
        match first_value(rows)? {
            Value::Integer(value) => Ok(value != 0),
            Value::Unsigned(value) => Ok(value != 0),
            Value::Bool(value) => Ok(value),
            _ => Err(DatabaseError::InvalidQuery("exists result")),
        }
    }

    #[track_caller]
    pub fn doesnt_exist(&self) -> impl Future<Output = DatabaseResult<bool>> + use<'connection> {
        let exists = self.exists();
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            exists.await.map(|value| !value)
        })
    }

    /// 统计查询返回的行或分组，包含去重、分页与 UNION 的影响。
    #[track_caller]
    pub fn count(&self) -> impl Future<Output = DatabaseResult<u64>> + use<'connection> {
        let snapshot = self.scalar_snapshot();
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let mut view;
            let (mut query, transaction) = snapshot?;
            if let Some((transaction, name)) = transaction {
                view = transaction;
                query.executor = Executor::Transaction(&mut view, name);
            }
            query.count_result_rows().await
        })
    }

    /// 对指定列执行 SQL COUNT，忽略列值为 NULL 的行。
    #[track_caller]
    pub fn count_column(self, column: &str) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            count_value(self.aggregate("count", column).await?)
                .ok_or(DatabaseError::InvalidQuery("count result"))
        })
    }

    async fn count_result_rows(mut self) -> DatabaseResult<u64> {
        self.prepare_execution()?;
        let grouped = self.has_grouping();
        let paged = self.get_limit().is_some() || self.get_offset().is_some();
        let distinct = !matches!(self.distinct, Distinct::None);
        let locked = self.has_aggregate_lock()?;
        if !locked {
            self.lock = None;
        }
        let derived =
            grouped || paged || distinct || !self.unions.is_empty() || self.group_limit.is_some();
        if !paged {
            self = self.reorder();
        }
        self.resolve_aggregate_union(None, None).await?;
        if !derived && !locked {
            let (sql, bindings) =
                self.compile_with_database(Some(("count", &["*".into()])), None)?;
            return self.execute_row_count(&sql, &bindings).await;
        }

        if !derived {
            self = self.select([Expression::new("1 as aggregate_row")]);
        }
        if self.columns.is_empty()
            && self.unions.is_empty()
            && self.group_limit.is_none()
            && (grouped || !distinct)
        {
            self.select_implicit_group_projection();
        }
        if self.grammar()?.is_mysql() && self.unions.is_empty() && self.group_limit.is_none() {
            self.normalize_mysql_count_projection().await?;
        }
        let (inner, bindings) = self.compile_select(None, None)?;
        let table = self.grammar()?.table("aggregate_table")?;
        let sql = self.apply_select_timeout(format!(
            "select count(*) as aggregate from ({inner}) as {table}"
        ))?;
        self.execute_row_count(&sql, &bindings).await
    }

    fn select_implicit_group_projection(&mut self) {
        if matches!(self.distinct, Distinct::All) {
            self.distinct = Distinct::None;
        }
        let expression = if self.groups.is_empty() && !self.havings.is_empty() {
            "count(*) as aggregate_row"
        } else {
            "1 as aggregate_row"
        };
        self.columns.push(Expression::new(expression).into());
    }

    async fn execute_row_count(&mut self, sql: &str, bindings: &[Value]) -> DatabaseResult<u64> {
        let rows = self.execute(sql, bindings).await?;
        count_value(
            aggregate_value(self.apply_after_query_callbacks(rows)?)?.unwrap_or(Value::Null),
        )
        .ok_or(DatabaseError::InvalidQuery("count result"))
    }

    #[track_caller]
    pub fn min_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.aggregate("min", column).await
        })
    }

    #[track_caller]
    pub fn max_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.aggregate("max", column).await
        })
    }

    #[track_caller]
    pub fn sum_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            match self.aggregate("sum", column).await? {
                Value::Null => Ok(0.into()),
                value => Ok(value),
            }
        })
    }

    #[track_caller]
    pub fn avg_untyped(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.aggregate("avg", column).await
        })
    }

    #[track_caller]
    pub fn average(self, column: &str) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.avg_untyped(column).await
        })
    }

    /// 执行数据库聚合函数，保留驱动返回的原始值。
    #[track_caller]
    pub fn aggregate(
        self,
        function: &str,
        column: impl Into<Column>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        self.aggregate_columns(function, [column.into()])
    }

    /// 以一组列或表达式执行聚合，保持参数在 SQL 中的顺序。
    #[track_caller]
    pub fn aggregate_columns(
        self,
        function: &str,
        columns: impl IntoIterator<Item = impl Into<Column>>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        let columns: Vec<_> = columns.into_iter().map(Into::into).collect();
        crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            self.run_aggregate(function, columns),
        )
    }

    /// 将聚合结果转换为数值，空结果返回零。
    #[track_caller]
    pub fn numeric_aggregate(
        self,
        function: &str,
        column: impl Into<Column>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        self.numeric_aggregate_columns(function, [column.into()])
    }

    /// 将一组列或表达式的聚合结果转换为数值。
    #[track_caller]
    pub fn numeric_aggregate_columns(
        self,
        function: &str,
        columns: impl IntoIterator<Item = impl Into<Column>>,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        let columns: Vec<_> = columns.into_iter().map(Into::into).collect();
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            let result = self.run_aggregate(function, columns).await?;
            let invalid = || DatabaseError::InvalidQuery("聚合结果不是数值");
            match result {
                Value::Null => Ok(Value::Integer(0)),
                Value::Bool(value) => Ok(Value::Integer(i64::from(value))),
                value @ (Value::Integer(_) | Value::Unsigned(_) | Value::Real(_)) => Ok(value),
                Value::Text(value) => {
                    let value = value.trim_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
                    if !value.contains('.') {
                        if let Ok(integer) = value.parse::<i64>() {
                            return Ok(Value::Integer(integer));
                        }
                        if let Ok(integer) = value.parse::<u64>() {
                            return Ok(Value::Unsigned(integer));
                        }
                        if !value.contains(['e', 'E']) {
                            return Err(invalid());
                        }
                    }
                    let number = value
                        .parse::<f64>()
                        .ok()
                        .filter(|value| value.is_finite())
                        .ok_or_else(invalid)?;
                    if value.contains('.') {
                        return Ok(Value::Real(number));
                    }
                    // 固定上游按小数点选择类型，纯指数形式转换为整数。
                    #[allow(clippy::cast_possible_truncation)]
                    let integer = number as i64;
                    Ok(Value::Integer(integer))
                }
                _ => Err(invalid()),
            }
        })
    }

    async fn run_aggregate(
        mut self,
        function: &str,
        columns: Vec<Column>,
    ) -> DatabaseResult<Value> {
        let mut name = function.bytes();
        if !name.next().is_some_and(|byte| byte.is_ascii_alphabetic())
            || !name.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err(DatabaseError::InvalidQuery("无效的聚合函数名"));
        }
        if columns.is_empty() {
            return Err(DatabaseError::InvalidQuery("聚合列不能为空"));
        }
        if self.groups.is_empty()
            && !(self.lock.is_some() && (self.limit.is_some() || self.offset.is_some()))
        {
            self.orders.clear();
            self.clear_binding_changes(6);
        }
        self.prepare_execution()?;
        let locked = self.has_aggregate_lock()?;
        let (sql, bindings) = if locked
            && self.groups.is_empty()
            && self.havings.is_empty()
            && self.group_limit.is_none()
        {
            self.compile_locked_aggregate(function, &columns)?
        } else {
            self.compile(Some((function, &columns)))?
        };
        let rows = self.execute(&sql, &bindings).await?;
        Ok(aggregate_value(self.apply_after_query_callbacks(rows)?)?.unwrap_or(Value::Null))
    }

    fn has_aggregate_lock(&self) -> DatabaseResult<bool> {
        if self.lock.is_none() {
            return Ok(false);
        }
        if !self.unions.is_empty() {
            return Err(DatabaseError::InvalidQuery("联合聚合查询不支持行锁"));
        }
        self.validate_query_lock()?;
        let grammar = self.grammar()?;
        Ok(grammar.is_postgres() || grammar.is_mysql())
    }

    fn compile_locked_aggregate(
        &self,
        function: &str,
        columns: &[Column],
    ) -> DatabaseResult<(String, Vec<Value>)> {
        let columns = match &self.distinct {
            Distinct::Columns(columns) => columns,
            _ => columns,
        };
        let mut query = self.snapshot();
        query.columns.clear();
        query.clear_binding_changes(0);
        let mut arguments = Vec::with_capacity(columns.len());
        for (index, column) in columns.iter().enumerate() {
            if matches!(column, Column::Identifier(name) if name == "*") {
                arguments.push(column.clone());
            } else {
                let name = format!("aggregate_value_{index}");
                query.columns.push(column.clone().alias(&name));
                arguments.push(Column::Identifier(name));
            }
        }
        let (inner, inner_bindings) = query.compile_components(None, None, None)?;
        query.distinct = Distinct::None;
        let (sql, bindings) = query.wrap_aggregate(function, &arguments, &inner, inner_bindings)?;
        Ok((self.apply_select_timeout(sql)?, bindings))
    }

    async fn execute(&mut self, sql: &str, bindings: &[Value]) -> DatabaseResult<Vec<Row>> {
        self.execute_select(sql, bindings, self.use_write).await
    }

    async fn execute_select(
        &mut self,
        sql: &str,
        bindings: &[Value],
        use_write: bool,
    ) -> DatabaseResult<Vec<Row>> {
        match &mut self.executor {
            Executor::Connection(connection) if use_write => {
                connection.select_from_write_connection(sql, bindings).await
            }
            Executor::Connection(connection) => connection.select(sql, bindings).await,
            Executor::Transaction(transaction, _) => transaction.select(sql, bindings).await,
            Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery")),
            Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
        }
    }

    fn compile(
        &self,
        aggregate: Option<(&str, &[Column])>,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        self.preview(|query| query.compile_with_database(aggregate, None))
    }

    fn compile_with_database(
        &self,
        aggregate: Option<(&str, &[Column])>,
        database: Option<&str>,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        let (sql, bindings) = self.compile_select(aggregate, database)?;
        Ok((self.apply_select_timeout(sql)?, bindings))
    }

    fn apply_select_timeout(&self, mut sql: String) -> DatabaseResult<String> {
        let first_statement = sql.trim_start_matches('(');
        if self.grammar()?.is_mysql()
            && !self.grammar()?.is_mariadb()
            && let Some(millis) = self.timeout_millis
            && first_statement.starts_with("select ")
        {
            let hint_position = sql.len() - first_statement.len() + "select".len();
            sql.insert_str(
                hint_position,
                &format!(" /*+ MAX_EXECUTION_TIME({millis}) */"),
            );
        }
        Ok(sql)
    }

    fn compile_select(
        &self,
        aggregate: Option<(&str, &[Column])>,
        database: Option<&str>,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        self.validate_query_lock()?;
        if let Some(group) = &self.group_limit {
            let (sql, bindings) = self.compile_group_limit(group, database)?;
            return match aggregate {
                Some((function, column)) => self.wrap_aggregate(function, column, &sql, bindings),
                None => Ok((sql, bindings)),
            };
        }
        if let Some((function, column)) = aggregate
            && (!self.unions.is_empty() || !self.havings.is_empty())
        {
            let (sql, bindings) = self.compile_components(None, database, None)?;
            return self.wrap_aggregate(function, column, &sql, bindings);
        }
        self.compile_components(aggregate, database, None)
    }

    fn validate_query_lock(&self) -> DatabaseResult<()> {
        if let Some((lock, wait)) = &self.lock {
            if !self.unions.is_empty()
                || matches!(&self.source, SourceKind::Query(Subselect::Query(inner), _) if !inner.unions.is_empty())
            {
                return Err(DatabaseError::InvalidQuery("联合查询不能锁定行"));
            }
            if matches!(lock, QueryLock::Raw(_)) && *wait != super::LockWait::Block {
                return Err(DatabaseError::InvalidQuery("自定义锁语句不能追加等待策略"));
            }
        }
        Ok(())
    }

    fn wrap_aggregate(
        &self,
        function: &str,
        columns: &[Column],
        inner_sql: &str,
        inner_bindings: Vec<Value>,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        let mut sql = String::from("select ");
        let mut bindings = Vec::new();
        self.compile_aggregate(function, columns, &self.distinct, &mut sql, &mut bindings)?;
        let subquery = self.grammar()?.table("temp_table")?;
        sql.push_str(&format!(" from ({inner_sql}) as {subquery}"));
        bindings.extend(inner_bindings);
        Ok((sql, bindings))
    }

    fn compile_aggregate(
        &self,
        function: &str,
        columns: &[Column],
        distinct: &Distinct,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        sql.push_str(function);
        sql.push('(');
        let columns = match distinct {
            Distinct::Columns(columns) => {
                sql.push_str("distinct ");
                columns
            }
            Distinct::All if !matches!(columns, [Column::Identifier(column)] if column == "*") => {
                sql.push_str("distinct ");
                columns
            }
            _ => columns,
        };
        self.compile_columns(columns, sql, bindings, false)?;
        let alias = self.grammar()?.column("aggregate")?;
        sql.push_str(") as ");
        sql.push_str(&alias);
        Ok(())
    }

    fn compile_components(
        &self,
        aggregate: Option<(&str, &[Column])>,
        database: Option<&str>,
        rank: Option<&Expression>,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        let mut sql = String::from("select ");
        let mut bindings = Vec::new();
        let sql_server = self.grammar()?.is_sql_server();

        if let Some((function, columns)) = aggregate {
            self.compile_aggregate(function, columns, &self.distinct, &mut sql, &mut bindings)?;
        } else {
            self.compile_distinct(&mut sql, &mut bindings)?;
            if sql_server && self.limit == Some(0) {
                sql.push_str("top (0) ");
            }
            if self.columns.is_empty() {
                sql.push('*');
            } else {
                self.compile_columns(&self.columns, &mut sql, &mut bindings, true)?;
            }
        }

        if aggregate.is_none() {
            self.change_bindings(0, &mut bindings, 0);
        }
        if let Some(rank) = rank {
            sql.push_str(", ");
            sql.push_str(&rank.sql);
            bindings.extend_from_slice(&rank.bindings);
        }
        sql.push_str(" from ");
        let source_start = bindings.len();
        self.compile_retained_from(&mut bindings)?;
        sql.push_str(
            &self
                .source
                .compile(self.executor.compiler()?, database, &mut bindings)?,
        );
        self.change_bindings(1, &mut bindings, source_start);
        self.compile_table_hints(&mut sql, self.lock.as_ref())?;
        self.compile_joins(&mut sql, &mut bindings)?;

        self.compile_predicates(&mut sql, &mut bindings)?;
        let group_start = bindings.len();
        if !self.groups.is_empty() {
            sql.push_str(" group by ");
            self.compile_columns(&self.groups, &mut sql, &mut bindings, false)?;
        }

        self.change_bindings(4, &mut bindings, group_start);
        let having_start = bindings.len();
        if !self.havings.is_empty() {
            sql.push_str(" having ");
            self.havings.compile(
                self.executor.compiler()?,
                self.source_qualifier(),
                &mut sql,
                &mut bindings,
            )?;
        }

        self.change_bindings(5, &mut bindings, having_start);
        let order_start = bindings.len();
        let ordered = rank.is_none()
            && !self.orders.is_empty()
            && (aggregate.is_none() || !self.groups.is_empty());
        if ordered {
            self.compile_orders(&self.orders, &mut sql, &mut bindings)?;
        }

        if rank.is_none() && (aggregate.is_none() || !self.groups.is_empty()) {
            self.change_bindings(6, &mut bindings, order_start);
        }
        let offset = if rank.is_some() { None } else { self.offset };
        if sql_server {
            if self.limit != Some(0) && (self.limit.is_some() || offset.is_some()) {
                if !ordered {
                    sql.push_str(" order by (select 0)");
                }
                use std::fmt::Write as _;
                write!(sql, " offset {} rows", offset.unwrap_or(0)).expect("writing to String");
                if let Some(limit) = self.limit {
                    write!(sql, " fetch next {limit} rows only").expect("writing to String");
                }
            }
        } else {
            self.grammar()?
                .select_pagination(&mut sql, self.limit, offset);
        }
        if let Some(lock) = &self.lock {
            self.grammar()?.compile_lock(lock, &mut sql);
        }
        if !self.unions.is_empty() {
            sql = self.compile_unions(sql, &mut bindings)?;
        } else {
            let start = bindings.len();
            self.change_bindings(7, &mut bindings, start);
            let start = bindings.len();
            self.change_bindings(8, &mut bindings, start);
        }
        Ok((sql, bindings))
    }

    fn compile_distinct(&self, sql: &mut String, bindings: &mut Vec<Value>) -> DatabaseResult<()> {
        match &self.distinct {
            Distinct::None => {}
            Distinct::Columns(columns) if self.grammar()?.is_postgres() => {
                sql.push_str("distinct on (");
                self.compile_columns(columns, sql, bindings, false)?;
                sql.push_str(") ");
            }
            _ => sql.push_str("distinct "),
        }
        Ok(())
    }

    fn compile_joins(&self, sql: &mut String, bindings: &mut Vec<Value>) -> DatabaseResult<()> {
        let start = bindings.len();
        for join in &self.joins {
            join.compile(
                self.executor.compiler()?,
                self.source_qualifier(),
                sql,
                bindings,
            )?;
        }
        self.change_bindings(2, bindings, start);
        Ok(())
    }

    fn compile_predicates(
        &self,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let start = bindings.len();
        if !self.predicates.is_empty() {
            sql.push_str(" where ");
            self.predicates.compile(
                self.executor.compiler()?,
                self.source_qualifier(),
                sql,
                bindings,
            )?;
        }
        self.change_bindings(3, bindings, start);
        Ok(())
    }

    fn compile_columns(
        &self,
        columns: &[Column],
        sql: &mut String,
        bindings: &mut Vec<Value>,
        projection: bool,
    ) -> DatabaseResult<()> {
        for (index, column) in columns.iter().enumerate() {
            if index != 0 {
                sql.push_str(", ");
            }
            column.compile(
                self.executor.compiler()?,
                self.source_qualifier(),
                sql,
                bindings,
                projection,
            )?;
        }
        Ok(())
    }

    fn compile_orders(
        &self,
        orders: &[OrderClause],
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        if orders.is_empty() {
            return Ok(());
        }
        sql.push_str(" order by ");
        for (index, order) in orders.iter().enumerate() {
            if index != 0 {
                sql.push_str(", ");
            }
            match order {
                OrderClause::Column {
                    column, direction, ..
                } => {
                    let direction = direction.to_ascii_lowercase();
                    if direction != "asc" && direction != "desc" {
                        return Err(DatabaseError::InvalidQuery("order direction"));
                    }
                    let grammar = self.grammar()?;
                    let nulls_last = column.sorts_null_distance_last();
                    let expression_start = sql.len();
                    let bindings_start = bindings.len();
                    column.compile(
                        self.executor.compiler()?,
                        self.source_qualifier(),
                        sql,
                        bindings,
                        false,
                    )?;
                    if nulls_last && grammar.is_mariadb() {
                        let expression = sql[expression_start..].to_owned();
                        sql.push_str(" is null, ");
                        sql.push_str(&expression);
                        bindings.extend_from_within(bindings_start..);
                    }
                    sql.push(' ');
                    sql.push_str(&direction);
                    if nulls_last && grammar.is_postgres() {
                        sql.push_str(" nulls last");
                    }
                }
                OrderClause::Raw(expression) => {
                    expression.append(self.grammar()?, sql, bindings)?;
                }
                OrderClause::Expression(expression) => {
                    expression.compile(
                        self.executor.compiler()?,
                        self.source_qualifier(),
                        sql,
                        bindings,
                        false,
                    )?;
                }
                OrderClause::InOrderOf(matches) => {
                    sql.push_str("case");
                    for (rank, condition) in matches.iter().enumerate() {
                        sql.push_str(" when ");
                        condition.compile(
                            self.executor.compiler()?,
                            self.source_qualifier(),
                            sql,
                            bindings,
                        )?;
                        write!(sql, " then {rank}").expect("writing to String");
                    }
                    write!(sql, " else {} end asc", matches.len()).expect("writing to String");
                }
                OrderClause::FullText(columns, term, options) => {
                    sql.push_str(&self.grammar()?.postgres_full_text_rank(columns, *options)?);
                    bindings.push(Value::from(term.as_str()));
                }
            }
        }
        Ok(())
    }
}

fn sole_result<T>(mut rows: Vec<T>) -> DatabaseResult<T> {
    match rows.len() {
        0 => Err(DatabaseError::RecordNotFound),
        1 => Ok(rows.pop().expect("已确认查询返回一条记录")),
        count => Err(DatabaseError::MultipleRecordsFound { count }),
    }
}

fn first_value(rows: Vec<Row>) -> DatabaseResult<Value> {
    rows.into_iter().next().map_or(Ok(Value::Null), Row::scalar)
}

fn projected_values(rows: Vec<Row>, output: &str) -> DatabaseResult<Vec<Value>> {
    rows.into_iter()
        .map(|row| {
            row.into_columns()?
                .into_iter()
                .rfind(|(name, _)| name == output)
                .map(|(_, value)| value)
                .ok_or(DatabaseError::InvalidQuery("查询结果缺少类型化投影的列"))
        })
        .collect()
}

fn pluck_output(column: &str) -> &str {
    pluck_alias(column).unwrap_or_else(|| column.rsplit('.').next().unwrap_or(column))
}

fn pluck_alias(column: &str) -> Option<&str> {
    column
        .as_bytes()
        .windows(4)
        .rposition(|part| part.eq_ignore_ascii_case(b" as "))
        .map(|alias| &column[alias + 4..])
}

fn pluck_column<'a>(row: &'a Row, output: &str) -> DatabaseResult<&'a Value> {
    row.columns()?
        .iter()
        .rfind(|(name, _)| name == output)
        .map(|(_, value)| value)
        .ok_or(DatabaseError::InvalidQuery("查询结果缺少 pluck 指定的列"))
}

fn count_value(value: Value) -> Option<u64> {
    match value {
        Value::Null => Some(0),
        Value::Unsigned(count) => Some(count),
        Value::Integer(count) => u64::try_from(count).ok(),
        Value::Text(count) => count
            .trim_matches(|ch: char| ch.is_ascii_whitespace())
            .parse()
            .ok(),
        _ => None,
    }
}

fn aggregate_value(rows: Vec<Row>) -> DatabaseResult<Option<Value>> {
    rows.into_iter()
        .next()
        .map(|row| {
            row.into_columns()?
                .into_iter()
                .rfind(|(name, _)| name.eq_ignore_ascii_case("aggregate"))
                .map(|(_, value)| value)
                .ok_or(DatabaseError::InvalidScalar)
        })
        .transpose()
}
