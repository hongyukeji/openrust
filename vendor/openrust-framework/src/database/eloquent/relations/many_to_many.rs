use std::{future::Future, ops::Deref, sync::Arc};

use crate::{
    database::{
        Connection, DatabaseCursor, DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode,
        Transaction, Value, Values,
        eloquent::{
            Attributes, Builder, Collection, Column, CreateModel, CreateTarget, EagerLoads,
            IntoCreate, IntoEager, JoinRow, JoinValues, MassUpdateModel, Model, MorphModel,
            QueryTable, RelationBuilder,
        },
        events::with_query_caller,
        query,
    },
    http::{HttpError, HttpFuture},
    pagination::{CursorOptions, CursorPaginator, Paginate, Paginator, SimplePaginator},
    routing::BindingContext,
};

use super::{
    BelongsToMany, ConstrainableRelation, ExistenceRelation, JoinRelation, JoinedQuery,
    NestedRelation, PushContext, Relation, RelationCountQuery, SyncChanges, ToggleChanges,
    belongs_to_many::PivotOperation,
    child_query::delegate_bound_relation,
    join_keys::{IntoJoinKeys, JoinWriteValues},
};

/// 由模型方法返回并已绑定父模型的多对多关系。
#[derive(Clone)]
pub struct ManyToMany<D>(ManyToManyValues<D>);

/// 为未声明类型化主键的模型保留数据库原始值接口。
#[doc(hidden)]
#[derive(Clone)]
pub struct ManyToManyValues<D> {
    descriptor: D,
}

type JoinWriteInput<P> = (P, Vec<(Value, Values)>);

impl<D> ManyToMany<D> {
    #[doc(hidden)]
    pub fn __new(descriptor: D) -> Self {
        Self(ManyToManyValues { descriptor })
    }

    /// 借用原关系描述器，以便按显式父模型执行关系操作。
    pub fn descriptor(&self) -> &D {
        &self.0.descriptor
    }

    /// 取出原关系描述器。
    pub fn into_descriptor(self) -> D {
        self.0.descriptor
    }
}

impl<D> Deref for ManyToMany<D> {
    type Target = ManyToManyValues<D>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl<D> Deref for ManyToManyValues<D> {
    type Target = D;

    fn deref(&self) -> &D {
        &self.descriptor
    }
}

#[doc(hidden)]
pub trait JoinDescriptor: NestedRelation {
    type Values: JoinWriteValues;

    fn join_relation(&self) -> &BelongsToMany<Self::Parent, Self::Related>;
}

impl<P: Model, R: Model> JoinDescriptor for BelongsToMany<P, R> {
    type Values = Values;

    fn join_relation(&self) -> &Self {
        self
    }
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> JoinDescriptor
    for JoinRelation<P, R, J, READ>
where
    Self: NestedRelation<Parent = P, Related = R>,
{
    type Values = JoinValues<J>;

    fn join_relation(&self) -> &BelongsToMany<P, R> {
        self.factory_relation()
    }
}

impl<D: JoinDescriptor> ManyToMany<D> {
    /// 返回已限定父模型和中间表条件的关联模型查询。
    pub fn query(self) -> RelationBuilder<D::Related> {
        self.related_query()
    }

    fn related_query(&self) -> RelationBuilder<D::Related> {
        self.0.join_relation().bound_query().with_mode()
    }

    /// 在关联模型查询上追加筛选条件。
    pub fn filter(&self, conditions: impl Into<query::Conditions>) -> RelationBuilder<D::Related> {
        self.related_query().filter(conditions)
    }

    /// 在关联模型查询上追加排序规则。
    pub fn order_by(&self, order: impl Into<query::Order>) -> RelationBuilder<D::Related> {
        self.related_query().order_by(order)
    }

    /// 查询关联模型时同时预加载指定关系。
    pub fn with(&self, relations: impl IntoEager<D::Related>) -> RelationBuilder<D::Related> {
        self.related_query().with(relations)
    }

    /// 限制关联模型查询返回的行数。
    pub fn limit(&self, limit: u64) -> RelationBuilder<D::Related> {
        self.related_query().limit(limit)
    }

    /// 读取关联模型。使用 `joined()` 同时读取类型化中间表行。
    #[track_caller]
    pub fn get(
        &self,
    ) -> impl Future<Output = DatabaseResult<Collection<D::Related>>> + Send + use<D> {
        self.related_query().get_collection()
    }

    /// 读取第一个关联模型。
    #[track_caller]
    pub fn first(
        &self,
    ) -> impl Future<Output = DatabaseResult<Option<D::Related>>> + Send + use<D> {
        self.related_query().first()
    }

