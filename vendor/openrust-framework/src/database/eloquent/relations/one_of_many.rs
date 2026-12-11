use std::{any::TypeId, sync::Arc};

use indexmap::IndexMap;

use crate::database::{
    DatabaseResult,
    eloquent::{Builder, Model, ModelKeyType, ModelState},
    query::{self, Conditions, col},
};

/// Selects the minimum or maximum value among a relation's candidates.
#[derive(Clone, Copy)]
pub enum OneOfManyAggregate {
    Min,
    Max,
}

impl OneOfManyAggregate {
    fn select(self, column: &str) -> query::Column {
        match self {
            Self::Min => col(column).min(),
            Self::Max => col(column).max(),
        }
    }
}

/// Ranking columns for the latest and oldest relationship shortcuts.
pub enum OneOfManyColumns<'a> {
    /// Rank by the related model's primary key.
    Default,
    Column(&'static str),
    Columns(&'a [&'static str]),
}

impl From<Option<&'static str>> for OneOfManyColumns<'_> {
    fn from(column: Option<&'static str>) -> Self {
        column.map_or(Self::Default, Self::Column)
    }
}

impl From<&'static str> for OneOfManyColumns<'_> {
    fn from(column: &'static str) -> Self {
        Self::Column(column)
    }
}

impl<'a> From<&'a [&'static str]> for OneOfManyColumns<'a> {
    fn from(columns: &'a [&'static str]) -> Self {
        Self::Columns(columns)
    }
}

impl<'a, const N: usize> From<&'a [&'static str; N]> for OneOfManyColumns<'a> {
    fn from(columns: &'a [&'static str; N]) -> Self {
        Self::Columns(columns)
    }
}

type CandidateFilter = dyn Fn(Conditions) -> Conditions + Send + Sync;

#[derive(Clone)]
pub(super) struct OneOfMany {
    columns: IndexMap<&'static str, OneOfManyAggregate>,
    filter: Option<Arc<CandidateFilter>>,
    declared_filter: Conditions,
}

impl OneOfMany {
    pub fn new<R: Model>(
        columns: impl IntoIterator<Item = (&'static str, OneOfManyAggregate)>,
        tie: OneOfManyAggregate,
    ) -> Self {
        let mut columns: IndexMap<_, _> = columns.into_iter().collect();
        columns.entry(R::metadata().primary_key).or_insert(tie);
        Self {
            columns,
            filter: None,
            declared_filter: Conditions::default(),
        }
    }

    pub(super) fn shortcut<R: Model>(
        columns: OneOfManyColumns<'_>,
        aggregate: OneOfManyAggregate,
    ) -> Self {
        let single;
        let columns = match columns {
            OneOfManyColumns::Default => {
                single = [R::metadata().primary_key];
                &single[..]
            }
            OneOfManyColumns::Column(name) => {
                single = [name];
                &single[..]
            }
            OneOfManyColumns::Columns(names) => names,
        };
        Self::new::<R>(
            columns.iter().map(|column| (*column, aggregate)),
            OneOfManyAggregate::Max,
        )
    }

    pub fn filter(&mut self, filter: impl Fn(Conditions) -> Conditions + Send + Sync + 'static) {
        self.filter = Some(Arc::new(filter));
    }

    pub(super) fn constrain_declared_candidates(&mut self, filter: Conditions) {
        self.declared_filter = std::mem::take(&mut self.declared_filter).where_nested(|_| filter);
    }

    pub fn apply<R: Model>(
        &self,
        related: Builder<'static, R>,
        foreign_key: &str,
        discriminator: Option<(&str, &str)>,
    ) -> DatabaseResult<Builder<'static, R>> {
        let outer_foreign = related.qualify_column(foreign_key);
        self.apply_grouped(related, &outer_foreign, None, |mut candidates| {
            if let Some((column, value)) = discriminator {
                let column = candidates.qualify_column(column);
                candidates = candidates.require_relation_value(&column, value);
            }
            let candidate_foreign = candidates.qualify_column(foreign_key);
            Ok((candidates.scoped()?.0, candidate_foreign))
        })
    }

