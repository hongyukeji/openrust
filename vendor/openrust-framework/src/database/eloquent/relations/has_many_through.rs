use futures_util::TryStreamExt as _;
use std::{collections::HashMap, sync::Arc};

use crate::database::{
    Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult, Transaction, Value,
    eloquent::{
        Attributes, Builder, ChildQuery, CreateMany, CreateModel, CreateTarget, IntoCreate, Model,
        ModelState, NamedRelations, RelationBuilder,
        concerns::{
            has_relationships::load_eager_with_transaction, queries_relationships::cast_existence,
        },
    },
    events::with_query_caller,
    query,
};

use crate::pagination::{CursorOptions, CursorPaginator, PageOptions, Paginator, SimplePaginator};

use super::{
    ExistenceRelation, HasOneThrough, Relation, ThroughRelation,
    one_of_many::OneOfMany,
    relation::{ParentKeys, RelationKeys, dictionary_key},
};

struct ThroughLookup<'a> {
    use_writer: bool,
    selection: super::lookup::LookupSelection<'a>,
    include_trashed: bool,
}

type HopScope<M> = dyn Fn(Builder<'static, M>) -> DatabaseResult<Builder<'static, M>> + Send + Sync;

fn owned_model<R: Model>(model: Arc<R>) -> R {
    Arc::try_unwrap(model).unwrap_or_else(|model| R::from_state(model.state().clone()))
}

/// Links a parent to related models through an intermediate model.
pub struct HasManyThrough<P: Model, I: Model, R: Model> {
    pub(super) keys: RelationKeys<P, R>,
    first_key: &'static str,
    second_local_key: &'static str,
    include_trashed_parents: bool,
    intermediate_morph: Option<(&'static str, &'static str)>,
    pub(super) selection: Option<OneOfMany>,
    intermediate_scope: Option<Arc<HopScope<I>>>,
    related_scope: Option<Arc<HopScope<R>>>,
    declaration: Option<(&'static str, &'static str)>,
    declared_filter: Option<query::Conditions>,
    ranked_hop: bool,
}

impl<P: Model, I: Model, R: Model> Clone for HasManyThrough<P, I, R> {
    fn clone(&self) -> Self {
        Self {
            keys: self.keys.clone(),
            first_key: self.first_key,
            second_local_key: self.second_local_key,
            include_trashed_parents: self.include_trashed_parents,
            intermediate_morph: self.intermediate_morph,
            selection: self.selection.clone(),
            intermediate_scope: self.intermediate_scope.clone(),
            related_scope: self.related_scope.clone(),
            declaration: self.declaration,
            declared_filter: self.declared_filter.clone(),
            ranked_hop: self.ranked_hop,
        }
    }
}

impl<P: Model, I: Model, R: CreateModel> HasManyThrough<P, I, R> {
    /// 报告应从哪一个中间模型关系创建记录。
    #[track_caller]
    pub fn create(self) -> R::Builder {
        self.__create_target()
    }

    /// 穿越关系无法确定新记录的中间外键，批量创建在写入前返回错误。
    #[track_caller]
    pub fn create_many<V: IntoCreate<R>>(
        self,
        creates: impl IntoIterator<Item = V>,
    ) -> CreateMany<R> {
        self.query().create_many(creates)
    }
}

impl<P: Model, I: Model, R: CreateModel> CreateTarget for HasManyThrough<P, I, R> {
    type Related = R;

    #[track_caller]
    fn __create_target(self) -> R::Builder {
        self.query().__create_target()
    }
}

impl<P: Model, I: Model, R: Model> HasManyThrough<P, I, R> {
    pub const fn new(
        first_key: &'static str,
        second_key: &'static str,
        local_key: &'static str,
        second_local_key: &'static str,
    ) -> Self {
        Self {
            keys: RelationKeys::new(local_key, second_key),
            first_key,
            second_local_key,
            include_trashed_parents: false,
            intermediate_morph: None,
            selection: None,
            intermediate_scope: None,
            related_scope: None,
            declaration: None,
            declared_filter: None,
            ranked_hop: false,
        }
    }

    #[doc(hidden)]
    pub fn __from_methods<L, D, F, G>(
        _first: F,
        _second: G,
        name: &'static str,
        via: &'static str,
    ) -> Self
    where
        L: ThroughRelation<Parent = P, Related = I> + Relation<Parent = P>,
        D: ThroughRelation<Parent = I, Related = R> + Relation<Parent = I>,
        F: Fn(&P) -> L + 'static,
        G: Fn(&I) -> D + 'static,
    {
        let (_, first) = NamedRelations::<P>::method_descriptor::<F>();
        let (_, second) = NamedRelations::<I>::method_descriptor::<G>();
        let first = first()
            .downcast::<L>()
            .expect("第一跳与已注册关系的类型必须一致");
        let second = second()
            .downcast::<D>()
            .expect("第二跳与已注册关系的类型必须一致");
        let (local_key, first_key, _) = first.keys();
        let (second_local_key, second_key, _) = second.keys();
        let mut relation = Self::new(first_key, second_key, local_key, second_local_key);
        relation.ranked_hop = first.is_ranked() || second.is_ranked();
        relation.intermediate_scope = Some(Arc::new(move |query| first.configure_hop(query)));
        relation.related_scope = Some(Arc::new(move |query| second.configure_hop(query)));
        relation.declaration = Some((name, via));
        relation
    }

    #[doc(hidden)]
    pub fn __bind_model(mut self, parent: &P) -> Self {
        self.keys.bind_parent(parent);
        self
    }

    #[doc(hidden)]
    pub fn __bound_child_query(self, parent: &P) -> ChildQuery<Self> {
        let descriptor = self.__bind_model(parent);
        ChildQuery::with_child_descriptor(descriptor.clone().query(), descriptor)
    }

    /// 从已绑定的父模型经中间表查询目标模型。
    #[must_use]
    pub fn query(self) -> RelationBuilder<R> {
        let result = self
            .keys
            .bound_parent()
            .and_then(|parent| self.pagination_query(&parent, &["*"]));
        match result {
            Ok(query) => {
                let (relation, via) = self
                    .declaration
                    .unwrap_or(("HasManyThrough", I::metadata().table));
                query
                    .with_relation_creation(None, None, move |_| {
                        Err(DatabaseError::ThroughCreation { relation, via })
                    })
                    .with_mode()
            }
            Err(error) => Builder::failed_relation(error).with_mode(),
        }
    }

    /// 为穿越关系的约束查询追加条件。
    #[must_use]
    pub fn filter(self, conditions: impl Into<query::Conditions>) -> RelationBuilder<R> {
        self.query().filter(conditions)
    }

    /// 对穿越关系中的目标记录排序。
    #[must_use]
    pub fn order_by(self, order: impl Into<query::Order>) -> RelationBuilder<R> {
        self.query().order_by(order)
    }

    /// 统计穿越关系中的匹配记录。
    #[track_caller]
    pub fn count(self) -> impl Future<Output = DatabaseResult<u64>> {
        self.query().count()
    }

    pub(super) fn with_intermediate_morph(
        mut self,
        morph: Option<(&'static str, &'static str)>,
    ) -> Self {
        self.intermediate_morph = morph;
        self
    }

    #[must_use]
    pub fn one(self) -> HasOneThrough<P, I, R> {
        HasOneThrough::from_many(self)
    }

    #[must_use]
    pub fn with_trashed_parents(mut self) -> Self {
        self.include_trashed_parents = true;
        self
    }

    #[must_use]
    pub fn constrain(
        mut self,
        configure: impl Fn(Builder<'static, R>) -> Builder<'static, R> + Send + Sync + 'static,
    ) -> Self {
        self.keys.constrain(configure);
        self
    }

    #[track_caller]
    pub fn paginate(
        &self,
        parent: &P,
        per_page: u64,
    ) -> impl Future<Output = DatabaseResult<Paginator<R>>> {
        self.paginate_with(
            parent,
            PageOptions {
                per_page: Some(per_page),
                ..PageOptions::default()
            },
        )
    }

    #[track_caller]
    pub fn paginate_with(
        &self,
        parent: &P,
        options: PageOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<Paginator<R>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_query(parent, options.columns)?
                .paginate_with(options)
                .await
        })
    }

    #[track_caller]
    pub fn simple_paginate(
        &self,
        parent: &P,
        per_page: u64,
    ) -> impl Future<Output = DatabaseResult<SimplePaginator<R>>> {
        self.simple_paginate_with(
            parent,
            PageOptions {
                per_page: Some(per_page),
                ..PageOptions::default()
            },
        )
    }

    #[track_caller]
    pub fn simple_paginate_with(
        &self,
        parent: &P,
        options: PageOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<SimplePaginator<R>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_query(parent, options.columns)?
                .simple_paginate_with(options)
                .await
        })
    }

    #[track_caller]
    pub fn cursor_paginate(
        &self,
        parent: &P,
        per_page: u64,
    ) -> impl Future<Output = DatabaseResult<CursorPaginator<R>>> {
        self.cursor_paginate_with(
            parent,
            CursorOptions {
                per_page: Some(per_page),
                ..CursorOptions::default()
            },
        )
    }

    #[track_caller]
    pub fn cursor_paginate_with(
        &self,
        parent: &P,
        options: CursorOptions<'_>,
    ) -> impl Future<Output = DatabaseResult<CursorPaginator<R>>> {
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_query(parent, options.columns)?
                .cursor_paginate_with(options)
                .await
        })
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
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_query(parent, &["*"])?
                .chunk_with(count, callback)
                .await
        })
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
            let query = self.pagination_query(parent, &["*"])?;
            let mut models = if let Some((column, alias, descending)) = key {
                query.lazy_by_key(chunk_size, column, alias.or(Some(R::metadata().primary_key)), descending)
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
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_query(parent, &["*"])?
                .each(callback, count)
                .await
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
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_query(parent, &["*"])?
                .each_by_id(
                    callback,
                    count,
                    column,
                    alias.or(Some(R::metadata().primary_key)),
                )
                .await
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
        with_query_caller(std::panic::Location::caller(), async move {
            self.pagination_query(parent, &["*"])?
                .ordered_chunk_by_id(
                    count,
                    callback,
                    column,
                    alias.or(Some(R::metadata().primary_key)),
                    descending,
                )
                .await
        })
    }

    /// Streams related models across the constrained intermediate join.
    #[track_caller]
    pub fn cursor<'a>(&'a self, parent: &'a P) -> DatabaseCursor<'a, R> {
        Box::pin(crate::database::events::stream_with_query_caller(
            std::panic::Location::caller(),
            async_stream::try_stream! {
                let query = self.pagination_query(parent, &["*"])?;
                let mut models = query.cursor();
                while let Some(model) = models.try_next().await? {
                    yield model;
                }
            },
        ))
    }

    fn pagination_query(
        &self,
        parent: &P,
        columns: &[&str],
    ) -> DatabaseResult<Builder<'static, R>> {
        let connection = self.keys.connection(parent)?;
        let query = R::query_on(&connection);
        let projection = query.qualify_column("*");
        let query = if columns.is_empty() || columns == ["*"] {
            query.with_relation_projection(&projection)
        } else {
            let columns: Vec<_> = columns
                .iter()
                .map(|column| query.qualify_column(column))
                .collect();
            query.select_relation_columns(columns.iter().map(String::as_str))
        };
        let query = self.configure_related(query)?;
        let join = self.join(&query, None, &connection)?;
        let query = self.select_one(query, &join, &connection)?;
        let keys = ParentKeys::new(&[parent], self.keys.parent)?;
        query
            .restrict_relation(&join.match_key, &keys.bindings)
            .try_map_relation_query(|query| join.apply(query))
    }

    fn configure_related(&self, query: Builder<'static, R>) -> DatabaseResult<Builder<'static, R>> {
        self.keys.configure(self.apply_related_hop(query)?)
    }

    fn apply_related_hop(&self, query: Builder<'static, R>) -> DatabaseResult<Builder<'static, R>> {
        match &self.related_scope {
            Some(scope) => query.require_relation_scope(scope.as_ref()),
            None => Ok(query),
        }
    }

    fn join(
        &self,
        related: &Builder<'_, R>,
        parent_table: Option<&str>,
        connection: &Connection,
    ) -> DatabaseResult<ThroughJoin> {
        if self.ranked_hop {
            return Err(DatabaseError::InvalidQuery(
                "穿越关系的两跳必须是未排序选行的直接关系",
            ));
        }
        let intermediate = I::metadata();
        if intermediate
            .connection
            .is_some_and(|name| name != connection.get_name())
        {
            return Err(DatabaseError::InvalidQuery(
                "through models require one joined connection",
            ));
        }
        let related_table = related.table_name();
        let table = intermediate.table;
        let mut alias = table;
        if table == related_table || parent_table == Some(table) {
            alias = ["orm_reserved_1", "orm_reserved_2", "orm_reserved_3"]
                .into_iter()
                .find(|alias| *alias != related_table && Some(*alias) != parent_table)
                .expect("three aliases for two tables");
        }
        let source = if alias == table {
            table.into()
        } else {
            format!("{table} as {alias}")
        };
        let scope = self
            .intermediate_scope
            .as_ref()
            .map(|configure| {
                let mut query = I::query_on(connection);
                if self.include_trashed_parents {
                    query = query.with_trashed();
                }
                let query = configure(query)?;
                let key = query.qualify_column(intermediate.primary_key);
                Ok::<_, DatabaseError>((
                    format!("{alias}.{}", intermediate.primary_key),
                    query.scoped()?.0.select([key]),
                ))
            })
            .transpose()?;
        let declared_filter = self.declared_filter.clone().map(|mut filter| {
            filter.qualify_relation_columns(Some(R::metadata().table), related_table);
            if table != R::metadata().table {
                filter.qualify_relation_columns(Some(table), alias);
            }
            filter
        });
        Ok(ThroughJoin {
            source,
            alias,
            match_key: format!("{alias}.{}", self.first_key),
            intermediate_key: format!("{alias}.{}", self.second_local_key),
            related_key: related.qualify_column(self.keys.related),
            scope,
            declared_filter,
            morph: self
                .intermediate_morph
                .map(|(column, value)| (format!("{alias}.{column}"), value)),
            deleted_at: intermediate
                .deleted_at
                .filter(|_| !self.include_trashed_parents)
                .map(|column| format!("{alias}.{column}")),
        })
    }

    fn select_one(
        &self,
        related: Builder<'static, R>,
        outer: &ThroughJoin,
        connection: &Connection,
    ) -> DatabaseResult<Builder<'static, R>> {
        let Some(selection) = &self.selection else {
            return Ok(related);
        };
        selection.apply_grouped(related, &outer.match_key, Some(outer.alias), |candidates| {
            let join = self.join(&candidates, Some(outer.alias), connection)?;
            let table = candidates.table_name().to_owned();
            let candidates = self.apply_related_hop(candidates)?.scoped()?.0;
            // 跨表声明筛选需要同时访问两张候选表。
            if join.declared_filter.is_some() {
                return Ok((join.apply(candidates)?, join.match_key));
            }
            // 在连接中间表之前应用目标表的手动约束，保留未限定列名的原始 SQL。
            let mut eligible = candidates.reorder().select([format!("{table}.*")]);
            let candidates = eligible.subquery("").from_sub(&mut eligible, &table)?;
            Ok((join.apply(candidates)?, join.match_key))
        })
    }

    pub(super) async fn contains_model(&self, parent: &P, related: &R) -> DatabaseResult<bool> {
        if !self.keys.shares_related_source(parent, related) {
            return Ok(false);
        }
        let (Some(parent_key), Some(related_key)) = (
            parent
                .get_attribute(self.keys.parent)
                .filter(|key| !matches!(key, Value::Null)),
            related.get_key().filter(|key| !matches!(key, Value::Null)),
        ) else {
            return Ok(false);
        };
        let connection = self.keys.connection(parent)?;
        let query = self.configure_related(R::query_on(&connection))?;
        let join = self.join(&query, None, &connection)?;
        let query = self.select_one(query, &join, &connection)?;
        let primary = query.qualify_column(R::metadata().primary_key);
        let query = query
            .restrict_relation(&join.match_key, std::slice::from_ref(parent_key))
            .restrict_relation(&primary, std::slice::from_ref(related_key));
        join.apply(query.scoped()?.0)?.exists().await
    }

    query_callers! {
    /// Writes the related table using the supplied intermediate foreign keys.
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
        let connection = self.keys.connection(parent)?;
        self.keys
            .configure(R::query_on(&connection))?
            .upsert(rows, unique_by, update)
            .await
    }

    /// Finds the related primary key through the join or returns an unsaved model.
    pub async fn find_or_new(&self, parent: &P, key: impl Into<Value> + Send) -> DatabaseResult<R> {
        match self.find(parent, key).await? {
            Some(model) => Ok(model),
            None => R::new_instance_on(&self.keys.connection(parent)?, Attributes::new()),
        }
    }
    }

    super::lookup::relation_lookup!();

    pub(super) async fn lookup_models(
        &self,
        parent: &P,
        keys: &Attributes,
        limit: u64,
    ) -> DatabaseResult<Vec<R>> {
        let lookup = ThroughLookup {
            selection: super::lookup::LookupSelection::limited(keys, limit),
            include_trashed: false,
            use_writer: false,
        };
        let mut groups = self.match_many(&[parent], None, Some(lookup)).await?;
        Ok(groups
            .pop()
            .unwrap_or_default()
            .into_iter()
            .map(owned_model)
            .collect())
    }

    pub(super) async fn lookup_many(
        &self,
        parent: &P,
        keys: &[Value],
    ) -> DatabaseResult<crate::database::eloquent::Collection<R>> {
        let lookup = ThroughLookup {
            selection: super::lookup::LookupSelection::Keys(keys),
            include_trashed: false,
            use_writer: false,
        };
        let mut groups = self.match_many(&[parent], None, Some(lookup)).await?;
        let models = groups
            .pop()
            .unwrap_or_default()
            .into_iter()
            .map(owned_model)
            .collect();
        Ok(R::new_collection(models))
    }

    query_callers! {
    /// Finds a related row or makes an unsaved model using the supplied attributes.
    pub async fn first_or_new(
        &self,
        parent: &P,
        attributes: Attributes,
        values: Attributes,
    ) -> DatabaseResult<R> {
        if let Some(model) = self.first_match(parent, &attributes, false, false).await? {
            return Ok(model);
        }
        let mut attributes = attributes;
        attributes.extend(values);
        let connection = self.keys.connection(parent)?;
        self.keys
            .configure(R::query_on(&connection))?
            .make_async(attributes)
            .await
    }

    pub async fn first_or_create(
        &self,
        parent: &P,
        attributes: Attributes,
        values: Attributes,
    ) -> DatabaseResult<R> {
        self.find_or_create(parent, attributes, values, false, false)
            .await
    }

    pub async fn create_or_first(
        &self,
        parent: &P,
        attributes: Attributes,
        values: Attributes,
    ) -> DatabaseResult<R> {
        self.find_or_create(parent, attributes, values, false, true)
            .await
    }

    pub async fn update_or_create(
        &self,
        parent: &P,
        attributes: Attributes,
        values: Attributes,
    ) -> DatabaseResult<R> {
        let mut model = self
            .first_or_create(parent, attributes, values.clone())
            .await?;
        if !model.state().was_recently_created() {
            model.fill_async(values).await?;
            model.save().await?;
        }
        Ok(model)
    }

    pub async fn restore_or_create(
        &self,
        parent: &P,
        attributes: Attributes,
        values: Attributes,
    ) -> DatabaseResult<R> {
        super::require_soft_deletes::<R>()?;
        let mut model = self
            .find_or_create(parent, attributes, values, true, false)
            .await?;
        model.restore().await?;
        Ok(model)
    }

    pub async fn create_or_restore(
        &self,
        parent: &P,
        attributes: Attributes,
        values: Attributes,
    ) -> DatabaseResult<R> {
        super::require_soft_deletes::<R>()?;
        let mut model = self
            .find_or_create(parent, attributes, values, true, true)
            .await?;
        model.restore().await?;
        Ok(model)
    }

    pub async fn increment_or_create(
        &self,
        parent: &P,
        attributes: Attributes,
        column: &str,
        default: impl Into<Value>,
        step: impl Into<Value>,
        mut extra: Attributes,
    ) -> DatabaseResult<R> {
        use super::super::persistence::{increment_related, validate_counter};

        let default = default.into();
        let step = step.into();
        validate_counter::<R>(column, &default, &step, &extra)?;
        extra.remove(column);
        let mut values = extra.clone();
        values.insert(column.into(), default);
        let model = self
            .find_or_create(parent, attributes, values, false, false)
            .await?;
        if model.state().was_recently_created() {
            return Ok(model);
        }
        increment_related(model, column, step, extra).await
    }
    }

    async fn find_or_create(
        &self,
        parent: &P,
        mut attributes: Attributes,
        values: Attributes,
        include_trashed: bool,
        insert_first: bool,
    ) -> DatabaseResult<R> {
        if parent
            .get_attribute(self.keys.parent)
            .is_none_or(|key| matches!(key, Value::Null))
        {
            return Err(DatabaseError::InvalidQuery("relationship parent key"));
        }
        if !insert_first {
            if let Some(model) = self
                .first_match(parent, &attributes, include_trashed, true)
                .await?
            {
                return Ok(model);
            }
            // through firstOrCreate passes the merged attributes to createOrFirst.
            attributes.extend(values.clone());
        }
        let connection = self.keys.connection(parent)?;
        let mut insert = attributes.clone();
        insert.extend(values);
        let mut model = self
            .keys
            .configure(R::query_on(&connection))?
            .make_async(insert)
            .await?;
        match model.save().await {
            Ok(true) => Ok(model),
            Ok(false) => Err(DatabaseError::InvalidQuery(
                "related model creation cancelled",
            )),
            Err(error) if super::super::persistence::is_unique_violation(&error) => self
                .first_match(parent, &attributes, include_trashed, true)
                .await?
                .ok_or(error),
            Err(error) => Err(error),
        }
    }

    async fn first_match(
        &self,
        parent: &P,
        attributes: &Attributes,
        include_trashed: bool,
        use_writer: bool,
    ) -> DatabaseResult<Option<R>> {
        Ok(self
            .match_many(
                &[parent],
                None,
                Some(ThroughLookup {
                    selection: super::lookup::LookupSelection::limited(attributes, 1),
                    include_trashed,
                    use_writer,
                }),
            )
            .await?
            .pop()
            .and_then(|matches| matches.into_iter().next())
            .map(owned_model))
    }

    async fn match_many(
        &self,
        parents: &[&P],
        mut transaction: Option<&mut Transaction>,
        lookup: Option<ThroughLookup<'_>>,
    ) -> DatabaseResult<Vec<Vec<Arc<R>>>> {
        let keys = ParentKeys::new(parents, self.keys.parent)?;
        let mut dictionary: HashMap<_, Vec<_>> = HashMap::new();
        if !keys.bindings.is_empty() {
            let connection = self.keys.eager_connection(parents)?;
            let projection = format!("{}.*", R::metadata().table);
            for batch in keys.bindings.chunks(500) {
                let query = self
                    .configure_related(self.keys.eager_query_on(&connection, Some(&projection)))?
                    .apply_default_counts()?;
                let query = if lookup.as_ref().is_some_and(|lookup| lookup.include_trashed) {
                    query.with_trashed()
                } else {
                    query
                };
                let join = self.join(&query, None, &connection)?;
                let query = self.select_one(query, &join, &connection)?;
                let mut query = query.restrict_relation(&join.match_key, batch);
                if let Some(lookup) = &lookup {
                    query = lookup.selection.apply(query);
                    if lookup.use_writer {
                        query = query.use_write_pdo();
                    }
                }
                let eager_load = query.take_eager_load();
                let existence = query.take_existence_attributes();
                let casts = query.casts.clone();
                let match_column = format!("{} as orm_through_key", join.match_key);
                let rows = join
                    .apply(query.scoped()?.0)?
                    .add_select([match_column.as_str()])
                    .get_with_transaction(transaction.as_deref_mut())
                    .await?;
                let mut matches = Vec::with_capacity(rows.len());
                let mut related = Vec::with_capacity(rows.len());
                for row in rows {
                    let mut columns = row.into_columns()?;
                    let (_, key) = columns
                        .pop()
                        .ok_or(DatabaseError::InvalidQuery("through match key"))?;
                    if let Some(key) = dictionary_key(Some(&key))? {
                        matches.push(key);
                        let mut attributes = columns.into_iter().collect();
                        cast_existence(&mut attributes, &existence);
                        related.push(R::__hydrate(ModelState::hydrated_attributes(
                            attributes,
                            connection.clone(),
                            casts.clone(),
                        ))?);
                    }
                }
                super::super::concerns::has_events::retrieved_with_transaction(
                    &mut related,
                    &connection,
                    transaction
                        .as_deref_mut()
                        .filter(|tx| tx.belongs_to(&connection)),
                )
                .await?;
                load_eager_with_transaction(eager_load, &mut related, transaction.as_deref_mut())
                    .await?;
                for (key, model) in matches.into_iter().zip(related) {
                    dictionary.entry(key).or_default().push(Arc::new(model));
                }
            }
        }
        Ok(keys.match_models(&dictionary))
    }
}

