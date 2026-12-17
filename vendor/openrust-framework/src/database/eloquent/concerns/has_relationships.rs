use std::{any::Any, sync::Arc};

use indexmap::IndexMap;
use serde_json::{Map, Value as Json};

use crate::database::{DatabaseError, DatabaseFuture, DatabaseResult, Transaction};

use super::super::{
    Model,
    relations::{Pivot, PushContext, Relation},
};

#[derive(Clone, Default)]
pub(in crate::database::eloquent) struct LoadedRelations {
    values: IndexMap<String, Arc<dyn LoadedRelation>>,
}

type PushedRelation<'a> =
    DatabaseFuture<'a, (Option<Arc<dyn LoadedRelation>>, DatabaseResult<bool>)>;
type PushOutput<T> =
    for<'a> fn(&'a T, &'a mut PushContext) -> DatabaseFuture<'a, (Option<T>, DatabaseResult<bool>)>;

trait LoadedRelation: Send + Sync {
    fn value(&self) -> &dyn Any;
    fn project(&self) -> DatabaseResult<Option<Json>>;
    fn queueable_paths(&self) -> Option<Vec<String>>;
    fn reloadable(&self) -> bool;
    fn is_empty_collection(&self) -> bool;
    fn pivot_table(&self) -> Option<&'static str>;
    fn push<'a>(&'a self, context: &'a mut PushContext) -> PushedRelation<'a>;
}

struct LoadedValue<T> {
    value: T,
    project: fn(&T) -> DatabaseResult<Option<Json>>,
    queueable_paths: Option<fn(&T) -> Vec<String>>,
    push: Option<PushOutput<T>>,
    is_empty_collection: Option<fn(&T) -> bool>,
    pivot_table: Option<fn(&T) -> &'static str>,
}

impl<T: Send + Sync + 'static> LoadedRelation for LoadedValue<T> {
    fn value(&self) -> &dyn Any {
        &self.value
    }

    fn project(&self) -> DatabaseResult<Option<Json>> {
        (self.project)(&self.value)
    }

    fn queueable_paths(&self) -> Option<Vec<String>> {
        self.queueable_paths.map(|paths| paths(&self.value))
    }
    fn reloadable(&self) -> bool {
        self.queueable_paths.is_some()
    }
    fn is_empty_collection(&self) -> bool {
        self.is_empty_collection
            .is_some_and(|check| check(&self.value))
    }

    fn pivot_table(&self) -> Option<&'static str> {
        self.pivot_table.map(|table| table(&self.value))
    }

    fn push<'a>(&'a self, context: &'a mut PushContext) -> PushedRelation<'a> {
        Box::pin(async move {
            let Some(push) = self.push else {
                return (None, Ok(true));
            };
            let (value, result) = push(&self.value, context).await;
            let replacement = value.map(|value| {
                Arc::new(Self {
                    value,
                    project: self.project,
                    queueable_paths: self.queueable_paths,
                    push: self.push,
                    is_empty_collection: self.is_empty_collection,
                    pivot_table: self.pivot_table,
                }) as Arc<dyn LoadedRelation>
            });
            (replacement, result)
        })
    }
}

impl LoadedRelations {
    pub(in crate::database::eloquent) fn shares_values(&self, other: &Self) -> bool {
        self.values.len() == other.values.len()
            && self
                .values
                .iter()
                .zip(&other.values)
                .all(|((name, left), (other_name, right))| {
                    name == other_name && Arc::ptr_eq(left, right)
                })
    }

