use std::fmt::Write as _;

use crate::database::{DatabaseError, DatabaseResult, Value};

use super::{
    Builder, IntoRows, Record, ValueOperand, Values, insert_column_name, value_parameters,
};
use crate::database::query::{Column, UpsertUpdate, excluded};

const CONFLICT_COLUMNS: DatabaseError = DatabaseError::InvalidQuery("upsert conflict columns");
const UPDATE_COLUMNS: DatabaseError = DatabaseError::InvalidQuery("upsert update columns");

/// 冲突时要复制的列名或要执行的赋值。
pub trait IntoUpdates {
    fn into_updates(self) -> Values;
}

impl IntoUpdates for Values {
    fn into_updates(self) -> Values {
        self
    }
}

impl<I: IntoIterator<Item: AsRef<str>>> IntoUpdates for I {
    fn into_updates(self) -> Values {
        self.into_iter().fold(Values::new(), |updates, column| {
            let column = column.as_ref();
            updates.set(column, excluded(column))
        })
    }
}

/// 将待插入的行与匹配的冲突列、更新参数类型关联起来。
///
/// 借用的 `Record` 切片接受既有的 `Option<&[&str]>`，`Values` 行接受列名列表或赋值。
pub trait IntoUpsertRows<'a, K, U> {
    type ConflictColumns: IntoIterator<Item: Into<Column>>;
    type Updates;

    #[doc(hidden)]
    fn into_upsert_rows(self) -> UpsertRows<'a>;

    #[doc(hidden)]
    fn into_upsert_updates(updates: Self::Updates) -> Option<Values>;
}

#[doc(hidden)]
pub enum UpsertRows<'a> {
    Records(&'a [Record]),
    Values(Vec<Values>),
}

impl<'a, R: AsRef<[Record]> + ?Sized> IntoUpsertRows<'a, (), ()> for &'a R {
    type ConflictColumns = &'a [&'a str];
    type Updates = Option<&'a [&'a str]>;

    fn into_upsert_rows(self) -> UpsertRows<'a> {
        UpsertRows::Records(self.as_ref())
    }

    fn into_upsert_updates(updates: Self::Updates) -> Option<Values> {
        updates.map(|columns| copy_incoming(columns.iter().copied()))
    }
}

// 用单元素元组区分类型化行和旧 Record 切片的 () 标记。
impl<'a, R, K, U> IntoUpsertRows<'a, (K,), U> for R
where
    R: IntoRows,
    K: IntoIterator<Item: Into<Column>>,
    U: IntoUpdates,
{
    type ConflictColumns = K;
    type Updates = U;

    fn into_upsert_rows(self) -> UpsertRows<'a> {
        UpsertRows::Values(self.into_rows())
    }

    fn into_upsert_updates(updates: Self::Updates) -> Option<Values> {
        Some(updates.into_updates())
    }
}

impl UpsertRows<'_> {
    fn columns(&self) -> Option<Vec<&str>> {
        match self {
            Self::Records(rows) => rows
                .first()
                .map(|row| row.keys().map(String::as_str).collect()),
            Self::Values(rows) => rows.first().map(|row| row.columns().collect()),
        }
    }

    pub(super) fn compile_insert(
        &self,
        query: &Builder<'_>,
        ignore: bool,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        let rows = match self {
            Self::Records(rows) => return query.compile_insert(rows, ignore),
            Self::Values(rows) => rows,
        };
        let target = query.insert_target(ignore)?;
        let suffix = if ignore && query.grammar()?.is_postgres() {
            " on conflict do nothing"
        } else {
            ""
        };
        let columns = query.insert_value_columns(rows[0].columns())?;
        let (values, bindings) = query.compile_value_rows(rows)?;
        if !columns.is_empty() || query.grammar()?.is_mysql() {
            return Ok((
                format!("{target} ({columns}) values {values}{suffix}"),
                bindings,
            ));
        }
        if rows.len() == 1 {
            return Ok((format!("{target} default values{suffix}"), bindings));
        }
        Err(DatabaseError::InvalidQuery("批量插入至少需要一列"))
    }

    fn compile_tuples(&self, query: &Builder<'_>) -> DatabaseResult<(String, Vec<Value>)> {
        match self {
            Self::Records(rows) => value_parameters(rows, None),
            Self::Values(rows) => query.compile_value_rows(rows),
        }
    }
}

