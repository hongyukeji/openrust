use crate::database::{AnyQuery, DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode};

use super::{Builder, Column, chunks::named_projection};

enum Projection {
    Single,
    Name(String),
    Position(usize),
    DescribedPrefix(Box<AnyQuery<'static>>),
}

impl<'connection> Builder<'connection> {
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
    ) -> DatabaseResult<(AnyQuery<'static>, Projection)> {
        let mut query = self.clone_connection_query()?;
        if let Some(limit) = limit {
            query = query.limit(limit);
        }
        query.prepare_execution()?;
        let Column::Identifier(requested) = &column else {
            return Ok((query.select([column]).into_query(), Projection::Single));
        };
        if !requested.contains('.') {
            if requested != "*"
                && query
                    .columns
                    .iter()
                    .any(|selected| selected.pluck_output() == Some(requested.as_str()))
            {
                return Ok((query.into_query(), Projection::Name(requested.clone())));
            }
            return Ok((query.select([column]).into_query(), Projection::Single));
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
            return Ok((query.select([column]).into_query(), Projection::Single));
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
            Projection::DescribedPrefix(Box::new(probe.into_query()))
        } else {
            Projection::Position(index)
        };
        Ok((query.into_query(), projection))
    }
}
