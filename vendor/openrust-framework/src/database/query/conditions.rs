use std::sync::Arc;

use crate::database::{Connection, DatabaseError, DatabaseResult, Value};

use super::{
    Builder, Column, Expression,
    builder::{SubqueryPredicate, Subselect},
    grammars::{DatePart, Grammar},
    vector,
};

/// How PostgreSQL turns a search term into a tsquery.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PostgresFullTextMode {
    #[default]
    Plain,
    Phrase,
    WebSearch,
    Raw,
}

/// Options for the database's native full-text predicate.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FullTextOptions {
    #[default]
    NaturalLanguage,
    Boolean,
    QueryExpansion,
    Postgres {
        language: &'static str,
        mode: PostgresFullTextMode,
        vector: bool,
    },
}

/// A JSON value or a trusted SQL expression that returns JSON.
#[derive(Clone)]
pub enum JsonOperand {
    Value(serde_json::Value),
    Expression(Expression),
}

impl From<serde_json::Value> for JsonOperand {
    fn from(value: serde_json::Value) -> Self {
        Self::Value(value)
    }
}

impl From<Expression> for JsonOperand {
    fn from(expression: Expression) -> Self {
        Self::Expression(expression)
    }
}

/// A bound query value or an explicitly trusted SQL expression.
#[derive(Clone)]
pub enum ValueOperand {
    Value(Value),
    Expression(Expression),
    Column(Column),
}

/// 可在查询值位置使用的绑定值、列、条件、SQL 表达式或单值子查询。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不能用作查询表达式",
    label = "应传入数据库值、列表达式、条件或查询构建器"
)]
pub trait IntoExpr: Sized {
    fn into_expr(self) -> Column;

    #[doc(hidden)]
    fn into_operand(self) -> ValueOperand {
        self.into_expr().into()
    }
}

impl<T: Into<ValueOperand>> IntoExpr for T {
    fn into_expr(self) -> Column {
        match self.into() {
            ValueOperand::Value(value) => Column::bound(value),
            ValueOperand::Expression(expression) => expression.into(),
            ValueOperand::Column(column) => column,
        }
    }

    fn into_operand(self) -> ValueOperand {
        self.into()
    }
}

/// 将一个数据库值或查询构造为可参与比较、投影和排序的表达式。
pub fn expr(value: impl IntoExpr) -> Column {
    value.into_expr()
}

/// 成员条件使用的值迭代器或返回一列的查询。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不能用作成员条件的列表",
    label = "应传入值迭代器或单列查询"
)]
pub trait IntoList {
    #[doc(hidden)]
    fn into_membership(self, column: Column) -> Conditions;
}

impl<I: IntoIterator<Item: IntoExpr>> IntoList for I {
    fn into_membership(self, column: Column) -> Conditions {
        Conditions::in_operands(
            column,
            self.into_iter().map(IntoExpr::into_operand).collect(),
        )
    }
}

impl IntoList for Builder<'_> {
    fn into_membership(self, column: Column) -> Conditions {
        Conditions::in_subselect(false, column, self.into_subselect(), false)
    }
}

impl<M: crate::database::eloquent::Model, Mode: 'static> IntoList
    for crate::database::eloquent::Builder<'static, M, Mode>
{
    fn into_membership(self, column: Column) -> Conditions {
        Conditions::in_subselect(false, column, self.into(), false)
    }
}

impl<T: Into<Value>> From<T> for ValueOperand {
    fn from(value: T) -> Self {
        Self::Value(value.into())
    }
}

impl<T: Into<ValueOperand>> From<Option<T>> for ValueOperand {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Value(Value::Null), Into::into)
    }
}

impl<'a, T> From<&'a Option<T>> for ValueOperand
where
    &'a T: Into<Value>,
{
    fn from(value: &'a Option<T>) -> Self {
        Self::Value(value.as_ref().map_or(Value::Null, Into::into))
    }
}

macro_rules! temporal_operands {
    ($($ty:ty => $variant:ident),+ $(,)?) => { $(
        impl From<$ty> for ValueOperand {
            fn from(value: $ty) -> Self {
                Self::Column(Column::temporal_value(super::grammars::TemporalValue::$variant(value)))
            }
        }

        impl From<&$ty> for ValueOperand {
            fn from(value: &$ty) -> Self {
                (*value).into()
            }
        }

        impl From<&Option<$ty>> for ValueOperand {
            fn from(value: &Option<$ty>) -> Self {
                value.as_ref().map_or(Self::Value(Value::Null), Into::into)
            }
        }
    )+ };
}

temporal_operands!(
    jiff::civil::Date => Date,
    jiff::civil::Time => Time,
    jiff::civil::DateTime => DateTime,
    jiff::Timestamp => Timestamp,
);

impl From<jiff::Zoned> for ValueOperand {
    fn from(value: jiff::Zoned) -> Self {
        value.timestamp().into()
    }
}

impl From<&jiff::Zoned> for ValueOperand {
    fn from(value: &jiff::Zoned) -> Self {
        value.timestamp().into()
    }
}

impl From<&Option<jiff::Zoned>> for ValueOperand {
    fn from(value: &Option<jiff::Zoned>) -> Self {
        value.as_ref().map_or(Self::Value(Value::Null), Into::into)
    }
}

impl From<&&str> for ValueOperand {
    fn from(value: &&str) -> Self {
        (*value).into()
    }
}

impl From<f32> for ValueOperand {
    fn from(value: f32) -> Self {
        f64::from(value).into()
    }
}

impl From<&f32> for ValueOperand {
    fn from(value: &f32) -> Self {
        (*value).into()
    }
}

impl From<&f64> for ValueOperand {
    fn from(value: &f64) -> Self {
        (*value).into()
    }
}

impl From<f64> for ValueOperand {
    fn from(value: f64) -> Self {
        Self::Value(Value::Real(value))
    }
}

impl From<Expression> for ValueOperand {
    fn from(expression: Expression) -> Self {
        Self::Expression(expression)
    }
}

impl From<Column> for ValueOperand {
    fn from(column: Column) -> Self {
        column.into_bound().map_or_else(Self::Column, Self::Value)
    }
}

impl From<super::Vector> for ValueOperand {
    fn from(value: super::Vector) -> Self {
        Self::Column(value.into())
    }
}

impl From<&super::Vector> for ValueOperand {
    fn from(value: &super::Vector) -> Self {
        value.clone().into()
    }
}

impl From<&Option<super::Vector>> for ValueOperand {
    fn from(value: &Option<super::Vector>) -> Self {
        value.as_ref().map_or(Self::Value(Value::Null), Into::into)
    }
}

impl From<&Column> for ValueOperand {
    fn from(column: &Column) -> Self {
        column.clone().into()
    }
}

impl From<Conditions> for ValueOperand {
    fn from(conditions: Conditions) -> Self {
        Self::Column(Column::condition(conditions))
    }
}

impl From<Builder<'_>> for ValueOperand {
    fn from(query: Builder<'_>) -> Self {
        Self::Column(query.into_scalar_column())
    }
}

impl<M: crate::database::eloquent::Model, Mode: 'static>
    From<crate::database::eloquent::Builder<'static, M, Mode>> for ValueOperand
{
    fn from(query: crate::database::eloquent::Builder<'static, M, Mode>) -> Self {
        Self::Column(Column::subselect(query.into(), false))
    }
}

impl From<super::ColumnBinding> for ValueOperand {
    fn from(binding: super::ColumnBinding) -> Self {
        Self::Value(binding.0)
    }
}