    /// 读取第一个关联模型，范围内没有记录时返回模型未找到错误。
    #[track_caller]
    pub fn first_or_fail(
        &self,
    ) -> impl Future<Output = DatabaseResult<D::Related>> + Send + use<D> {
        self.related_query().first_or_fail()
    }

    /// 读取唯一的关联模型，链接为空或匹配多行时返回错误。
    #[track_caller]
    pub fn sole(&self) -> impl Future<Output = DatabaseResult<D::Related>> + Send + use<D> {
        self.related_query().sole()
    }

    /// 按关联模型的主键查找。
    #[track_caller]
    pub fn find<K: TryInto<Value>>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<Option<D::Related>>> + Send + use<D, K>
    where
        K::Error: Into<DatabaseError>,
    {
        let key: DatabaseResult<Value> = key.try_into().map_err(Into::into);
        let query = self.related_query();
        with_query_caller(std::panic::Location::caller(), async move {
            query.find_value(key?).await
        })
    }

    /// 按关联模型主键查找，范围内没有记录时返回模型未找到错误。
    #[track_caller]
    pub fn find_or_fail<K: TryInto<Value>>(
        &self,
        key: K,
    ) -> impl Future<Output = DatabaseResult<D::Related>> + Send + use<D, K>
    where
        K::Error: Into<DatabaseError>,
    {
        let key: DatabaseResult<Value> = key.try_into().map_err(Into::into);
        let query = self.related_query();
        with_query_caller(std::panic::Location::caller(), async move {
            query.find_value_or_fail(key?).await
        })
    }

    /// 按关联查询顺序返回请求键中符合关系条件的模型。
    #[track_caller]
    pub fn find_many<I>(
        &self,
        keys: I,
    ) -> impl Future<Output = DatabaseResult<Collection<D::Related>>> + Send + use<D, I>
    where
        I: IntoIterator,
        I::Item: TryInto<Value>,
        <I::Item as TryInto<Value>>::Error: Into<DatabaseError>,
    {
        let keys: DatabaseResult<Vec<Value>> = keys
            .into_iter()
            .map(|key| key.try_into().map_err(Into::into))
            .collect();
        let query = self.related_query();
        let column = query.qualify_query_column(D::Related::__primary_key());
        with_query_caller(std::panic::Location::caller(), async move {
            let keys = keys?;
            if keys.is_empty() {
                return Ok(D::Related::new_collection(Vec::new()));
            }
            query
                .filter(query::Conditions::default().where_in(&column, keys))
                .get_collection()
                .await
        })
    }

    /// 判断是否存在关联模型。
    #[track_caller]
    pub fn exists(&self) -> impl Future<Output = DatabaseResult<bool>> + Send + use<D> {
        self.related_query().exists()
    }

    /// 统计此关系的关联模型。
    #[track_caller]
    pub fn count(&self) -> impl Future<Output = DatabaseResult<u64>> + Send + use<D> {
        self.related_query().count()
    }

    /// 读取首个匹配行的类型化模型列或中间表列。
    #[track_caller]
    pub fn value<C: QueryTable<D::Related>, T: QueryDecode>(
        &self,
        column: Column<C, T>,
    ) -> impl Future<Output = DatabaseResult<Option<T>>> + Send + use<D, C, T> {
        self.related_query().value(column)
    }

    /// 按关系查询顺序读取模型或中间表的一列，并解码为该列的类型。
    #[track_caller]
    pub fn pluck<C: QueryTable<D::Related>, T: QueryDecode>(
        &self,
        column: Column<C, T>,
    ) -> impl Future<Output = DatabaseResult<Vec<T>>> + Send + use<D, C, T> {
        self.related_query().pluck_typed(column)
    }

    /// 返回关联模型及分页总数。
    #[track_caller]
    pub fn paginate(&self, per_page: u64) -> Paginate<Paginator<D::Related>> {
        self.related_query().paginate(per_page)
    }

    /// 读取一页关联模型及相邻页状态。
    #[track_caller]
    pub fn simple_paginate(&self, per_page: u64) -> Paginate<SimplePaginator<D::Related>> {
        self.related_query().simple_paginate(per_page)
    }

    /// 读取当前请求游标对应的一页关联模型。
    #[track_caller]
    pub fn cursor_paginate(&self, per_page: u64) -> Paginate<CursorPaginator<D::Related>> {
        self.related_query().cursor_paginate(per_page)
    }

    /// 按指定游标和分页选项读取关联模型。
    #[track_caller]
    pub fn cursor_paginate_with<'a>(
        &self,
        options: CursorOptions<'a>,
    ) -> impl Future<Output = DatabaseResult<CursorPaginator<D::Related>>> + Send + use<'a, D> {
        self.related_query().cursor_paginate_with(options)
    }

