use std::{any::Any, sync::Arc};

use crate::database::{Connection, DatabaseFuture, DatabaseResult, Transaction, query};

use super::{
    Attributes, Builder, EagerLoads, IntoHas, Model, MorphEager, NamedRelations, RelatedModels,
    RelationCount,
    column_aggregate::AggregateProjection,
    concerns::has_relationships::{EagerLoad, load_missing_eager, load_with_transaction},
    named_relations::{Descriptor, load_missing_children},
    relation_count::RelationCountSource,
    relations::{ExistenceRelation, MorphTo, NestedRelation, Relation as LoadedRelation},
};

/// 接受关系方法、查询声明或关系元组，用于计算计数和存在结果。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不是模型 `{M}` 的可聚合关系",
    note = "请传入该模型的普通关系方法、查询声明或元组。反向多态关系可用 `has` 检查存在性"
)]
pub trait IntoCount<M: Model> {
    #[doc(hidden)]
    fn __aggregate(self, loads: EagerLoads<M>, existence: bool) -> EagerLoads<M>;
}

/// 接受需要按关联列求和、平均值或最值的关系方法或查询声明。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是模型 `{M}` 的可聚合关系")]
pub trait IntoAggregate<M: Model> {
    type Related: Model;

    #[doc(hidden)]
    fn __eager(self) -> Eager<M, Self::Related>;
}

/// 接受本模型的关系方法、嵌套加载或关系元组。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不是模型 `{M}` 的可加载关系",
    note = "请传入该模型的关系方法、嵌套加载或关系元组"
)]
pub trait IntoEager<M: Model> {
    #[doc(hidden)]
    fn __with(self, loads: EagerLoads<M>) -> EagerLoads<M>;
}

/// 用模型方法指定关系的加载范围。
pub trait Relation<M: Model>: Copy + Send + Sync + 'static {
    type Related: Model;

    #[doc(hidden)]
    fn __eager(self) -> Eager<M, Self::Related>;

    /// 预加载当前关系，并在关联模型上继续预加载指定关系。
    fn with(self, relations: impl IntoEager<Self::Related>) -> Eager<M, Self::Related> {
        self.__eager().with(relations)
    }

    /// 在声明关系时设置关联查询，回调只执行一次。
    fn query(
        self,
        clauses: impl FnOnce(Builder<'static, Self::Related>) -> Builder<'static, Self::Related>,
    ) -> Eager<M, Self::Related> {
        self.__eager().query(clauses)
    }

    /// 创建可参与组合和取反的关联存在条件。
    fn exists(self) -> crate::database::query::Conditions
    where
        Self: IntoHas<M>,
    {
        self.__exists(None)
    }

    /// 创建关联模型满足指定条件时才成立的存在条件。
    fn exists_where(
        self,
        condition: impl Into<crate::database::query::Conditions>,
    ) -> crate::database::query::Conditions
    where
        Self: IntoHas<M>,
    {
        self.__exists(Some(condition.into()))
    }

    /// 创建可用于比较、投影和排序的关联记录计数。
    fn count(self) -> RelationCount
    where
        Self: RelationCountSource<M>,
    {
        self.__count(None)
    }

    /// 仅计数符合条件的关联记录。
    fn count_where(self, condition: impl Into<crate::database::query::Conditions>) -> RelationCount
    where
        Self: RelationCountSource<M>,
    {
        self.__count(Some(condition.into()))
    }
}

impl<M, R, F> Relation<M> for F
where
    M: Model,
    R: NestedRelation<Parent = M>,
    R::Output: RelatedModels<Model = R::Related>,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    type Related = R::Related;

    fn __eager(self) -> Eager<M, Self::Related> {
        Eager::for_method::<F, R>()
    }
}

type LoadRelation<M, N> = for<'a> fn(
    &'a Eager<M, N>,
    &'a str,
    &'a mut [M],
    bool,
    Option<&'a mut Transaction>,
) -> DatabaseFuture<'a, DatabaseResult<()>>;

type LoadAggregate<M, N> = for<'a> fn(
    &'a Eager<M, N>,
    &'a mut [M],
    AggregateProjection,
    bool,
    Option<&'a mut Transaction>,
) -> DatabaseFuture<'a, DatabaseResult<()>>;

type AggregateSubquery<M, N> = fn(
    &Eager<M, N>,
    &Connection,
    &str,
    super::RelationAggregate<'_>,
) -> DatabaseResult<Option<query::Builder<'static>>>;

/// 一个包含子关系的类型化预加载声明。
#[must_use]
pub struct Eager<M: Model, N: Model> {
    name: &'static str,
    descriptor: Arc<Descriptor>,
    load_relation: LoadRelation<M, N>,
    load_aggregate: LoadAggregate<M, N>,
    aggregate_subquery: AggregateSubquery<M, N>,
    query: Option<Arc<Builder<'static, N>>>,
    nested: EagerLoads<N>,
}

