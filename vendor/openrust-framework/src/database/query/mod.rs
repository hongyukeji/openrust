//! SQL query construction and execution.

mod builder;
mod conditions;
pub mod embeddings;
mod expression;
pub mod grammars;
mod join_clause;
mod ordering;
pub mod processors;
mod search;
mod selections;
mod values;
pub(super) mod vector;

#[doc(hidden)]
pub use builder::ColumnBinding;
#[doc(hidden)]
pub use builder::UpsertRows;
pub(super) use builder::dates::relative_date_methods;
pub(in crate::database) use builder::pagination::{
    CursorPage, CursorSelection, make_cursor, validate_cursor_keys,
};
pub use builder::{
    BindingValues, Builder, Column, ComputedColumn, InsertInput, IntoDerivedSource, IntoRows,
    IntoUpdates, IntoUpsertRows, MappedQuery, Order, QueryProperty, Source, col, excluded, random,
    sub, vector,
};
pub(super) use builder::{
    ChunkKey, collection_chunk_index, flatten_batches, map_chunk_rows, visit_batches,
};
pub use conditions::{
    Conditions, FullTextOptions, IntoCondition, IntoExists, IntoExpr, IntoList, JsonOperand,
    PostgresFullTextMode, ValueOperand, all, any, exists, expr,
};
pub use expression::Expression;
pub use join_clause::JoinClause;
pub use ordering::{Direction, InOrderOfColumn};
pub use search::{Search, search};
pub use selections::IntoSelections;
pub(in crate::database) use values::{ArithmeticOperator, ColumnArithmetic};
pub use values::{UpdateAssignments, Values};
pub use vector::Vector;

/// 一次编译生成的 SQL 和按占位符顺序排列的绑定值。
#[derive(Clone, PartialEq)]
pub struct Sql {
    text: String,
    bindings: Vec<crate::database::Value>,
}

impl Sql {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn bindings(&self) -> &[crate::database::Value] {
        &self.bindings
    }
}

impl std::fmt::Debug for Sql {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Sql")
            .field("text", &self.text)
            .field("binding_count", &self.bindings.len())
            .finish()
    }
}

/// 可用于查询的列、绑定值、条件或子查询表达式。
pub type Expr = Column;

/// 可在查询中组合的谓词。
pub type Condition = Conditions;

/// Named column values for an insert or update.
pub type Record = std::collections::BTreeMap<String, crate::database::Value>;

/// An ordinary value, a trusted expression, or a scalar query for an update assignment.
pub enum UpdateValue<'query, 'connection> {
    Operand(ValueOperand),
    Subquery(&'query mut Builder<'connection>),
}

impl<T: Into<ValueOperand>> From<T> for UpdateValue<'_, '_> {
    fn from(value: T) -> Self {
        Self::Operand(value.into())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum LockWait {
    Block,
    SkipLocked,
    NoWait,
}

/// A pessimistic lock mode or an application-defined SQL locking clause.
#[derive(Clone)]
pub enum QueryLock {
    Exclusive,
    Shared,
    Raw(String),
}

impl From<bool> for QueryLock {
    fn from(exclusive: bool) -> Self {
        if exclusive {
            Self::Exclusive
        } else {
            Self::Shared
        }
    }
}

impl From<&str> for QueryLock {
    fn from(sql: &str) -> Self {
        Self::Raw(sql.to_owned())
    }
}

impl From<String> for QueryLock {
    fn from(sql: String) -> Self {
        Self::Raw(sql)
    }
}

/// The value assigned to a column when an upsert finds a conflict.
pub enum UpsertUpdate<'a> {
    /// Copy the named column from the attempted insert.
    FromInsert(&'a str),
    /// Bind a value for this column regardless of the attempted insert.
    Value(&'a str, crate::database::Value),
    /// Evaluate a trusted SQL expression for this column.
    Expression(&'a str, Expression),
}

/// 存在性条件已满足，或条件不满足时执行回调取得的结果。
#[derive(Debug, PartialEq, Eq)]
pub enum ExistsOr<T> {
    Satisfied,
    Callback(T),
}

/// 按主键查询所得的记录，或未找到记录时的回调结果。
#[derive(Debug, PartialEq)]
pub enum FindOr<T, R = crate::database::Row> {
    Found(R),
    Callback(T),
}
