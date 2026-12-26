use std::sync::Arc;

use crate::database::{
    Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode,
    Transaction, Value,
    eloquent::{
        Attributes, Builder, ChildQuery, Column, MassUpdateBuilder, MassUpdateModel, Model,
        RelationBuilder,
    },
    query,
};

use super::RelatedValues;

use super::{
    ExistenceRelation, HasMany, OneOfManyAggregate, Relation,
    default_model::{ConfigureDefault, match_defaults},
    one_of_many::OneOfMany,
};

/// Links a parent key to the first related model with a matching foreign key.
pub struct HasOne<P: Model, R: Model>(
    pub(super) HasMany<P, R>,
    Option<Arc<ConfigureDefault<P, R>>>,
);

impl<P: Model, R: Model> Clone for HasOne<P, R> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), self.1.clone())
    }
}

impl<P: Model, R: Model> HasOne<P, R> {
    pub const fn new(local_key: &'static str, foreign_key: &'static str) -> Self {
        HasMany::new(local_key, foreign_key).one()
    }

    pub(super) const fn from_many(relation: HasMany<P, R>) -> Self {
        Self(relation, None)
    }

    pub(in crate::database::eloquent) fn into_create_relation(self) -> HasMany<P, R> {
        self.0
    }

    #[doc(hidden)]
    pub fn __bind_model(self, parent: &P) -> Self {
        Self(self.0.__bind_model(parent), self.1)
    }

    #[doc(hidden)]
    pub fn __bound_child_query(self, parent: &P) -> ChildQuery<Self> {
        let descriptor = self.__bind_model(parent);
        ChildQuery::with_child_descriptor(descriptor.clone().query(), descriptor)
    }

    /// 查询绑定父模型的关联记录。单选聚合在调用方追加筛选前完成。
    #[must_use]
    pub fn query(self) -> RelationBuilder<R> {
        self.0.query()
    }

    /// 筛选绑定父模型的关联记录。
    #[must_use]
    pub fn filter(self, conditions: impl Into<query::Conditions>) -> RelationBuilder<R> {
        self.query().filter(conditions)
    }

    /// 对绑定父模型的关联记录排序。
    #[must_use]
    pub fn order_by(self, order: impl Into<query::Order>) -> RelationBuilder<R> {
        self.query().order_by(order)
    }

    /// 取得绑定父模型的首条关联记录。
    #[track_caller]
    pub fn first(self) -> impl Future<Output = DatabaseResult<Option<R>>> {
        self.query().first()
    }

    /// 取得首条关联记录上的指定列。
    #[track_caller]
    pub fn value<T: QueryDecode>(
        self,
        column: Column<R, T>,
    ) -> impl Future<Output = DatabaseResult<Option<T>>> {
        self.query().value(column)
    }

    /// 统计绑定父模型的关联记录。
    #[track_caller]
    pub fn count(self) -> impl Future<Output = DatabaseResult<u64>> {
        self.query().count()
    }

    /// 更新绑定父模型选中的单个关联模型。
    #[track_caller]
    pub fn update(&self) -> R::MassUpdate
    where
        R: MassUpdateModel,
    {
        let query = self.0.bound_update_query().and_then(|query| {
            query
                .map(|query| self.0.0.select_one(query).map(|query| query.limit(1)))
                .transpose()
        });
        MassUpdateBuilder::for_relation(query).into()
    }

    /// Configures an unsaved related model when there is no matching row.
    #[must_use]
    pub fn with_default(mut self, configure: impl Fn(&mut R, &P) + Send + Sync + 'static) -> Self {
        self.1 = Some(Arc::new(configure));
        self
    }

    /// Hydrates the named inverse relation from the parent already in memory.
    #[must_use]
    pub fn chaperone(self, relation: &'static str) -> Self {
        Self(self.0.chaperone(relation), self.1)
    }

    #[must_use]
    pub fn inverse(self, relation: &'static str) -> Self {
        self.chaperone(relation)
    }

    #[must_use]
    pub fn without_chaperone(self) -> Self {
        Self(self.0.without_chaperone(), self.1)
    }

    #[must_use]
    pub fn without_inverse(self) -> Self {
        self.without_chaperone()
    }

    /// Applies constraints and nested eager loads to the related query.
    #[must_use]
    pub fn constrain(
        mut self,
        configure: impl Fn(Builder<'static, R>) -> Builder<'static, R> + Send + Sync + 'static,
    ) -> Self {
        self.0 = self.0.constrain(configure);
        self
    }

    query_callers! {
    pub async fn is(&self, parent: &P, related: Option<&R>) -> DatabaseResult<bool> {
        match related {
            Some(related) => self.0.0.matches_selected(parent, related).await,
            None => Ok(false),
        }
    }

    pub async fn is_not(&self, parent: &P, related: Option<&R>) -> DatabaseResult<bool> {
        Ok(!self.is(parent, related).await?)
    }
    }

    #[must_use]
    pub fn latest_of_many<'a>(mut self, columns: impl Into<super::OneOfManyColumns<'a>>) -> Self {
        self.0.0.selection = Some(OneOfMany::shortcut::<R>(
            columns.into(),
            OneOfManyAggregate::Max,
        ));
        self
    }