struct ThroughJoin {
    source: String,
    alias: &'static str,
    match_key: String,
    intermediate_key: String,
    related_key: String,
    deleted_at: Option<String>,
    morph: Option<(String, &'static str)>,
    scope: Option<(String, query::Builder<'static>)>,
    declared_filter: Option<query::Conditions>,
}

impl ThroughJoin {
    fn apply(&self, query: query::Builder<'static>) -> DatabaseResult<query::Builder<'static>> {
        let query =
            query.join_columns(&self.source, &self.intermediate_key, "=", &self.related_key);
        let query = self.filter_intermediate(query)?;
        Ok(query.where_nested(|_| self.declared_filter.clone().unwrap_or_default()))
    }

    fn filter_intermediate(
        &self,
        mut query: query::Builder<'static>,
    ) -> DatabaseResult<query::Builder<'static>> {
        if let Some((column, value)) = &self.morph {
            query = query.r#where(column, "=", *value);
        }
        if let Some(column) = &self.deleted_at {
            query = query.where_null(column);
        }
        if let Some((key, scope)) = &self.scope {
            query = query.where_in_sub(key, &mut scope.clone_connection_query()?)?;
        }
        Ok(query)
    }
}

impl<P: Model, I: Model, R: Model> Relation for HasManyThrough<P, I, R> {
    type Parent = P;
    type Output = super::super::RelatedCollection<R>;

    fn is_empty_collection(output: &Self::Output) -> bool {
        output.is_empty()
    }

    fn attach_autoload(outputs: &mut [Self::Output]) {
        super::super::detached_autoload::attach_outputs(outputs);
    }

    fn push_loaded<'a>(
        output: &'a Self::Output,
        context: &'a mut super::PushContext,
    ) -> DatabaseFuture<'a, (Option<Self::Output>, DatabaseResult<bool>)> {
        Box::pin(async move {
            let (models, result) = context.push_many(output).await;
            (models.map(|models| output.with_models(models)), result)
        })
    }