    pub fn apply_grouped<R: Model>(
        &self,
        related: Builder<'static, R>,
        outer_group: &str,
        outer_group_table: Option<&str>,
        group: impl FnOnce(Builder<'static, R>) -> DatabaseResult<(query::Builder<'static>, String)>,
    ) -> DatabaseResult<Builder<'static, R>> {
        const GROUP: &str = "orm_of_many_group";
        let alias = ["orm_candidates", "orm_candidates_1", "orm_candidates_2"]
            .into_iter()
            .find(|alias| *alias != related.table_name() && Some(*alias) != outer_group_table)
            .expect("three aliases for two tables");
        let mut candidates = related
            .relation_candidate(alias)
            .filter(self.declared_filter.clone());
        if let Some(filter) = &self.filter {
            candidates.where_nested(|conditions| {
                let mut conditions = filter(conditions);
                conditions.qualify_relation_columns(Some(R::metadata().table), alias);
                conditions
            });
        }
        let (candidates, partition) = group(candidates)?;
        let candidates = candidates.reorder();
        let primary = R::metadata().primary_key;
        let uuid_key = TypeId::of::<R::Key>() == TypeId::of::<uuid::Uuid>()
            || R::from_state(ModelState::default()).get_key_type() == ModelKeyType::Uuid;
        let rank_key = if uuid_key {
            let grammar = candidates.get_grammar()?;
            grammar.is_postgres() || grammar.is_mariadb()
        } else {
            false
        };
        let group_table = partition.rsplit_once('.').map(|(table, _)| table);
        let previous_alias = ["orm_of_many_previous", "orm_of_many_previous_1"]
            .into_iter()
            .find(|name| Some(*name) != group_table)
            .expect("two aliases for one table");
        let value_alias = |index| format!("orm_of_many_value_{index}");
        let mut groups = None;

        // 每层只聚合满足此前全部极值的行，保留声明的多列优先级。
        for (index, (column, aggregate)) in self.columns.iter().enumerate() {
            let mut stage = candidates.clone_connection_query()?;
            let previous: Vec<_> = self.columns.keys().take(index).collect();
            if let Some(mut prior) = groups.take() {
                stage = stage.join_sub(&mut prior, previous_alias, |mut join| {
                    join = join.on(&partition, "=", &format!("{previous_alias}.{GROUP}"));
                    for (prior_index, column) in previous.iter().enumerate() {
                        join = join.on(
                            &format!("{alias}.{column}"),
                            "=",
                            &format!("{previous_alias}.{}", value_alias(prior_index)),
                        );
                    }
                    join
                })?;
            }
            let grouped_columns = std::iter::once(partition.clone())
                .chain(previous.iter().map(|column| format!("{alias}.{column}")));
            let projections = grouped_columns.clone().enumerate().map(|(position, name)| {
                let projection = if position == 0 {
                    GROUP.to_owned()
                } else {
                    value_alias(position - 1)
                };
                col(name).alias(projection)
            });
            stage = stage.select(projections.collect::<Vec<_>>());
            let ranked = format!("{alias}.{column}");
            if *column == primary && rank_key {
                let direction = match aggregate {
                    OneOfManyAggregate::Min => "asc",
                    OneOfManyAggregate::Max => "desc",
                };
                stage = stage
                    .add_select([col(&ranked).alias(value_alias(index))])
                    .order_by_column(&ranked, direction)
                    .group_limit(1, &partition);
            } else {
                stage = stage
                    .add_select([aggregate.select(&ranked).alias(value_alias(index))])
                    .group_by(grouped_columns);
            }
            groups = Some(stage);
        }
        let mut groups = groups.expect("模型主键始终参与选行");
        let matches = [
            "orm_of_many_selected",
            "orm_of_many_selected_1",
            "orm_of_many_selected_2",
        ]
        .into_iter()
        .find(|name| *name != related.table_name() && Some(*name) != outer_group_table)
        .expect("three aliases for two tables");
        let mut winners = groups
            .subquery("")
            .from_sub(&mut groups, matches)?
            .select([query::Expression::new("1")])
            .where_column(&format!("{matches}.{GROUP}"), "=", outer_group);
        // 比较全部极值也保留了主键显式放在可空列之前时的 NULL 行为。
        for (index, column) in self.columns.keys().enumerate() {
            winners = winners.where_column(
                &format!("{matches}.{}", value_alias(index)),
                "=",
                &related.qualify_column(column),
            );
        }
        related.try_map_relation_query(|query| query.where_exists(&mut winners))
    }
}
