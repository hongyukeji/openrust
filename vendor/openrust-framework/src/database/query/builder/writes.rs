use std::{collections::BTreeMap, sync::Arc};

use crate::database::{DatabaseError, DatabaseFuture, DatabaseResult, Row, Transaction, Value};

use super::{Builder, Executor};
use crate::database::query::{
    Record, UpdateAssignments, UpdateValue, ValueOperand, Values, col, grammars::Grammar,
};

mod json;
mod upsert;

pub use upsert::{IntoUpdates, IntoUpsertRows, UpsertRows};

/// 将单行或多行赋值转换为待插入的记录。
pub trait IntoRows {
    fn into_rows(self) -> Vec<Values>;
}

impl IntoRows for Values {
    fn into_rows(self) -> Vec<Values> {
        vec![self]
    }
}

impl IntoRows for Vec<Values> {
    fn into_rows(self) -> Vec<Values> {
        self
    }
}

impl<const N: usize> IntoRows for [Values; N] {
    fn into_rows(self) -> Vec<Values> {
        self.into()
    }
}

#[doc(hidden)]
pub trait InsertInput<'a> {
    type Output;
    fn batch(self) -> UpsertRows<'a>;
    fn result(count: u64) -> Self::Output;
}

impl<'a, R: IntoRows> InsertInput<'a> for R {
    type Output = u64;
    fn batch(self) -> UpsertRows<'a> {
        UpsertRows::Values(self.into_rows())
    }
    fn result(count: u64) -> u64 {
        count
    }
}

macro_rules! record_input {
    ($rows:ty $(, $parameter:tt)*) => {
        impl<'a, $($parameter)*> InsertInput<'a> for &'a $rows {
            type Output = bool;
            fn batch(self) -> UpsertRows<'a> {
                UpsertRows::Records(self)
            }
            fn result(count: u64) -> bool {
                count != 0
            }
        }
    };
}

record_input!([Record]);
record_input!(Vec<Record>);
record_input!([Record; N], const, N, :, usize);