    /// 逐行读取关联模型。
    #[track_caller]
    pub fn cursor(&self) -> DatabaseCursor<'static, D::Related> {
        self.related_query().cursor()
    }

    /// 更新此关系选中的关联模型。
    #[track_caller]
    pub fn update(&self) -> <D::Related as MassUpdateModel>::MassUpdate
    where
        D::Related: MassUpdateModel,
    {
        self.0.join_relation().update()
    }

    /// 新增链接，可为每个关联键提供中间表列值。
    #[track_caller]
    pub fn attach<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
    ) -> impl Future<Output = DatabaseResult<()>> {
        let input = self.write_input(related);
        with_query_caller(std::panic::Location::caller(), async move {
            let (parent, records) = input?;
            self.0
                .join_relation()
                .attach_bound_records(&parent, records)
                .await
        })
    }

    /// 删除指定的链接。
    #[track_caller]
    pub fn detach<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        let input = self.write_input(related);
        with_query_caller(std::panic::Location::caller(), async move {
            let (parent, records) = input?;
            let keys = records.into_iter().map(|(key, _)| key).collect();
            self.0
                .join_relation()
                .detach_bound_keys(&parent, keys)
                .await
        })
    }

    /// 将给定列值写入选中的中间表行。
    #[track_caller]
    pub fn update_join_row<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
        values: impl Into<D::Values>,
    ) -> impl Future<Output = DatabaseResult<u64>> {
        let values = values.into().into_values();
        let input = self.write_input(related);
        with_query_caller(std::panic::Location::caller(), async move {
            let values = values?;
            if values.is_empty() {
                return Ok(0);
            }
            let (parent, records) = input?;
            let keys = records.into_iter().map(|(key, _)| key).collect();
            self.0
                .join_relation()
                .update_bound_pivot(&parent, keys, values)
                .await
        })
    }
}

type RelatedKey<D> = <<D as NestedRelation>::Related as Model>::Key;

impl<D: JoinDescriptor> ManyToMany<D>
where
    D::Related: MorphModel<Key: QueryDecode>,
{
    /// 同步链接并返回关联模型主键类型的变更集合。
    #[track_caller]
    pub fn sync<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
    ) -> impl Future<Output = DatabaseResult<SyncChanges<RelatedKey<D>>>> {
        self.0.synchronize(
            related,
            PivotOperation::Sync { detach: true },
            QueryDecode::decode_query_value,
        )
    }

    /// 切换链接并返回关联模型主键类型的新增和移除集合。
    #[track_caller]
    pub fn toggle<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
    ) -> impl Future<Output = DatabaseResult<SyncChanges<RelatedKey<D>>>> {
        self.0.synchronize(
            related,
            PivotOperation::Toggle,
            QueryDecode::decode_query_value,
        )
    }
}

impl<D: JoinDescriptor> ManyToManyValues<D> {
    /// 同步链接，并以数据库原始值返回未声明主键类型的模型键。
    #[track_caller]
    pub fn sync<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
    ) -> impl Future<Output = DatabaseResult<SyncChanges>> {
        self.synchronize(related, PivotOperation::Sync { detach: true }, Ok)
    }

    /// 切换链接，并以数据库原始值返回未声明主键类型的模型键。
    #[track_caller]
    pub fn toggle<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
    ) -> impl Future<Output = DatabaseResult<ToggleChanges>> {
        let changes = self.synchronize(related, PivotOperation::Toggle, Ok);
        async move { changes.await.map(ToggleChanges::from) }
    }

    #[track_caller]
    fn synchronize<I, K, T: Send + 'static>(
        &self,
        related: I,
        operation: PivotOperation,
        decode: fn(Value) -> DatabaseResult<T>,
    ) -> impl Future<Output = DatabaseResult<SyncChanges<T>>> + use<'_, D, I, K, T>
    where
        I: IntoJoinKeys<D::Related, D::Values, K>,
    {
        let input = self.write_input(related);
        with_query_caller(std::panic::Location::caller(), async move {
            let (parent, records) = input?;
            self.descriptor
                .join_relation()
                .synchronize_bound_records(&parent, records, operation, decode)
                .await
        })
    }

    fn write_input<K>(
        &self,
        related: impl IntoJoinKeys<D::Related, D::Values, K>,
    ) -> DatabaseResult<JoinWriteInput<D::Parent>> {
        let relation = self.descriptor.join_relation();
        let parent = relation.bound_parent()?;
        let mut records = Vec::new();
        related.__push_join_keys(
            &|model| relation.bound_model_key(&parent, model),
            &mut records,
        )?;
        Ok((parent, records))
    }
}

impl<P: Model, R: Model> ManyToMany<BelongsToMany<P, R>> {
    /// 为中间表启用默认的创建与更新时间戳列。
    pub fn with_timestamps(self) -> Self {
        Self::__new(self.into_descriptor().with_timestamps())
    }