impl ValueOperand {
    pub(super) fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        match self {
            Self::Value(value) => {
                sql.push('?');
                bindings.push(value.clone());
                Ok(())
            }
            Self::Expression(expression) => expression.append(&connection.grammar, sql, bindings),
            Self::Column(column) => column.compile(connection, qualifier, sql, bindings, false),
        }
    }

    pub(super) fn has_subquery(&self) -> bool {
        match self {
            Self::Value(_) => false,
            Self::Expression(_) => true,
            Self::Column(column) => column.has_subquery(),
        }
    }

    pub(super) fn map_identifiers(&mut self, map: &impl Fn(&mut String)) {
        if let Self::Column(column) = self {
            column.map_identifiers(map);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Boolean {
    And,
    Or,
}

type ResolveExpression = dyn Fn(&Connection) -> DatabaseResult<Expression> + Send + Sync;
type ResolveRelation = dyn Fn(&Connection, &str) -> DatabaseResult<Conditions> + Send + Sync;

#[derive(Clone)]
enum Membership {
    Values(Vec<ValueOperand>),
    Query(Subselect),
}

#[derive(Clone)]
enum Predicate {
    Truth(bool),
    Value(String, String, Value, bool),
    ExpressionComparison(Column, &'static str, Value),
    OperandComparison(Column, &'static str, ValueOperand),
    NullSafeOperands(Column, ValueOperand),
    ExactText(String, String),
    Binary(String, Value, bool),
    IntegerInRaw(String, Vec<i64>, bool),
    RowValues(Vec<String>, String, Vec<Value>),
    Column(String, String, String),
    Null(String, bool, bool),
    In(String, Vec<Value>, bool),
    Membership(Column, Membership, bool),
    Between(String, [Value; 2], bool),
    Group(Conditions, bool),
    Like(String, String, bool, bool),
    TextPattern(super::grammars::TextPattern, bool),
    FullText(Vec<String>, String, FullTextOptions),
    Search(super::Search),
    VectorDistance(Column, Vec<f64>, f64),
    Date(DatePart, String, String, String),
    BetweenColumns(String, [String; 2], bool),
    ValueBetween(ValueOperand, [ValueOperand; 2], bool),
    JsonContains(String, serde_json::Value, bool),
    JsonExpressionContains(Column, Result<serde_json::Value, Arc<serde_json::Error>>),
    JsonOverlaps(String, JsonOperand, bool),
    JsonContainsKey(String, bool),
    JsonLength(String, String, i64),
    Subquery(SubqueryPredicate),
    BooleanExpression(Column),
    Raw(Expression),
    DeferredRaw(Arc<ResolveExpression>),
    DeferredRelation(Arc<ResolveRelation>),
    BindingFailure(Arc<DatabaseError>),
}

/// Predicates for a parenthesized where group.
#[derive(Clone, Default)]
pub struct Conditions(
    Vec<(Boolean, Predicate)>,
    Option<Box<super::builder::bindings::Change>>,
);

impl Conditions {
    pub(in crate::database) fn search_filter(&self) -> Option<crate::search::Filter> {
        use crate::search::{Filter, Operator};
        use serde_json::Value as Json;

        fn comparison(operator: &str) -> Option<Operator> {
            Some(match operator {
                "=" => Operator::Eq,
                "!=" | "<>" => Operator::Ne,
                "<" => Operator::Lt,
                "<=" => Operator::Le,
                ">" => Operator::Gt,
                ">=" => Operator::Ge,
                _ => return None,
            })
        }

        fn literal(operand: &ValueOperand) -> Option<Json> {
            match operand {
                ValueOperand::Value(value) => search_json(value),
                ValueOperand::Column(value) => value.search_literal(),
                ValueOperand::Expression(_) => None,
            }
        }

        let [(Boolean::And, predicate)] = self.0.as_slice() else {
            return None;
        };
        if self.1.is_some() {
            return None;
        }
        let (field, operator, value) = match predicate {
            Predicate::Value(name, operation, value, _) => {
                (name, comparison(operation)?, search_json(value)?)
            }
            Predicate::ExpressionComparison(Column::Identifier(name), operation, value) => {
                (name, comparison(operation)?, search_json(value)?)
            }
            Predicate::OperandComparison(Column::Identifier(name), operation, value) => {
                (name, comparison(operation)?, literal(value)?)
            }
            Predicate::Null(name, negated, _) => (
                name,
                if *negated { Operator::Ne } else { Operator::Eq },
                Json::Null,
            ),
            Predicate::In(name, values, negated) => (
                name,
                if *negated {
                    Operator::NotIn
                } else {
                    Operator::In
                },
                Json::Array(values.iter().map(search_json).collect::<Option<_>>()?),
            ),
            Predicate::Group(Conditions(predicates, None), true) => match predicates.as_slice() {
                [(Boolean::And, Predicate::Null(name, false, _))]
                | [
                    (
                        Boolean::And,
                        Predicate::ExpressionComparison(Column::Identifier(name), "=", Value::Null),
                    ),
                ] => (name, Operator::Ne, Json::Null),
                _ => return None,
            },
            Predicate::Membership(
                Column::Identifier(name),
                Membership::Values(values),
                negated,
            ) => (
                name,
                if *negated {
                    Operator::NotIn
                } else {
                    Operator::In
                },
                Json::Array(values.iter().map(literal).collect::<Option<_>>()?),
            ),
            _ => return None,
        };
        Some(Filter {
            field: field.clone(),
            operator,
            value,
        })
    }
}

pub(super) fn search_json(value: &Value) -> Option<serde_json::Value> {
    Some(match value {
        Value::InvalidJson(_) => return None,
        Value::Null => serde_json::Value::Null,
        Value::Bool(value) => (*value).into(),
        Value::Integer(value) => (*value).into(),
        Value::Unsigned(value) => (*value).into(),
        Value::Real(value) => (*value).into(),
        Value::Text(value) => value.clone().into(),
        Value::Bytes(value) => value.clone().into(),
        Value::Json(value) => value.clone(),
        Value::RawJson(value) => serde_json::from_str(value.0.get())
            .unwrap_or_else(|_| serde_json::Value::String(value.0.get().to_owned())),
    })
}

/// 可用于查询筛选或条件组合的条件、布尔表达式及其可选形式。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不能用作查询条件",
    label = "应传入条件或布尔表达式"
)]
pub trait IntoCondition {
    /// 返回要加入的条件，可返回 `None` 省略该条件。
    fn into_condition(self) -> Option<Conditions>;
}

impl<C: Into<Conditions>> IntoCondition for C {
    fn into_condition(self) -> Option<Conditions> {
        let conditions = self.into();
        (!conditions.is_empty()).then_some(conditions)
    }
}

/// 可在外层条件中检查是否返回行的查询。
pub trait IntoExists {
    #[doc(hidden)]
    fn into_exists(self) -> Conditions;
}

impl IntoExists for Builder<'_> {
    fn into_exists(self) -> Conditions {
        Conditions::subquery(
            false,
            SubqueryPredicate::Exists(self.into_subselect(), false),
        )
    }
}

impl<M: crate::database::eloquent::Model, Mode: 'static> IntoExists
    for crate::database::eloquent::Builder<'static, M, Mode>
{
    fn into_exists(self) -> Conditions {
        Conditions::subquery(false, SubqueryPredicate::Exists(self.into(), false))
    }
}

/// 匹配子查询返回至少一行的记录。
pub fn exists(query: impl IntoExists) -> Conditions {
    query.into_exists()
}

/// 匹配满足任一条件的记录。没有条件时匹配不到记录。
pub fn any(conditions: impl IntoIterator<Item: IntoCondition>) -> Conditions {
    combine_conditions(conditions, Boolean::Or)
}

/// 匹配满足全部条件的记录。没有条件时匹配所有记录。
pub fn all(conditions: impl IntoIterator<Item: IntoCondition>) -> Conditions {
    combine_conditions(conditions, Boolean::And)
}

fn combine_conditions(
    conditions: impl IntoIterator<Item: IntoCondition>,
    connective: Boolean,
) -> Conditions {
    let mut conditions = conditions
        .into_iter()
        .filter_map(IntoCondition::into_condition)
        .filter(|condition| !condition.is_empty())
        .peekable();
    let Some(first) = conditions.next() else {
        return Conditions(
            vec![(Boolean::And, Predicate::Truth(connective == Boolean::And))],
            None,
        );
    };
    if conditions.peek().is_none() {
        return first;
    }
    let mut output = Conditions::default();
    for mut condition in std::iter::once(first).chain(conditions) {
        let next = if output.is_empty() {
            Boolean::And
        } else {
            connective
        };
        if condition.1.is_none()
            && condition
                .0
                .iter()
                .skip(1)
                .all(|(operator, _)| *operator == connective)
        {
            condition.0[0].0 = next;
            output.0.append(&mut condition.0);
        } else {
            output.0.push((next, Predicate::Group(condition, false)));
        }
    }
    output
}

impl From<Expression> for Conditions {
    fn from(expression: Expression) -> Self {
        Self(
            vec![(Boolean::And, Predicate::Raw(expression.parenthesized()))],
            None,
        )
    }
}

impl From<Column> for Conditions {
    fn from(column: Column) -> Self {
        Self(
            vec![(Boolean::And, Predicate::BooleanExpression(column))],
            None,
        )
    }
}

impl From<super::Search> for Conditions {
    fn from(search: super::Search) -> Self {
        Self(vec![(Boolean::And, Predicate::Search(search))], None)
    }
}

impl<C: IntoCondition> From<Option<C>> for Conditions {
    fn from(value: Option<C>) -> Self {
        value
            .and_then(IntoCondition::into_condition)
            .unwrap_or_default()
    }
}

impl std::ops::Not for Conditions {
    type Output = Self;

    fn not(mut self) -> Self {
        if self.1.is_none()
            && let [(Boolean::And, predicate)] = self.0.as_mut_slice()
        {
            match predicate {
                Predicate::Membership(_, _, negated)
                | Predicate::TextPattern(_, negated)
                | Predicate::Subquery(SubqueryPredicate::Exists(_, negated))
                | Predicate::Truth(negated) => {
                    *negated = !*negated;
                    return self;
                }
                _ => {}
            }
        }
        Self::default().where_not(|_| self)
    }
}

impl std::ops::Not for Expression {
    type Output = Conditions;

    fn not(self) -> Conditions {
        !Conditions::from(self)
    }
}

macro_rules! condition_expression_operators {
    ($operation:ident, $binary:ident, $assignment:ident, $assign:ident, $nested:ident) => {
        impl<C: Into<Conditions>> std::ops::$operation<C> for Conditions {
            type Output = Conditions;

            fn $binary(self, other: C) -> Conditions {
                Self::default()
                    .where_nested(|_| self)
                    .$nested(|_| other.into())
            }
        }

        impl<C: Into<Conditions>> std::ops::$operation<C> for Expression {
            type Output = Conditions;

            fn $binary(self, other: C) -> Conditions {
                std::ops::$operation::$binary(Conditions::from(self), other)
            }
        }

        impl<C: Into<Conditions>> std::ops::$assignment<C> for Conditions {
            fn $assign(&mut self, other: C) {
                *self = std::ops::$operation::$binary(std::mem::take(self), other);
            }
        }
    };
}

condition_expression_operators!(BitAnd, bitand, BitAndAssign, bitand_assign, where_nested);
condition_expression_operators!(BitOr, bitor, BitOrAssign, bitor_assign, or_where_nested);

impl Conditions {
    pub(in crate::database) fn failed_binding(error: DatabaseError) -> Self {
        let mut conditions = Self::default();
        conditions.push(false, Predicate::BindingFailure(Arc::new(error)));
        conditions
    }

    pub(in crate::database) fn validate_bindings(&self) -> DatabaseResult<()> {
        self.binding_failure().map_or(Ok(()), |error| {
            Err(DatabaseError::QueryBinding(error.clone()))
        })
    }

    pub(in crate::database) fn binding_failure(&self) -> Option<&Arc<DatabaseError>> {
        self.0.iter().find_map(|(_, predicate)| match predicate {
            Predicate::BindingFailure(error) => Some(error),
            Predicate::Group(group, _) => group.binding_failure(),
            _ => None,
        })
    }

    pub(in crate::database) fn for_each_equality(&self, mut visit: impl FnMut(&str, &Value, bool)) {
        self.visit_equalities(&mut visit);
    }

    fn visit_equalities(&self, visit: &mut impl FnMut(&str, &Value, bool)) {
        if self
            .0
            .iter()
            .skip(1)
            .any(|(boolean, _)| matches!(boolean, Boolean::Or))
        {
            return;
        }
        for (_, predicate) in &self.0 {
            match predicate {
                Predicate::Value(column, operator, value, typed) if operator == "=" => {
                    visit(column, value, *typed)
                }
                Predicate::ExpressionComparison(Column::Identifier(column), "=", value)
                | Predicate::OperandComparison(
                    Column::Identifier(column),
                    "=",
                    ValueOperand::Value(value),
                ) => visit(column, value, false),
                Predicate::Null(column, false, typed) => visit(column, &Value::Null, *typed),
                Predicate::Group(group, false) => group.visit_equalities(visit),
                _ => {}
            }
        }
    }

    pub(super) fn has_subquery(&self) -> bool {
        self.0.iter().any(|(_, predicate)| match predicate {
            Predicate::Subquery(_)
            | Predicate::Raw(_)
            | Predicate::DeferredRaw(_)
            | Predicate::DeferredRelation(_) => true,
            Predicate::Group(conditions, _) => conditions.has_subquery(),
            Predicate::NullSafeOperands(column, value)
            | Predicate::OperandComparison(column, _, value) => {
                column.has_subquery() || value.has_subquery()
            }
            Predicate::Membership(column, Membership::Values(values), _) => {
                column.has_subquery() || values.iter().any(ValueOperand::has_subquery)
            }
            Predicate::Membership(_, Membership::Query(_), _) => true,
            Predicate::TextPattern(pattern, _) => pattern.has_subquery(),
            Predicate::Search(search) => search.has_subquery(),
            Predicate::ExpressionComparison(column, ..)
            | Predicate::BooleanExpression(column)
            | Predicate::JsonExpressionContains(column, ..)
            | Predicate::VectorDistance(column, ..) => column.has_subquery(),
            Predicate::ValueBetween(value, bounds, _) => {
                value.has_subquery() || bounds.iter().any(ValueOperand::has_subquery)
            }
            Predicate::JsonOverlaps(_, JsonOperand::Expression(_), _) => true,
            _ => false,
        })
    }
    pub(super) fn with_binding_change(
        mut self,
        change: Option<super::builder::bindings::Change>,
    ) -> Self {
        self.1 = change.map(Box::new);
        self
    }

    pub(in crate::database) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(in crate::database) fn extend(&mut self, conditions: Self) {
        self.0.extend(conditions.0);
    }

    pub(in crate::database) fn append_local_scope(self, scope: Self) -> Self {
        if scope.is_empty() {
            return self;
        }
        let mut combined = Self::default();
        for mut conditions in [self, scope] {
            if conditions.1.is_some()
                || conditions
                    .0
                    .iter()
                    .any(|(boolean, _)| matches!(boolean, Boolean::Or))
            {
                let boolean = conditions.0[0].0;
                combined
                    .0
                    .push((boolean, Predicate::Group(conditions, false)));
            } else {
                combined.0.append(&mut conditions.0);
            }
        }
        combined
    }

    pub(crate) fn qualify_columns(&mut self, table: &str) {
        self.qualify_relation_columns(None, table);
    }

    pub(in crate::database) fn qualify_relation_columns(
        &mut self,
        model_table: Option<&str>,
        table: &str,
    ) {
        self.map_columns(&|column| {
            let name = column
                .split_once("->")
                .map_or(column.as_str(), |(name, _)| name);
            if let Some((qualifier, _)) = name.rsplit_once('.') {
                if model_table == Some(qualifier) && qualifier != table {
                    *column = format!("{table}{}", &column[qualifier.len()..]);
                }
            } else {
                *column = format!("{table}.{column}");
            }
        });
    }

    pub(super) fn map_columns(&mut self, qualify: &impl Fn(&mut String)) {
        for (_, predicate) in &mut self.0 {
            match predicate {
                Predicate::Value(column, ..)
                | Predicate::ExactText(column, ..)
                | Predicate::Binary(column, ..)
                | Predicate::IntegerInRaw(column, ..)
                | Predicate::Null(column, ..)
                | Predicate::In(column, ..)
                | Predicate::Between(column, ..)
                | Predicate::Like(column, ..)
                | Predicate::Date(_, column, ..)
                | Predicate::JsonContains(column, ..)
                | Predicate::JsonOverlaps(column, ..)
                | Predicate::JsonContainsKey(column, ..)
                | Predicate::JsonLength(column, ..) => qualify(column),
                Predicate::RowValues(columns, ..) => columns.iter_mut().for_each(qualify),
                Predicate::Column(first, _, second) => {
                    qualify(first);
                    qualify(second);
                }
                Predicate::BetweenColumns(column, bounds, _) => {
                    qualify(column);
                    bounds.iter_mut().for_each(qualify);
                }
                Predicate::ValueBetween(value, bounds, _) => {
                    value.map_identifiers(qualify);
                    for bound in bounds {
                        bound.map_identifiers(qualify);
                    }
                }
                Predicate::FullText(columns, ..) => columns.iter_mut().for_each(qualify),
                Predicate::Search(search) => search.map_identifiers(qualify),
                Predicate::VectorDistance(column, ..)
                | Predicate::ExpressionComparison(column, ..)
                | Predicate::BooleanExpression(column)
                | Predicate::JsonExpressionContains(column, ..) => {
                    column.map_identifiers(qualify);
                }
                Predicate::NullSafeOperands(column, value)
                | Predicate::OperandComparison(column, _, value) => {
                    column.map_identifiers(qualify);
                    value.map_identifiers(qualify);
                }
                Predicate::Membership(column, list, _) => {
                    column.map_identifiers(qualify);
                    if let Membership::Values(values) = list {
                        for value in values {
                            value.map_identifiers(qualify);
                        }
                    }
                }
                Predicate::TextPattern(pattern, _) => pattern.map_identifiers(qualify),
                Predicate::Subquery(predicate) => predicate.map_columns(qualify),
                Predicate::Group(conditions, _) => conditions.map_columns(qualify),
                Predicate::Truth(_)
                | Predicate::Raw(_)
                | Predicate::DeferredRaw(_)
                | Predicate::DeferredRelation(_)
                | Predicate::BindingFailure(_) => {}
            }
        }
    }

    pub(super) fn subquery(or: bool, predicate: SubqueryPredicate) -> Self {
        let mut conditions = Self::default();
        conditions.push(or, Predicate::Subquery(predicate));
        conditions
    }

    pub(super) fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        self.compile_continued(connection, qualifier, sql, bindings, false)
    }

    pub(super) fn compile_continued(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
        has_predicates: bool,
    ) -> DatabaseResult<()> {
        let start = bindings.len();
        for (index, (boolean, predicate)) in self.0.iter().enumerate() {
            if has_predicates || index > 0 {
                sql.push_str(match boolean {
                    Boolean::And => " and ",
                    Boolean::Or => " or ",
                });
            }
            predicate.compile(connection, qualifier, sql, bindings)?;
        }
        if let Some(change) = &self.1 {
            change.apply(bindings, start);
        }
        Ok(())
    }
}

