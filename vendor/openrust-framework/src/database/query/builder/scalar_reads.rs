use crate::database::{DatabaseError, DatabaseFuture, DatabaseResult, Query, QueryDecode};

use super::{
    Builder, Column, ColumnOperation, Distinct, OrderClause, SourceKind, Subselect,
    chunks::named_projection,
};

enum Projection {
    Single,
    Name(String),
    Position(usize),
    DescribedPrefix(Box<Query<'static>>),
}

impl<'connection> Builder<'connection> {
    pub(in crate::database) fn include_distinct_model(mut self, table: &str) -> Self {
        if matches!(self.distinct, Distinct::All) && self.groups.is_empty() {
            self.columns
                .insert(0, Column::Identifier(format!("{table}.*")));
        }
        self
    }

    /// 读取最小值，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn min<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        self.typed_aggregate("min", column.into())
    }

    /// 读取最大值，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn max<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        self.typed_aggregate("max", column.into())
    }

    /// 读取总和，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn sum<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        self.typed_aggregate("sum", column.into())
    }

    /// 以浮点数读取平均值，没有非空输入时返回 `None`。
    #[track_caller]
    pub fn avg(
        &self,
        column: impl Into<Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<f64>>> {
        self.typed_aggregate("avg", column.into())
    }

    #[track_caller]
    fn typed_aggregate<T: QueryDecode + Send + 'static>(
        &self,
        function: &'static str,
        column: Column,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        let prepared = self.typed_snapshot().and_then(|(mut query, tx)| {
            query.prepare_execution()?;
            Ok((query, tx.map(super::Transaction::query_view)))
        });
        Box::pin(crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            async move {
                let (query, tx) = prepared?;
                let statement =
                    Self::aggregate_projection(query, tx.as_ref(), function, column).await?;
                Ok(statement.scalar::<Option<T>>().await?.flatten())
            },
        ))
    }

    async fn aggregate_projection(
        mut query: Builder<'static>,
        tx: Option<&super::Transaction>,
        function: &'static str,
        mut column: Column,
    ) -> DatabaseResult<Query<'static>> {
        let grouped = !query.groups.is_empty();
        let locked = query.has_aggregate_lock()?;
        query.use_write |= query.lock.is_some();
        let paged = query.limit.is_some()
            || query.offset.is_some()
            || query.union_limit.is_some()
            || query.union_offset.is_some()
            || query.group_limit.is_some();
        if !paged {
            query.clear_orders();
        }
        query.resolve_aggregate_union(Some(&mut column), tx).await?;
        let distinct = !matches!(query.distinct, Distinct::None);
        let derived =
            paged || distinct || grouped || !query.havings.is_empty() || !query.unions.is_empty();
        if locked && !derived {
            query.columns.clear();
            query.clear_binding_changes(0);
        }
        if derived || locked {
            // 先保留分组、去重和分页得到的行集，再在外层聚合。
            if query.columns.is_empty() && (!distinct || grouped) && query.unions.is_empty() {
                if grouped && matches!(query.distinct, Distinct::All) {
                    query.distinct = Distinct::None;
                }
                query = query.select([column.alias("aggregate_value")]);
                column = Column::from("aggregate_value");
            } else {
                if !query.joins.is_empty() || query.columns.len() > 1 {
                    query.expand_aggregate_wildcards(tx).await?;
                }
                unique_outputs(&mut query.columns);
                map_aggregate_operand(&mut column, &query.columns);
            }
            let mut outer = query.clone_connection_query()?.new_query();
            outer.use_write = query.use_write;
            outer.timeout_millis = query.timeout_millis;
            query = outer.from_sub(&mut query, "aggregate_table")?;
        }
        Ok(query
            .select([column.aggregate(function, false).alias("aggregate")])
            .into_read_query(tx))
    }

    pub(super) async fn resolve_aggregate_union(
        &mut self,
        operand: Option<&mut Column>,
        tx: Option<&super::Transaction>,
    ) -> DatabaseResult<()> {
        let SourceKind::Query(source, alias) = &mut self.source else {
            return Ok(());
        };
        if !matches!(&*source, Subselect::Query(first) if !first.unions.is_empty()) {
            return Ok(());
        }
        let tx = tx.or(match &self.executor {
            super::Executor::Transaction(transaction, _) => Some(&**transaction),
            _ => None,
        });
        let connection = self.executor.compiler()?.clone();
        let mut first = source.prepared(&connection)?;
        first.expand_aggregate_wildcards(tx).await?;
        unique_outputs(&mut first.columns);
        for (_, branch) in &mut first.unions {
            let mut member = branch.prepared(&connection)?;
            member.expand_aggregate_wildcards(tx).await?;
            *branch = Subselect::Query(std::sync::Arc::new(member));
        }
        if self.joins.is_empty() {
            // UNION 的列名由首分支决定，其余分支只能按位置对应。
            let resolve = |requested: &mut String| {
                let Some((_, name)) = requested.rsplit_once('.') else {
                    return;
                };
                let position = std::iter::once(&first.columns)
                    .chain(first.unions.iter().filter_map(|(_, branch)| match branch {
                        Subselect::Query(member) => Some(&member.columns),
                        Subselect::Failed(_) => None,
                    }))
                    .find_map(|columns| {
                        columns.iter().position(|column| {
                            named_projection(column).is_some_and(|(source, _)| {
                                super::chunks::projection_matches(source, requested.as_str(), name)
                            })
                        })
                    });
                if let Some(output) = position.and_then(|i| first.columns.get(i)?.pluck_output()) {
                    *requested = format!("{alias}.{output}");
                }
            };
            if let Some(operand) = operand {
                operand.map_identifiers(&resolve);
            }
            for selected in &mut self.columns {
                let original = selected.pluck_output().map(str::to_owned);
                selected.map_identifiers(&resolve);
                if let Some(original) = original
                    && selected.pluck_output() != Some(original.as_str())
                {
                    *selected = selected.clone().alias(original);
                }
            }
            for order in &mut self.orders {
                if let OrderClause::Column { column, .. } | OrderClause::Expression(column) = order
                {
                    column.map_identifiers(&resolve);
                }
            }
        }
        *source = Subselect::Query(std::sync::Arc::new(first));
        Ok(())
    }

    async fn expand_aggregate_wildcards(
        &mut self,
        tx: Option<&super::Transaction>,
    ) -> DatabaseResult<()> {
        let mut selections = std::mem::take(&mut self.columns);
        if selections.is_empty() {
            selections.push(Column::from("*"));
        }
        let named_sources = self.source.qualifier().is_some()
            && self
                .joins
                .iter()
                .all(|join| join.source.qualifier().is_some());
        for selection in selections {
            if matches!(&selection, Column::Identifier(name) if name.ends_with(".*") || (name == "*" && named_sources))
            {
                let probe = self.clone_connection_query()?.select([selection]);
                let names = probe.page_projection(true, tx).await?;
                self.columns
                    .extend(names.into_iter().map(Column::Identifier));
            } else {
                self.columns.push(selection);
            }
        }
        Ok(())
    }

    /// 在调用时捕获连接并读取首行的指定列。空值或无匹配行返回 `None`。
    #[track_caller]
    pub fn value<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Option<T>>> {
        let values = self.scalar_values::<Option<T>>(column.into(), Some(1));
        Box::pin(async move { Ok(values.await?.into_iter().next().flatten()) })
    }

    /// 依查询顺序读取指定列。需要保留数据库空值时使用 `Option<T>`。
    #[track_caller]
    pub fn pluck<T: QueryDecode + Send + 'static>(
        &self,
        column: impl Into<Column>,
    ) -> DatabaseFuture<'static, DatabaseResult<Vec<T>>> {
        self.scalar_values(column.into(), None)
    }

    #[track_caller]
    fn scalar_values<T: QueryDecode + Send + 'static>(
        &self,
        column: Column,
        limit: Option<u64>,
    ) -> DatabaseFuture<'static, DatabaseResult<Vec<T>>> {
        let prepared = self.scalar_projection(column, limit);
        Box::pin(async move {
            let (query, projection) = prepared?;
            let index = match projection {
                Projection::Single => return query.select_as::<T>().await,
                Projection::Name(name) => {
                    return query
                        .select()
                        .await?
                        .iter()
                        .map(|row| row.try_get::<T>(name.as_str()))
                        .collect();
                }
                Projection::Position(index) => index,
                Projection::DescribedPrefix(probe) => probe
                    .column_names()
                    .await?
                    .len()
                    .checked_sub(1)
                    .ok_or(DatabaseError::InvalidScalar)?,
            };
            query
                .select()
                .await?
                .iter()
                .map(|row| row.try_get::<T>(index))
                .collect()
        })
    }

    #[track_caller]
    fn scalar_projection(
        &self,
        column: Column,
        limit: Option<u64>,
    ) -> DatabaseResult<(Query<'static>, Projection)> {
        let (mut query, tx) = self.typed_snapshot()?;
        if let Some(limit) = limit {
            query = query.limit(limit);
        }
        query.prepare_execution()?;
        let Column::Identifier(requested) = &column else {
            return Ok((
                query.select([column]).into_read_query(tx),
                Projection::Single,
            ));
        };
        if !requested.contains('.') {
            if requested != "*"
                && query
                    .columns
                    .iter()
                    .any(|selected| selected.pluck_output() == Some(requested.as_str()))
            {
                return Ok((
                    query.into_read_query(tx),
                    Projection::Name(requested.clone()),
                ));
            }
            return Ok((
                query.select([column]).into_read_query(tx),
                Projection::Single,
            ));
        }

        let name = requested.rsplit('.').next().unwrap_or(requested);
        let Some((index, source, output)) =
            query
                .columns
                .iter()
                .enumerate()
                .find_map(|(index, selected)| {
                    let (source, output) = named_projection(selected)?;
                    (name != "*"
                        && (source == name
                            || source == requested
                            || source
                                .strip_suffix(requested)
                                .is_some_and(|prefix| prefix.ends_with('.'))))
                    .then_some((index, source, output))
                })
        else {
            return Ok((
                query.select([column]).into_read_query(tx),
                Projection::Single,
            ));
        };
        if source != requested {
            let output = output.to_owned();
            query.columns[index] = if output == name {
                column
            } else {
                column.alias(output)
            };
        }
        let projection = if query.columns[..index].iter().any(|selected| {
            matches!(selected, Column::Raw(_))
                || matches!(selected, Column::Identifier(name) if name == "*" || name.ends_with(".*"))
        }) {
            // 驱动知道通配符和原始投影实际展开了几列，原查询的联结与去重形状不必改变。
            let mut probe = query.clone_connection_query()?.unordered();
            probe.unions.clear();
            probe.group_limit = None;
            probe.use_write |= probe.lock.take().is_some();
            probe.columns.truncate(index + 1);
            Projection::DescribedPrefix(Box::new(probe.into_read_query(tx)))
        } else {
            Projection::Position(index)
        };
        Ok((query.into_read_query(tx), projection))
    }
}

