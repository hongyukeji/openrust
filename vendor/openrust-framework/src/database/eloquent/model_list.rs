use crate::database::{DatabaseFuture, DatabaseResult, Value, events::with_query_caller};

use super::{
    Column, EagerLoads, IntoAggregate, IntoCount, IntoEager, Model, Numeric, Ordered, QueryTable,
    RelationAggregate,
    column_aggregate::AggregateProjection,
    concerns::has_relationships::{load_eager, load_missing_eager},
};

/// 对已有模型切片或 `Vec` 成批加载关系。
pub trait ModelList<M: Model> {
    /// 按原顺序返回模型主键，未设置主键的位置为 `Null`。
    fn keys(&self) -> Vec<Value>;

    /// 加载指定关系和子关系。
    fn load(&mut self, relations: impl IntoEager<M>) -> DatabaseFuture<'_, DatabaseResult<()>>;

    /// 补载缺失的关系，并检查已加载关系的子关系。
    fn load_missing(
        &mut self,
        relations: impl IntoEager<M>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>;

    /// 加载关系计数。
    fn load_count(
        &mut self,
        relations: impl IntoCount<M>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>;

    /// 加载关系存在结果。
    fn load_exists(
        &mut self,
        relations: impl IntoCount<M>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>;

    /// 求关联列的总和。
    fn load_sum<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Numeric;

    /// 求关联列的平均值。
    fn load_avg<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Numeric;

    /// 读取关联列的最小值。
    fn load_min<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Ordered;

    /// 读取关联列的最大值。
    fn load_max<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Ordered;
}

impl<M: Model> ModelList<M> for [M] {
    fn keys(&self) -> Vec<Value> {
        self.iter()
            .map(|model| model.get_key().cloned().unwrap_or(Value::Null))
            .collect()
    }

    #[track_caller]
    fn load(&mut self, relations: impl IntoEager<M>) -> DatabaseFuture<'_, DatabaseResult<()>> {
        let loads = relations.__with(EagerLoads::default());
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            load_eager(loads, self),
        ))
    }

    #[track_caller]
    fn load_missing(
        &mut self,
        relations: impl IntoEager<M>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>> {
        let loads = relations.__with(EagerLoads::default());
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            load_missing_eager(loads, self),
        ))
    }

    #[track_caller]
    fn load_count(
        &mut self,
        relations: impl IntoCount<M>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>> {
        let loads = relations.__aggregate(EagerLoads::default(), false);
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            load_eager(loads, self),
        ))
    }

    #[track_caller]
    fn load_exists(
        &mut self,
        relations: impl IntoCount<M>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>> {
        let loads = relations.__aggregate(EagerLoads::default(), true);
        Box::pin(with_query_caller(
            std::panic::Location::caller(),
            load_eager(loads, self),
        ))
    }

    #[track_caller]
    fn load_sum<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Numeric,
    {
        load_column(
            self,
            relation,
            AggregateProjection::sum::<T>(column.name(), C::__aggregate_table()),
        )
    }

    #[track_caller]
    fn load_avg<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Numeric,
    {
        load_column(
            self,
            relation,
            AggregateProjection::avg(column.name(), C::__aggregate_table()),
        )
    }

    #[track_caller]
    fn load_min<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Ordered,
    {
        load_column(
            self,
            relation,
            AggregateProjection::extreme::<T>(
                RelationAggregate::Min(column.name()),
                C::__aggregate_table(),
            ),
        )
    }

    #[track_caller]
    fn load_max<R, C, T>(
        &mut self,
        relation: R,
        column: Column<C, T>,
    ) -> DatabaseFuture<'_, DatabaseResult<()>>
    where
        R: IntoAggregate<M>,
        C: QueryTable<R::Related>,
        T: Ordered,
    {
        load_column(
            self,
            relation,
            AggregateProjection::extreme::<T>(
                RelationAggregate::Max(column.name()),
                C::__aggregate_table(),
            ),
        )
    }
}

#[track_caller]
fn load_column<M: Model>(
    models: &mut [M],
    relation: impl IntoAggregate<M>,
    projection: AggregateProjection,
) -> DatabaseFuture<'_, DatabaseResult<()>> {
    let loads = relation
        .__eager()
        .with_aggregate(EagerLoads::default(), projection);
    Box::pin(with_query_caller(
        std::panic::Location::caller(),
        load_eager(loads, models),
    ))
}