macro_rules! date_methods {
    ($(($and:ident, $or:ident, $part:ident, $value:ty, $convert:expr)),+ $(,)?) => {
        $(
            pub fn $and(mut self, column: &str, operator: &str, value: $value) -> Self {
                self.conditions().date(false, DatePart::$part, column, operator, $convert(value));
                self
            }

            pub fn $or(mut self, column: &str, operator: &str, value: $value) -> Self {
                self.conditions().date(true, DatePart::$part, column, operator, $convert(value));
                self
            }
        )+
    };
}

// Both a query and a nested group expose the same predicate methods.
macro_rules! predicate_methods {
    () => {
        date_methods! {
            (where_date, or_where_date, Date, jiff::civil::Date, |value| format!("{value}")),
            (where_time, or_where_time, Time, jiff::civil::Time, |value: jiff::civil::Time| value.strftime("%H:%M:%S").to_string()),
            (where_day, or_where_day, Day, u32, |value| format!("{value:02}")),
            (where_month, or_where_month, Month, u32, |value| format!("{value:02}")),
            (where_year, or_where_year, Year, i32, |value| format!("{value:04}")),
        }

        pub fn where_json_contains(mut self, selector: &str, value: ::serde_json::Value) -> Self {
            self.conditions().json_contains(false, selector, value, false);
            self
        }

        pub fn or_where_json_contains(mut self, selector: &str, value: ::serde_json::Value) -> Self {
            self.conditions().json_contains(true, selector, value, false);
            self
        }

        pub fn where_json_doesnt_contain(mut self, selector: &str, value: ::serde_json::Value) -> Self {
            self.conditions().json_contains(false, selector, value, true);
            self
        }

        pub fn or_where_json_doesnt_contain(mut self, selector: &str, value: ::serde_json::Value) -> Self {
            self.conditions().json_contains(true, selector, value, true);
            self
        }

        pub fn where_json_overlaps(mut self, selector: &str, value: impl Into<$crate::database::query::JsonOperand>) -> Self {
            self.conditions().json_overlaps(false, selector, value.into(), false);
            self
        }

        pub fn or_where_json_overlaps(mut self, selector: &str, value: impl Into<$crate::database::query::JsonOperand>) -> Self {
            self.conditions().json_overlaps(true, selector, value.into(), false);
            self
        }

        pub fn where_json_doesnt_overlap(mut self, selector: &str, value: impl Into<$crate::database::query::JsonOperand>) -> Self {
            self.conditions().json_overlaps(false, selector, value.into(), true);
            self
        }

        pub fn or_where_json_doesnt_overlap(mut self, selector: &str, value: impl Into<$crate::database::query::JsonOperand>) -> Self {
            self.conditions().json_overlaps(true, selector, value.into(), true);
            self
        }

        pub fn where_json_contains_key(mut self, selector: &str) -> Self {
            self.conditions().json_contains_key(false, selector, false);
            self
        }

        pub fn or_where_json_contains_key(mut self, selector: &str) -> Self {
            self.conditions().json_contains_key(true, selector, false);
            self
        }

        pub fn where_json_doesnt_contain_key(mut self, selector: &str) -> Self {
            self.conditions().json_contains_key(false, selector, true);
            self
        }

        pub fn or_where_json_doesnt_contain_key(mut self, selector: &str) -> Self {
            self.conditions().json_contains_key(true, selector, true);
            self
        }

        pub fn where_json_length(mut self, selector: &str, operator: &str, value: i64) -> Self {
            self.conditions().json_length(false, selector, operator, value);
            self
        }

        pub fn or_where_json_length(mut self, selector: &str, operator: &str, value: i64) -> Self {
            self.conditions().json_length(true, selector, operator, value);
            self
        }

        pub fn where_between_columns(mut self, column: &str, bounds: [&str; 2]) -> Self {
            self.conditions().between_columns(false, column, bounds, false);
            self
        }

        pub fn or_where_between_columns(mut self, column: &str, bounds: [&str; 2]) -> Self {
            self.conditions().between_columns(true, column, bounds, false);
            self
        }

        pub fn where_not_between_columns(mut self, column: &str, bounds: [&str; 2]) -> Self {
            self.conditions().between_columns(false, column, bounds, true);
            self
        }

        pub fn or_where_not_between_columns(mut self, column: &str, bounds: [&str; 2]) -> Self {
            self.conditions().between_columns(true, column, bounds, true);
            self
        }

        pub fn where_value_between(
            mut self,
            value: impl Into<$crate::database::query::ValueOperand>,
            bounds: [impl Into<$crate::database::query::Column>; 2],
        ) -> Self {
            self.conditions().value_between(false, value.into(), bounds.map(Into::into), false);
            self
        }

        pub fn or_where_value_between(
            mut self,
            value: impl Into<$crate::database::query::ValueOperand>,
            bounds: [impl Into<$crate::database::query::Column>; 2],
        ) -> Self {
            self.conditions().value_between(true, value.into(), bounds.map(Into::into), false);
            self
        }

        pub fn where_value_not_between(
            mut self,
            value: impl Into<$crate::database::query::ValueOperand>,
            bounds: [impl Into<$crate::database::query::Column>; 2],
        ) -> Self {
            self.conditions().value_between(false, value.into(), bounds.map(Into::into), true);
            self
        }

        pub fn or_where_value_not_between(
            mut self,
            value: impl Into<$crate::database::query::ValueOperand>,
            bounds: [impl Into<$crate::database::query::Column>; 2],
        ) -> Self {
            self.conditions().value_between(true, value.into(), bounds.map(Into::into), true);
            self
        }

        pub fn r#where(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
            self.conditions()
                .compare(false, column, operator, value.into());
            self
        }

        pub fn or_where(mut self, column: &str, operator: &str, value: impl Into<Value>) -> Self {
            self.conditions()
                .compare(true, column, operator, value.into());
            self
        }

        pub fn where_null_safe_equals(self, column: &str, value: impl Into<Value>) -> Self {
            self.r#where(column, "<=>", value)
        }

        pub fn or_where_null_safe_equals(self, column: &str, value: impl Into<Value>) -> Self {
            self.or_where(column, "<=>", value)
        }

        /// 使用空值安全等号比较显式 SQL 表达式、列或绑定值。
        pub fn where_null_safe_equals_operands(
            mut self,
            left: impl Into<$crate::database::query::Column>,
            right: impl Into<$crate::database::query::ValueOperand>,
            or: bool,
        ) -> Self {
            self.conditions().null_safe_operands(or, left.into(), right.into());
            self
        }

        /// Compare text literally, including case, regardless of the column collation.
        pub fn where_exact_text(mut self, column: &str, text: &str) -> Self {
            self.conditions().exact_text(column, text);
            self
        }

        pub fn where_like(mut self, column: &str, pattern: &str, case_sensitive: bool) -> Self {
            self.conditions()
                .like(false, column, pattern, case_sensitive, false);
            self
        }

        pub fn or_where_like(mut self, column: &str, pattern: &str, case_sensitive: bool) -> Self {
            self.conditions()
                .like(true, column, pattern, case_sensitive, false);
            self
        }

        pub fn where_not_like(mut self, column: &str, pattern: &str, case_sensitive: bool) -> Self {
            self.conditions()
                .like(false, column, pattern, case_sensitive, true);
            self
        }

        pub fn or_where_not_like(mut self, column: &str, pattern: &str, case_sensitive: bool) -> Self {
            self.conditions()
                .like(true, column, pattern, case_sensitive, true);
            self
        }

        pub fn where_full_text(self, columns: &[&str], value: &str) -> Self {
            self.where_full_text_with(columns, value, $crate::database::query::FullTextOptions::default())
        }

        pub fn or_where_full_text(self, columns: &[&str], value: &str) -> Self {
            self.or_where_full_text_with(columns, value, $crate::database::query::FullTextOptions::default())
        }

        pub fn where_full_text_with(mut self, columns: &[&str], value: &str, options: $crate::database::query::FullTextOptions) -> Self {
            self.conditions().full_text(false, columns, value, options);
            self
        }

        pub fn or_where_full_text_with(mut self, columns: &[&str], value: &str, options: $crate::database::query::FullTextOptions) -> Self {
            self.conditions().full_text(true, columns, value, options);
            self
        }

        pub fn where_binary(mut self, column: &str, value: impl Into<Value>) -> Self {
            self.conditions().binary(false, column, value.into(), false);
            self
        }

        pub fn or_where_binary(mut self, column: &str, value: impl Into<Value>) -> Self {
            self.conditions().binary(true, column, value.into(), false);
            self
        }

        pub fn where_not_binary(mut self, column: &str, value: impl Into<Value>) -> Self {
            self.conditions().binary(false, column, value.into(), true);
            self
        }

        pub fn or_where_not_binary(mut self, column: &str, value: impl Into<Value>) -> Self {
            self.conditions().binary(true, column, value.into(), true);
            self
        }

        pub fn where_integer_in_raw(mut self, column: &str, values: Vec<i64>) -> Self {
            self.conditions().integer_in_raw(false, column, values, false);
            self
        }

        pub fn or_where_integer_in_raw(mut self, column: &str, values: Vec<i64>) -> Self {
            self.conditions().integer_in_raw(true, column, values, false);
            self
        }

        pub fn where_integer_not_in_raw(mut self, column: &str, values: Vec<i64>) -> Self {
            self.conditions().integer_in_raw(false, column, values, true);
            self
        }

        pub fn or_where_integer_not_in_raw(mut self, column: &str, values: Vec<i64>) -> Self {
            self.conditions().integer_in_raw(true, column, values, true);
            self
        }

        pub fn where_row_values(mut self, columns: &[&str], operator: &str, values: Vec<Value>) -> $crate::database::DatabaseResult<Self> {
            self.conditions().row_values(false, columns, operator, values)?;
            Ok(self)
        }

        pub fn or_where_row_values(mut self, columns: &[&str], operator: &str, values: Vec<Value>) -> $crate::database::DatabaseResult<Self> {
            self.conditions().row_values(true, columns, operator, values)?;
            Ok(self)
        }

        pub fn or_where_any(self, columns: &[&str], operator: &str, value: impl Into<Value>) -> Self {
            let value = value.into();
            self.or_where_nested(|group| columns.iter().fold(group, |group, column| group.or_where(column, operator, value.clone())))
        }

        pub fn or_where_all(self, columns: &[&str], operator: &str, value: impl Into<Value>) -> Self {
            let value = value.into();
            self.or_where_nested(|group| columns.iter().fold(group, |group, column| group.r#where(column, operator, value.clone())))
        }

        pub fn or_where_none(self, columns: &[&str], operator: &str, value: impl Into<Value>) -> Self {
            let value = value.into();
            self.or_where_not(|group| columns.iter().fold(group, |group, column| group.or_where(column, operator, value.clone())))
        }

        pub fn where_any(self, columns: &[&str], operator: &str, value: impl Into<Value>) -> Self {
            let value = value.into();
            self.where_nested(|group| {
                columns.iter().fold(group, |group, column| {
                    group.or_where(column, operator, value.clone())
                })
            })
        }

        pub fn where_all(self, columns: &[&str], operator: &str, value: impl Into<Value>) -> Self {
            let value = value.into();
            self.where_nested(|group| {
                columns.iter().fold(group, |group, column| {
                    group.r#where(column, operator, value.clone())
                })
            })
        }

        pub fn where_none(self, columns: &[&str], operator: &str, value: impl Into<Value>) -> Self {
            let value = value.into();
            self.where_not(|group| {
                columns.iter().fold(group, |group, column| {
                    group.or_where(column, operator, value.clone())
                })
            })
        }

        pub fn where_column(mut self, column: &str, operator: &str, other: &str) -> Self {
            self.conditions()
                .compare_column(false, column, operator, other);
            self
        }

        pub fn or_where_column(mut self, column: &str, operator: &str, other: &str) -> Self {
            self.conditions()
                .compare_column(true, column, operator, other);
            self
        }

        pub fn where_null(mut self, column: &str) -> Self {
            self.conditions().null(false, column, false);
            self
        }

        pub fn or_where_null(mut self, column: &str) -> Self {
            self.conditions().null(true, column, false);
            self
        }

        pub fn where_not_null(mut self, column: &str) -> Self {
            self.conditions().null(false, column, true);
            self
        }

        pub fn or_where_not_null(mut self, column: &str) -> Self {
            self.conditions().null(true, column, true);
            self
        }

        pub fn where_in(mut self, column: &str, values: Vec<Value>) -> Self {
            self.conditions().in_values(false, column, values, false);
            self
        }

        pub fn or_where_in(mut self, column: &str, values: Vec<Value>) -> Self {
            self.conditions().in_values(true, column, values, false);
            self
        }

        pub fn where_not_in(mut self, column: &str, values: Vec<Value>) -> Self {
            self.conditions().in_values(false, column, values, true);
            self
        }

        pub fn or_where_not_in(mut self, column: &str, values: Vec<Value>) -> Self {
            self.conditions().in_values(true, column, values, true);
            self
        }

        pub fn where_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
            self.conditions().between(false, column, bounds, false);
            self
        }

        pub fn or_where_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
            self.conditions().between(true, column, bounds, false);
            self
        }

        pub fn where_not_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
            self.conditions().between(false, column, bounds, true);
            self
        }

        pub fn or_where_not_between(mut self, column: &str, bounds: [Value; 2]) -> Self {
            self.conditions().between(true, column, bounds, true);
            self
        }

        pub fn where_nested(mut self, configure: impl FnOnce(Conditions) -> Conditions) -> Self {
            self.conditions().nested(false, configure, false);
            self
        }

        pub fn or_where_nested(mut self, configure: impl FnOnce(Conditions) -> Conditions) -> Self {
            self.conditions().nested(true, configure, false);
            self
        }

        pub fn where_not(mut self, configure: impl FnOnce(Conditions) -> Conditions) -> Self {
            self.conditions().nested(false, configure, true);
            self
        }

        pub fn or_where_not(mut self, configure: impl FnOnce(Conditions) -> Conditions) -> Self {
            self.conditions().nested(true, configure, true);
            self
        }

        pub fn where_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
            self.conditions()
                .raw(false, Expression::new(sql).with_bindings(bindings));
            self
        }

        pub fn or_where_raw(mut self, sql: &str, bindings: Vec<Value>) -> Self {
            self.conditions()
                .raw(true, Expression::new(sql).with_bindings(bindings));
            self
        }
    };
}
pub(super) use {date_methods, predicate_methods};

