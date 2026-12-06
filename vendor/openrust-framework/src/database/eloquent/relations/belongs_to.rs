use futures_util::TryStreamExt as _;
use std::sync::Arc;

use crate::database::{
    Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode,
    Transaction, Value,
    eloquent::{
        Attributes, Builder, Column, CreateMany, CreateModel, CreateTarget, IntoCreate,
        MassUpdateBuilder, MassUpdateModel, Model, RelationBuilder, touches::TouchedOwners,
    },
    query,
};

use super::super::concerns::has_relationships::update_association_cache;

use super::{
    ExistenceRelation, Relation,
    default_model::{ConfigureDefault, match_defaults, new_default},
    relation::RelationKeys,
};

/// Resolves a model's foreign key against a related owner's key.
pub struct BelongsTo<P: Model, R: Model>(
    RelationKeys<P, R>,
    Option<Box<ConfigureDefault<P, R>>>,
    Option<&'static str>,
);

impl<P: Model, R: CreateModel> BelongsTo<P, R> {
    /// 在所属查询的连接上开始创建模型。调用方可另行将新模型关联到当前记录。
    #[track_caller]
    pub fn create(self) -> R::Builder {
        self.query().create()
    }

    /// 在所属查询的连接上使用一个事务创建多条记录。
    #[track_caller]
    pub fn create_many<V: IntoCreate<R>>(
        self,
        creates: impl IntoIterator<Item = V>,
    ) -> CreateMany<R> {
        self.query().create_many(creates)
    }
}

impl<P: Model, R: CreateModel> CreateTarget for BelongsTo<P, R> {
    type Related = R;

    #[track_caller]
    fn __create_target(self) -> R::Builder {
        self.query().__create_target()
    }
}

impl<P: Model, R: Model> BelongsTo<P, R> {
    pub(in crate::database::eloquent) fn identity_columns(&self) -> (&'static str, &'static str) {
        (self.0.parent, self.0.related)
    }