fn unique_outputs(columns: &mut [Column]) {
    use std::collections::HashSet;

    let reserved: HashSet<_> = columns
        .iter()
        .filter_map(Column::pluck_output)
        .map(str::to_ascii_lowercase)
        .collect();
    let mut seen = HashSet::new();
    let mut aliases = (0_u64..)
        .map(|n| format!("aggregate_column_{n}"))
        .filter(|name| !reserved.contains(name));
    for column in columns {
        let Some((source, name)) = named_projection(column) else {
            continue;
        };
        if name == "*" || seen.insert(name.to_ascii_lowercase()) {
            continue;
        }
        let source = source.to_owned();
        let alias = aliases.next().expect("聚合列别名序列不会耗尽");
        match column {
            Column::Identifier(_) => *column = Column::Identifier(source).alias(alias),
            Column::Computed(operation) => {
                if let ColumnOperation::Alias { name, .. } = operation.0.as_mut() {
                    *name = alias;
                }
            }
            Column::Raw(_) => {}
        }
    }
}

fn map_aggregate_operand(column: &mut Column, columns: &[Column]) {
    column.map_identifiers(&|requested| {
        let Some((_, name)) = requested.rsplit_once('.') else {
            return;
        };
        let output = columns
            .iter()
            .filter_map(named_projection)
            .find(|(source, _)| {
                super::chunks::projection_matches(source, requested.as_str(), name)
            });
        if let Some((_, output)) = output {
            *requested = output.to_owned();
        } else if columns.is_empty() || columns.iter().any(|c| c.pluck_output() == Some("*")) {
            *requested = name.to_owned();
        }
    });
}
