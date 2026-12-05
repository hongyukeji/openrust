use std::sync::Arc;

use indexmap::IndexMap;

use crate::database::{
    DatabaseResult,
    eloquent::{Builder, Model},
    query::{self, Conditions},
};

/// Selects the minimum or maximum value among a relation's candidates.
#[derive(Clone, Copy)]
pub enum OneOfManyAggregate {
    Min,
    Max,
}

impl OneOfManyAggregate {
    const fn function(self) -> &'static str {
        match self {
            Self::Min => "min",
            Self::Max => "max",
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
        self.apply_grouped(related, None, |mut candidates| {
            if let Some((column, value)) = discriminator {
                let column = candidates.qualify_column(column);
                candidates = candidates.require_relation_value(&column, value);
            }
            let candidate_foreign = candidates.qualify_column(foreign_key);
            Ok(candidates
                .scoped()?
                .0
                .where_column(&candidate_foreign, "=", &outer_foreign))
        })
    }

    pub fn apply_grouped<R: Model>(
        &self,
        mut related: Builder<'static, R>,
        outer_group_table: Option<&str>,
        group: impl Fn(Builder<'static, R>) -> DatabaseResult<query::Builder<'static>>,
    ) -> DatabaseResult<Builder<'static, R>> {
        let alias = ["orm_candidates", "orm_candidates_1", "orm_candidates_2"]
            .into_iter()
            .find(|alias| *alias != related.table_name() && Some(*alias) != outer_group_table)
            .expect("three aliases for two tables");
        // Narrow the candidate group by each preceding aggregate before
        // calculating the next one, including the primary key tie breaker.
        for (index, (column, aggregate)) in self.columns.iter().enumerate() {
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
            let candidate_column = candidates.qualify_column(column);
            let mut query = group(candidates)?;
            for previous in self.columns.keys().take(index) {
                query = query.where_column(
                    &format!("{alias}.{previous}"),
                    "=",
                    &related.qualify_column(previous),
                );
            }
            let mut query =
                query.select_related_aggregate(aggregate.function(), &candidate_column)?;
            let outer_column = related.qualify_column(column);
            related = related.require_relation_subquery(&outer_column, &mut query)?;
        }
        Ok(related)
    }
}
