use std::sync::Arc;

use crate::database::{DatabaseError, DatabaseResult, Value};

use super::{Builder, Column, Executor, Order, col};
use crate::database::query::{Expression, JoinClause, ValueOperand, grammars::Grammar};

#[derive(Clone)]
pub(super) enum Source {
    Table(String),
    Query(Expression, String),
    Raw(Expression),
}

#[derive(Clone)]
pub(super) struct Subselect {
    query: Arc<Builder<'static>>,
    database: Option<String>,
}

impl Subselect {
    pub(super) fn compile(&self) -> DatabaseResult<(String, Vec<Value>)> {
        self.query
            .compile_with_database(None, self.database.as_deref())
    }
}

impl Source {
    pub(super) fn compile(
        &self,
        grammar: &Grammar,
        database: Option<&str>,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<String> {
        match self {
            Self::Table(table) => match database {
                Some(database) => grammar.table_in_database(table, database),
                None => grammar.table(table),
            },
            Self::Raw(expression) => {
                bindings.extend_from_slice(&expression.bindings);
                Ok(expression.sql.clone())
            }
            Self::Query(query, alias) => {
                bindings.extend_from_slice(&query.bindings);
                Ok(format!("({}) as {}", query.sql, grammar.table(alias)?))
            }
        }
    }

    pub(super) fn table_name(&self) -> DatabaseResult<&str> {
        match self {
            Self::Table(table) => Ok(table),
            Self::Query(_, _) | Self::Raw(_) => Err(DatabaseError::InvalidQuery("write target")),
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
    Lateral {
        operator: &'static str,
        condition: &'static str,
    },
}

#[derive(Clone)]
pub(super) struct Join {
    pub(super) source: Source,
    kind: JoinType,
    pub(super) clause: JoinClause,
}

impl Join {
    pub(super) fn compile(
        &self,
        grammar: &Grammar,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        sql.push_str(match self.kind {
            JoinType::Inner => " inner join ",
            JoinType::Left => " left join ",
            JoinType::Right => " right join ",
            JoinType::Cross => " cross join ",
            JoinType::Straight if grammar.is_mysql() => " straight_join ",
            JoinType::Straight => {
                return Err(DatabaseError::UnsupportedOperation("straight joins"));
            }
            JoinType::Lateral { operator, .. } => operator,
        });
        sql.push_str(&self.source.compile(grammar, None, bindings)?);
        if let JoinType::Lateral { condition, .. } = self.kind {
            sql.push_str(condition);
        } else if !self.clause.0.is_empty() {
            sql.push_str(" on ");
            self.clause.0.compile(grammar, sql, bindings)?;
        }
        Ok(())
    }
}

impl Builder<'_> {
    /// Starts a query to be embedded as SQL in another builder on this connection.
    pub fn subquery(&self, table: &str) -> Builder<'static> {
        Builder::new(
            Executor::Detached(self.executor.source().clone()),
            self.grammar.clone(),
            table,
        )
    }

    pub(in crate::database) fn relation_qualifier(&self) -> &str {
        if let Source::Raw(expression) = &self.source {
            return &expression.sql;
        }
        self.source_qualifier().unwrap_or_default()
    }

    pub(in crate::database) fn source_qualifier(&self) -> Option<&str> {
        match &self.source {
            Source::Table(table) => Some(super::writes::table_alias(table).unwrap_or(table)),
            Source::Query(_, alias) => Some(alias),
            Source::Raw(_) => None,
        }
    }

    fn subquery_database(&self, query: &Builder<'_>) -> DatabaseResult<Option<String>> {
        let outer = self.executor.source();
        let inner = query.executor.source();
        if outer.same_query_source(inner) {
            return Ok(None);
        }
        if !self.grammar.is_mysql() || !query.grammar.is_mysql() {
            return Err(DatabaseError::InvalidQuery("subquery connection"));
        }
        let Some((outer_database, inner_database)) =
            outer.pools.mysql_schemas_for_subquery(&inner.pools)?
        else {
            return Err(DatabaseError::InvalidQuery("subquery connection"));
        };
        Ok((outer_database != inner_database).then_some(inner_database))
    }

    fn subselect(&self, query: &mut Builder<'_>) -> DatabaseResult<Subselect> {
        let database = self.subquery_database(query)?;
        query.apply_before_query_callbacks()?;
        Ok(Subselect {
            query: Arc::new(query.snapshot()),
            database,
        })
    }

    pub(super) fn subquery_expression(
        &self,
        query: &mut Builder<'_>,
    ) -> DatabaseResult<Expression> {
        let database = self.subquery_database(query)?;
        query.apply_before_query_callbacks()?;
        let (sql, bindings) = query.compile_with_database(None, database.as_deref())?;
        Ok(Expression::new(sql).with_bindings(bindings))
    }

    pub fn select_sub(self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        Grammar::validate_identifier(alias)?;
        let select = self.subselect(query)?;
        Ok(self.add_select([Column::subselect(select, false).alias(alias)]))
    }

    /// 按标量子查询的结果排序。
    pub fn order_by_sub(self, query: &mut Builder<'_>, direction: &str) -> DatabaseResult<Self> {
        let direction = direction.to_ascii_lowercase();
        if !matches!(direction.as_str(), "asc" | "desc") {
            return Err(DatabaseError::InvalidQuery("order direction"));
        }
        let select = self.subselect(query)?;
        Ok(self.order_by(Column::subselect(select, false), &direction))
    }

    /// 追加具名子查询，首次选列时一并选取查询来源的全部列。
    pub fn add_select_sub(self, query: &mut Builder<'_>, alias: &str) -> DatabaseResult<Self> {
        let mut builder = self;
        if !builder.has_columns() {
            let wildcard = match &builder.source {
                Source::Table(table) => {
                    let qualifier = super::writes::table_alias(table).unwrap_or(table);
                    format!("{qualifier}.*")
                }
                Source::Query(_, alias) => format!("{alias}.*"),
                Source::Raw(_) => "*".to_owned(),
            };
            builder = builder.select_default(&wildcard);
        }
        builder.select_sub(query, alias)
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
        let source = self.subquery_expression(query)?;
        self.retain_source_bindings();
        self.source = Source::Query(source, alias.into());
        Ok(self)
    }

    /// 原始来源片段只用于可信 SQL；外部输入必须通过 bindings 传递。
    pub fn from_raw(mut self, expression: &str, bindings: Vec<Value>) -> Self {
        self.retain_source_bindings();
        self.source = Source::Raw(Expression::new(expression).with_bindings(bindings));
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

    pub fn join(self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.join_with(table, |join| join.on(column, operator, other))
    }

    pub fn join_with(self, table: &str, configure: impl FnOnce(JoinClause) -> JoinClause) -> Self {
        self.add_join(
            Source::Table(table.into()),
            JoinType::Inner,
            configure(JoinClause::default()),
        )
    }

    pub fn left_join(self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.left_join_with(table, |join| join.on(column, operator, other))
    }

    pub fn left_join_with(
        self,
        table: &str,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> Self {
        self.add_join(
            Source::Table(table.into()),
            JoinType::Left,
            configure(JoinClause::default()),
        )
    }

    pub fn right_join(self, table: &str, column: &str, operator: &str, other: &str) -> Self {
        self.right_join_with(table, |join| join.on(column, operator, other))
    }

    /// 使用闭包组合右连接的 ON 条件。
    pub fn right_join_with(
        self,
        table: &str,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> Self {
        self.add_join(
            Source::Table(table.into()),
            JoinType::Right,
            configure(JoinClause::default()),
        )
    }

    pub fn cross_join(self, table: &str) -> Self {
        self.add_join(
            Source::Table(table.into()),
            JoinType::Cross,
            JoinClause::default(),
        )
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
            Source::Table(table.into()),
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
        let (operator, condition) = self.grammar.lateral_join(left)?;
        self.join_sub_with_type(
            query,
            alias,
            JoinType::Lateral {
                operator,
                condition,
            },
            |join| join,
        )
    }

    fn join_sub_with_type(
        self,
        query: &mut Builder<'_>,
        alias: &str,
        kind: JoinType,
        configure: impl FnOnce(JoinClause) -> JoinClause,
    ) -> DatabaseResult<Self> {
        let expression = self.subquery_expression(query)?;
        Ok(self.add_join(
            Source::Query(expression, alias.into()),
            kind,
            configure(JoinClause::default()),
        ))
    }

    fn add_join(mut self, source: Source, kind: JoinType, clause: JoinClause) -> Self {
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
        let column = self.grammar.column(column)?;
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
            format!("not coalesce(({predicate}), 0)")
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
        let expression = self.exists_expression(query, negated)?;
        self.predicates.raw(or, expression);
        Ok(self)
    }

    pub(in crate::database) fn exists_expression(
        &self,
        query: &mut Builder<'_>,
        negated: bool,
    ) -> DatabaseResult<Expression> {
        let query = self.subquery_expression(query)?;
        let operator = if negated { "not exists" } else { "exists" };
        Ok(Expression::new(format!("{operator} ({})", query.sql)).with_bindings(query.bindings))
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
        let expression = self.in_sub_expression(column, query, negated)?;
        self.predicates.raw(or, expression);
        Ok(self)
    }

    pub(in crate::database) fn in_sub_expression(
        &self,
        column: &str,
        query: &mut Builder<'_>,
        negated: bool,
    ) -> DatabaseResult<Expression> {
        let query = self.subquery_expression(query)?;
        let column = self.grammar.column(column)?;
        let operator = if negated { "not in" } else { "in" };
        Ok(
            Expression::new(format!("{column} {operator} ({})", query.sql))
                .with_bindings(query.bindings),
        )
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
        let expression = self.scalar_sub_comparison(column, operator, query)?;
        self.predicates.raw(or, expression);
        Ok(self)
    }

    pub(in crate::database) fn scalar_sub_comparison(
        &self,
        column: &str,
        operator: &str,
        query: &mut Builder<'_>,
    ) -> DatabaseResult<Expression> {
        let query = self.subquery_expression(query)?;
        let column = self.grammar.column(column)?;
        let operator = crate::database::query::conditions::operator(operator, &self.grammar)?;
        Ok(
            Expression::new(format!("{column} {operator} ({})", query.sql))
                .with_bindings(query.bindings),
        )
    }

    /// 将标量子查询的结果与绑定值或原始表达式比较。
    pub fn where_sub_value(
        mut self,
        query: &mut Builder<'_>,
        operator: &str,
        value: impl Into<ValueOperand>,
        or: bool,
    ) -> DatabaseResult<Self> {
        let expression = self.scalar_sub_value_comparison(query, operator, value)?;
        self.predicates.raw(or, expression);
        Ok(self)
    }

    pub(in crate::database) fn scalar_sub_value_comparison(
        &self,
        query: &mut Builder<'_>,
        operator: &str,
        value: impl Into<ValueOperand>,
    ) -> DatabaseResult<Expression> {
        let comparison = super::super::conditions::operator(operator, &self.grammar)?;
        let query = self.subquery_expression(query)?;
        let mut bindings = query.bindings;
        let null_safe = operator == "<=>";
        let right = match value.into() {
            ValueOperand::Value(Value::Null) => match comparison.as_str() {
                "=" | "is" => "is null".into(),
                "!=" | "<>" | "is not" => "is not null".into(),
                _ if null_safe => "is null".into(),
                _ => return Err(DatabaseError::InvalidQuery("operator for null value")),
            },
            operand => {
                let value = match operand {
                    ValueOperand::Value(value) => {
                        bindings.push(value);
                        "?".into()
                    }
                    ValueOperand::Expression(expression) => {
                        bindings.extend(expression.bindings);
                        expression.sql
                    }
                };
                if null_safe && self.grammar.is_sql_server() {
                    let sql = format!("exists (select ({}) intersect select {value})", query.sql);
                    return Ok(Expression::new(sql).with_bindings(bindings));
                }
                format!("{comparison} {value}")
            }
        };
        Ok(Expression::new(format!("({}) {right}", query.sql)).with_bindings(bindings))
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
        let query = self.subquery_expression(query)?;
        self.unions.push((all, query));
        Ok(self)
    }

    pub(super) fn compile_unions(
        &self,
        sql: String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<String> {
        let mut sql = self.grammar.wrap_union(&sql);
        let start = bindings.len();
        for (all, query) in &self.unions {
            sql.push_str(if *all { " union all " } else { " union " });
            sql.push_str(&self.grammar.wrap_union(&query.sql));
            bindings.extend_from_slice(&query.bindings);
        }
        self.change_bindings(7, bindings, start);
        let order_start = bindings.len();
        self.compile_orders(&self.union_orders, &mut sql, bindings)?;
        self.change_bindings(8, bindings, order_start);
        Grammar::pagination(&mut sql, self.union_limit, self.union_offset);
        Ok(sql)
    }

    pub(super) fn active_orders(&mut self) -> &mut Vec<Order> {
        if self.unions.is_empty() {
            &mut self.orders
        } else {
            &mut self.union_orders
        }
    }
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
