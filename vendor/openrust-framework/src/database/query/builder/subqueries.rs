use std::sync::Arc;

use crate::database::{Connection, DatabaseError, DatabaseResult, Value};

use super::{Builder, Column, Executor, Order, OrderClause, QueryTarget, col};
use crate::database::query::{
    Conditions, Expression, JoinClause, ValueOperand,
    conditions::{operator, valid_operator},
    grammars::Grammar,
};

#[derive(Clone)]
pub(super) enum SourceKind {
    Table(String),
    Query(Subselect, String),
    Raw(Expression),
    Failed(Arc<DatabaseError>),
}

/// 用于 FROM 或 JOIN 的表名、派生查询或可信 SQL 来源。
#[derive(Clone)]
pub struct Source(pub(super) SourceKind);

impl crate::database::DeferredUnionQuery for Builder<'static> {
    fn failed_union(error: DatabaseError) -> Self {
        Self::on_default(Source(SourceKind::Failed(Arc::new(error))))
    }
}

impl std::fmt::Debug for Source {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.0 {
            SourceKind::Table(name) => formatter.debug_tuple("Table").field(name).finish(),
            SourceKind::Query(_, alias) => formatter.debug_tuple("Subquery").field(alias).finish(),
            SourceKind::Raw(_) => formatter.write_str("Raw"),
            SourceKind::Failed(_) => formatter.write_str("Failed"),
        }
    }
}

impl<T: AsRef<str> + ?Sized> From<&T> for Source {
    fn from(name: &T) -> Self {
        Self(SourceKind::Table(name.as_ref().to_owned()))
    }
}

impl From<String> for Source {
    fn from(name: String) -> Self {
        Self(SourceKind::Table(name))
    }
}

impl From<&Source> for Source {
    fn from(source: &Source) -> Self {
        source.clone()
    }
}

impl From<Expression> for Source {
    fn from(expression: Expression) -> Self {
        Self(SourceKind::Raw(expression))
    }
}

/// 可作为派生表来源的表查询或模型查询。
pub trait IntoDerivedSource {
    #[doc(hidden)]
    fn into_derived_source(self, alias: String) -> Source;
}

/// 捕获查询并命名，随后可将它用作 FROM 或 JOIN 的来源。
pub fn sub(query: impl IntoDerivedSource, alias: impl Into<String>) -> Source {
    query.into_derived_source(alias.into())
}

impl IntoDerivedSource for Builder<'_> {
    fn into_derived_source(self, alias: String) -> Source {
        if self.executor.fixed().is_some()
            && let Err(error) = self.executor.compiler()
        {
            return Source(SourceKind::Failed(Arc::new(error)));
        }
        Source(SourceKind::Query(self.capture_subselect(), alias))
    }
}

impl<M: crate::database::eloquent::Model, Mode: 'static> IntoDerivedSource
    for crate::database::eloquent::Builder<'static, M, Mode>
{
    fn into_derived_source(self, alias: String) -> Source {
        match self.to_base() {
            Ok(query) => query.into_derived_source(alias),
            Err(error) => Source(SourceKind::Failed(Arc::new(error))),
        }
    }
}

#[derive(Clone)]
pub(in crate::database::query) enum Subselect {
    Query(Arc<Builder<'static>>),
    Failed(Arc<DatabaseError>),
}

impl<M: crate::database::eloquent::Model, Mode: 'static>
    From<crate::database::eloquent::Builder<'static, M, Mode>> for Subselect
{
    fn from(query: crate::database::eloquent::Builder<'static, M, Mode>) -> Self {
        match query.to_base() {
            Ok(query) => query.into_subselect(),
            Err(error) => Self::Failed(Arc::new(error)),
        }
    }
}

impl Subselect {
    pub(super) fn prepared(&self, outer: &Connection) -> DatabaseResult<Builder<'static>> {
        let mut query = match self {
            Self::Query(query) => query.snapshot(),
            Self::Failed(error) => return Err(DatabaseError::Subquery(error.clone())),
        };
        if matches!(&query.executor, Executor::Detached(_, true)) {
            query.executor = Executor::Detached(QueryTarget::Connection(outer.clone()), false);
        }
        query.prepare_execution()?;
        subquery_database(outer, query.executor.compiler()?)?;
        Ok(query)
    }