impl Conditions {
    fn conditions(&mut self) -> &mut Self {
        self
    }

    predicate_methods!();

    /// Keeps rows within the given cosine distance in this group.
    pub fn where_vector_distance_less_than(
        mut self,
        column: impl Into<Column>,
        vector: &[f64],
        max_distance: f64,
    ) -> Self {
        self.vector_distance(false, column.into(), vector, max_distance);
        self
    }

    pub fn or_where_vector_distance_less_than(
        mut self,
        column: impl Into<Column>,
        vector: &[f64],
        max_distance: f64,
    ) -> Self {
        self.vector_distance(true, column.into(), vector, max_distance);
        self
    }

    fn vector_distance(&mut self, or: bool, column: Column, vector: &[f64], max_distance: f64) {
        self.push(
            or,
            Predicate::VectorDistance(column, vector.to_vec(), max_distance),
        );
    }

    pub(super) fn exact_text(&mut self, column: &str, text: &str) {
        self.push(false, Predicate::ExactText(column.into(), text.into()));
    }

    pub(super) fn binary(&mut self, or: bool, column: &str, value: Value, negated: bool) {
        self.push(or, Predicate::Binary(column.into(), value, negated));
    }

    pub(super) fn integer_in_raw(
        &mut self,
        or: bool,
        column: &str,
        values: Vec<i64>,
        negated: bool,
    ) {
        self.push(or, Predicate::IntegerInRaw(column.into(), values, negated));
    }