    #[must_use]
    pub fn oldest_of_many<'a>(mut self, columns: impl Into<super::OneOfManyColumns<'a>>) -> Self {
        self.0.0.selection = Some(OneOfMany::shortcut::<R>(
            columns.into(),
            OneOfManyAggregate::Min,
        ));
        self
    }

    #[must_use]
    pub fn of_many(mut self, columns: &[(&'static str, OneOfManyAggregate)]) -> Self {
        self.0.0.selection = Some(OneOfMany::new::<R>(
            columns.iter().copied(),
            OneOfManyAggregate::Max,
        ));
        self
    }

    #[must_use]
    pub fn of_many_by(mut self, column: &'static str, aggregate: OneOfManyAggregate) -> Self {
        self.0.0.selection = Some(OneOfMany::new::<R>([(column, aggregate)], aggregate));
        self
    }

    pub fn where_candidates(
        mut self,
        filter: impl Fn(query::Conditions) -> query::Conditions + Send + Sync + 'static,
    ) -> DatabaseResult<Self> {
        self.0
            .0
            .selection
            .as_mut()
            .ok_or(DatabaseError::InvalidQuery(
                "configure one-of-many before its candidates",
            ))?
            .filter(filter);
        Ok(self)
    }

    query_callers! {
    /// Writes related rows, assigning the parent key and any morph discriminator.
    pub async fn upsert(
        &self,
        parent: &P,
        rows: Vec<Attributes>,
        unique_by: &[&str],
        update: Option<&[&str]>,
    ) -> DatabaseResult<u64> {
        self.0.upsert(parent, rows, unique_by, update).await
    }
    }

    pub(in crate::database::eloquent) fn factory_attributes(
        &self,
        parent: &P,
    ) -> DatabaseResult<(Attributes, Attributes)> {
        self.0.factory_attributes(parent)
    }

    #[doc(hidden)]
    pub fn __named_factory(self, name: &'static str) -> Self {
        Self(self.0.__named_factory(name), self.1)
    }

    pub(in crate::database::eloquent) fn factory_name(&self) -> Option<&'static str> {
        self.0.factory_name()
    }

    pub(in crate::database::eloquent) async fn save_factory_child(
        &self,
        parent: &P,
        model: &mut R,
    ) -> DatabaseResult<bool> {
        self.0.save_factory_child(parent, model).await
    }

    query_callers! {
    pub async fn save(&self, parent: &P, model: &mut R) -> DatabaseResult<bool> {
        self.0.save(parent, model).await
    }
    }

    /// Constructs an unsaved child with the relationship attributes.
    pub async fn make(&self, parent: &P, attributes: Attributes) -> DatabaseResult<R> {
        self.0.make(parent, attributes).await
    }

    /// Constructs unsaved children in input order.
    pub async fn make_many(
        &self,
        parent: &P,
        records: impl IntoIterator<Item = Attributes, IntoIter: Send> + Send,
    ) -> DatabaseResult<crate::database::eloquent::Collection<R>> {
        self.0.make_many(parent, records).await
    }

    /// Reads this parent's related models in ordered batches.
    #[track_caller]
    pub fn chunk<Fut>(
        &self,
        parent: &P,
        count: u64,
        callback: impl FnMut(crate::database::eloquent::Collection<R>, u64) -> Fut,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        self.0.chunk(parent, count, callback)
    }

    super::key_chunks::key_chunks!(forward 0);
    super::pagination::relation_pages!();

    pub(super) fn pagination_target(
        &self,
        parent: &P,
    ) -> DatabaseResult<Option<Builder<'static, R>>> {
        self.0.single_pagination_query(parent).map(Some)
    }

    super::key_chunks::lazy_chunks!(forward 0);

    #[track_caller]
    pub fn cursor<'a>(&'a self, parent: &'a P) -> DatabaseCursor<'a, R> {
        self.0.cursor(parent)
    }

    query_callers! {
    pub async fn find_or_new(&self, parent: &P, key: impl Into<Value> + Send) -> DatabaseResult<R> {
        self.0.find_or_new(parent, key).await
    }
    }

    super::lookup::relation_lookup!(.0);

    query_callers! {
    pub async fn first_or_new<'a>(
        &self,
        parent: &P,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> DatabaseResult<R> {
        self.0.first_or_new(parent, attributes, values).await
    }

    pub async fn first_or_create<'a>(
        &self,
        parent: &P,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> DatabaseResult<R> {
        self.0.first_or_create(parent, attributes, values).await
    }

    pub async fn create_or_first<'a>(
        &self,
        parent: &P,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> DatabaseResult<R> {
        self.0.create_or_first(parent, attributes, values).await
    }

    pub async fn update_or_create<'a>(
        &self,
        parent: &P,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> DatabaseResult<R> {
        self.0.update_or_create(parent, attributes, values).await
    }

    pub async fn restore_or_create<'a>(
        &self,
        parent: &P,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> DatabaseResult<R> {
        self.0.restore_or_create(parent, attributes, values).await
    }

    pub async fn create_or_restore<'a>(
        &self,
        parent: &P,
        attributes: Attributes,
        values: impl Into<RelatedValues<'a>> + Send,
    ) -> DatabaseResult<R> {
        self.0.create_or_restore(parent, attributes, values).await
    }

    pub async fn increment_or_create(
        &self,
        parent: &P,
        attributes: Attributes,
        column: &str,
        default: impl Into<Value>,
        step: impl Into<Value>,
        extra: Attributes,
    ) -> DatabaseResult<R> {
        self.0
            .increment_or_create(parent, attributes, column, default, step, extra)
            .await
    }

    pub async fn save_quietly(&self, parent: &P, model: &mut R) -> DatabaseResult<bool> {
        self.0.save_quietly(parent, model).await
    }

    pub async fn save_many(&self, parent: &P, models: &mut [R]) -> DatabaseResult<()> {
        self.0.save_many(parent, models).await
    }

    pub async fn save_many_quietly(&self, parent: &P, models: &mut [R]) -> DatabaseResult<()> {
        self.0.save_many_quietly(parent, models).await
    }

    pub async fn create_quietly(&self, parent: &P, attributes: Attributes) -> DatabaseResult<R> {
        self.0.create_quietly(parent, attributes).await
    }

    pub async fn create_many(
        &self,
        parent: &P,
        records: impl IntoIterator<Item = Attributes, IntoIter: Send> + Send,
    ) -> DatabaseResult<Vec<R>> {
        self.0.create_many(parent, records).await
    }

    pub async fn create_many_quietly(
        &self,
        parent: &P,
        records: impl IntoIterator<Item = Attributes, IntoIter: Send> + Send,
    ) -> DatabaseResult<Vec<R>> {
        self.0.create_many_quietly(parent, records).await
    }

    pub async fn force_create(&self, parent: &P, attributes: Attributes) -> DatabaseResult<R> {
        self.0.force_create(parent, attributes).await
    }

    pub async fn force_create_quietly(
        &self,
        parent: &P,
        attributes: Attributes,
    ) -> DatabaseResult<R> {
        self.0.force_create_quietly(parent, attributes).await
    }

    pub async fn force_create_many(
        &self,
        parent: &P,
        records: impl IntoIterator<Item = Attributes, IntoIter: Send> + Send,
    ) -> DatabaseResult<Vec<R>> {
        self.0.force_create_many(parent, records).await
    }

    pub async fn force_create_many_quietly(
        &self,
        parent: &P,
        records: impl IntoIterator<Item = Attributes, IntoIter: Send> + Send,
    ) -> DatabaseResult<Vec<R>> {
        self.0.force_create_many_quietly(parent, records).await
    }

    pub async fn create(&self, parent: &P, attributes: Attributes) -> DatabaseResult<R> {
        self.0.create(parent, attributes).await
    }
    }
}