    pub(in crate::database::eloquent) fn get<T: Send + Sync + 'static>(
        &self,
        name: &str,
    ) -> Option<&T> {
        self.values.get(name)?.value().downcast_ref()
    }

    pub(in crate::database::eloquent) fn contains(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    pub(in crate::database::eloquent) fn pivot_table(&self, name: &str) -> Option<&'static str> {
        self.values.get(name)?.pivot_table()
    }

    pub(in crate::database::eloquent) fn insert_pivot(&mut self, name: String, value: Pivot) {
        self.values.insert(
            name,
            Arc::new(LoadedValue {
                value,
                project: Pivot::serialize,
                queueable_paths: None,
                push: None,
                is_empty_collection: None,
                pivot_table: Some(Pivot::get_table),
            }),
        );
    }

    pub(in crate::database::eloquent) fn insert_relation<R: Relation>(
        &mut self,
        name: String,
        value: R::Output,
    ) {
        self.values.insert(
            name,
            Arc::new(LoadedValue {
                value,
                project: R::serialize,
                queueable_paths: Some(R::queueable_relations),
                push: Some(R::push_loaded),
                is_empty_collection: Some(R::is_empty_collection),
                pivot_table: None,
            }),
        );
    }

    pub(in crate::database::eloquent) fn insert_inverse<M: Model>(
        &mut self,
        name: String,
        model: Option<Arc<M>>,
    ) {
        self.values.insert(
            name,
            Arc::new(LoadedValue {
                value: model,
                project: super::super::serialization::one::<M>,
                queueable_paths: None,
                is_empty_collection: None,
                pivot_table: None,
                push: Some(|model, context| Box::pin(context.push_one(model))),
            }),
        );
    }

    pub(in crate::database::eloquent) fn insert_pivot_model<M: Model>(
        &mut self,
        name: String,
        model: M,
        project: fn(&M) -> DatabaseResult<Option<Json>>,
    ) {
        self.values.insert(
            name,
            Arc::new(LoadedValue {
                value: model,
                project,
                queueable_paths: None,
                is_empty_collection: None,
                pivot_table: Some(M::get_table),
                push: Some(|model, context| {
                    Box::pin(async move {
                        let mut model = M::from_state(model.state().clone());
                        let result = context.push(&mut model).await;
                        (Some(model), result)
                    })
                }),
            }),
        );
    }

    pub(in crate::database::eloquent) async fn push(
        &mut self,
        context: &mut PushContext,
    ) -> DatabaseResult<bool> {
        for value in self.values.values_mut() {
            let (replacement, result) = value.push(context).await;
            if let Some(replacement) = replacement {
                *value = replacement;
            }
            if !result? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub(in crate::database::eloquent) fn reloadable_names(&self) -> Vec<String> {
        self.values
            .iter()
            .filter(|(_, relation)| relation.reloadable())
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub(in crate::database::eloquent) fn queueable_paths(&self) -> Vec<String> {
        let mut paths = Vec::new();
        for (name, relation) in &self.values {
            if let Some(children) = relation.queueable_paths() {
                paths.push(name.clone());
                paths.extend(children.into_iter().map(|child| format!("{name}.{child}")));
            }
        }
        paths
    }

    pub(in crate::database::eloquent) fn project(
        &self,
        include: impl Fn(&str) -> bool,
    ) -> DatabaseResult<Map<String, Json>> {
        let mut output = Map::new();
        for (name, relation) in self.values.iter().filter(|(name, _)| include(name)) {
            if let Some(value) = relation.project()? {
                output.insert(super::super::serialization::snake_relation(name), value);
            }
        }
        Ok(output)
    }

    pub(in crate::database::eloquent) fn only(&self, name: &str) -> Self {
        let mut output = Self::default();
        output.copy_from(name, self);
        output
    }

    pub(in crate::database::eloquent) fn same_value(&self, name: &str, other: &Self) -> bool {
        self.values
            .get(name)
            .zip(other.values.get(name))
            .is_some_and(|(left, right)| Arc::ptr_eq(left, right))
    }

    pub(in crate::database::eloquent) fn same_instances(&self, other: &Self) -> bool {
        self.values.len() == other.values.len()
            && self.values.keys().all(|name| self.same_value(name, other))
    }

    pub(in crate::database::eloquent) fn copy_from(&mut self, name: &str, other: &Self) {
        if let Some(value) = other.values.get(name) {
            self.values.insert(name.to_owned(), value.clone());
        }
    }

    pub(in crate::database::eloquent) fn remove(&mut self, name: &str) {
        self.values.shift_remove(name);
    }

    pub(in crate::database::eloquent) fn remove_empty_collections(&mut self) {
        self.values
            .retain(|_, relation| !relation.is_empty_collection());
    }

    pub(in crate::database::eloquent) fn clear(&mut self) {
        self.values.clear();
    }
}

// Run before editing the foreign key so detached autoload snapshots still match.
pub(in crate::database::eloquent) fn update_association_cache<R: Relation>(
    model: &mut R::Parent,
    name: Option<&str>,
    output: impl FnOnce() -> Option<R::Output>,
) {
    let state = model.state_mut();
    if let Some(name) = name {
        if let Some(link) = state.detached_autoload.take() {
            state.relations = link.visible_relations(state, |key| key != name);
        }
        match output() {
            Some(output) => state
                .relations
                .insert_relation::<R>(name.to_owned(), output),
            None => state.relations.remove(name),
        }
    } else {
        state.relations.clear();
    }
    model.__sync_declared_relations();
}

pub(in crate::database::eloquent) async fn load<M, R>(
    models: &mut [M],
    name: &str,
    relation: &R,
    only_missing: bool,
) -> DatabaseResult<()>
where
    M: Model,
    R: Relation<Parent = M>,
{
    load_with_transaction(models, name, relation, only_missing, None).await
}

pub(in crate::database::eloquent) async fn load_with_transaction<M, R>(
    models: &mut [M],
    name: &str,
    relation: &R,
    only_missing: bool,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<()>
where
    M: Model,
    R: Relation<Parent = M>,
{
    for (index, value) in match_eager(models, name, relation, only_missing, transaction).await? {
        models[index]
            .state_mut()
            .relations
            .insert_relation::<R>(name.to_owned(), value);
        models[index].__sync_declared_relations();
        models[index].__validate_declared_relations()?;
    }
    Ok(())
}

pub(in crate::database::eloquent) async fn match_eager<M, R>(
    models: &[M],
    name: &str,
    relation: &R,
    only_missing: bool,
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<Vec<(usize, R::Output)>>
where
    M: Model,
    R: Relation<Parent = M>,
{
    let (indexes, parents): (Vec<_>, Vec<_>) = models
        .iter()
        .enumerate()
        .filter(|(_, model)| !only_missing || !model.relation_loaded(name))
        .unzip();
    if parents.is_empty() {
        return Ok(Vec::new());
    }
    let values = match transaction {
        Some(transaction) => {
            relation
                .match_results_in_transaction(&parents, transaction)
                .await?
        }
        None => relation.match_results(&parents).await?,
    };
    if indexes.len() != values.len() {
        return Err(DatabaseError::InvalidQuery("relation result cardinality"));
    }
    Ok(indexes.into_iter().zip(values).collect())
}

pub(in crate::database::eloquent) async fn load_on_access<M, R>(
    model: &mut M,
    name: &str,
    relation: &R,
) -> DatabaseResult<()>
where
    M: Model,
    R: Relation<Parent = M>,
{
    if model.prevents_lazy_loading() {
        model.handle_lazy_loading_violation_using(DatabaseError::LazyLoadingViolation {
            model: std::any::type_name::<M>(),
            relation: name.to_owned(),
        })?;
    }
    let output = relation.get_results(model).await?;
    model
        .state_mut()
        .relations
        .insert_relation::<R>(name.to_owned(), output);
    model.__sync_declared_relations();
    model.__validate_declared_relations()?;
    Ok(())
}

pub(in crate::database::eloquent) trait EagerLoad<M: Model>:
    Any + Send + Sync
{
    fn load<'a>(
        &'a self,
        name: &'a str,
        models: &'a mut [M],
        only_missing: bool,
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>;

    fn merge(&self, _later: &dyn EagerLoad<M>) -> Option<Arc<dyn EagerLoad<M>>> {
        None
    }

    fn inline_aggregate(
        &self,
        _connection: &crate::database::Connection,
        _parent_table: &str,
    ) -> DatabaseResult<Option<crate::database::query::Builder<'static>>> {
        Ok(None)
    }

    fn aggregate_projection(&self) -> Option<super::super::column_aggregate::AggregateProjection> {
        None
    }
}

impl<M, R> EagerLoad<M> for R
where
    M: Model,
    R: Relation<Parent = M>,
{
    fn load<'a>(
        &'a self,
        name: &'a str,
        models: &'a mut [M],
        only_missing: bool,
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(load_with_transaction(
            models,
            name,
            self,
            only_missing,
            transaction,
        ))
    }
}

pub(in crate::database::eloquent) async fn load_eager<M: Model>(
    eager_load: EagerLoads<M>,
    models: &mut [M],
) -> DatabaseResult<()> {
    load_eager_with_transaction(eager_load, models, None).await
}

pub(in crate::database::eloquent) async fn load_eager_with_transaction<M: Model>(
    eager_load: EagerLoads<M>,
    models: &mut [M],
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<()> {
    let writer = eager_load.writer;
    let load = load_eager_using(eager_load, models, false, transaction);
    if writer {
        EAGER_WRITER.scope((), load).await
    } else {
        load.await
    }
}

tokio::task_local! {
    // 仅在关联加载期间继承写连接，不修改共享连接的读写配置。
    pub(in crate::database::eloquent) static EAGER_WRITER: ();
}

pub(in crate::database::eloquent) async fn load_missing_eager<M: Model>(
    eager_load: EagerLoads<M>,
    models: &mut [M],
) -> DatabaseResult<()> {
    load_eager_using(eager_load, models, true, None).await
}

async fn load_eager_using<M: Model>(
    eager_load: EagerLoads<M>,
    models: &mut [M],
    only_missing: bool,
    mut transaction: Option<&mut Transaction>,
) -> DatabaseResult<()> {
    if models.is_empty() {
        return Ok(());
    }
    for (name, relation) in eager_load.relations {
        relation
            .load(&name, models, only_missing, transaction.as_deref_mut())
            .await?;
    }
    for ((name, _, _), aggregate) in eager_load.aggregates {
        aggregate
            .load(name, models, only_missing, transaction.as_deref_mut())
            .await?;
    }
    Ok(())
}

type AggregateKey = (
    &'static str,
    super::super::RelationAggregate<'static>,
    Option<&'static str>,
);

/// The typed relationships to eager load for a model query.
pub struct EagerLoads<M: Model> {
    writer: bool,
    relations: IndexMap<String, Arc<dyn EagerLoad<M>>>,
    aggregates: IndexMap<AggregateKey, Arc<dyn EagerLoad<M>>>,
}

impl<M: Model> Clone for EagerLoads<M> {
    fn clone(&self) -> Self {
        Self {
            writer: self.writer,
            relations: self.relations.clone(),
            aggregates: self.aggregates.clone(),
        }
    }
}

impl<M: Model> Default for EagerLoads<M> {
    fn default() -> Self {
        Self {
            writer: false,
            relations: IndexMap::new(),
            aggregates: IndexMap::new(),
        }
    }
}

impl<M: Model> EagerLoads<M> {
    pub(in crate::database::eloquent) fn on_writer(mut self) -> Self {
        self.writer = true;
        self
    }

    pub(in crate::database::eloquent) fn inline_aggregates(
        &mut self,
        mut query: crate::database::query::Builder<'static>,
        connection: &crate::database::Connection,
        parent_table: &str,
    ) -> DatabaseResult<(
        crate::database::query::Builder<'static>,
        Vec<(String, super::super::column_aggregate::AggregateProjection)>,
    )> {
        use super::super::RelationAggregate::{Exists, Max, Min};

        let mut projections = Vec::new();
        for (key @ (name, operation, table), loader) in std::mem::take(&mut self.aggregates) {
            if table.is_none()
                && matches!(operation, Exists | Max(_) | Min(_))
                && let Some(mut related) = loader.inline_aggregate(connection, parent_table)?
                && let Some(projection) = loader.aggregate_projection()
            {
                let alias = operation.alias(name)?;
                query = if matches!(operation, Exists) {
                    query
                        .select_default(&format!("{parent_table}.*"))
                        .select_exists(&mut related, &alias)?
                } else {
                    query.add_select_sub(&mut related, &alias)?
                };
                projections.push((alias, projection));
            } else {
                self.aggregates.insert(key, loader);
            }
        }
        Ok((query, projections))
    }

    pub(in crate::database::eloquent) fn has_loads(&self) -> bool {
        !self.relations.is_empty() || !self.aggregates.is_empty()
    }

    pub(in crate::database::eloquent) fn with_aggregate(
        mut self,
        key: AggregateKey,
        loader: Arc<dyn EagerLoad<M>>,
    ) -> Self {
        self.aggregates.insert(key, loader);
        self
    }

    /// 按注册顺序读取预加载关系名称。
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.relations.keys().map(String::as_str)
    }

    #[must_use]
    pub fn with(self, name: impl Into<String>, relation: impl Relation<Parent = M>) -> Self {
        self.with_loader(name, Arc::new(relation))
    }

    pub(in crate::database::eloquent) fn with_loader(
        mut self,
        name: impl Into<String>,
        loader: Arc<dyn EagerLoad<M>>,
    ) -> Self {
        self.insert(name.into(), loader);
        self
    }

    pub(in crate::database::eloquent) fn extend(&mut self, other: Self) {
        for (name, loader) in other.relations {
            self.insert(name, loader);
        }
        self.aggregates.extend(other.aggregates);
    }

    fn insert(&mut self, name: String, loader: Arc<dyn EagerLoad<M>>) {
        let loader = self
            .relations
            .get(&name)
            .and_then(|existing| existing.merge(loader.as_ref()))
            .unwrap_or(loader);
        self.relations.insert(name, loader);
    }

    #[must_use]
    pub fn without(mut self, names: &[&str]) -> Self {
        for name in names {
            self.relations.shift_remove(*name);
        }
        self
    }
}