impl<M: Model, N: Model> Eager<M, N> {
    fn for_method<F: 'static, R>() -> Self
    where
        R: NestedRelation<Parent = M, Related = N>,
        R::Output: RelatedModels<Model = N>,
    {
        let (name, descriptor) = NamedRelations::<M>::method_descriptor::<F>();
        Self {
            name,
            descriptor,
            load_relation: Self::load_relation::<R>,
            load_aggregate: Self::load_aggregate::<R>,
            aggregate_subquery: Self::aggregate_subquery::<R>,
            query: None,
            nested: EagerLoads::default(),
        }
    }

    fn aggregate_subquery<R: NestedRelation<Parent = M, Related = N>>(
        &self,
        connection: &Connection,
        parent_table: &str,
        operation: super::RelationAggregate<'_>,
    ) -> DatabaseResult<Option<query::Builder<'static>>> {
        let mut relation = relation_from::<R>(self.descriptor.as_ref());
        if let Some(query) = &self.query {
            relation = relation.with_eager_query(query.clone())?;
        }
        relation.__aggregate_subquery(connection, parent_table, operation)
    }

    /// 追加子关系。重复声明的子关系会合并。
    pub fn with(mut self, relations: impl IntoEager<N>) -> Self {
        self.nested = relations.__with(self.nested);
        self
    }

    /// 设置查询条件、排序和分页。关联查询在执行时解析连接并应用关系键。
    pub fn query(
        mut self,
        clauses: impl FnOnce(Builder<'static, N>) -> Builder<'static, N>,
    ) -> Self {
        let query = self
            .query
            .take()
            .map_or_else(Builder::eager_template, |query| {
                Arc::try_unwrap(query).unwrap_or_else(|shared| shared.eager_snapshot(None))
            });
        let mut configured = clauses(query.with_eager_loads(self.nested));
        self.nested = configured.take_eager_load();
        self.query = Some(Arc::new(configured));
        self
    }

    fn load_relation<'a, R>(
        &'a self,
        name: &'a str,
        models: &'a mut [M],
        only_missing: bool,
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>
    where
        R: NestedRelation<Parent = M, Related = N>,
        R::Output: RelatedModels<Model = N>,
    {
        Box::pin(async move {
            let mut relation = relation_from::<R>(&*self.descriptor);
            if let Some(query) = &self.query {
                relation = relation.with_eager_query(query.clone())?;
            }
            let has_children = self.nested.has_loads();
            if only_missing {
                load_with_transaction(models, name, &relation, true, transaction).await?;
                if has_children {
                    load_missing_children::<R, _>(models, name, &self.nested, |models, nested| {
                        Box::pin(load_missing_eager(nested.clone(), models))
                    })
                    .await?;
                }
                return Ok(());
            }
            let relation = if has_children {
                relation.with_nested(self.nested.clone())
            } else {
                relation
            };
            load_with_transaction(models, name, &relation, false, transaction).await
        })
    }

    fn load_aggregate<'a, R>(
        &'a self,
        models: &'a mut [M],
        projection: AggregateProjection,
        only_missing: bool,
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>>
    where
        R: NestedRelation<Parent = M, Related = N>,
    {
        Box::pin(async move {
            let alias = projection.operation.alias(self.name)?;
            let (indexes, parents): (Vec<_>, Vec<_>) = models
                .iter()
                .enumerate()
                .filter(|(_, model)| !only_missing || model.get_attribute(&alias).is_none())
                .unzip();
            if parents.is_empty() {
                return Ok(());
            }
            let mut relation = relation_from::<R>(self.descriptor.as_ref());
            if let Some(query) = &self.query {
                relation = relation.with_eager_query(query.clone())?;
            }
            let values = relation
                .aggregate_source(&parents)?
                .get(&parents, projection, transaction)
                .await?;
            for (index, value) in indexes.into_iter().zip(values) {
                let attributes = Attributes::from([(alias.clone(), value)]);
                let state = models[index].state_mut();
                state.apply_attributes(attributes.clone());
                state.original.extend(attributes);
                models[index].__sync_declared_relations();
            }
            Ok(())
        })
    }

    pub(super) fn with_aggregate(
        self,
        loads: EagerLoads<M>,
        projection: AggregateProjection,
    ) -> EagerLoads<M> {
        loads.with_aggregate(
            (self.name, projection.operation, projection.table),
            Arc::new(Aggregated {
                eager: self,
                projection,
            }),
        )
    }
}

struct Aggregated<M: Model, N: Model> {
    eager: Eager<M, N>,
    projection: AggregateProjection,
}

impl<M: Model, N: Model> EagerLoad<M> for Aggregated<M, N> {
    fn inline_aggregate(
        &self,
        connection: &Connection,
        parent_table: &str,
    ) -> DatabaseResult<Option<query::Builder<'static>>> {
        (self.eager.aggregate_subquery)(
            &self.eager,
            connection,
            parent_table,
            self.projection.operation,
        )
    }

    fn aggregate_projection(&self) -> Option<AggregateProjection> {
        Some(self.projection)
    }

    fn load<'a>(
        &'a self,
        _: &'a str,
        models: &'a mut [M],
        only_missing: bool,
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        (self.eager.load_aggregate)(
            &self.eager,
            models,
            self.projection,
            only_missing,
            transaction,
        )
    }
}