    pub(in crate::database) fn row_values(
        &mut self,
        or: bool,
        columns: &[&str],
        operator: &str,
        values: Vec<Value>,
    ) -> DatabaseResult<()> {
        if columns.len() != values.len() {
            return Err(DatabaseError::InvalidQuery("row value count"));
        }
        if !valid_operator(operator) {
            return Err(DatabaseError::InvalidQuery("comparison operator"));
        }
        self.push(
            or,
            Predicate::RowValues(
                columns.iter().map(|column| (*column).into()).collect(),
                operator.into(),
                values,
            ),
        );
        Ok(())
    }

    fn push(&mut self, or: bool, predicate: Predicate) {
        let boolean = if or { Boolean::Or } else { Boolean::And };
        self.0.push((boolean, predicate));
    }

    pub(in crate::database) fn add_dynamic_where(
        &mut self,
        method: &str,
        values: Vec<Value>,
    ) -> DatabaseResult<()> {
        let finder = method
            .strip_prefix("where")
            .filter(|finder| !finder.is_empty())
            .ok_or(DatabaseError::InvalidQuery("dynamic where method"))?;
        let mut columns = Vec::new();
        let mut start = 0;
        let mut or = false;
        for (index, _) in finder.char_indices() {
            let suffix = &finder[index..];
            let connector = ["And", "Or"].into_iter().find(|connector| {
                suffix
                    .strip_prefix(*connector)
                    .and_then(|rest| rest.as_bytes().first())
                    .is_some_and(u8::is_ascii_uppercase)
            });
            if let Some(connector) = connector {
                columns.push((or, &finder[start..index]));
                start = index + connector.len();
                or = connector == "Or";
            }
        }
        columns.push((or, &finder[start..]));
        if columns.iter().any(|(_, column)| column.is_empty()) || columns.len() > values.len() {
            return Err(DatabaseError::InvalidQuery("dynamic where arguments"));
        }
        for ((or, column), value) in columns.into_iter().zip(values) {
            self.compare(or, &crate::support::Str::snake(column, "_"), "=", value);
        }
        Ok(())
    }

