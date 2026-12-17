use std::{marker::PhantomData, ops::Deref, sync::Arc};

use crate::database::{DatabaseError, DatabaseResult, QueryDecode, Value};

use super::{
    Attributes, Column, FillValue, JoinRow, Model, ModelState, Numeric, Ordered, QueryTable,
    RelatedCollection, RelationAggregate, relations::JoinedCollection,
};

#[doc(hidden)]
pub fn __model_column<T: QueryDecode + Default>(
    state: &ModelState,
    model: &'static str,
    column: &str,
    required: bool,
) -> DatabaseResult<T> {
    match state.get_attribute(column) {
        Some(value) => T::decode_query_value(value.clone()),
        None if !required => Ok(T::default()),
        None => Err(DatabaseError::MissingAttribute {
            model,
            attribute: column.to_owned(),
        }),
    }
}

#[doc(hidden)]
pub fn __declared_column_changes<T: QueryDecode + Default + serde::Serialize + 'static>(
    state: &ModelState,
    changes: &mut Attributes,
    column: &'static str,
    value: &T,
) -> DatabaseResult<()> {
    track_column(state, changes, column, value, |value| {
        // 时间戳沿用模型填充的 UTC 日期时间格式，避免将 JSON 的时区后缀写入数据库。
        let field = value as &dyn std::any::Any;
        if let Some(timestamp) = field.downcast_ref::<jiff::Timestamp>() {
            return FillValue::<jiff::Timestamp>::fill_value(*timestamp);
        }
        if let Some(timestamp) = field.downcast_ref::<Option<jiff::Timestamp>>() {
            return FillValue::<Option<jiff::Timestamp>>::fill_value(*timestamp);
        }
        super::column_aggregate::encode(value)
    })
}

fn track_column<T: QueryDecode + Default>(
    state: &ModelState,
    changes: &mut Attributes,
    column: &'static str,
    value: &T,
    encode: impl Fn(&T) -> DatabaseResult<Value>,
) -> DatabaseResult<()> {
    let new = encode(value)?;
    let current = state
        .get_attribute(column)
        .cloned()
        .map(T::decode_query_value)
        .transpose()?
        .unwrap_or_default();
    if new != encode(&current)? {
        changes.insert(column.to_owned(), new);
    }
    Ok(())
}

/// 隐藏列可用数据库值比较变更，凭据无需支持 JSON 序列化。
#[doc(hidden)]
pub struct __HiddenColumn<'a, T>(pub &'a T);

#[doc(hidden)]
pub trait __TrackHiddenColumn {
    fn __track(
        self,
        state: &ModelState,
        changes: &mut Attributes,
        column: &'static str,
    ) -> DatabaseResult<()>;
}

impl<T: QueryDecode + Default + serde::Serialize + 'static> __TrackHiddenColumn
    for &&__HiddenColumn<'_, T>
{
    fn __track(
        self,
        state: &ModelState,
        changes: &mut Attributes,
        column: &'static str,
    ) -> DatabaseResult<()> {
        __declared_column_changes(state, changes, column, self.0)
    }
}

impl<T: QueryDecode + Default + FillValue<T> + Clone> __TrackHiddenColumn
    for &__HiddenColumn<'_, T>
{
    fn __track(
        self,
        state: &ModelState,
        changes: &mut Attributes,
        column: &'static str,
    ) -> DatabaseResult<()> {
        track_column(state, changes, column, self.0, |value| {
            value.clone().fill_value()
        })
    }
}

#[doc(hidden)]
pub fn __copy_declared_without_relations<M: Model + Clone>(model: &M) -> M {
    let mut copy = M::clone(model);
    let state = copy.state_mut();
    let pivot = state.pivot_identity;
    let columns = M::__declared_columns();
    state.retain_columns(|name| {
        columns.contains(&name) || pivot.is_some_and(|pivot| pivot.columns().any(|key| key == name))
    });
    copy.unset_relations();
    copy
}

#[derive(Clone, Default)]
struct FieldAggregates {
    name: &'static str,
    values: Attributes,
}

const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<FieldAggregates>();
};

impl FieldAggregates {
    fn collect<M: Model>(model: &M, name: &'static str) -> Self {
        let prefix = format!("{name}_");
        let values = model
            .state()
            .get_attributes()
            .iter()
            .filter(|(key, _)| {
                key.strip_prefix(&prefix).is_some_and(|suffix| {
                    matches!(suffix, "count" | "exists")
                        || ["sum_", "avg_", "min_", "max_"]
                            .iter()
                            .any(|operation| suffix.starts_with(operation))
                })
            })
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        Self { name, values }
    }