impl Builder<'_> {
    // 在调用时捕获查询和事务层级，延迟执行不能退回连接池。
    #[track_caller]
    fn write_snapshot<T: Send + 'static>(
        &self,
        operation: impl for<'a> FnOnce(Builder<'a>) -> DatabaseFuture<'a, DatabaseResult<T>>
        + Send
        + 'static,
    ) -> DatabaseFuture<'static, DatabaseResult<T>> {
        let snapshot = self.scalar_snapshot();
        Box::pin(crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            async move {
                let mut view;
                let (mut query, transaction) = snapshot?;
                if let Some((transaction, name)) = transaction {
                    view = transaction;
                    query.executor = Executor::Transaction(&mut view, name);
                }
                operation(query).await
            },
        ))
    }

    /// 将指定插入列中的字节参数按数据库的文本列规则写入。
    #[doc(hidden)]
    pub fn with_binary_text_column(mut self, column: &str) -> Self {
        self.binary_text_column = Some(column.into());
        self
    }

    #[track_caller]
    pub fn insert<'a, R: InsertInput<'a>>(
        &self,
        rows: R,
    ) -> DatabaseFuture<'a, DatabaseResult<R::Output>>
    where
        R::Output: 'a,
    {
        let pending = self.insert_batch(rows.batch(), false);
        let result: fn(u64) -> R::Output = R::result;
        Box::pin(async move { pending.await.map(result) })
    }

    #[track_caller]
    fn insert_batch<'a>(
        &self,
        rows: UpsertRows<'a>,
        ignore: bool,
    ) -> DatabaseFuture<'a, DatabaseResult<u64>> {
        let snapshot = self.scalar_snapshot();
        Box::pin(crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            async move {
                match &rows {
                    UpsertRows::Records([]) => return Ok(u64::from(!ignore)),
                    UpsertRows::Values(values) if values.is_empty() => return Ok(0),
                    _ => {}
                }
                let mut view;
                let (mut query, transaction) = snapshot?;
                if let Some((transaction, name)) = transaction {
                    view = transaction;
                    query.executor = Executor::Transaction(&mut view, name);
                }
                query.prepare_execution()?;
                let (sql, bindings) = rows.compile_insert(&query, ignore)?;
                if !ignore && matches!(rows, UpsertRows::Records(_)) {
                    return query.execute_insert(&sql, &bindings).await.map(u64::from);
                }
                query.affect(&sql, &bindings).await
            },
        ))
    }

    pub(in crate::database) async fn insert_value_rows(
        mut self,
        rows: &[Values],
    ) -> DatabaseResult<bool> {
        let Some(first) = rows.first() else {
            return Ok(true);
        };
        self.prepare_execution()?;
        let (values, bindings) = self.compile_value_rows(rows)?;
        let columns = self.insert_value_columns(first.columns())?;
        let target = self.insert_target(false)?;
        self.execute_insert(&format!("{target} ({columns}) values {values}"), &bindings)
            .await
    }

    fn compile_value_rows(&self, rows: &[Values]) -> DatabaseResult<(String, Vec<Value>)> {
        let first = &rows[0];
        let connection = self.executor.compiler()?;
        let mut bindings = Vec::new();
        let mut values = String::new();
        for (row_index, row) in rows.iter().enumerate() {
            if first.assignments().len() != row.assignments().len() {
                return Err(DatabaseError::InvalidQuery("批量插入的列不一致"));
            }
            if row_index != 0 {
                values.push_str(", ");
            }
            values.push('(');
            for (index, column) in first.columns().enumerate() {
                if index != 0 {
                    values.push_str(", ");
                }
                let (name, operand) = &row.assignments()[index];
                let operand = if name == column {
                    operand
                } else {
                    row.get(column)
                        .ok_or(DatabaseError::InvalidQuery("批量插入的列不一致"))?
                };
                operand.compile(connection, None, &mut values, &mut bindings)?;
            }
            values.push(')');
        }
        Ok((values, bindings))
    }

    /// 插入包含绑定值或 SQL 表达式的记录。
    #[track_caller]
    pub fn insert_values(self, rows: &[Values]) -> impl Future<Output = DatabaseResult<bool>> {
        crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            self.insert_value_rows(rows),
        )
    }

    async fn execute_insert(&mut self, sql: &str, bindings: &[Value]) -> DatabaseResult<bool> {
        match &mut self.executor {
            Executor::Connection(connection) => connection.insert(sql, bindings).await,
            Executor::Transaction(transaction, _) => transaction.insert(sql, bindings).await,
            Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery")),
            Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
        }
    }

    pub(in crate::database) async fn insert_count(
        mut self,
        rows: &[Record],
    ) -> DatabaseResult<u64> {
        if rows.is_empty() {
            return Ok(0);
        }
        self.prepare_execution()?;
        let (sql, bindings) = self.compile_insert(rows, false)?;
        self.affect(&sql, &bindings).await
    }

    #[track_caller]
    pub fn insert_or_ignore<'a>(
        &self,
        rows: impl InsertInput<'a>,
    ) -> DatabaseFuture<'a, DatabaseResult<u64>> {
        self.insert_batch(rows.batch(), true)
    }

    query_callers! {
    pub async fn insert_or_ignore_returning(
        mut self,
        rows: &[Record],
        returning: &[&str],
        unique_by: Option<&[&str]>,
    ) -> DatabaseResult<Vec<Row>> {
        if rows.is_empty() {
            return Ok(Vec::new());
        }
        if returning.is_empty() || unique_by.is_some_and(<[_]>::is_empty) {
            return Err(DatabaseError::InvalidQuery("insert returning columns"));
        }
        self.executor.bind()?;
        if self.grammar()?.is_mysql() || self.grammar()?.is_sql_server() {
            return Err(DatabaseError::UnsupportedOperation(
                "insert or ignore returning",
            ));
        }
        self.prepare_execution()?;
        let (mut sql, bindings) = self.compile_insert(rows, false)?;
        sql.push_str(" on conflict");
        if let Some(columns) = unique_by {
            sql.push_str(" (");
            sql.push_str(&self.write_columns(columns.iter().copied())?);
            sql.push(')');
        }
        let projection = returning
            .iter()
            .map(|column| self.grammar()?.projection(column))
            .collect::<DatabaseResult<Vec<_>>>()?;
        sql.push_str(" do nothing returning ");
        sql.push_str(&projection.join(", "));
        self.run_insert_returning(&sql, &bindings).await
    }
    }

    pub(in crate::database) async fn insert_returning_row(
        mut self,
        values: Record,
        columns: &[&str],
    ) -> DatabaseResult<Row> {
        self.prepare_execution()?;
        let (mut sql, bindings) = self.compile_insert(&[values], false)?;
        sql.push_str(" returning ");
        sql.push_str(&self.write_columns(columns.iter().copied())?);
        self.run_insert_returning(&sql, &bindings)
            .await?
            .into_iter()
            .next()
            .ok_or(DatabaseError::RecordNotFound)
    }

    async fn run_insert_returning(
        &mut self,
        sql: &str,
        bindings: &[Value],
    ) -> DatabaseResult<Vec<Row>> {
        match &mut self.executor {
            Executor::Connection(connection) => connection.insert_returning(sql, bindings).await,
            Executor::Transaction(transaction, _) => {
                transaction.insert_returning(sql, bindings).await
            }
            Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery")),
            Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
        }
    }

    #[track_caller]
    pub fn insert_get_id(
        &self,
        row: Values,
        column: &str,
    ) -> DatabaseFuture<'static, DatabaseResult<i64>> {
        let column = column.to_owned();
        self.write_snapshot(move |mut query| {
            Box::pin(async move {
                use crate::database::typed_query::{Source, TransactionHandle};
                query.prepare_execution()?;
                let (mut sql, bindings) =
                    UpsertRows::Values(vec![row]).compile_insert(&query, false)?;
                let grammar = query.grammar()?;
                if grammar.is_sql_server() {
                    sql.push_str("; select cast(scope_identity() as bigint)");
                    return match query.execute_insert_id(&sql, &bindings).await? {
                        Value::Integer(id) => Ok(id),
                        _ => Err(DatabaseError::InvalidScalar),
                    };
                }
                if !grammar.is_mysql() && !grammar.is_mariadb() {
                    sql.push_str(" returning ");
                    sql.push_str(&grammar.quote(&column)?);
                }
                let source = match query.executor {
                    Executor::Connection(connection) => Source::Connection(connection),
                    Executor::Transaction(tx, _) => {
                        Source::Transaction(TransactionHandle::Borrowed(tx))
                    }
                    _ => return Err(DatabaseError::InvalidQuery("插入查询需要可执行的连接")),
                };
                crate::database::Query::from_compiled_select(source, sql, bindings)
                    .use_write_connection()
                    .insert_returning_id()
                    .await?
                    .ok_or(DatabaseError::InvalidQuery("插入未返回主键"))
            })
        })
    }

    #[track_caller]
    pub fn insert_get_id_untyped(
        self,
        values: Record,
    ) -> impl Future<Output = DatabaseResult<Value>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.insert_get_id_for(values, "id").await
        })
    }

    query_callers! {
    /// Uses a named PostgreSQL return column or the driver's native generated ID.
    pub async fn insert_get_id_for(mut self, values: Record, key: &str) -> DatabaseResult<Value> {
        self.prepare_execution()?;
        let (mut sql, bindings) = self.compile_insert(&[values], false)?;
        let grammar = self.grammar()?;
        let mysql = grammar.is_mysql() || grammar.is_mariadb();
        if grammar.is_postgres() {
            sql.push_str(" returning ");
            sql.push_str(&grammar.column(key)?);
        } else if grammar.is_sql_server() {
            sql.push_str("; select cast(scope_identity() as bigint)");
        }
        let id = self.execute_insert_id(&sql, &bindings).await?;
        Ok(match id {
            Value::Unsigned(id) if mysql => {
                i64::try_from(id).map_or(Value::Unsigned(id), Value::Integer)
            }
            id => id,
        })
    }
    }

    async fn execute_insert_id(&mut self, sql: &str, bindings: &[Value]) -> DatabaseResult<Value> {
        match &mut self.executor {
            Executor::Connection(connection) => connection.insert_get_id(sql, bindings).await,
            Executor::Transaction(transaction, _) => transaction.insert_get_id(sql, bindings).await,
            Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery")),
            Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
        }
    }

    /// 在目标连接上执行 INSERT ... SELECT，空列清单按表的列顺序插入。
    #[track_caller]
    pub fn insert_using(
        &self,
        columns: impl IntoIterator<Item = impl Into<super::Column>>,
        source: impl super::IntoDerivedSource,
    ) -> DatabaseFuture<'static, DatabaseResult<u64>> {
        let columns = columns.into_iter().map(Into::into).collect::<Vec<_>>();
        let source = source.into_derived_source(String::new());
        self.write_snapshot(move |mut query| {
            Box::pin(async move {
                query.prepare_execution()?;
                let mut sql = query.insert_target(false)?;
                if !columns.is_empty() {
                    sql.push_str(" (");
                    for (index, column) in columns.iter().enumerate() {
                        let super::Column::Identifier(name) = column else {
                            return Err(DatabaseError::InvalidQuery(
                                "insert_using 目标列必须是列名",
                            ));
                        };
                        if name.contains("->") || table_alias(name).is_some() {
                            return Err(DatabaseError::InvalidQuery(
                                "insert_using 不接受 JSON 路径或别名",
                            ));
                        }
                        if index != 0 {
                            sql.push_str(", ");
                        }
                        let name = name.rsplit('.').next().unwrap_or(name);
                        if name == "*" {
                            return Err(DatabaseError::InvalidQuery(
                                "insert_using 目标列不能是通配符",
                            ));
                        }
                        Grammar::validate_identifier(name)?;
                        sql.push_str(&query.grammar()?.quote(name)?);
                    }
                    sql.push(')');
                }
                let select = match source.0 {
                    super::SourceKind::Query(select, _) => select,
                    super::SourceKind::Failed(error) => return Err(DatabaseError::Subquery(error)),
                    _ => return Err(DatabaseError::InvalidQuery("insert_using 需要来源查询")),
                };
                let (statement, bindings) = select.compile(query.executor.compiler()?)?;
                sql.push(' ');
                sql.push_str(&statement);
                query.affect(&sql, &bindings).await
            })
        })
    }

    query_callers! {
    pub async fn insert_using_mut(
        self,
        columns: &[&str],
        source: &mut Builder<'_>,
    ) -> DatabaseResult<u64> {
        self.insert_using_with_ignore(columns, source, false).await
    }

    pub async fn insert_or_ignore_using(
        self,
        columns: &[&str],
        source: &mut Builder<'_>,
    ) -> DatabaseResult<u64> {
        self.insert_using_with_ignore(columns, source, true).await
    }
    }

    async fn insert_using_with_ignore(
        mut self,
        columns: &[&str],
        source: &mut Builder<'_>,
        ignore: bool,
    ) -> DatabaseResult<u64> {
        self.prepare_execution()?;
        let mut sql = self.insert_target(ignore)?;
        let source = self.subquery_expression(source)?;
        if !columns.is_empty() && columns != ["*"] {
            let columns = self.write_columns(columns.iter().copied())?;
            sql.push_str(&format!(" ({columns})"));
        }
        sql.push(' ');
        sql.push_str(&source.sql);
        if ignore && self.grammar()?.is_postgres() {
            sql.push_str(" on conflict do nothing");
        }
        self.affect(&sql, &source.bindings).await
    }

    /// 从写库检查匹配行，再更新全部匹配行或插入合并后的值。原子写入请用 upsert。
    #[track_caller]
    pub fn update_or_insert(
        &self,
        mut attributes: Values,
        values: Values,
    ) -> DatabaseFuture<'static, DatabaseResult<()>> {
        self.write_snapshot(move |mut query| {
            Box::pin(async move {
                for (name, operand) in attributes.assignments() {
                    query = query.filter(col(name.as_str()).eq(operand.clone()));
                }
                query.use_write = true;
                if !query.exists_query().await? {
                    attributes.extend(values);
                    query.insert(attributes).await?;
                } else if !values.is_empty() {
                    query
                        .update_statement(values, Record::new(), "+", true)
                        .await?;
                }
                Ok(())
            })
        })
    }

    query_callers! {
    pub async fn update_or_insert_untyped(
        self,
        attributes: Record,
        values: Record,
    ) -> DatabaseResult<bool> {
        self.update_or_insert_with(attributes, |_| values).await
    }

    pub async fn update_or_insert_with(
        mut self,
        mut attributes: Record,
        values: impl FnOnce(bool) -> Record,
    ) -> DatabaseResult<bool> {
        for (column, value) in &attributes {
            self.predicates.compare(false, column, "=", value.clone());
        }
        self.use_write = true;
        let exists = self.exists_query().await?;
        let values = values(exists);
        if !exists {
            attributes.extend(values);
            return self.insert(&[attributes]).await;
        }
        if values.is_empty() {
            return Ok(true);
        }
        self.limit(1).update(values).await.map(|count| count > 0)
    }
    }

    pub(in crate::database) fn write_table_reference(&self) -> DatabaseResult<&str> {
        self.source.table_name().map(table_reference)
    }

    #[track_caller]
    pub fn update(
        &self,
        values: impl Into<UpdateAssignments>,
    ) -> DatabaseFuture<'static, DatabaseResult<u64>> {
        let (values, ordered) = match values.into() {
            UpdateAssignments::Record(record) => (record.into(), false),
            UpdateAssignments::Ordered(values) => (values, true),
        };
        self.write_snapshot(move |query| {
            Box::pin(query.update_statement(values, Record::new(), "+", ordered))
        })
    }

    /// 更新绑定值、计算表达式和 JSON 路径，保持赋值顺序。
    #[track_caller]
    pub fn update_values(
        self,
        values: impl Into<Values>,
    ) -> impl Future<Output = DatabaseResult<u64>> + Send {
        let values = values.into();
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            if values.is_empty() {
                return Ok(0);
            }
            self.update_statement(values, Record::new(), "+", true)
                .await
        })
    }

    query_callers! {
    /// Updates column values using bound data, expressions, or scalar subqueries.
    pub async fn update_with(
        mut self,
        values: BTreeMap<String, UpdateValue<'_, '_>>,
    ) -> DatabaseResult<u64> {
        self.executor.bind()?;
        let values = values
            .into_iter()
            .map(|(column, value)| {
                let value = match value {
                    UpdateValue::Operand(value) => value,
                    UpdateValue::Subquery(query) => {
                        ValueOperand::Expression(self.subquery_expression(query)?.parenthesized())
                    }
                };
                Ok((column, value))
            })
            .collect::<DatabaseResult<BTreeMap<_, _>>>()?;
        self.update_statement(values.into(), Record::new(), "+", false)
            .await
    }

    /// Updates a PostgreSQL target using joined sources in the FROM clause.
    pub async fn update_from<V: Into<ValueOperand>>(
        mut self,
        values: BTreeMap<String, V>,
    ) -> DatabaseResult<u64> {
        self.executor.bind()?;
        if !self.grammar()?.is_postgres() {
            return Err(DatabaseError::UnsupportedOperation("updateFrom"));
        }
        self.prepare_execution()?;
        let target = self.source.table_name()?;
        let table = self.grammar()?.table(target)?;
        let qualifier = self.grammar()?.table(table_reference(target))?;
        let (assignments, mut bindings) = json::compile_assignments(
            self.executor.compiler()?,
            self.source_qualifier(),
            values.into(),
            Some(&qualifier),
            false,
        )?;
        if assignments.is_empty() {
            return Err(DatabaseError::InvalidQuery("update assignments"));
        }
        let mut sql = format!("update {table} set {}", assignments.join(", "));
        let assignments_end = bindings.len();
        let mut source_lengths = Vec::new();
        for (index, join) in self.joins.iter().enumerate() {
            sql.push_str(if index == 0 { " from " } else { ", " });
            let start = bindings.len();
            sql.push_str(
                &join
                    .source
                    .compile(self.executor.compiler()?, None, &mut bindings)?,
            );
            source_lengths.push(bindings.len() - start);
        }
        let sources_end = bindings.len();
        self.compile_predicates(&mut sql, &mut bindings)?;
        let where_end = bindings.len();
        let mut clause_lengths = Vec::new();
        let mut has_predicates = !self.predicates.is_empty();
        for join in &self.joins {
            if join.clause.0.is_empty() {
                clause_lengths.push(0);
                continue;
            }
            let start = bindings.len();
            if !has_predicates {
                sql.push_str(" where ");
            }
            join.clause.0.compile_continued(
                self.executor.compiler()?,
                self.source_qualifier(),
                &mut sql,
                &mut bindings,
                has_predicates,
            )?;
            clause_lengths.push(bindings.len() - start);
            has_predicates = true;
        }
        if self
            .binding_changes
            .as_ref()
            .is_some_and(|changes| changes[2].is_some())
        {
            // UPDATE FROM把来源放在WHERE前、连接条件放在WHERE后，按SQL位置分配join类别。
            let mut changed = self.natural_bindings(2)?;
            self.change_bindings(2, &mut changed, 0);
            let mut changed = changed.into_iter();
            let mut sources = Vec::new();
            let mut clauses = Vec::new();
            for (source, clause) in source_lengths.into_iter().zip(clause_lengths) {
                sources.extend(changed.by_ref().take(source));
                clauses.extend(changed.by_ref().take(clause));
            }
            clauses.extend(changed);
            let wheres = bindings[sources_end..where_end].to_vec();
            bindings.truncate(assignments_end);
            bindings.extend(sources);
            bindings.extend(wheres);
            bindings.extend(clauses);
        }
        self.affect(&sql, &bindings).await
    }
    }

    #[track_caller]
    pub fn increment(
        &self,
        column: &str,
        amount: impl crate::database::query::IntoExpr,
    ) -> DatabaseFuture<'static, DatabaseResult<u64>> {
        self.update(Values::new().set(column, col(column) + amount))
    }

    #[track_caller]
    pub fn increment_with(
        self,
        column: &str,
        amount: impl Into<Value>,
        extra: Record,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.increment_each(Record::from([(column.into(), amount.into())]), extra)
                .await
        })
    }

    #[track_caller]
    pub fn decrement(
        &self,
        column: &str,
        amount: impl crate::database::query::IntoExpr,
    ) -> DatabaseFuture<'static, DatabaseResult<u64>> {
        self.update(Values::new().set(column, col(column) - amount))
    }

    #[track_caller]
    pub fn decrement_with(
        self,
        column: &str,
        amount: impl Into<Value>,
        extra: Record,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.decrement_each(Record::from([(column.into(), amount.into())]), extra)
                .await
        })
    }

    query_callers! {
    pub async fn increment_each(self, columns: Record, extra: Record) -> DatabaseResult<u64> {
        self.update_statement(extra.into(), columns, "+", false)
            .await
    }

    pub async fn decrement_each(self, columns: Record, extra: Record) -> DatabaseResult<u64> {
        self.update_statement(extra.into(), columns, "-", false)
            .await
    }
    }

    async fn update_statement(
        mut self,
        mut values: Values,
        arithmetic: Record,
        operator: &str,
        ordered: bool,
    ) -> DatabaseResult<u64> {
        self.prepare_execution()?;
        self.validate_write_query()?;
        let table = self.source.table_name()?;
        let mut sql = format!("update {}", self.grammar()?.table(table)?);
        let mut bindings = Vec::new();
        if self.grammar()?.is_mysql() {
            self.compile_joins(&mut sql, &mut bindings)?;
        }
        let mut assignments = Vec::new();
        for (column, value) in arithmetic {
            if !matches!(
                &value,
                Value::Integer(_) | Value::Unsigned(_) | Value::Real(_)
            ) {
                return Err(DatabaseError::InvalidQuery("increment amount"));
            }
            let qualified =
                (!column.contains('.')).then(|| format!("{}.{column}", table_reference(table)));
            values
                .0
                .retain(|(name, _)| name != &column && qualified.as_ref() != Some(name));
            let target = if self.grammar()?.is_sql_server() && column.contains('.') {
                Some(json::write_column(self.grammar()?, &column)?)
            } else {
                None
            };
            let source = self.grammar()?.column(&column)?;
            let target = target.as_deref().unwrap_or(&source);
            assignments.push(format!("{target} = {source} {operator} ?"));
            bindings.push(value);
        }
        let (columns, parameters) = json::compile_assignments(
            self.executor.compiler()?,
            self.source_qualifier(),
            values,
            None,
            ordered,
        )?;
        assignments.extend(columns);
        bindings.extend(parameters);
        if assignments.is_empty() {
            return Err(DatabaseError::InvalidQuery("update assignments"));
        }
        let assignments = assignments.join(", ");
        if self.grammar()?.is_sql_server() {
            let sql = self.compile_sql_server_write(table, Some(&assignments), &mut bindings)?;
            return self.affect(&sql, &bindings).await;
        }
        sql.push_str(" set ");
        sql.push_str(&assignments);
        self.compile_write_tail(table, &mut sql, &mut bindings)?;
        self.affect(&sql, &bindings).await
    }

    /// 将模型查询中的筛选和分页转为主键子查询，写入仅以模型表为目标。
    pub(in crate::database) fn model_update_target(
        mut self,
        primary_key: &str,
    ) -> DatabaseResult<Self> {
        self.prepare_execution()?;
        self.validate_write_clauses()?;
        let table = self.source.table_name()?.to_owned();
        if self.joins.is_empty()
            && self.orders.is_empty()
            && self.limit.is_none()
            && self.offset.is_none()
            && !self.predicates.has_subquery()
        {
            return Ok(self);
        }

        let primary_key = format!("{}.{primary_key}", table_reference(&table));
        let target = self.for_table(&table);
        let wrapped = self.subquery("");
        if self.grammar()?.is_sql_server()
            && !self.orders.is_empty()
            && self.limit.is_none()
            && self.offset.is_none()
        {
            self.offset = Some(0);
        }
        let mut selected = self.select([col(&primary_key).alias("selected_model_key")]);
        // 派生表阻止 MySQL 在写入时直接从目标表取键，去重位于分页之外。
        let mut keys = wrapped
            .from_sub(&mut selected, "selected_model_rows")?
            .select(["selected_model_key"])
            .distinct();
        target.where_in_sub(&primary_key, &mut keys)
    }

    pub(in crate::database) async fn delete_pruning_batch(
        &self,
        chunk: u64,
    ) -> DatabaseResult<u64> {
        let Executor::Connection(connection) = &self.executor else {
            return Err(DatabaseError::InvalidQuery("批量清理需要独立的数据库连接"));
        };
        let mut query = self.snapshot();
        query.executor = Executor::Connection(connection.clone());
        if query.limit.is_none_or(|limit| limit == 0) {
            query = query.limit(chunk);
        }
        query.prepare_execution()?;
        if query.limit.is_none_or(|limit| limit == 0) {
            return Err(DatabaseError::InvalidQuery("批量清理须设置正数删除上限"));
        }
        if query.grammar()?.is_sql_server()
            && (!query.joins.is_empty() || query.offset.unwrap_or_default() > 0)
        {
            return Err(DatabaseError::UnsupportedOperation(
                "SQL Server 批量清理的连接查询或偏移",
            ));
        }
        query.delete().await
    }

    #[track_caller]
    pub fn delete(&self) -> DatabaseFuture<'static, DatabaseResult<u64>> {
        self.write_snapshot(|query| Box::pin(query.delete_rows()))
    }

    #[track_caller]
    fn delete_rows(mut self) -> impl Future<Output = DatabaseResult<u64>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.prepare_execution()?;
            self.validate_write_query()?;
            let table = self.source.table_name()?;
            let mut bindings = Vec::new();
            if self.grammar()?.is_sql_server() {
                let sql = self.compile_sql_server_write(table, None, &mut bindings)?;
                return self.affect(&sql, &bindings).await;
            }
            let target = self.grammar()?.table(table)?;
            let mut sql = if self.grammar()?.is_mysql() && !self.joins.is_empty() {
                let alias = self.grammar()?.table(table_reference(table))?;
                let mut sql = format!("delete {alias} from {target}");
                self.compile_joins(&mut sql, &mut bindings)?;
                sql
            } else {
                format!("delete from {target}")
            };
            self.compile_write_tail(table, &mut sql, &mut bindings)?;
            self.affect(&sql, &bindings).await
        })
    }

    /// 清空整张表。带筛选、联结、分组、排序或分页的查询返回错误。
    #[track_caller]
    pub fn truncate(&self) -> DatabaseFuture<'static, DatabaseResult<()>> {
        self.write_snapshot(|query| Box::pin(query.truncate_table()))
    }

    #[track_caller]
    fn truncate_table(mut self) -> impl Future<Output = DatabaseResult<()>> {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            self.prepare_execution()?;
            if !self.predicates.is_empty()
                || !self.joins.is_empty()
                || !self.groups.is_empty()
                || !self.havings.is_empty()
                || !self.orders.is_empty()
                || self.limit.is_some()
                || self.offset.is_some()
                || self.group_limit.is_some()
                || !self.unions.is_empty()
            {
                return Err(DatabaseError::InvalidQuery(
                    "truncate 只能清空整张表，请用 delete 删除查询匹配的行",
                ));
            }
            let table = self.write_base_table()?;
            let grammar = self.grammar()?;
            let target = grammar.table(table)?;
            if grammar.is_sql_server() && table_alias(self.source.table_name()?).is_some() {
                return Err(DatabaseError::InvalidQuery("truncate table alias"));
            }
            let native_sql = if grammar.is_postgres() {
                Some(grammar.postgres_truncate(&target))
            } else if grammar.is_mysql() || grammar.is_sql_server() {
                Some(format!("truncate table {target}"))
            } else {
                None
            };
            if let Some(sql) = native_sql {
                let mysql = self.grammar()?.is_mysql();
                return match &mut self.executor {
                    Executor::Connection(connection) => {
                        connection.statement(&sql, &[]).await.map(|_| ())
                    }
                    Executor::Transaction(..) if mysql => Err(DatabaseError::InvalidQuery(
                        "MySQL truncate implicitly commits",
                    )),
                    Executor::Transaction(transaction, _) => {
                        transaction.statement(&sql, &[]).await.map(|_| ())
                    }
                    Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery")),
                    Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
                };
            }

            let (schema, name) = table
                .rsplit_once('.')
                .map_or((None, table), |(schema, name)| {
                    (Some(schema.to_owned()), name)
                });
            let query = Arc::new(SqliteTruncate {
                grammar: self.grammar()?.clone(),
                schema,
                name: format!("{}{name}", self.grammar()?.table_prefix()),
            });
            match &mut self.executor {
                Executor::Connection(connection) => {
                    connection
                        .transaction_boxed(
                            |transaction| Box::pin(truncate_sqlite(transaction, query.clone())),
                            1,
                        )
                        .await
                }
                Executor::Transaction(transaction, _) => {
                    transaction
                        .transaction(|transaction| Box::pin(truncate_sqlite(transaction, query)))
                        .await
                }
                Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery")),
                Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
            }
        })
    }

    fn validate_write_clauses(&self) -> DatabaseResult<()> {
        if self.group_limit.is_some()
            || !self.unions.is_empty()
            || !self.groups.is_empty()
            || !self.havings.is_empty()
            || self.lock.is_some()
        {
            return Err(DatabaseError::InvalidQuery("write query clauses"));
        }
        Ok(())
    }

    fn validate_write_query(&self) -> DatabaseResult<()> {
        self.validate_write_clauses()?;
        if self.grammar()?.is_mysql()
            && (self.offset.is_some()
                || (!self.joins.is_empty() && (self.limit.is_some() || !self.orders.is_empty())))
        {
            return Err(DatabaseError::InvalidQuery("MySQL write pagination"));
        }
        if !self.grammar()?.is_mysql()
            && !self.grammar()?.is_sql_server()
            && self.offset.is_some()
            && self.limit.is_none()
        {
            return Err(DatabaseError::InvalidQuery(
                "SQLite write offset requires limit",
            ));
        }
        Ok(())
    }

    fn compile_sql_server_write(
        &self,
        table: &str,
        assignments: Option<&str>,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<String> {
        let table_sql = self.grammar()?.table(table)?;
        let top = self.limit.filter(|&limit| {
            limit > 0 && self.offset.unwrap_or_default() == 0 && self.joins.is_empty()
        });
        let ordered_top = top.filter(|_| !self.orders.is_empty());
        let reference = if table_alias(table).is_some() || ordered_top.is_some() {
            Some(self.grammar()?.table(table_reference(table))?)
        } else {
            None
        };
        let from_target = reference.is_some() || !self.joins.is_empty();
        let target = reference.as_deref().unwrap_or(&table_sql);
        let mut sql = match assignments {
            Some(_) => String::from("update "),
            None => String::from("delete "),
        };
        if let Some(limit) = top.filter(|_| ordered_top.is_none()) {
            sql.push_str(&format!("top ({limit}) "));
        }
        if !from_target && assignments.is_none() {
            sql.push_str("from ");
        }
        sql.push_str(target);
        if let Some(assignments) = assignments {
            sql.push_str(" set ");
            sql.push_str(assignments);
        }
        if let Some(limit) = ordered_top {
            sql.push_str(&format!(" from (select top ({limit}) * from {table_sql}"));
            self.compile_predicates(&mut sql, bindings)?;
            self.compile_bound_orders(&mut sql, bindings)?;
            sql.push_str(") as ");
            sql.push_str(target);
        } else {
            if from_target {
                sql.push_str(" from ");
                sql.push_str(&table_sql);
                self.compile_joins(&mut sql, bindings)?;
            }
            self.compile_predicates(&mut sql, bindings)?;
        }
        Ok(sql)
    }

    fn compile_write_tail(
        &self,
        table: &str,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        if !self.grammar()?.is_mysql() && (!self.joins.is_empty() || self.limit.is_some()) {
            let reference = table_reference(table);
            let reference = self.grammar()?.table(reference)?;
            let qualified_table = self.grammar()?.table(table)?;
            if self.grammar()?.is_postgres() {
                // 同一个 CTID 在不同分区中可能出现，写入必须同时匹配物理表。
                sql.push_str(&format!(
                    " where (\"tableoid\", \"ctid\") in (select {reference}.\"tableoid\", {reference}.\"ctid\" from {qualified_table}"
                ));
            } else {
                sql.push_str(&format!(
                    " where \"rowid\" in (select {reference}.\"rowid\" from {qualified_table}"
                ));
            }
            self.compile_table_hints(sql, None)?;
            self.compile_joins(sql, bindings)?;
            self.compile_predicates(sql, bindings)?;
            self.compile_bound_orders(sql, bindings)?;
            Grammar::pagination(sql, self.limit, self.offset);
            sql.push(')');
        } else {
            self.compile_predicates(sql, bindings)?;
            if self.grammar()?.is_mysql() && self.joins.is_empty() {
                self.compile_bound_orders(sql, bindings)?;
                Grammar::pagination(sql, self.limit, None);
            }
        }
        Ok(())
    }

    fn compile_insert(
        &self,
        rows: &[Record],
        ignore: bool,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        let first = &rows[0];
        let sql = self.insert_target(ignore)?;
        let conflict = if ignore && self.grammar()?.is_postgres() {
            " on conflict do nothing"
        } else {
            ""
        };
        if first.is_empty() && rows.len() == 1 {
            let default = if self.grammar()?.is_mysql() {
                " () values ()"
            } else {
                " default values"
            };
            return Ok((format!("{sql}{default}{conflict}"), Vec::new()));
        }
        let driver = self.executor.compiler()?.get_driver_name();
        let binary_text = self.binary_text_column.as_deref().and_then(|column| {
            let expression = match driver {
                "sqlite" => "cast(? as text)",
                "pgsql" => "convert_from(?, 'UTF8')",
                _ => return None,
            };
            Some((column, expression))
        });
        let (values, bindings) = value_parameters(rows, binary_text)?;
        let columns = self.write_columns(first.keys().map(String::as_str))?;
        Ok((
            format!("{sql} ({columns}) values {values}{conflict}"),
            bindings,
        ))
    }

    fn write_base_table(&self) -> DatabaseResult<&str> {
        let table = self.source.table_name()?;
        match table_alias(table) {
            Some(alias) => {
                Grammar::validate_identifier(alias)?;
                Ok(&table[..table.len() - alias.len() - 4])
            }
            None => Ok(table),
        }
    }

    fn insert_target(&self, ignore: bool) -> DatabaseResult<String> {
        let verb = if !ignore || self.grammar()?.is_postgres() {
            "insert into"
        } else if self.grammar()?.is_mysql() {
            "insert ignore into"
        } else if self.grammar()?.is_sql_server() {
            return Err(DatabaseError::UnsupportedOperation("insert or ignore"));
        } else {
            "insert or ignore into"
        };
        Ok(format!(
            "{verb} {}",
            self.grammar()?.table(self.write_base_table()?)?
        ))
    }

    fn write_columns<'a>(
        &self,
        columns: impl IntoIterator<Item = &'a str>,
    ) -> DatabaseResult<String> {
        columns
            .into_iter()
            .map(|column| self.grammar()?.column(column))
            .collect::<DatabaseResult<Vec<_>>>()
            .map(|columns| columns.join(", "))
    }

    fn insert_value_columns<'a>(
        &self,
        columns: impl IntoIterator<Item = &'a str>,
    ) -> DatabaseResult<String> {
        let grammar = self.grammar()?;
        columns
            .into_iter()
            .map(|column| grammar.quote(insert_column_name(column)?))
            .collect::<DatabaseResult<Vec<_>>>()
            .map(|columns| columns.join(", "))
    }

    async fn affect(&mut self, sql: &str, bindings: &[Value]) -> DatabaseResult<u64> {
        match &mut self.executor {
            Executor::Connection(connection) => connection.affecting_statement(sql, bindings).await,
            Executor::Transaction(transaction, _) => {
                transaction.affecting_statement(sql, bindings).await
            }
            Executor::Detached(..) => Err(DatabaseError::InvalidQuery("detached subquery")),
            Executor::Deferred(_) => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
        }
    }
}