    pub(super) fn compare(&mut self, or: bool, column: &str, operator: &str, value: Value) {
        self.push(
            or,
            Predicate::Value(column.into(), operator.into(), value, false),
        );
    }

    pub(super) fn null_safe_operands(&mut self, or: bool, left: Column, right: ValueOperand) {
        self.push(or, Predicate::NullSafeOperands(left, right));
    }

    pub(super) fn compare_column(&mut self, or: bool, column: &str, operator: &str, other: &str) {
        self.push(
            or,
            Predicate::Column(column.into(), operator.into(), other.into()),
        );
    }

    pub(super) fn null(&mut self, or: bool, column: &str, negated: bool) {
        self.push(or, Predicate::Null(column.into(), negated, false));
    }

    pub(in crate::database) fn typed_equality(column: String, value: Value) -> Self {
        let predicate = if value == Value::Null {
            Predicate::Null(column, false, true)
        } else {
            Predicate::Value(column, "=".into(), value, true)
        };
        let mut conditions = Self::default();
        conditions.push(false, predicate);
        conditions
    }

    pub(super) fn in_values(&mut self, or: bool, column: &str, values: Vec<Value>, negated: bool) {
        self.push(or, Predicate::In(column.into(), values, negated));
    }

    pub(super) fn between(&mut self, or: bool, column: &str, bounds: [Value; 2], negated: bool) {
        self.push(or, Predicate::Between(column.into(), bounds, negated));
    }

    pub(super) fn nested(&mut self, or: bool, configure: impl FnOnce(Self) -> Self, negated: bool) {
        let group = configure(Self::default());
        if !group.is_empty() {
            self.push(or, Predicate::Group(group, negated));
        }
    }

    pub(super) fn like(
        &mut self,
        or: bool,
        column: &str,
        pattern: &str,
        case_sensitive: bool,
        negated: bool,
    ) {
        self.push(
            or,
            Predicate::Like(column.into(), pattern.into(), case_sensitive, negated),
        );
    }

    pub(super) fn full_text(
        &mut self,
        or: bool,
        columns: &[&str],
        value: &str,
        options: FullTextOptions,
    ) {
        self.push(
            or,
            Predicate::FullText(
                columns.iter().map(|column| (*column).to_owned()).collect(),
                value.to_owned(),
                options,
            ),
        );
    }

    pub(super) fn date(
        &mut self,
        or: bool,
        part: DatePart,
        column: &str,
        operator: &str,
        value: String,
    ) {
        self.push(
            or,
            Predicate::Date(part, column.into(), operator.into(), value),
        );
    }

    pub(super) fn between_columns(
        &mut self,
        or: bool,
        column: &str,
        bounds: [&str; 2],
        negated: bool,
    ) {
        self.push(
            or,
            Predicate::BetweenColumns(column.into(), bounds.map(str::to_owned), negated),
        );
    }

    pub(super) fn value_between(
        &mut self,
        or: bool,
        value: ValueOperand,
        bounds: [Column; 2],
        negated: bool,
    ) {
        self.push(
            or,
            Predicate::ValueBetween(value, bounds.map(ValueOperand::Column), negated),
        );
    }