    #[track_caller]
    fn count(&self, loaded: Option<usize>) -> u64 {
        self.values
            .get(&format!("{}_count", self.name))
            .cloned()
            .map(|value| u64::decode_query_value(value).expect("关系计数必须是非负整数"))
            .or_else(|| loaded.map(|size| size as u64))
            .unwrap_or_else(|| {
                panic!(
                    "关系 `{}` 缺少计数，请调用 `with_count` 或加载关系",
                    self.name
                )
            })
    }

    #[track_caller]
    fn exists(&self, loaded: Option<usize>) -> bool {
        self.values
            .get(&format!("{}_exists", self.name))
            .cloned()
            .map(|value| bool::decode_query_value(value).expect("关系存在结果必须是布尔值"))
            .unwrap_or_else(|| self.count(loaded) != 0)
    }

    #[track_caller]
    fn value<T: QueryDecode>(&self, aggregate: RelationAggregate<'_>) -> T {
        let alias = aggregate.alias(self.name).expect("无效的关系聚合名称");
        let value = self.values.get(&alias).unwrap_or_else(|| {
            let (method, _) = aggregate.function();
            panic!(
                "关系 `{}` 缺少 `{alias}`，请调用 `with_{method}`",
                self.name
            )
        });
        T::decode_query_value(value.clone()).expect("关系字段聚合返回类型不匹配")
    }
}

macro_rules! aggregate_readers {
    () => {
        #[track_caller]
        pub fn count(&self) -> u64 {
            self.aggregates.count(self.loaded_size)
        }

        #[track_caller]
        pub fn exists(&self) -> bool {
            self.aggregates.exists(self.loaded_size)
        }

        #[track_caller]
        pub fn sum<C: QueryTable<R>, V: Numeric>(&self, column: Column<C, V>) -> V::Sum {
            self.aggregates.value(RelationAggregate::Sum(column.name()))
        }

        #[track_caller]
        pub fn avg<C: QueryTable<R>, V: Numeric>(&self, column: Column<C, V>) -> Option<f64> {
            self.aggregates.value(RelationAggregate::Avg(column.name()))
        }

        #[track_caller]
        pub fn min<C: QueryTable<R>, V: Ordered>(&self, column: Column<C, V>) -> Option<V::Value> {
            self.aggregates.value(RelationAggregate::Min(column.name()))
        }

        #[track_caller]
        pub fn max<C: QueryTable<R>, V: Ordered>(&self, column: Column<C, V>) -> Option<V::Value> {
            self.aggregates.value(RelationAggregate::Max(column.name()))
        }
    };
}

#[doc(hidden)]
pub trait ManyFieldRows<R: Model> {
    type Rows: Clone + Send + Sync + 'static;
    fn size(rows: &Self::Rows) -> usize;
}

impl<R: Model> ManyFieldRows<R> for () {
    type Rows = RelatedCollection<R>;
    fn size(rows: &Self::Rows) -> usize {
        rows.len()
    }
}

impl<R: Model, J: JoinRow> ManyFieldRows<R> for J {
    type Rows = JoinedCollection<R, J>;
    fn size(rows: &Self::Rows) -> usize {
        rows.len()
    }
}

/// 由 `#[model]` 装配的多条关联记录及其聚合字段。
pub struct LoadedMany<R: Model, J: ManyFieldRows<R> = ()> {
    rows: Option<J::Rows>,
    loaded_size: Option<usize>,
    aggregates: FieldAggregates,
}

// 安全性：ManyFieldRows 保证 Rows 实现 Send 和 Sync，其余字段同样满足。
// 直接使用关联类型的约束，避免编译器递归遍历关系图。
unsafe impl<R: Model, J: ManyFieldRows<R>> Send for LoadedMany<R, J> {}
unsafe impl<R: Model, J: ManyFieldRows<R>> Sync for LoadedMany<R, J> {}

impl<R: Model, J: ManyFieldRows<R>> LoadedMany<R, J> {
    #[doc(hidden)]
    pub fn __unloaded(name: &'static str) -> Self {
        Self {
            rows: None,
            loaded_size: None,
            aggregates: FieldAggregates {
                name,
                values: Attributes::new(),
            },
        }
    }