fn insert_column_name(column: &str) -> DatabaseResult<&str> {
    let name = column.rsplit('.').next().unwrap_or(column);
    if name == "*" || column.contains("->") {
        return Err(DatabaseError::InvalidQuery("插入目标必须是单个列名"));
    }
    Ok(name)
}

fn value_parameters(
    rows: &[Record],
    binary_text: Option<(&str, &str)>,
) -> DatabaseResult<(String, Vec<Value>)> {
    let first = &rows[0];
    if first.is_empty() || rows.iter().any(|row| !row.keys().eq(first.keys())) {
        return Err(DatabaseError::InvalidQuery("insert row columns"));
    }
    let values = if let Some((column, expression)) = binary_text.filter(|(column, _)| {
        rows.iter()
            .any(|row| matches!(row.get(*column), Some(Value::Bytes(_))))
    }) {
        rows.iter()
            .map(|row| {
                let placeholders = row.iter().map(|(name, value)| {
                    if name == column && matches!(value, Value::Bytes(_)) {
                        expression
                    } else {
                        "?"
                    }
                });
                format!("({})", placeholders.collect::<Vec<_>>().join(", "))
            })
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        let placeholders = format!("({})", vec!["?"; first.len()].join(", "));
        vec![placeholders.as_str(); rows.len()].join(", ")
    };
    let bindings = rows.iter().flat_map(|row| row.values().cloned()).collect();
    Ok((values, bindings))
}