    pub(in crate::database) fn between_operands(value: Column, bounds: [ValueOperand; 2]) -> Self {
        let mut conditions = Self::default();
        conditions.push(false, Predicate::ValueBetween(value.into(), bounds, false));
        conditions
    }

    pub(super) fn text_pattern(pattern: super::grammars::TextPattern) -> Self {
        let mut conditions = Self::default();
        conditions.push(false, Predicate::TextPattern(pattern, false));
        conditions
    }

    pub(in crate::database) fn compare_operands(
        column: Column,
        operator: &'static str,
        value: ValueOperand,
    ) -> Self {
        match value {
            ValueOperand::Value(value)
                if value != Value::Null || matches!(operator, "=" | "!=") =>
            {
                Self::compare_expression(column, operator, value)
            }
            value => {
                let mut conditions = Self::default();
                conditions.push(false, Predicate::OperandComparison(column, operator, value));
                conditions
            }
        }
    }

    pub(in crate::database) fn in_operands(column: Column, values: Vec<ValueOperand>) -> Self {
        let mut conditions = Self::default();
        conditions.push(
            false,
            Predicate::Membership(column, Membership::Values(values), false),
        );
        conditions
    }

    pub(super) fn in_subselect(or: bool, column: Column, query: Subselect, negated: bool) -> Self {
        let mut conditions = Self::default();
        conditions.push(
            or,
            Predicate::Membership(column, Membership::Query(query), negated),
        );
        conditions
    }

    pub(super) fn json_contains(
        &mut self,
        or: bool,
        selector: &str,
        value: serde_json::Value,
        negated: bool,
    ) {
        self.push(or, Predicate::JsonContains(selector.into(), value, negated));
    }

    pub(super) fn compare_expression(column: Column, operator: &'static str, value: Value) -> Self {
        let mut conditions = Self::default();
        conditions.push(
            false,
            Predicate::ExpressionComparison(column, operator, value),
        );
        conditions
    }

    pub(super) fn json_expression_contains(
        column: Column,
        value: Result<serde_json::Value, serde_json::Error>,
    ) -> Self {
        let mut conditions = Self::default();
        conditions.push(
            false,
            Predicate::JsonExpressionContains(column, value.map_err(Arc::new)),
        );
        conditions
    }

    pub(super) fn invalid_json_expression(message: &'static str) -> Self {
        let mut conditions = Self::default();
        conditions.deferred_raw(false, move |_| Err(DatabaseError::InvalidQuery(message)));
        conditions
    }

    pub(super) fn json_overlaps(
        &mut self,
        or: bool,
        selector: &str,
        value: JsonOperand,
        negated: bool,
    ) {
        self.push(or, Predicate::JsonOverlaps(selector.into(), value, negated));
    }

    pub(super) fn json_contains_key(&mut self, or: bool, selector: &str, negated: bool) {
        self.push(or, Predicate::JsonContainsKey(selector.into(), negated));
    }

    pub(super) fn json_length(&mut self, or: bool, selector: &str, operator: &str, value: i64) {
        self.push(
            or,
            Predicate::JsonLength(selector.into(), operator.into(), value),
        );
    }

    pub(in crate::database) fn raw(&mut self, or: bool, expression: Expression) {
        self.push(or, Predicate::Raw(expression));
    }

    pub(in crate::database) fn deferred_raw(
        &mut self,
        or: bool,
        resolve: impl Fn(&Connection) -> DatabaseResult<Expression> + Send + Sync + 'static,
    ) {
        self.push(or, Predicate::DeferredRaw(Arc::new(resolve)));
    }

    pub(in crate::database) fn deferred_relation(
        resolve: impl Fn(&Connection, &str) -> DatabaseResult<Conditions> + Send + Sync + 'static,
    ) -> Self {
        let mut conditions = Self::default();
        conditions.push(false, Predicate::DeferredRelation(Arc::new(resolve)));
        conditions
    }
}

pub(super) fn valid_operator(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "<=>"
            | "="
            | "!="
            | "<>"
            | "<"
            | ">"
            | "<="
            | ">="
            | "like"
            | "not like"
            | "is"
            | "is not"
            | "&"
            | "|"
            | "<<"
            | ">>"
            | "regexp"
            | "not regexp"
    )
}

pub(super) fn operator(value: &str, grammar: &Grammar) -> DatabaseResult<String> {
    let value = value.to_ascii_lowercase();
    match value.as_str() {
        "<=>" => Ok(grammar.null_safe_operator().into()),
        "=" | "!=" | "<>" | "<" | ">" | "<=" | ">=" | "like" | "not like" | "is" | "is not"
        | "&" | "|" | "<<" | ">>" | "regexp" | "not regexp" => Ok(value),
        _ => Err(DatabaseError::InvalidQuery("comparison operator")),
    }
}

