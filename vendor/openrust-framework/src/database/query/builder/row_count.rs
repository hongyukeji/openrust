use std::collections::HashSet;

use crate::database::{DatabaseError, DatabaseResult, Value, transaction};

use super::{Builder, Column, ColumnOperation, Executor, pluck_alias};

impl Builder<'_> {
    // MySQL 要求派生表的输出列名唯一。展开联结通配符时保留每个来源的列。
    pub(super) async fn normalize_mysql_count_projection(&mut self) -> DatabaseResult<()> {
        if self.columns.is_empty() && self.joins.is_empty() {
            return Ok(());
        }
        let selected = if self.columns.is_empty() {
            vec![Column::from("*")]
        } else {
            self.columns.clone()
        };
        let mut probe = Builder::new(Executor::Connection(self.executor.compiler()?.clone()), "");
        probe.source = self.source.clone();
        probe.joins.clone_from(&self.joins);
        let mut projection = Vec::new();
        for column in selected {
            let qualifiers = match &column {
                Column::Identifier(name) if name == "*" && !self.joins.is_empty() => {
                    std::iter::once(&self.source)
                        .chain(self.joins.iter().map(|join| &join.source))
                        .map(|source| {
                            source
                                .qualifier()
                                .map(str::to_owned)
                                .ok_or(DatabaseError::InvalidQuery("联结原始来源时请显式选择列"))
                        })
                        .collect::<DatabaseResult<Vec<_>>>()?
                }
                Column::Identifier(name) if name.ends_with(".*") => {
                    vec![name[..name.len() - 2].to_owned()]
                }
                _ => {
                    let name = column.pluck_output().map(str::to_owned);
                    projection.push((column, name));
                    continue;
                }
            };
            for qualifier in qualifiers {
                probe.columns = vec![Column::from(format!("{qualifier}.*"))];
                let (sql, bindings) = probe.compile_select(None, None)?;
                let names = self.mysql_count_projection_names(&sql, &bindings).await?;
                projection.extend(
                    names
                        .into_iter()
                        .map(|name| (Column::from(format!("{qualifier}.{name}")), Some(name))),
                );
            }
        }

        let mut used: HashSet<_> = projection
            .iter()
            .filter_map(|(_, name)| name.as_ref().map(|name| name.to_lowercase()))
            .collect();
        let mut seen = HashSet::new();
        let mut index = 0;
        self.columns = projection
            .into_iter()
            .map(|(column, name)| {
                if name.is_none_or(|name| seen.insert(name.to_lowercase())) {
                    return column;
                }
                loop {
                    index += 1;
                    let alias = format!("aggregate_column_{index}");
                    if used.insert(alias.clone()) {
                        return replace_projection_alias(column, alias);
                    }
                }
            })
            .collect();
        Ok(())
    }

    async fn mysql_count_projection_names(
        &self,
        sql: &str,
        bindings: &[Value],
    ) -> DatabaseResult<Vec<String>> {
        match &self.executor {
            Executor::Transaction(active, _) => {
                let mut physical = active.physical().await?;
                physical.validate(sql, true)?;
                physical.mysql_projection_names(sql, bindings).await
            }
            Executor::Connection(connection) => {
                let joined = transaction::joined(Some(connection))?;
                let mut lease = connection
                    .acquire_query(!self.use_write, joined.as_ref())
                    .await?;
                lease.physical.validate(sql, true)?;
                lease.physical.mysql_projection_names(sql, bindings).await
            }
            _ => Err(DatabaseError::InvalidQuery("查询连接尚未解析")),
        }
    }
}

fn replace_projection_alias(mut column: Column, alias: String) -> Column {
    match &mut column {
        Column::Identifier(name) => {
            if let Some(old) = pluck_alias(name) {
                name.truncate(name.len() - old.len() - 4);
            }
        }
        Column::Computed(computed) => {
            if let ColumnOperation::Alias { name, .. } = computed.0.as_mut() {
                *name = alias;
                return column;
            }
        }
        Column::Raw(_) => return column,
    }
    column.alias(alias)
}