    pub(in crate::database::eloquent) fn factory_name(&self) -> Option<&'static str> {
        self.2
    }

    pub const fn new(foreign_key: &'static str, owner_key: &'static str) -> Self {
        Self(RelationKeys::new(foreign_key, owner_key), None, None)
    }

    #[doc(hidden)]
    pub fn __bind_model(mut self, child: &P) -> Self {
        self.0.bind_parent(child);
        self
    }

    /// 根据已绑定模型的外键查询所属模型。
    #[must_use]
    pub fn query(self) -> RelationBuilder<R> {
        self.0.bound_owner_query().map_or_else(
            |error| Builder::failed_relation(error).with_mode(),
            Builder::with_mode,
        )
    }

    /// 在所属关系约束内追加筛选条件。
    #[must_use]
    pub fn filter(self, conditions: impl Into<query::Conditions>) -> RelationBuilder<R> {
        self.query().filter(conditions)
    }

    /// 对所属关系的查询结果排序。
    #[must_use]
    pub fn order_by(self, order: impl Into<query::Order>) -> RelationBuilder<R> {
        self.query().order_by(order)
    }

    /// 获取匹配外键的首个所属模型。
    #[track_caller]
    pub fn first(self) -> impl Future<Output = DatabaseResult<Option<R>>> {
        self.query().first()
    }

    /// 要求外键恰好匹配一个所属模型。
    #[track_caller]
    pub fn sole(self) -> impl Future<Output = DatabaseResult<R>> {
        self.query().sole()
    }

    /// 统计匹配所属关系的记录。
    #[track_caller]
    pub fn count(self) -> impl Future<Output = DatabaseResult<u64>> {
        self.query().count()
    }

    /// 读取首个匹配所属模型上的指定列。
    #[track_caller]
    pub fn value<T: QueryDecode>(
        self,
        column: Column<R, T>,
    ) -> impl Future<Output = DatabaseResult<Option<T>>> {
        self.query().value(column)
    }

    /// 更新绑定子模型的外键所指向的模型。
    #[track_caller]
    pub fn update(&self) -> R::MassUpdate
    where
        R: MassUpdateModel,
    {
        let query = self
            .0
            .bound_parent()
            .and_then(|child| self.0.owner_query(&child));
        MassUpdateBuilder::for_relation(query).into()
    }

    /// Processes persisted owners that match the child's foreign key.
    #[track_caller]
    pub fn chunk<Fut>(
        &self,
        child: &P,
        count: u64,
        callback: impl FnMut(crate::database::eloquent::Collection<R>, u64) -> Fut,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            if count == 0 {
                return Err(DatabaseError::InvalidQuery("chunk size must be positive"));
            }
            let Some(query) = self.0.owner_query(child)? else {
                return Ok(true);
            };
            query.chunk_with(count, callback).await
        })
    }

    super::pagination::relation_pages!();

    fn pagination_target(&self, parent: &P) -> DatabaseResult<Option<Builder<'static, R>>> {
        self.0.owner_query(parent)
    }

    super::key_chunks::lazy_chunks!(R);

    pub(super) fn relation_chunk_rows<'a>(
        &'a self,
        parent: &'a P,
        chunk_size: u64,
        key: Option<(Option<&'a str>, Option<&'a str>, bool)>,
        lazy: bool,
    ) -> DatabaseCursor<'a, R> {
        Box::pin(async_stream::try_stream! {
            if chunk_size == 0 {
                Err(DatabaseError::InvalidQuery("chunk size must be positive"))?;
            }
            let Some(query) = self.0.owner_query(parent)? else { return };
            let mut models = if let Some((column, alias, descending)) = key {
                query.lazy_by_key(chunk_size, column, alias, descending)
            } else {
                crate::database::query::flatten_batches(
                    query.chunk_collections_using(chunk_size, None, lazy, |_, _| Ok(())),
                    |models| models,
                )
            };
            while let Some(model) = models.try_next().await? {
                yield model;
            }
        })
    }

    #[track_caller]
    pub fn each<Fut>(
        &self,
        parent: &P,
        callback: impl FnMut(R, crate::support::ArrayKey) -> Fut,
        count: u64,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            if count == 0 {
                return Err(DatabaseError::InvalidQuery("chunk size must be positive"));
            }
            let Some(query) = self.0.owner_query(parent)? else {
                return Ok(true);
            };
            query.each(callback, count).await
        })
    }

    #[track_caller]
    pub fn each_by_id<Fut>(
        &self,
        parent: &P,
        callback: impl FnMut(R, i64) -> Fut,
        count: u64,
        column: Option<&str>,
        alias: Option<&str>,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            if count == 0 {
                return Err(DatabaseError::InvalidQuery("chunk size must be positive"));
            }
            let Some(query) = self.0.owner_query(parent)? else {
                return Ok(true);
            };
            query.each_by_id(callback, count, column, alias).await
        })
    }

    super::key_chunks::key_chunks!(crate::database::eloquent::Collection<R>);

    #[track_caller]
    pub fn ordered_chunk_by_id<Fut>(
        &self,
        parent: &P,
        count: u64,
        callback: impl FnMut(crate::database::eloquent::Collection<R>, u64) -> Fut,
        column: Option<&str>,
        alias: Option<&str>,
        descending: bool,
    ) -> impl Future<Output = DatabaseResult<bool>>
    where
        Fut: Future<Output = DatabaseResult<bool>>,
    {
        crate::database::events::with_query_caller(std::panic::Location::caller(), async move {
            if count == 0 {
                return Err(DatabaseError::InvalidQuery("chunk size must be positive"));
            }
            let Some(query) = self.0.owner_query(parent)? else {
                return Ok(true);
            };
            query
                .ordered_chunk_by_id(count, callback, column, alias, descending)
                .await
        })
    }

    /// Streams the persisted owner when a foreign key is present.
    #[track_caller]
    pub fn cursor<'a>(&'a self, child: &'a P) -> DatabaseCursor<'a, R> {
        Box::pin(crate::database::events::stream_with_query_caller(
            std::panic::Location::caller(),
            async_stream::try_stream! {
                if let Some(query) = self.0.owner_query(child)? {
                    let mut models = query.cursor();
                    while let Some(model) = models.try_next().await? {
                        yield model;
                    }
                }
            },
        ))
    }

    /// Names the relationship cache entry updated by association.
    #[must_use]
    pub const fn named(mut self, name: &'static str) -> Self {
        self.2 = Some(name);
        self
    }

    /// Configures an unsaved owner for children without a matching owner.
    #[must_use]
    pub fn with_default(mut self, configure: impl Fn(&mut R, &P) + Send + Sync + 'static) -> Self {
        self.1 = Some(Box::new(configure));
        self
    }

    /// Applies constraints and nested eager loads to the related query.
    #[must_use]
    pub fn constrain(
        mut self,
        configure: impl Fn(Builder<'static, R>) -> Builder<'static, R> + Send + Sync + 'static,
    ) -> Self {
        self.0.constrain(configure);
        self
    }

    /// Compares the configured foreign and owner keys without loading the relation.
    pub fn is(&self, parent: &P, related: Option<&R>) -> bool {
        related.is_some_and(|related| self.0.matches_identity(parent, related))
    }

    pub fn is_not(&self, parent: &P, related: Option<&R>) -> bool {
        !self.is(parent, related)
    }

    query_callers! {
    /// 更新反向关联的所有者时间戳，不加载关联模型。
    pub async fn touch(&self, child: &P) -> DatabaseResult<()> {
        if !R::is_ignoring_touch()
            && let Some(owner) = self.0.owner_query(child)?
        {
            owner.without_global_scopes().update(Attributes::new()).await?;
        }
        Ok(())
    }

    /// Writes the owner table using the supplied rows and conflict columns.
    pub async fn upsert(
        &self,
        parent: &P,
        rows: Vec<Attributes>,
        unique_by: &[&str],
        update: Option<&[&str]>,
    ) -> DatabaseResult<u64> {
        if rows.is_empty() {
            return Ok(0);
        }
        let connection = self.0.connection(parent)?;
        self.0
            .configure(R::query_on(&connection))?
            .upsert(rows, unique_by, update)
            .await
    }
    }

    pub fn associate(&self, model: &mut P, related: &R) -> DatabaseResult<()> {
        let value = self.association_key(model, related)?.clone();
        update_association_cache::<Self>(model, self.2, || {
            Some(Some(Arc::new(R::from_state(related.state().clone()))))
        });
        model.set_attribute(self.0.parent, value);
        Ok(())
    }

    pub(in crate::database::eloquent) fn association_key<'a>(
        &self,
        model: &P,
        related: &'a R,
    ) -> DatabaseResult<&'a Value> {
        let value = related
            .get_attribute(self.0.related)
            .filter(|value| !matches!(value, Value::Null))
            .ok_or(DatabaseError::InvalidQuery("relationship owner key"))?;
        if let (Some(parent), Some(owner)) =
            (&model.state().connection, &related.state().connection)
            && !parent.same_query_source(owner)
            && R::metadata().connection.is_none()
        {
            return Err(DatabaseError::InvalidQuery(
                "mixed relationship connections",
            ));
        }
        Ok(value)
    }

    pub(in crate::database::eloquent) fn hold_created_owner(
        &self,
        model: &mut P,
        related: Arc<R>,
        name: &'static str,
    ) -> DatabaseResult<()> {
        let key = self.association_key(model, &related)?;
        if super::relation::dictionary_key(model.get_attribute(self.0.parent))?
            == super::relation::dictionary_key(Some(key))?
        {
            model.set_relation::<Self>(name, Some(related));
        }
        Ok(())
    }

    /// Sets the foreign key and invalidates the cached owner.
    pub fn associate_key(&self, model: &mut P, key: impl Into<Value>) {
        update_association_cache::<Self>(model, self.2, || None);
        model.set_attribute(self.0.parent, key);
    }

    pub fn dissociate(&self, model: &mut P) {
        update_association_cache::<Self>(model, self.2, || Some(None));
        model.set_attribute(self.0.parent, Value::Null);
    }

    /// Alias for `dissociate`.
    pub fn disassociate(&self, model: &mut P) {
        self.dissociate(model);
    }

    pub(in crate::database::eloquent) async fn touch_owner(
        &self,
        model: &P,
        attributes: &Attributes,
        visited: &mut TouchedOwners,
        transaction: Option<&mut Transaction>,
    ) -> DatabaseResult<()> {
        self.0
            .touch_owner(model, attributes, visited, transaction)
            .await
    }
}