impl Predicate {
    fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let grammar = &connection.grammar;
        match self {
            Self::Truth(value) => sql.push_str(if *value { "1 = 1" } else { "0 = 1" }),
            Self::BindingFailure(error) => return Err(DatabaseError::QueryBinding(error.clone())),
            Self::Subquery(predicate) => predicate.compile(connection, qualifier, sql, bindings)?,
            Self::NullSafeOperands(left, right) => {
                if grammar.is_sql_server() {
                    sql.push_str("exists (select ");
                }
                left.compile(connection, qualifier, sql, bindings, false)?;
                if grammar.is_sql_server() {
                    sql.push_str(" intersect select ");
                } else {
                    sql.push_str(&format!(" {} ", grammar.null_safe_operator()));
                }
                right.compile(connection, qualifier, sql, bindings)?;
                if grammar.is_sql_server() {
                    sql.push(')');
                }
            }
            Self::ExpressionComparison(column, operator, value) => {
                let value = if let Some(path) = column.json_path() {
                    let (expression, binding) = grammar.json_comparison(path, value, bindings)?;
                    sql.push_str(&expression);
                    binding
                } else {
                    column.compile(connection, qualifier, sql, bindings, false)?;
                    value.clone()
                };
                if value == Value::Null {
                    sql.push_str(match *operator {
                        "=" => " is null",
                        "!=" => " is not null",
                        _ => return Err(DatabaseError::InvalidQuery("operator for null value")),
                    });
                } else {
                    sql.push_str(&format!(" {operator} ?"));
                    bindings.push(value);
                }
            }
            Self::OperandComparison(column, operator, value) => {
                column.compile(connection, qualifier, sql, bindings, false)?;
                sql.push_str(&format!(" {operator} "));
                value.compile(connection, qualifier, sql, bindings)?;
            }
            Self::Value(column, comparison, value, _) => {
                let operator = operator(comparison, grammar)?;
                if matches!(value, Value::Null) {
                    let negated = match operator.as_str() {
                        "=" | "is" => false,
                        "!=" | "<>" | "is not" => true,
                        _ if comparison == "<=>" => false,
                        _ => return Err(DatabaseError::InvalidQuery("operator for null value")),
                    };
                    return Self::Null(column.clone(), negated, false)
                        .compile(connection, qualifier, sql, bindings);
                }
                if grammar.is_sql_server() && comparison == "<=>" {
                    let column = grammar.column(column)?;
                    sql.push_str(&format!("({column} is not null and {column} = ?)"));
                    bindings.push(value.clone());
                    return Ok(());
                }
                sql.push_str(&format!("{} {operator} ?", grammar.column(column)?));
                bindings.push(value.clone());
            }
            Self::Binary(column, value, negated) => {
                if !grammar.is_mysql() {
                    return Err(DatabaseError::UnsupportedOperation("binary comparison"));
                }
                sql.push_str(&format!(
                    "{} {} binary ?",
                    grammar.column(column)?,
                    if *negated { "!=" } else { "=" }
                ));
                bindings.push(value.clone());
            }
            Self::IntegerInRaw(column, values, negated) => {
                if values.is_empty() {
                    sql.push_str(if *negated { "1 = 1" } else { "0 = 1" });
                } else {
                    sql.push_str(&grammar.column(column)?);
                    sql.push_str(if *negated { " not in (" } else { " in (" });
                    sql.push_str(
                        &values
                            .iter()
                            .map(i64::to_string)
                            .collect::<Vec<_>>()
                            .join(", "),
                    );
                    sql.push(')');
                }
            }
            Self::RowValues(columns, comparison, values) => {
                let operator = operator(comparison, grammar)?;
                sql.push('(');
                for (index, column) in columns.iter().enumerate() {
                    if index > 0 {
                        sql.push_str(", ");
                    }
                    sql.push_str(&grammar.column(column)?);
                }
                sql.push_str(&format!(
                    ") {operator} ({})",
                    vec!["?"; values.len()].join(", ")
                ));
                // 元组中的 null 保留为绑定值，不改写成 IS NULL。
                bindings.extend_from_slice(values);
            }
            Self::ExactText(column, value) => {
                grammar.exact_text(column, value, sql, bindings)?;
            }
            Self::Column(column, comparison, other) => {
                if grammar.is_sql_server() && comparison == "<=>" {
                    let column = grammar.column(column)?;
                    let other = grammar.column(other)?;
                    sql.push_str(&format!("(({column} is not null and {other} is not null and {column} = {other}) or ({column} is null and {other} is null))"));
                    return Ok(());
                }
                let operator = operator(comparison, grammar)?;
                sql.push_str(&format!(
                    "{} {operator} {}",
                    grammar.column(column)?,
                    grammar.column(other)?
                ));
            }
            Self::Null(column, negated, _) => {
                sql.push_str(&grammar.column(column)?);
                sql.push_str(if *negated { " is not null" } else { " is null" });
            }
            Self::In(_, values, negated) if values.is_empty() => {
                sql.push_str(if *negated { "1 = 1" } else { "0 = 1" });
            }
            Self::In(column, values, negated) => {
                sql.push_str(&grammar.column(column)?);
                sql.push_str(if *negated { " not in (" } else { " in (" });
                for index in 0..values.len() {
                    if index != 0 {
                        sql.push_str(", ");
                    }
                    sql.push('?');
                }
                sql.push(')');
                bindings.extend_from_slice(values);
            }
            Self::Membership(_, Membership::Values(values), negated) if values.is_empty() => {
                sql.push_str(if *negated { "1 = 1" } else { "0 = 1" });
            }
            Self::Membership(column, Membership::Query(query), negated) => {
                column.compile(connection, qualifier, sql, bindings, false)?;
                sql.push_str(if *negated { " not in " } else { " in " });
                query.compile_parenthesized(connection, sql, bindings)?;
            }
            Self::Membership(column, Membership::Values(values), negated) => {
                let jsonb = if let Some(path) = column.json_path() {
                    let jsonb = grammar.is_postgres() && values.iter().all(|value| {
                        matches!(value, ValueOperand::Value(value) if !matches!(value, Value::Null | Value::Text(_)))
                    });
                    sql.push_str(&grammar.json_read(path, jsonb, bindings)?);
                    Some(jsonb)
                } else {
                    column.compile(connection, qualifier, sql, bindings, false)?;
                    None
                };
                sql.push_str(if *negated { " not in (" } else { " in (" });
                for (index, value) in values.iter().enumerate() {
                    if index != 0 {
                        sql.push_str(", ");
                    }
                    if let (Some(jsonb), ValueOperand::Value(value)) = (jsonb, value) {
                        sql.push('?');
                        bindings.push(grammar.json_comparison_value(value, jsonb)?);
                    } else {
                        value.compile(connection, qualifier, sql, bindings)?;
                    }
                }
                sql.push(')');
            }
            Self::Between(column, bounds, negated) => {
                sql.push_str(&grammar.column(column)?);
                sql.push_str(if *negated {
                    " not between ? and ?"
                } else {
                    " between ? and ?"
                });
                bindings.extend_from_slice(bounds);
            }
            Self::Group(group, negated) => {
                sql.push_str(if *negated { "not (" } else { "(" });
                group.compile(connection, qualifier, sql, bindings)?;
                sql.push(')');
            }
            Self::Date(part, column, comparison, value) => {
                let operator = operator(comparison, grammar)?;
                sql.push_str(&grammar.date_part(*part, column, &operator)?);
                bindings.push(value.clone().into());
            }
            Self::BetweenColumns(column, bounds, negated) => {
                let operator = if *negated { "not between" } else { "between" };
                sql.push_str(&format!(
                    "{} {operator} {} and {}",
                    grammar.column(column)?,
                    grammar.column(&bounds[0])?,
                    grammar.column(&bounds[1])?
                ));
            }
            Self::ValueBetween(value, bounds, negated) => {
                value.compile(connection, qualifier, sql, bindings)?;
                sql.push_str(if *negated {
                    " not between "
                } else {
                    " between "
                });
                bounds[0].compile(connection, qualifier, sql, bindings)?;
                sql.push_str(" and ");
                bounds[1].compile(connection, qualifier, sql, bindings)?;
            }
            Self::Like(column, pattern, case_sensitive, negated) => {
                let (operator, pattern) = grammar.like(pattern, *case_sensitive);
                let not = if *negated { " not " } else { " " };
                let collation = if grammar.is_sql_server() && *case_sensitive {
                    " collate Latin1_General_100_BIN2"
                } else {
                    ""
                };
                sql.push_str(&format!(
                    "{}{collation}{not}{operator} ?",
                    grammar.column(column)?
                ));
                bindings.push(pattern.into());
            }
            Self::TextPattern(pattern, negated) => {
                pattern.compile(connection, qualifier, sql, bindings, *negated)?;
            }
            Self::FullText(columns, value, options) => {
                sql.push_str(&grammar.full_text(columns, *options)?);
                bindings.push(value.clone().into());
            }
            Self::Search(search) => search.compile(connection, qualifier, sql, bindings, false)?,
            Self::VectorDistance(column, values, max_distance) => {
                sql.push_str(&vector::distance(
                    connection, qualifier, column, values, bindings,
                )?);
                vector::append_max_distance(sql, bindings, *max_distance)?;
            }
            Self::JsonContains(selector, value, negated) => {
                if *negated {
                    sql.push_str("not ");
                }
                sql.push_str(&grammar.json_contains(selector, value, bindings)?);
            }
            Self::JsonExpressionContains(column, value) => {
                let value = value.as_ref().map_err(|error| DatabaseError::Encode {
                    operation: "JSON containment",
                    source: Box::new(Arc::clone(error)),
                    query: None,
                })?;
                sql.push_str(&grammar.json_expression_contains(
                    column.json_selector()?,
                    value,
                    bindings,
                )?);
            }
            Self::JsonOverlaps(selector, value, negated) => {
                if *negated {
                    sql.push_str("not ");
                }
                sql.push_str(&grammar.json_overlaps(selector, value, bindings)?);
            }
            Self::JsonContainsKey(selector, negated) => {
                let predicate = grammar.json_contains_key(selector, bindings)?;
                if *negated {
                    sql.push_str(&format!("not ({predicate})"));
                } else {
                    sql.push_str(&predicate);
                }
            }
            Self::JsonLength(selector, comparison, value) => {
                let operator = operator(comparison, grammar)?;
                let length = grammar.json_length(selector, bindings)?;
                sql.push_str(&format!("{length} {operator} ?"));
                bindings.push((*value).into());
            }
            Self::BooleanExpression(column) => {
                column.compile_predicate(connection, qualifier, sql, bindings)?;
            }
            Self::Raw(expression) => {
                expression.append(grammar, sql, bindings)?;
            }
            Self::DeferredRaw(resolve) => {
                resolve(connection)?.append(grammar, sql, bindings)?;
            }
            Self::DeferredRelation(resolve) => {
                let qualifier =
                    qualifier.ok_or(DatabaseError::InvalidQuery("关系条件需要可引用的查询来源"))?;
                resolve(connection, qualifier)?.compile(
                    connection,
                    Some(qualifier),
                    sql,
                    bindings,
                )?;
            }
        }
        Ok(())
    }
}