    /// 限定中间表列值，并将该值用于此关系新增的链接。
    pub fn with_pivot_value(self, column: &str, value: impl Into<Value>) -> DatabaseResult<Self> {
        self.into_descriptor()
            .with_pivot_value(column, value)
            .map(Self::__new)
    }
}

impl<P: Model, R: Model, J: JoinRow, const READ: bool> ManyToMany<JoinRelation<P, R, J, READ>> {
    /// 查询关联模型及其类型化中间表行。
    pub fn joined(self) -> JoinedQuery<R, J> {
        self.into_descriptor().joined()
    }

    /// 为新增的中间表记录设定类型化默认值。
    pub fn with_create_values(self, values: impl Into<JoinValues<J>>) -> DatabaseResult<Self> {
        self.into_descriptor()
            .with_create_values(values)
            .map(Self::__new)
    }

    /// 创建关联模型，并为本次创建指定中间表列值。
    #[track_caller]
    pub fn create_with(&self, values: impl Into<JoinValues<J>>) -> R::Builder
    where
        R: CreateModel,
    {
        Arc::new(self.0.factory_relation().clone())
            .create_related(R::__create_builder(), values.into().attributes())
            .into()
    }
}

impl<D: JoinDescriptor> ManyToMany<D>
where
    D::Related: CreateModel,
{
    /// 在同一事务中创建关联模型并写入中间表。
    #[track_caller]
    pub fn create(&self) -> <D::Related as CreateModel>::Builder {
        self.0.join_relation().clone().__create_target()
    }

    /// 在同一个事务中创建多条关联及对应的中间表记录。
    #[track_caller]
    pub fn create_many<V: IntoCreate<D::Related>>(
        &self,
        creates: impl IntoIterator<Item = V>,
    ) -> super::super::CreateMany<D::Related> {
        let relation = Arc::new(self.0.join_relation().clone());
        super::super::CreateMany::through(creates, |create| {
            relation.create_related(create, Ok(Attributes::new()))
        })
    }
}

impl<D: JoinDescriptor> CreateTarget for ManyToMany<D>
where
    D::Related: CreateModel,
{
    type Related = D::Related;

    #[track_caller]
    fn __create_target(self) -> <Self::Related as CreateModel>::Builder {
        self.create()
    }
}

delegate_bound_relation!(ManyToMany);

impl<D: NestedRelation> NestedRelation for ManyToMany<D> {
    type Related = D::Related;

    fn aggregate_source(&self, parents: &[&Self::Parent]) -> DatabaseResult<RelationCountQuery> {
        self.0.aggregate_source(parents)
    }

    fn __aggregate_subquery(
        &self,
        connection: &crate::database::Connection,
        parent_table: &str,
        operation: super::super::RelationAggregate<'_>,
    ) -> DatabaseResult<Option<crate::database::query::Builder<'static>>> {
        self.descriptor()
            .__aggregate_subquery(connection, parent_table, operation)
    }

    fn resolve_route_child<'a>(
        &'a self,
        parent: &'a Self::Parent,
        binding: BindingContext<'a>,
    ) -> HttpFuture<'a, Result<Option<Self::Related>, HttpError>> {
        self.0.resolve_route_child(parent, binding)
    }

    fn with_nested(self, nested: EagerLoads<Self::Related>) -> Self {
        Self::__new(self.into_descriptor().with_nested(nested))
    }

    fn with_eager_query(self, query: Arc<Builder<'static, Self::Related>>) -> DatabaseResult<Self> {
        self.into_descriptor()
            .with_eager_query(query)
            .map(Self::__new)
    }

    fn with_path_columns(self, columns: Vec<String>) -> DatabaseResult<Self> {
        self.into_descriptor()
            .with_path_columns(columns)
            .map(Self::__new)
    }

    fn with_path_constraint(
        self,
        constrain: impl Fn(query::Conditions, &str) -> query::Conditions + Send + Sync + 'static,
    ) -> DatabaseResult<Self> {
        self.into_descriptor()
            .with_path_constraint(constrain)
            .map(Self::__new)
    }
}

impl<D: NestedRelation + ConstrainableRelation> ConstrainableRelation for ManyToMany<D> {
    type Related = <D as ConstrainableRelation>::Related;

    fn constrain_query(
        self,
        configure: impl Fn(Builder<'static, Self::Related>) -> Builder<'static, Self::Related>
        + Send
        + Sync
        + 'static,
    ) -> Self {
        Self::__new(self.into_descriptor().constrain_query(configure))
    }

    fn __apply_declared_conditions(self, conditions: query::Conditions) -> Self {
        Self::__new(
            self.into_descriptor()
                .__apply_declared_conditions(conditions),
        )
    }
}