impl<P: Model, R: Model> Relation for BelongsTo<P, R> {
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

    fn get_results<'a>(
        &'a self,
        parent: &'a P,
    ) -> DatabaseFuture<'a, DatabaseResult<Self::Output>> {
        Box::pin(crate::database::events::with_query_caller(
            std::panic::Location::caller(),
            async move {
                if let Some(query) = self.0.owner_query(parent)?
                    && let Some(owner) = query.first().await?
                {
                    return Ok(Some(Arc::new(owner)));
                }
                self.1
                    .as_deref()
                    .map(|configure| new_default(parent, configure, &self.0, Attributes::new()))
                    .transpose()
            },
        ))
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

impl<P: Model, R: Model> BelongsTo<P, R> {
    fn match_results<'a>(
        &'a self,
        parents: &'a [&'a P],
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<<Self as Relation>::Output>>> {
        Box::pin(async move {
            let matches = self.0.match_many(parents, transaction).await?;
            match_defaults(
                parents,
                matches.into_iter().map(|rows| rows.into_iter().last()),
                self.1.as_deref(),
                &self.0,
                |_| Attributes::new(),
            )
        })
    }
}

impl<P: Model, R: Model> ExistenceRelation for BelongsTo<P, R> {
    fn get_relation_existence_query(
        &self,
        connection: &Connection,
        parent_table: &str,
    ) -> DatabaseResult<query::Builder<'static>> {
        self.0.existence_query(connection, parent_table)
    }
}