    fn autoload_output(output: &Self::Output) -> Option<Self::Output> {
        Some(output.clone())
    }

    fn serialize(output: &Self::Output) -> DatabaseResult<Option<serde_json::Value>> {
        super::super::serialization::many(output)
    }

    fn queueable_relations(output: &Self::Output) -> Vec<String> {
        super::super::queueable::common_relations(output.iter().map(Arc::as_ref))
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

impl<P: Model, I: Model, R: Model> HasManyThrough<P, I, R> {
    fn match_results<'a>(
        &'a self,
        parents: &'a [&'a P],
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<Vec<<Self as Relation>::Output>>> {
        Box::pin(async move {
            let results = self.match_many(parents, transaction, None).await?;
            Ok(results
                .into_iter()
                .map(super::super::RelatedCollection::from_models)
                .collect())
        })
    }
}

impl<P: Model, I: Model, R: Model> ExistenceRelation for HasManyThrough<P, I, R> {
    fn get_relation_existence_query(
        &self,
        connection: &Connection,
        parent_table: &str,
    ) -> DatabaseResult<query::Builder<'static>> {
        let related =
            self.apply_related_hop(self.keys.existence_builder(connection, parent_table)?)?;
        let join = self.join(&related, Some(parent_table), connection)?;
        let related = self.select_one(related, &join, connection)?;
        let parent = format!("{parent_table}.{}", self.keys.parent);
        Ok(join
            .apply(related.scoped()?.0)?
            .where_column(&join.match_key, "=", &parent))
    }
}