impl Builder<'_> {
    /// 插入一行或多行。冲突时复制指定列，或计算 `Values` 中的赋值。
    #[track_caller]
    pub fn upsert<'a, R, K, U>(
        &self,
        rows: R,
        unique_by: R::ConflictColumns,
        updates: R::Updates,
    ) -> crate::database::DatabaseFuture<'a, DatabaseResult<u64>>
    where
        R: IntoUpsertRows<'a, K, U>,
    {
        let rows = rows.into_upsert_rows();
        let keys = unique_by.into_iter().map(Into::into).collect::<Vec<_>>();
        let updates = R::into_upsert_updates(updates);
        let snapshot = self.scalar_snapshot();
        Box::pin(crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            async move {
                let mut view;
                let (mut query, transaction) = snapshot?;
                if let Some((transaction, name)) = transaction {
                    view = transaction;
                    query.executor = super::Executor::Transaction(&mut view, name);
                }
                query.run_upsert(rows, &keys, updates, false).await
            },
        ))
    }

    query_callers! {
    /// 在冲突时执行指定的赋值。
    pub async fn upsert_with(
        self,
        rows: &[Record],
        unique_by: &[&str],
        updates: &[UpsertUpdate<'_>],
    ) -> DatabaseResult<u64> {
        let keys = unique_by
            .iter()
            .map(|key| Column::from(*key))
            .collect::<Vec<_>>();
        let assignments = Values(
            updates
                .iter()
                .map(|update| match update {
                    UpsertUpdate::FromInsert(column) => {
                        ((*column).into(), excluded(*column).into())
                    }
                    UpsertUpdate::Value(column, value) => ((*column).into(), value.clone().into()),
                    UpsertUpdate::Expression(column, expression) => {
                        ((*column).into(), expression.clone().into())
                    }
                })
                .collect(),
        );
        self.run_upsert(UpsertRows::Records(rows), &keys, Some(assignments), false)
            .await
    }
    }

    pub(in crate::database) async fn upsert_declared(
        self,
        rows: &[Record],
        unique_by: &[&str],
        updates: &[&str],
    ) -> DatabaseResult<u64> {
        if updates.is_empty() {
            return Err(DatabaseError::InvalidQuery("批量更新需要指定更新列"));
        }
        let keys = unique_by
            .iter()
            .map(|key| Column::from(*key))
            .collect::<Vec<_>>();
        let assignments = copy_incoming(updates.iter().copied());
        self.run_upsert(UpsertRows::Records(rows), &keys, Some(assignments), true)
            .await
    }

    async fn run_upsert(
        mut self,
        rows: UpsertRows<'_>,
        keys: &[Column],
        updates: Option<Values>,
        use_column_defaults: bool,
    ) -> DatabaseResult<u64> {
        let Some(columns) = rows.columns() else {
            if matches!(rows, UpsertRows::Records(_)) {
                validate_conflict_columns(keys)?;
            }
            return Ok(0);
        };
        validate_conflict_columns(keys)?;
        if let UpsertRows::Records(records) = rows
            && updates.as_ref().is_some_and(Values::is_empty)
        {
            return self.insert(records).await.map(u64::from);
        }
        let mut updates = updates.unwrap_or_else(|| copy_incoming(columns.iter().copied()));
        if updates.is_empty() {
            return Err(UPDATE_COLUMNS);
        }

        self.prepare_execution()?;
        let grammar = self.grammar()?;
        let sql_server = grammar.is_sql_server();
        if matches!(rows, UpsertRows::Records(_)) && (!use_column_defaults || sql_server) {
            for (_, operand) in updates.assignments() {
                if let ValueOperand::Column(column) = operand
                    && column
                        .incoming_name()
                        .is_some_and(|name| !columns.contains(&name))
                {
                    return Err(UPDATE_COLUMNS);
                }
            }
        }
        if sql_server {
            let (sql, bindings) = self.compile_merge(&rows, &columns, keys, &mut updates)?;
            return self.affect(&sql, &bindings).await;
        }

        if let Some(alias) = super::table_alias(self.source.table_name()?) {
            let table = super::table_reference(self.write_base_table()?);
            for (_, operand) in &mut updates.0 {
                operand.map_identifiers(&|name| {
                    if let Some((prefix, column)) = name.rsplit_once('.')
                        && prefix == alias
                    {
                        *name = format!("{table}.{column}");
                    }
                });
            }
        }
        let (mut sql, mut bindings) = rows.compile_insert(&self, false)?;
        if grammar.is_mysql() {
            if let Some(alias) = grammar.upsert_row_alias() {
                write!(sql, " as {}", grammar.quote(alias)?).unwrap();
            }
            sql.push_str(" on duplicate key update ");
        } else {
            sql.push_str(" on conflict (");
            let connection = self.executor.compiler()?;
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    sql.push_str(", ");
                }
                key.compile(connection, None, &mut sql, &mut bindings, false)?;
            }
            sql.push_str(") do update set ");
        }
        if matches!(rows, UpsertRows::Values(_)) {
            let connection = self.executor.compiler()?;
            let table = grammar.table(super::table_reference(self.write_base_table()?))?;
            let (assignments, parameters) =
                super::json::compile_assignments(connection, None, updates, Some(&table), true)?;
            sql.push_str(&assignments.join(", "));
            bindings.extend(parameters);
        } else {
            self.compile_upsert_assignments(&updates, &mut sql, &mut bindings)?;
        }
        self.affect(&sql, &bindings).await
    }

    fn compile_upsert_assignments(
        &self,
        updates: &Values,
        sql: &mut String,
        bindings: &mut Vec<Value>,
    ) -> DatabaseResult<()> {
        let connection = self.executor.compiler()?;
        for (index, (column, operand)) in updates.assignments().iter().enumerate() {
            if index > 0 {
                sql.push_str(", ");
            }
            write!(sql, "{} = ", connection.grammar.column(column)?).unwrap();
            operand.compile(connection, None, sql, bindings)?;
        }
        Ok(())
    }

    fn compile_merge(
        &self,
        rows: &UpsertRows<'_>,
        columns: &[&str],
        keys: &[Column],
        updates: &mut Values,
    ) -> DatabaseResult<(String, Vec<Value>)> {
        if !self.joins.is_empty() {
            return Err(DatabaseError::UnsupportedOperation(
                "SQL Server joined upsert",
            ));
        }
        if columns.is_empty() {
            return Err(DatabaseError::InvalidQuery("insert row columns"));
        }
        let physical_columns;
        let columns = if matches!(rows, UpsertRows::Values(_)) {
            physical_columns = columns
                .iter()
                .map(|column| insert_column_name(column))
                .collect::<DatabaseResult<Vec<_>>>()?;
            physical_columns.as_slice()
        } else {
            columns
        };
        let grammar = self.grammar()?;
        let relation = self.write_base_table()?;
        let table = grammar.table(relation)?;
        let target = match rows {
            UpsertRows::Values(_) => {
                let qualifier = self.source.qualifier().unwrap_or(relation);
                for (_, operand) in &mut updates.0 {
                    operand.map_identifiers(&|name| {
                        if let Some((prefix, column)) = name.rsplit_once('.') {
                            if prefix == qualifier || prefix == relation {
                                *name = format!("target.{column}");
                            }
                        } else {
                            *name = format!("target.{name}");
                        }
                    });
                }
                grammar.table("target")?
            }
            UpsertRows::Records(_) => "[target]".into(),
        };
        let (values, mut bindings) = rows.compile_tuples(self)?;
        let listed = self.write_columns(columns.iter().copied())?;
        let matches = keys
            .iter()
            .map(|key| {
                let Column::Identifier(key) = key else {
                    return Err(CONFLICT_COLUMNS);
                };
                if !columns.contains(&key.as_str()) {
                    return Err(CONFLICT_COLUMNS);
                }
                let key = grammar.column(key)?;
                Ok(format!("{target}.{key} = [source].{key}"))
            })
            .collect::<DatabaseResult<Vec<_>>>()?
            .join(" and ");
        let inserted = columns
            .iter()
            .map(|column| grammar.upsert_incoming_column(column))
            .collect::<DatabaseResult<Vec<_>>>()?
            .join(", ");
        let mut sql = format!(
            "merge into {table} with (holdlock) as {target} using (values {values}) as [source] ({listed}) on {matches} when matched then update set "
        );
        self.compile_upsert_assignments(updates, &mut sql, &mut bindings)?;
        write!(
            sql,
            " when not matched then insert ({listed}) values ({inserted});"
        )
        .unwrap();
        Ok((sql, bindings))
    }
}

fn validate_conflict_columns(keys: &[Column]) -> DatabaseResult<()> {
    if keys.is_empty()
        || keys
            .iter()
            .any(|key| matches!(key, Column::Identifier(name) if name.is_empty()))
    {
        return Err(CONFLICT_COLUMNS);
    }
    Ok(())
}

fn copy_incoming<'a>(columns: impl IntoIterator<Item = &'a str>) -> Values {
    Values(
        columns
            .into_iter()
            .map(|column| (column.into(), excluded(column).into()))
            .collect(),
    )
}