impl<M: Model, N: Model> IntoCount<M> for Eager<M, N> {
    fn __aggregate(self, loads: EagerLoads<M>, existence: bool) -> EagerLoads<M> {
        self.with_aggregate(loads, AggregateProjection::count(existence))
    }
}

impl<M: Model, N: Model> IntoAggregate<M> for Eager<M, N> {
    type Related = N;

    fn __eager(self) -> Self {
        self
    }
}

impl<M, R, F> IntoAggregate<M> for F
where
    M: Model,
    R: NestedRelation<Parent = M> + ExistenceRelation,
    R::Output: RelatedModels<Model = R::Related>,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    type Related = R::Related;

    fn __eager(self) -> Eager<M, Self::Related> {
        Eager::<M, R::Related>::for_method::<F, R>()
    }
}

impl<M, R, F> IntoCount<M> for F
where
    M: Model,
    R: NestedRelation<Parent = M> + ExistenceRelation,
    R::Output: RelatedModels<Model = R::Related>,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    fn __aggregate(self, loads: EagerLoads<M>, existence: bool) -> EagerLoads<M> {
        Eager::<M, R::Related>::for_method::<F, R>().__aggregate(loads, existence)
    }
}

impl<M: Model, N: Model> IntoEager<M> for Eager<M, N> {
    fn __with(self, loads: EagerLoads<M>) -> EagerLoads<M> {
        loads.with_loader(self.name, Arc::new(self))
    }
}

impl<M: Model, N: Model> EagerLoad<M> for Eager<M, N> {
    fn load<'a>(
        &'a self,
        name: &'a str,
        models: &'a mut [M],
        only_missing: bool,
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        (self.load_relation)(self, name, models, only_missing, transaction)
    }

    fn merge(&self, later: &dyn EagerLoad<M>) -> Option<Arc<dyn EagerLoad<M>>> {
        let later = (later as &dyn Any).downcast_ref::<Self>()?;
        let mut nested = self.nested.clone();
        nested.extend(later.nested.clone());
        Some(Arc::new(Self {
            name: self.name,
            descriptor: self.descriptor.clone(),
            load_relation: self.load_relation,
            load_aggregate: self.load_aggregate,
            aggregate_subquery: self.aggregate_subquery,
            query: later.query.clone().or_else(|| self.query.clone()),
            nested,
        }))
    }
}

trait EagerMethod<M: Model> {
    fn add<F: 'static>(loads: EagerLoads<M>) -> EagerLoads<M>;
}

impl<M, R> EagerMethod<M> for R
where
    M: Model,
    R: NestedRelation<Parent = M>,
    R::Output: RelatedModels<Model = R::Related>,
{
    fn add<F: 'static>(loads: EagerLoads<M>) -> EagerLoads<M> {
        Eager::<M, R::Related>::for_method::<F, R>().__with(loads)
    }
}

impl<M: Model> EagerMethod<M> for MorphTo<M> {
    fn add<F: 'static>(loads: EagerLoads<M>) -> EagerLoads<M> {
        MorphEager::<M>::for_method::<F>().__with(loads)
    }
}

impl<M: Model, E: super::Morph> EagerMethod<M> for super::MorphQuery<M, E> {
    fn add<F: 'static>(loads: EagerLoads<M>) -> EagerLoads<M> {
        MorphEager::<M, E>::for_method::<F>().__with(loads)
    }
}

pub(super) fn relation_from<R: LoadedRelation>(descriptor: &Descriptor) -> R {
    *descriptor()
        .downcast::<R>()
        .unwrap_or_else(|_| panic!("模型关系工厂返回的类型应为 {}", std::any::type_name::<R>()))
}

impl<M, R, F> IntoEager<M> for F
where
    M: Model,
    R: EagerMethod<M>,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    fn __with(self, loads: EagerLoads<M>) -> EagerLoads<M> {
        R::add::<F>(loads)
    }
}

macro_rules! tuple_eager {
    ($($item:ident $value:ident),+) => {
        impl<M: Model, $($item: IntoEager<M>),+> IntoEager<M> for ($($item,)+) {
            fn __with(self, loads: EagerLoads<M>) -> EagerLoads<M> {
                let ($($value,)+) = self;
                $(let loads = $value.__with(loads);)+
                loads
            }
        }

        impl<M: Model, $($item: IntoCount<M>),+> IntoCount<M> for ($($item,)+) {
            fn __aggregate(self, loads: EagerLoads<M>, existence: bool) -> EagerLoads<M> {
                let ($($value,)+) = self;
                $(let loads = $value.__aggregate(loads, existence);)+
                loads
            }
        }
    };
}

tuple_eager!(A a, B b);
tuple_eager!(A a, B b, C c);
tuple_eager!(A a, B b, C c, D d);
tuple_eager!(A a, B b, C c, D d, E e);
tuple_eager!(A a, B b, C c, D d, E e, F f);
tuple_eager!(A a, B b, C c, D d, E e, F f, G g);
tuple_eager!(A a, B b, C c, D d, E e, F f, G g, H h);