    #[doc(hidden)]
    pub fn __project<M: Model>(model: &M, name: &'static str) -> Self {
        let rows = model.get_relation::<J::Rows>(name).cloned();
        Self {
            loaded_size: rows.as_ref().map(J::size),
            rows,
            aggregates: FieldAggregates::collect(model, name),
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.rows.is_some()
    }

    pub fn try_loaded(&self) -> Option<&J::Rows> {
        self.rows.as_ref()
    }

    aggregate_readers!();
}

impl<R: Model, J: ManyFieldRows<R>> Clone for LoadedMany<R, J> {
    fn clone(&self) -> Self {
        Self {
            rows: self.rows.clone(),
            loaded_size: self.loaded_size,
            aggregates: self.aggregates.clone(),
        }
    }
}

impl<R: Model, J: ManyFieldRows<R>> Default for LoadedMany<R, J> {
    fn default() -> Self {
        Self::__unloaded("")
    }
}

impl<R: Model, J: ManyFieldRows<R>> Deref for LoadedMany<R, J> {
    type Target = J::Rows;
    #[track_caller]
    fn deref(&self) -> &Self::Target {
        self.try_loaded().unwrap_or_else(|| {
            panic!(
                "关系 `{}` 尚未加载，请调用 `with` 或 `load`",
                self.aggregates.name
            )
        })
    }
}

pub type HasMany<R> = LoadedMany<R>;
/// 通过中间模型加载的多条关联记录。
pub type HasManyThrough<R> = LoadedMany<R>;
pub type BelongsToMany<R, J = ()> = LoadedMany<R, J>;
pub type MorphMany<R> = LoadedMany<R>;
pub type MorphToMany<R, J = ()> = LoadedMany<R, J>;
pub type MorphedByMany<R, J = ()> = LoadedMany<R, J>;

#[doc(hidden)]
pub trait OneFieldRow: Send + Sync + 'static {
    type Model: Model;
    type Loaded: Clone + Send + Sync + 'static;
    const OPTIONAL: bool;
    fn value(row: &Option<Arc<Self::Model>>) -> Option<Self::Loaded>;
}

impl<R: Model> OneFieldRow for R {
    type Model = R;
    type Loaded = Arc<R>;
    const OPTIONAL: bool = false;
    fn value(row: &Option<Arc<R>>) -> Option<Self::Loaded> {
        row.clone()
    }
}

impl<R: Model> OneFieldRow for Option<R> {
    type Model = R;
    type Loaded = Option<Arc<R>>;
    const OPTIONAL: bool = true;
    fn value(row: &Option<Arc<R>>) -> Option<Self::Loaded> {
        Some(row.clone())
    }
}

/// 由 `#[model]` 装配的单条关联记录及其聚合字段。
pub struct LoadedOne<T: OneFieldRow> {
    row: Option<T::Loaded>,
    loaded_size: Option<usize>,
    aggregates: FieldAggregates,
    marker: PhantomData<fn() -> T>,
}

// 安全性：OneFieldRow 保证 Loaded 实现 Send 和 Sync，其余字段同样满足。
unsafe impl<T: OneFieldRow> Send for LoadedOne<T> {}
unsafe impl<T: OneFieldRow> Sync for LoadedOne<T> {}

impl<T: OneFieldRow<Model = R>, R: Model> LoadedOne<T> {
    #[doc(hidden)]
    pub fn __unloaded(name: &'static str) -> Self {
        Self {
            row: None,
            loaded_size: None,
            aggregates: FieldAggregates {
                name,
                values: Attributes::new(),
            },
            marker: PhantomData,
        }
    }

    #[doc(hidden)]
    pub fn __project<M: Model>(model: &M, name: &'static str) -> Self {
        let row = model.get_relation::<Option<Arc<R>>>(name);
        Self {
            row: row.and_then(T::value),
            loaded_size: row.map(|row| usize::from(row.is_some())),
            aggregates: FieldAggregates::collect(model, name),
            marker: PhantomData,
        }
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded_size.is_some()
    }

    pub fn try_loaded(&self) -> Option<&T::Loaded> {
        self.row.as_ref()
    }

    #[doc(hidden)]
    pub fn __validate(&self) -> DatabaseResult<()> {
        if !T::OPTIONAL && self.loaded_size == Some(0) {
            return Err(DatabaseError::MissingAttribute {
                model: R::metadata().table,
                attribute: self.aggregates.name.to_owned(),
            });
        }
        Ok(())
    }

    aggregate_readers!();
}

impl<T: OneFieldRow> Clone for LoadedOne<T> {
    fn clone(&self) -> Self {
        Self {
            row: self.row.clone(),
            loaded_size: self.loaded_size,
            aggregates: self.aggregates.clone(),
            marker: PhantomData,
        }
    }
}

impl<T: OneFieldRow> Default for LoadedOne<T> {
    fn default() -> Self {
        Self::__unloaded("")
    }
}

impl<T: OneFieldRow<Model = R>, R: Model> Deref for LoadedOne<T> {
    type Target = T::Loaded;
    #[track_caller]
    fn deref(&self) -> &Self::Target {
        self.try_loaded().unwrap_or_else(|| {
            panic!(
                "关系 `{}` 尚无关联记录，请检查加载和外键",
                self.aggregates.name
            )
        })
    }
}

pub type HasOne<R> = LoadedOne<R>;
/// 通过中间模型加载的单条关联记录。
pub type HasOneThrough<R> = LoadedOne<R>;
pub type BelongsTo<R> = LoadedOne<R>;
pub type MorphOne<R> = LoadedOne<R>;