    pub(super) fn compile(&self, outer: &Connection) -> DatabaseResult<(String, Vec<Value>)> {
        let captured = match self {
            Self::Query(query) => query,
            Self::Failed(error) => return Err(DatabaseError::Subquery(error.clone())),
        };
        if let Some(inner) = captured.executor.fixed()
            && captured.before_query.is_empty()
        {
            let database = subquery_database(outer, inner)?;
            return captured.compile_with_database(None, database.as_deref());
        }
        let query = self.prepared(outer)?;
        let database = subquery_database(outer, query.executor.compiler()?)?;
        query.compile_with_database(None, database.as_deref())
    }

    pub(in crate::database::query) fn compile_parenthesized(
        &self,
        connection: &Connection,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let (statement, parameters) = self.compile(connection)?;
        sql.push('(');
        sql.push_str(&statement);
        sql.push(')');
        bindings.extend(parameters);
        Ok(())
    }
}

#[derive(Clone)]
pub(in crate::database::query) enum SubqueryPredicate {
    Exists(Subselect, bool),
    ColumnComparison(String, String, Subselect),
    ValueComparison(Subselect, String, ValueOperand),
}

impl SubqueryPredicate {
    pub(in crate::database::query) fn map_columns(&mut self, map: &impl Fn(&mut String)) {
        match self {
            Self::ColumnComparison(column, ..) => map(column),
            Self::ValueComparison(_, _, operand) => operand.map_identifiers(map),
            Self::Exists(..) => {}
        }
    }

    pub(in crate::database::query) fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let grammar = &connection.grammar;
        match self {
            Self::Exists(query, negated) => {
                sql.push_str(if *negated { "not exists " } else { "exists " });
                query.compile_parenthesized(connection, sql, bindings)?;
            }
            Self::ColumnComparison(column, comparison, query) => {
                sql.push_str(&grammar.column(column)?);
                sql.push(' ');
                sql.push_str(&operator(comparison, grammar)?);
                sql.push(' ');
                query.compile_parenthesized(connection, sql, bindings)?;
            }
            Self::ValueComparison(query, comparison, operand) => {
                if matches!(operand, ValueOperand::Value(Value::Null)) {
                    query.compile_parenthesized(connection, sql, bindings)?;
                    sql.push_str(null_subquery_suffix(comparison)?);
                    return Ok(());
                }
                let intersect = comparison == "<=>" && grammar.is_sql_server();
                if intersect {
                    sql.push_str("exists (select ");
                }
                query.compile_parenthesized(connection, sql, bindings)?;
                if intersect {
                    sql.push_str(" intersect select ");
                } else {
                    sql.push(' ');
                    sql.push_str(&operator(comparison, grammar)?);
                    sql.push(' ');
                }
                operand.compile(connection, qualifier, sql, bindings)?;
                if intersect {
                    sql.push(')');
                }
            }
        }
        Ok(())
    }
}