impl<P: Model, I: Model, R: Model> HasManyThrough<P, I, R> {
    fn aggregate_query(
        &self,
        query: Builder<'static, R>,
        parent_table: Option<&str>,
        connection: &Connection,
    ) -> DatabaseResult<super::RelationCountQuery> {
        let query = self.configure_related(query)?;
        let join = self.join(&query, parent_table, connection)?;
        let query = self.select_one(query, &join, connection)?;
        let key = join.match_key.clone();
        let source =
            super::RelationCountQuery::new(join.apply(query.scoped()?.0)?, self.keys.parent, key);
        Ok(if self.selection.is_none() {
            source.correlated(super::relation::Correlation::Exists)
        } else {
            source
        })
    }
}

impl<P: Model, I: Model, R: Model> super::NestedRelation for HasManyThrough<P, I, R> {
    type Related = R;

    fn aggregate_source(&self, parents: &[&P]) -> DatabaseResult<super::RelationCountQuery> {
        let connection = self.keys.eager_connection(parents)?;
        self.aggregate_query(
            self.keys.eager_query_on(&connection, None),
            None,
            &connection,
        )
    }

    fn __aggregate_subquery(
        &self,
        connection: &Connection,
        parent_table: &str,
        operation: super::super::RelationAggregate<'_>,
    ) -> DatabaseResult<Option<query::Builder<'static>>> {
        if !matches!(operation, super::super::RelationAggregate::Exists)
            || self.selection.is_some()
            || I::metadata()
                .connection
                .is_some_and(|name| name != connection.get_name())
            || !self.keys.can_correlate_on(connection)?
        {
            return Ok(None);
        }
        self.aggregate_query(
            self.keys.correlated_builder(connection, parent_table),
            Some(parent_table),
            connection,
        )?
        .into_subquery(connection, parent_table, operation)
    }

    fn resolve_route_child<'a>(
        &'a self,
        parent: &'a P,
        binding: crate::routing::BindingContext<'a>,
    ) -> crate::http::HttpFuture<'a, Result<Option<R>, crate::http::HttpError>> {
        Box::pin(async move {
            let query = self.pagination_query(parent, &["*"])?;
            Ok(super::super::route_binding::lookup(query, binding).await?)
        })
    }

    fn with_nested(mut self, nested: super::super::EagerLoads<R>) -> Self {
        self.keys.with_nested(nested);
        self
    }

    fn with_eager_query(
        mut self,
        query: std::sync::Arc<super::super::Builder<'static, R>>,
    ) -> DatabaseResult<Self> {
        self.keys.eager_query = Some(query);
        Ok(self)
    }

    fn with_path_columns(mut self, columns: Vec<String>) -> DatabaseResult<Self> {
        self.keys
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

impl<P: Model, I: Model, R: Model> super::ConstrainableRelation for HasManyThrough<P, I, R> {
    type Related = R;

    fn constrain_query(
        mut self,
        configure: impl Fn(Builder<'static, R>) -> Builder<'static, R> + Send + Sync + 'static,
    ) -> Self {
        self.keys.append_constraint(configure);
        self
    }

    fn __apply_declared_conditions(mut self, conditions: query::Conditions) -> Self {
        let existing = self.declared_filter.take().unwrap_or_default();
        self.declared_filter = Some(existing.where_nested(|_| conditions));
        self
    }
}