impl<P: Model, R: Model> Relation for HasOne<P, R> {
    type Parent = P;
    type Output = Option<Arc<R>>;

    fn attach_autoload(outputs: &mut [Self::Output]) {
        super::super::detached_autoload::attach_outputs(outputs);
    }

    fn push_loaded<'a>(
        output: &'a Self::Output,
        context: &'a mut super::PushContext,
    ) -> DatabaseFuture<'a, (Option<Self::Output>, DatabaseResult<bool>)> {
        Box::pin(context.push_one(output))
    }

    fn autoload_output(output: &Self::Output) -> Option<Self::Output> {
        Some(output.clone())
    }

    fn serialize(output: &Self::Output) -> DatabaseResult<Option<serde_json::Value>> {
        super::super::serialization::one(output)
    }

    fn queueable_relations(output: &Self::Output) -> Vec<String> {
        output
            .as_deref()
            .map_or_else(Vec::new, Model::get_queueable_relations)
    }

    fn match_results<'a>(
        &'a self,
        parents: &'a [&'a P],
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
        Box::pin(crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            self.match_results(parents, None),
        ))
    }

    fn match_results_in_transaction<'a>(
        &'a self,
        parents: &'a [&'a P],
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<Self::Output>>> {
        Box::pin(crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            self.match_results(parents, Some(transaction)),
        ))
    }
}