impl SourceKind {
    pub(super) fn compile(
        &self,
        connection: &Connection,
        database: Option<&str>,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<String> {
        let grammar = &connection.grammar;
        match self {
            Self::Table(table) => match database {
                Some(database) => grammar.table_in_database(table, database),
                None => grammar.table(table),
            },
            Self::Raw(expression) => {
                let sql = expression.fragment_sql(grammar)?.into_owned();
                bindings.extend_from_slice(&expression.bindings);
                Ok(sql)
            }
            Self::Query(query, alias) => {
                let (sql, parameters) = query.compile(connection)?;
                bindings.extend(parameters);
                Ok(format!("({sql}) as {}", grammar.table(alias)?))
            }
            Self::Failed(error) => Err(DatabaseError::Subquery(error.clone())),
        }
    }

    pub(super) fn append_bindings(
        &self,
        connection: &Connection,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        match self {
            Self::Table(_) => {}
            Self::Raw(expression) => {
                expression.validate()?;
                bindings.extend_from_slice(&expression.bindings);
            }
            Self::Query(query, _) => bindings.extend(query.compile(connection)?.1),
            Self::Failed(error) => return Err(DatabaseError::Subquery(error.clone())),
        }
        Ok(())
    }

    pub(super) fn table_name(&self) -> DatabaseResult<&str> {
        match self {
            Self::Table(table) => Ok(table),
            Self::Query(_, _) | Self::Raw(_) => Err(DatabaseError::InvalidQuery("write target")),
            Self::Failed(error) => Err(DatabaseError::Subquery(error.clone())),
        }
    }

    pub(super) fn qualifier(&self) -> Option<&str> {
        match self {
            Self::Table(table) => Some(super::writes::table_alias(table).unwrap_or(table)),
            Self::Query(_, alias) => Some(alias),
            Self::Raw(_) | Self::Failed(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
enum JoinType {
    Inner,
    Left,
    Right,
    Cross,
    Straight,
    Lateral { left: bool },
}

#[derive(Clone)]
pub(super) struct Join {
    pub(super) source: SourceKind,
    kind: JoinType,
    pub(super) clause: JoinClause,
}

impl Join {
    pub(super) fn compile(
        &self,
        connection: &Connection,
        qualifier: Option<&str>,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let grammar = &connection.grammar;
        let join = match self.kind {
            JoinType::Inner => " inner join ",
            JoinType::Left => " left join ",
            JoinType::Right => " right join ",
            JoinType::Cross => " cross join ",
            JoinType::Straight if grammar.is_mysql() => " straight_join ",
            JoinType::Straight => {
                return Err(DatabaseError::UnsupportedOperation("straight joins"));
            }
            JoinType::Lateral { left } => {
                let (operator, condition) = grammar.lateral_join(left)?;
                sql.push_str(operator);
                sql.push_str(&self.source.compile(connection, None, bindings)?);
                sql.push_str(condition);
                return Ok(());
            }
        };
        sql.push_str(join);
        sql.push_str(&self.source.compile(connection, None, bindings)?);
        if !self.clause.0.is_empty() {
            sql.push_str(" on ");
            self.clause
                .0
                .compile(connection, qualifier, sql, bindings)?;
        }
        Ok(())
    }
}

impl Builder<'_> {
    /// Starts a query to be embedded as SQL in another builder on this connection.
    pub fn subquery(&self, table: &str) -> Builder<'static> {
        Builder::new(
            Executor::Detached(self.executor.target(), self.executor.fixed().is_none()),
            table,
        )
    }

    pub(in crate::database) fn relation_qualifier(&self) -> &str {
        if let SourceKind::Raw(expression) = &self.source {
            return &expression.sql;
        }
        self.source_qualifier().unwrap_or_default()
    }

    pub(in crate::database) fn source_qualifier(&self) -> Option<&str> {
        self.source.qualifier()
    }

    fn subselect(&self, query: &mut Builder<'_>) -> DatabaseResult<Subselect> {
        if query.executor.fixed().is_some() {
            if self.executor.fixed().is_some() {
                subquery_database(self.executor.compiler()?, query.executor.compiler()?)?;
            }
            query.executor.compiler()?;
            query.apply_before_query_callbacks()?;
        }
        Ok(query.capture_subselect())
    }

    fn capture_subselect(&self) -> Subselect {
        let mut captured = self.snapshot();
        if let Executor::Deferred(source @ super::DeferredConnection::Name(None)) = &self.executor {
            captured.executor = Executor::Detached(QueryTarget::Deferred(source.clone()), true);
        }
        Subselect::Query(Arc::new(captured))
    }

    pub(super) fn subquery_expression(
        &self,
        query: &mut Builder<'_>,
    ) -> DatabaseResult<Expression> {
        let outer = self.get_connection()?;
        let (sql, bindings) = self.subselect(query)?.compile(&outer)?;
        Ok(Expression::new(sql).with_bindings(bindings))
    }

    fn subquery_projection(&self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Column> {
        Grammar::validate_identifier(alias)?;
        let select = self.subselect(query)?;
        Ok(Column::subselect(select, false).alias(alias))
    }

    pub fn select_sub(self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        let column = self.subquery_projection(query, alias)?;
        Ok(self.append_select_columns([column]))
    }

    /// 捕获查询作为标量表达式，保留使用时的方言和参数绑定。
    pub fn scalar_subquery(&mut self) -> DatabaseResult<Column> {
        let outer = self.subquery("");
        Ok(Column::subselect(outer.subselect(self)?, false))
    }

    pub(in crate::database::query) fn into_scalar_column(self) -> Column {
        Column::subselect(self.into_subselect(), false)
    }

    pub(in crate::database::query) fn into_subselect(self) -> Subselect {
        if self.executor.fixed().is_some()
            && let Err(error) = self.executor.compiler()
        {
            Subselect::Failed(Arc::new(error))
        } else {
            self.capture_subselect()
        }
    }

    /// 将此查询的单值结果作为外层查询的具名投影。
    pub fn alias(self, alias: impl Into<String>) -> Column {
        self.into_scalar_column().alias(alias)
    }

    /// 以此查询的单值结果对外层查询升序排序。
    pub fn asc(self) -> Order {
        self.into_scalar_column().asc()
    }

    /// 以此查询的单值结果对外层查询降序排序。
    pub fn desc(self) -> Order {
        self.into_scalar_column().desc()
    }

    /// 按标量子查询的结果排序。
    pub fn order_by_sub(self, query: &mut Builder<'_>, direction: &str) -> DatabaseResult<Self> {
        let direction = direction.to_ascii_lowercase();
        if !matches!(direction.as_str(), "asc" | "desc") {
            return Err(DatabaseError::InvalidQuery("order direction"));
        }
        let select = self.subselect(query)?;
        Ok(self.order_by_column(Column::subselect(select, false), &direction))
    }

    /// 追加具名子查询，首次选列时一并选取查询来源的全部列。
    pub fn add_select_sub(self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        let column = self.subquery_projection(query, alias)?;
        Ok(self.add_select([column]))
    }

    pub(in crate::database) fn select_exists(
        self,
        query: &mut Builder<'_>,
        alias: &str,
    ) -> DatabaseResult<Self> {
        Grammar::validate_identifier(alias)?;
        let select = self.subselect(query)?;
        Ok(self.add_select([Column::subselect(select, true).alias(alias)]))
    }

    pub(in crate::database) fn select_related_aggregate(
        self,
        function: &'static str,
        column: &str,
    ) -> DatabaseResult<Self> {
        let column = if column == "*" || column.contains('.') {
            column.to_owned()
        } else {
            let table = self.source.table_name()?;
            let alias = table
                .as_bytes()
                .windows(4)
                .position(|part| part.eq_ignore_ascii_case(b" as "));
            let qualifier = alias.map_or(table, |index| &table[index + 4..]);
            format!("{qualifier}.{column}")
        };
        Ok(self
            .reorder()
            .select([col(column).aggregate(function, false)]))
    }

    pub(in crate::database) fn select_default(mut self, column: &str) -> Self {
        if self.columns.is_empty() {
            self.columns.push(column.into());
        }
        self
    }

    pub fn from_sub(mut self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        let source = self.subselect(query)?;
        self.replace_source(SourceKind::Query(source, alias.into()));
        Ok(self)
    }

    /// 原始来源片段只用于可信 SQL；外部输入必须通过 bindings 传递。
    pub fn from_raw(mut self, expression: &str, bindings: Vec<Value>) -> Self {
        self.replace_source(SourceKind::Raw(
            Expression::new(expression).with_bindings(bindings),
        ));
        self
    }

    pub fn join_where(
        self,
        table: &str,
        first: &str,
        operator: &str,
        second: impl Into<Value>,
    ) -> Self {
        self.join_with(table, |join| join.r#where(first, operator, second))
    }

    pub fn left_join_where(
        self,
        table: &str,
        first: &str,
        operator: &str,
        second: impl Into<Value>,
    ) -> Self {
        self.left_join_with(table, |join| join.r#where(first, operator, second))
    }

    pub fn right_join_where(
        self,
        table: &str,
        first: &str,
        operator: &str,
        second: impl Into<Value>,
    ) -> Self {
        self.right_join_with(table, |join| join.r#where(first, operator, second))
    }

    /// 内联结到指定来源，ON 条件可组合列、值与表达式。
    pub fn join(self, source: impl Into<Source>, on: impl Into<Conditions>) -> Self {
        self.add_join(source.into().0, JoinType::Inner, JoinClause(on.into()))
    }

    /// 使用列名和比较运算符添加内联结。
    pub fn join_columns(self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.join_with(table, |join| join.on(column, operator, other))
    }

    pub fn join_with(
        self,
        source: impl Into<Source>,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> Self {
        self.add_join(
            source.into().0,
            JoinType::Inner,
            configure(JoinClause::default()),
        )
    }

    /// 左联结到指定来源，保留左侧未匹配的行。
    pub fn left_join(self, source: impl Into<Source>, on: impl Into<Conditions>) -> Self {
        self.add_join(source.into().0, JoinType::Left, JoinClause(on.into()))
    }

    /// 使用列名和比较运算符添加左联结。
    pub fn left_join_columns(self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.left_join_with(table, |join| join.on(column, operator, other))
    }

    pub fn left_join_with(
        self,
        source: impl Into<Source>,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> Self {
        self.add_join(
            source.into().0,
            JoinType::Left,
            configure(JoinClause::default()),
        )
    }

    /// 右联结到指定来源，保留右侧未匹配的行。
    pub fn right_join(self, source: impl Into<Source>, on: impl Into<Conditions>) -> Self {
        self.add_join(source.into().0, JoinType::Right, JoinClause(on.into()))
    }

    /// 使用列名和比较运算符添加右联结。
    pub fn right_join_columns(
        self,
        table: &str,
        column: &str,
        operator: &str,
        other: &str,
    ) -> Self {
        self.right_join_with(table, |join| join.on(column, operator, other))
    }

    /// 使用闭包组合右连接的 ON 条件。
    pub fn right_join_with(
        self,
        source: impl Into<Source>,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> Self {
        self.add_join(
            source.into().0,
            JoinType::Right,
            configure(JoinClause::default()),
        )
    }

    /// 将当前查询的每一行与指定来源的每一行配对。
    pub fn cross_join(self, source: impl Into<Source>) -> Self {
        self.add_join(source.into().0, JoinType::Cross, JoinClause::default())
    }

    pub fn cross_join_sub(self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        self.join_sub_with_type(query, alias, JoinType::Cross, |join| join)
    }

    pub fn straight_join(self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.straight_join_with(table, |join| join.on(column, operator, other))
    }

    pub fn straight_join_where(
        self,
        table: &str,
        column: &str,
        operator: &str,
        value: impl Into<Value>,
    ) -> Self {
        self.straight_join_with(table, |join| join.r#where(column, operator, value))
    }

    pub fn straight_join_with(
        self,
        table: &str,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> Self {
        self.add_join(
            SourceKind::Table(table.into()),
            JoinType::Straight,
            configure(JoinClause::default()),
        )
    }

    pub fn straight_join_sub(
        self,
        query: &mut Builder<'_>,
        alias: &str,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> DatabaseResult<Self> {
        self.join_sub_with_type(query, alias, JoinType::Straight, configure)
    }

    pub fn join_sub(
        self,
        query: &mut Builder<'_>,
        alias: &str,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> DatabaseResult<Self> {
        self.join_sub_with_type(query, alias, JoinType::Inner, configure)
    }

    pub fn left_join_sub(
        self,
        query: &mut Builder<'_>,
        alias: &str,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> DatabaseResult<Self> {
        self.join_sub_with_type(query, alias, JoinType::Left, configure)
    }

    pub fn right_join_sub(
        self,
        query: &mut Builder<'_>,
        alias: &str,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> DatabaseResult<Self> {
        self.join_sub_with_type(query, alias, JoinType::Right, configure)
    }

    pub fn join_lateral(self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        self.join_lateral_with_side(query, alias, false)
    }

    pub fn left_join_lateral(self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        self.join_lateral_with_side(query, alias, true)
    }

    fn join_lateral_with_side(
        self,
        query: &mut Builder<'_>,
        alias: &str,
        left: bool,
    ) -> DatabaseResult<Self> {
        if let Some(connection) = self.executor.fixed() {
            connection.grammar.lateral_join(left)?;
        }
        self.join_sub_with_type(query, alias, JoinType::Lateral { left }, |join| join)
    }

    fn join_sub_with_type(
        self,
        query: &mut Builder<'_>,
        alias: &str,
        kind: JoinType,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> DatabaseResult<Self> {
        let select = self.subselect(query)?;
        Ok(self.add_join(
            SourceKind::Query(select, alias.into()),
            kind,
            configure(JoinClause::default()),
        ))
    }

    fn add_join(mut self, source: SourceKind, kind: JoinType, clause: JoinClause) -> Self {
        self.joins.push(Join {
            source,
            kind,
            clause,
        });
        self
    }

    pub(in crate::database) fn related_count_expression(
        &self,
        query: &mut Builder<'_>,
        operator: &str,
        count: u64,
    ) -> DatabaseResult<Expression> {
        let (operator, count) = related_count_comparison(operator, count)?;
        let query = self.subquery_expression(query)?;
        let mut bindings = query.bindings;
        bindings.push(count.into());
        Ok(Expression::new(format!("({}) {operator} ?", query.sql)).with_bindings(bindings))
    }

    pub(in crate::database) fn and_expression(mut self, expression: Expression) -> Self {
        self.predicates.raw(false, expression);
        self
    }

    pub(in crate::database) fn morph_count_expression(
        &self,
        column: &str,
        queries: Vec<(&str, Builder<'_>)>,
        operator: &str,
        count: u64,
        include_null: bool,
        negated: bool,
    ) -> DatabaseResult<Expression> {
        let (operator, count) = related_count_comparison(operator, count)?;
        let column = self.get_grammar()?.column(column)?;
        let mut bindings = Vec::new();
        let mut branches = Vec::with_capacity(queries.len());
        for (alias, query) in queries {
            bindings.push(alias.into());
            let use_exists = count == 1 && matches!(operator, ">=" | "<");
            let mut query = if use_exists {
                query.reorder()
            } else {
                query.select_related_aggregate("count", "*")?
            };
            let query = self.subquery_expression(&mut query)?;
            bindings.extend(query.bindings);
            let comparison = if use_exists {
                let prefix = if operator == "<" {
                    "not exists"
                } else {
                    "exists"
                };
                format!("{prefix} ({})", query.sql)
            } else {
                bindings.push(count.into());
                format!("({}) {operator} ?", query.sql)
            };
            branches.push(format!("({column} = ? and {comparison})"));
        }
        let predicate = if branches.is_empty() {
            bindings.push(count.into());
            format!("0 {operator} ?")
        } else {
            if include_null {
                branches.push(format!("{column} is null"));
            }
            format!("({})", branches.join(" or "))
        };
        let predicate = if negated {
            format!("case when ({predicate}) then 0 else 1 end = 1")
        } else {
            predicate
        };
        Ok(Expression::new(predicate).with_bindings(bindings))
    }

    pub fn where_exists(self, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.add_where_exists_query(query, false, false)
    }

    pub fn or_where_exists(self, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.add_where_exists_query(query, true, false)
    }

    pub fn where_not_exists(self, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.add_where_exists_query(query, false, true)
    }

    pub fn or_where_not_exists(self, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.add_where_exists_query(query, true, true)
    }

    /// 在当前连接的空查询上配置子查询，再按指定布尔关系加入 EXISTS 条件。
    pub fn where_exists_with(
        self,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Self> {
        let mut query = configure(self.subquery(""));
        self.add_where_exists_query(&mut query, or, negated)
    }

    /// 将已构造的子查询加入 WHERE，可选择 OR 和 NOT EXISTS。
    pub fn add_where_exists_query(
        mut self,
        query: &mut Builder<'_>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Self> {
        let conditions = self.exists_conditions(query, or, negated)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    pub(in crate::database) fn exists_conditions(
        &self,
        query: &mut Builder<'_>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Conditions> {
        let query = self.subselect(query)?;
        Ok(Conditions::subquery(
            or,
            SubqueryPredicate::Exists(query, negated),
        ))
    }

    pub(in crate::database) fn exists_expression(
        &self,
        query: &mut Builder<'_>,
        negated: bool,
    ) -> DatabaseResult<Expression> {
        let conditions = self.exists_conditions(query, false, negated)?;
        let mut sql = String::new();
        let mut bindings = Vec::new();
        conditions.compile(
            &self.get_connection()?,
            self.source_qualifier(),
            &mut sql,
            &mut bindings,
        )?;
        Ok(Expression::new(sql).with_bindings(bindings))
    }

    pub fn where_in_sub(self, column: &str, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.where_in_sub_boolean(column, query, false, false)
    }

    pub fn where_not_in_sub(self, column: &str, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.where_in_sub_boolean(column, query, false, true)
    }

    /// 使用 OR 检查列值是否在子查询结果中。
    pub fn or_where_in_sub(self, column: &str, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.where_in_sub_boolean(column, query, true, false)
    }

    /// 使用 OR 检查列值是否不在子查询结果中。
    pub fn or_where_not_in_sub(
        self,
        column: &str,
        query: &mut Builder<'_>,
    ) -> DatabaseResult<Self> {
        self.where_in_sub_boolean(column, query, true, true)
    }

    /// 在同一连接上配置 IN 或 NOT IN 子查询。
    pub fn where_in_sub_with(
        self,
        column: &str,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Self> {
        let mut query = configure(self.subquery(""));
        self.where_in_sub_boolean(column, &mut query, or, negated)
    }

    fn where_in_sub_boolean(
        mut self,
        column: &str,
        query: &mut Builder<'_>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Self> {
        let conditions = self.in_sub_conditions(column, query, or, negated)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    pub(in crate::database) fn in_sub_conditions(
        &self,
        column: impl Into<Column>,
        query: &mut Builder<'_>,
        or: bool,
        negated: bool,
    ) -> DatabaseResult<Conditions> {
        let query = self.subselect(query)?;
        Ok(Conditions::in_subselect(or, column.into(), query, negated))
    }

    pub fn where_sub(
        self,
        column: &str,
        operator: &str,
        query: &mut Builder<'_>,
    ) -> DatabaseResult<Self> {
        self.where_sub_boolean(column, operator, query, false)
    }

    /// 使用 OR 将列与标量子查询的结果比较。
    pub fn or_where_sub(
        self,
        column: &str,
        operator: &str,
        query: &mut Builder<'_>,
    ) -> DatabaseResult<Self> {
        self.where_sub_boolean(column, operator, query, true)
    }

    /// 从同一连接的空构造器配置标量子查询，然后与列比较。
    pub fn where_sub_with(
        self,
        column: &str,
        operator: &str,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
        or: bool,
    ) -> DatabaseResult<Self> {
        let mut query = configure(self.subquery(""));
        self.where_sub_boolean(column, operator, &mut query, or)
    }

    fn where_sub_boolean(
        mut self,
        column: &str,
        operator: &str,
        query: &mut Builder<'_>,
        or: bool,
    ) -> DatabaseResult<Self> {
        let conditions = self.scalar_sub_conditions(column, operator, query, or)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    pub(in crate::database) fn scalar_sub_conditions(
        &self,
        column: &str,
        operator: &str,
        query: &mut Builder<'_>,
        or: bool,
    ) -> DatabaseResult<Conditions> {
        let query = self.subselect(query)?;
        if !valid_operator(operator) {
            return Err(DatabaseError::InvalidQuery("comparison operator"));
        }
        Ok(Conditions::subquery(
            or,
            SubqueryPredicate::ColumnComparison(column.into(), operator.into(), query),
        ))
    }

    /// 将标量子查询的结果与绑定值或原始表达式比较。
    pub fn where_sub_value(
        mut self,
        query: &mut Builder<'_>,
        operator: &str,
        value: impl Into<ValueOperand>,
        or: bool,
    ) -> DatabaseResult<Self> {
        let conditions = self.scalar_sub_value_conditions(query, operator, value, or)?;
        self.predicates.extend(conditions);
        Ok(self)
    }

    pub(in crate::database) fn scalar_sub_value_conditions(
        &self,
        query: &mut Builder<'_>,
        operator: &str,
        value: impl Into<ValueOperand>,
        or: bool,
    ) -> DatabaseResult<Conditions> {
        if !valid_operator(operator) {
            return Err(DatabaseError::InvalidQuery("comparison operator"));
        }
        let query = self.subselect(query)?;
        let operand = value.into();
        let operator = operator.to_ascii_lowercase();
        if matches!(operand, ValueOperand::Value(Value::Null)) {
            null_subquery_suffix(&operator)?;
        }
        Ok(Conditions::subquery(
            or,
            SubqueryPredicate::ValueComparison(query, operator, operand),
        ))
    }

    /// 从当前连接配置左侧标量子查询，再与值比较。
    pub fn where_sub_value_with(
        self,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
        operator: &str,
        value: impl Into<ValueOperand>,
        or: bool,
    ) -> DatabaseResult<Self> {
        let mut query = configure(self.subquery(""));
        self.where_sub_value(&mut query, operator, value, or)
    }

    pub fn union(self, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.add_union(query, false)
    }

    pub fn union_all(self, query: &mut Builder<'_>) -> DatabaseResult<Self> {
        self.add_union(query, true)
    }

    pub(in crate::database) fn combine_union(
        mut self,
        queries: impl IntoIterator<Item = DatabaseResult<Builder<'static>>>,
        alias: &str,
        all: bool,
    ) -> DatabaseResult<Builder<'static>> {
        let mut outer = self.for_table(alias);
        outer.use_write = self.use_write;
        outer.timeout_millis = self.timeout_millis;
        outer.after_query = std::mem::take(&mut self.after_query);
        outer.after_pluck = std::mem::take(&mut self.after_pluck);
        outer.after_keyed_pluck = std::mem::take(&mut self.after_keyed_pluck);
        for query in queries {
            self = self.add_union(&mut query?, all)?;
        }
        outer.from_sub(&mut self, alias)
    }

    /// 在同一连接上配置并追加联合查询分支。
    pub fn union_with(
        self,
        configure: impl FnOnce(Builder<'static>) -> Builder<'static>,
        all: bool,
    ) -> DatabaseResult<Self> {
        let mut query = configure(self.subquery(""));
        self.add_union(&mut query, all)
    }

    fn add_union(mut self, query: &mut Builder<'_>, all: bool) -> DatabaseResult<Self> {
        let query = self.subselect(query)?;
        self.unions.push((all, query));
        Ok(self)
    }

    pub(super) fn compile_unions(
        &self,
        sql: String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<String> {
        let connection = self.executor.compiler()?;
        let grammar = &connection.grammar;
        let mut sql = grammar.wrap_union(&sql);
        let start = bindings.len();
        for (all, query) in &self.unions {
            let (statement, parameters) = query.compile(connection)?;
            sql.push_str(if *all { " union all " } else { " union " });
            sql.push_str(&grammar.wrap_union(&statement));
            bindings.extend(parameters);
        }
        self.change_bindings(7, bindings, start);
        let order_start = bindings.len();
        self.compile_orders(&self.union_orders, &mut sql, bindings)?;
        self.change_bindings(8, bindings, order_start);
        grammar.select_pagination(&mut sql, self.union_limit, self.union_offset);
        Ok(sql)
    }

    pub(super) fn active_orders(&mut self) -> &mut Vec<OrderClause> {
        if self.unions.is_empty() {
            &mut self.orders
        } else {
            &mut self.union_orders
        }
    }
}

fn subquery_database(outer: &Connection, inner: &Connection) -> DatabaseResult<Option<String>> {
    if outer.same_query_source(inner) {
        return Ok(None);
    }
    if !outer.grammar.is_mysql() || !inner.grammar.is_mysql() {
        return Err(DatabaseError::InvalidQuery("subquery connection"));
    }
    let Some((outer_database, inner_database)) =
        outer.pools.mysql_schemas_for_subquery(&inner.pools)?
    else {
        return Err(DatabaseError::InvalidQuery("subquery connection"));
    };
    Ok((outer_database != inner_database).then_some(inner_database))
}

fn related_count_comparison(operator: &str, count: u64) -> DatabaseResult<(&str, i64)> {
    let operator = match operator {
        "=" | "!=" | "<>" | "<" | "<=" | ">" | ">=" => operator,
        _ => return Err(DatabaseError::InvalidQuery("relationship count operator")),
    };
    let count = i64::try_from(count)
        .map_err(|_| DatabaseError::InvalidQuery("relationship count range"))?;
    Ok((operator, count))
}

fn null_subquery_suffix(operator: &str) -> DatabaseResult<&'static str> {
    match operator {
        "=" | "is" | "<=>" => Ok(" is null"),
        "!=" | "<>" | "is not" => Ok(" is not null"),
        _ => Err(DatabaseError::InvalidQuery("operator for null value")),
    }
}