impl<P: Model, R: Model> super::NestedRelation for BelongsTo<P, R> {
    type Related = R;

    fn aggregate_source(&self, parents: &[&P]) -> DatabaseResult<super::RelationCountQuery> {
        self.0.aggregate_source(parents)
    }

    fn resolve_route_child<'a>(
        &'a self,
        parent: &'a P,
        binding: crate::routing::BindingContext<'a>,
    ) -> crate::http::HttpFuture<'a, Result<Option<R>, crate::http::HttpError>> {
        Box::pin(async move {
            let Some(query) = self.0.owner_query(parent)? else {
                return Ok(None);
            };
            Ok(super::super::route_binding::lookup(query, binding).await?)
        })
    }

    fn with_nested(mut self, nested: super::super::EagerLoads<R>) -> Self {
        self.0.with_nested(nested);
        self
    }

    fn with_eager_query(
        mut self,
        query: std::sync::Arc<super::super::Builder<'static, R>>,
    ) -> DatabaseResult<Self> {
        self.0.eager_query = Some(query);
        Ok(self)
    }

    fn with_path_columns(mut self, columns: Vec<String>) -> DatabaseResult<Self> {
        self.0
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

impl<P: Model, R: Model> super::ConstrainableRelation for BelongsTo<P, R> {
    type Related = R;

    fn constrain_query(
        mut self,
        configure: impl Fn(Builder<'static, R>) -> Builder<'static, R> + Send + Sync + 'static,
    ) -> Self {
        self.0.append_constraint(configure);
        self
    }
}