impl<P: Model, R: Model> HasOne<P, R> {
    fn match_results<'a>(
        &'a self,
        parents: &'a [&'a P],
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<<Self as Relation>::Output>>> {
        Box::pin(async move {
            let matches = match transaction {
                Some(tx) => self.0.match_results_in_transaction(parents, tx),
                None => self.0.match_results(parents),
            }
            .await?;
            let keys = &self.0.0;
            let mut results = match_defaults(
                parents,
                matches.into_iter().map(|rows| rows.into_iter().next()),
                self.1.as_deref(),
                keys,
                |parent| {
                    let key = parent
                        .get_attribute(keys.parent)
                        .cloned()
                        .unwrap_or(Value::Null);
                    let mut attributes = Attributes::from([(keys.related.into(), key)]);
                    if let Some((column, alias)) = keys.discriminator {
                        attributes.insert(column.into(), alias.into());
                    }
                    attributes
                },
            )?;
            if keys.inverse.is_some() {
                for (parent, child) in parents.iter().zip(&mut results) {
                    if let Some(child) = child.as_mut().and_then(Arc::get_mut)
                        && !child.state().exists()
                    {
                        keys.hydrate_inverse(parent, child);
                    }
                }
            }
            Ok(results)
        })
    }
}

impl<P: Model, R: Model> ExistenceRelation for HasOne<P, R> {
    fn get_relation_existence_query(
        &self,
        connection: &Connection,
        parent_table: &str,
    ) -> DatabaseResult<query::Builder<'static>> {
        self.0.0.existence_query(connection, parent_table)
    }
}

impl<P: Model, R: Model> super::NestedRelation for HasOne<P, R> {
    type Related = R;
    const __LIMIT_BOUND_UPDATE_TO_ONE: bool = true;

    fn aggregate_source(&self, parents: &[&P]) -> DatabaseResult<super::RelationCountQuery> {
        self.0.0.direct_aggregate_source(parents)
    }

    fn __aggregate_subquery(
        &self,
        connection: &Connection,
        parent_table: &str,
        operation: super::super::RelationAggregate<'_>,
    ) -> DatabaseResult<Option<query::Builder<'static>>> {
        self.0
            .0
            .aggregate_subquery(connection, parent_table, operation)
    }

    fn resolve_route_child<'a>(
        &'a self,
        parent: &'a P,
        binding: crate::routing::BindingContext<'a>,
    ) -> crate::http::HttpFuture<'a, Result<Option<R>, crate::http::HttpError>> {
        Box::pin(async move {
            let query = self.0.single_pagination_query(parent)?;
            Ok(super::super::route_binding::lookup(query, binding).await?)
        })
    }

    fn with_nested(mut self, nested: super::super::EagerLoads<R>) -> Self {
        self.0.0.with_nested(nested);
        self
    }

    fn with_eager_query(
        mut self,
        query: std::sync::Arc<super::super::Builder<'static, R>>,
    ) -> DatabaseResult<Self> {
        self.0.0.eager_query = Some(query);
        Ok(self)
    }

    fn with_path_columns(mut self, columns: Vec<String>) -> DatabaseResult<Self> {
        self.0
            .0
            .append_constraint(move |query| query.select_path_columns(&columns));
        Ok(self)
    }

    fn with_path_constraint(
        self,
        constraint: impl Fn(
            crate::database::query::Conditions,
            &str,
        ) -> crate::database::query::Conditions
        + Send
        + Sync
        + 'static,
    ) -> DatabaseResult<Self> {
        Ok(super::ConstrainableRelation::constrain_query(
            self,
            move |query| query.with_path_constraint(&constraint),
        ))
    }
}

impl<P: Model, R: Model> super::ConstrainableRelation for HasOne<P, R> {
    type Related = R;

    fn constrain_query(
        mut self,
        configure: impl Fn(Builder<'static, R>) -> Builder<'static, R> + Send + Sync + 'static,
    ) -> Self {
        self.0.0.append_constraint(configure);
        self
    }

    fn __apply_declared_conditions(mut self, conditions: query::Conditions) -> Self {
        if let Some(selection) = &mut self.0.0.selection {
            selection.constrain_declared_candidates(conditions.clone());
        }
        self.0
            .0
            .append_constraint(move |query| query.with_declared_filter(conditions.clone()));
        self
    }
}
impl<P: Model, R: crate::database::eloquent::CreateModel> crate::database::eloquent::CreateTarget
    for HasOne<P, R>
{
    type Related = R;

    #[track_caller]
    fn __create_target(self) -> R::Builder {
        crate::database::eloquent::CreateTarget::__create_target(self.0)
    }
}