struct SqliteTruncate {
    grammar: Grammar,
    schema: Option<String>,
    name: String,
}

async fn truncate_sqlite(
    transaction: &mut Transaction,
    query: Arc<SqliteTruncate>,
) -> DatabaseResult<()> {
    let resolved;
    let schema = if let Some(schema) = &query.schema {
        schema.as_str()
    } else {
        resolved = transaction
            .scalar(
                "select t.schema from pragma_table_list as t join pragma_database_list as d on d.name = t.schema                  where t.name = ? collate nocase order by case d.name when 'temp' then -1 else d.seq end limit 1",
                &[query.name.as_str().into()],
            )
            .await?;
        match &resolved {
            Value::Text(schema) => schema,
            _ => "main",
        }
    };
    let schema = query.grammar.quote(schema)?;
    let name = query.grammar.quote(&query.name)?;
    transaction
        .delete(&format!("delete from {schema}.{name}"), &[])
        .await?;
    let exists = transaction
        .select_one(
            &format!("select 1 from {schema}.sqlite_schema where name = 'sqlite_sequence'"),
            &[],
        )
        .await?
        .is_some();
    if exists {
        transaction
            .delete(
                &format!("delete from {schema}.sqlite_sequence where name = ? collate nocase"),
                &[query.name.as_str().into()],
            )
            .await?;
    }
    Ok(())
}

fn table_reference(table: &str) -> &str {
    table_alias(table).unwrap_or_else(|| table.rsplit('.').next().expect("at least one segment"))
}

pub(super) fn table_alias(table: &str) -> Option<&str> {
    table
        .as_bytes()
        .windows(4)
        .position(|part| part.eq_ignore_ascii_case(b" as "))
        .map(|index| &table[index + 4..])
}
