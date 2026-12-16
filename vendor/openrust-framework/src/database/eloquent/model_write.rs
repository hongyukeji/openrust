use std::sync::Arc;
use std::{
    collections::{BTreeMap, HashSet},
    fmt,
    future::IntoFuture,
    ops::{Add, Sub},
    panic::Location,
};

use indexmap::IndexMap;

use crate::database::{
    Connection, DatabaseError, DatabaseFuture, DatabaseResult, QueryDecode, Transaction, Value,
    Values,
    events::with_query_caller,
    query::{ArithmeticOperator, ColumnArithmetic, IntoCondition},
};

use super::{
    Assignments, Attributes, Builder, Column, Columns, Fill, FillValue, JoinRow, Model, ModelState,
    Morph, MorphModel, MorphType, RelatedCollection, Variant,
    builder::declared_equality_attributes,
    factories::{
        EvaluatedFactoryRow, Factory, FactoryAttributes, FactoryBuild, FactoryBuildScope,
        FactoryChildInput, IntoModels, RecycledModel, Relationship, current_recycled_models,
        with_nested_transaction,
    },
    fill::PendingPassword,
    persistence,
    relations::{
        BelongsTo, BelongsToMany, HasMany, HasOne, JoinRelation, MorphAssignment, MorphMany,
        MorphOne, MorphTo, Relation,
    },
};

struct Pending<T> {
    assignments: DatabaseResult<T>,
    caller: &'static Location<'static>,
}

impl<T: Default> Pending<T> {
    fn new(caller: &'static Location<'static>) -> Self {
        Self {
            assignments: Ok(T::default()),
            caller,
        }
    }

    fn assign(&mut self, write: impl FnOnce(&mut T) -> DatabaseResult<()>) {
        if let Ok(assignments) = &mut self.assignments
            && let Err(error) = write(assignments)
        {
            self.assignments = Err(error);
        }
    }
}

/// 一个写入字段的值。更新还接受类型化的增减操作。
#[diagnostic::on_unimplemented(message = "输入类型 `{Self}` 无法更新 `{T}` 列")]
pub trait UpdateValue<T>: Send {
    #[doc(hidden)]
    fn __update<M: Model, U: Updates<M>>(self, column: Column<M, T>, update: U) -> U;
}

#[doc(hidden)]
pub trait Updates<M: Model>: Sized {
    fn __set<T>(self, column: Column<M, T>, value: impl FillValue<T>) -> Self;
    fn __increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self;
    fn __decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self;
}

impl<T, V: FillValue<T>> UpdateValue<T> for V {
    fn __update<M: Model, U: Updates<M>>(self, column: Column<M, T>, update: U) -> U {
        update.__set(column, self)
    }
}

#[doc(hidden)]
pub struct Null;

impl<T> FillValue<Option<T>> for Null {
    fn fill_value(self) -> DatabaseResult<crate::database::Value> {
        Ok(crate::database::Value::Null)
    }
}

#[doc(hidden)]
pub struct Increment<T>(pub T);

#[doc(hidden)]
pub struct Decrement<T>(pub T);

macro_rules! arithmetic_values {
    ($($number:ty),+ $(,)?) => {$(
        impl UpdateValue<$number> for Increment<$number> {
            fn __update<M: Model, U: Updates<M>>(self, column: Column<M, $number>, update: U) -> U {
                update.__increment(column, self.0)
            }
        }

        impl UpdateValue<$number> for Decrement<$number> {
            fn __update<M: Model, U: Updates<M>>(self, column: Column<M, $number>, update: U) -> U {
                update.__decrement(column, self.0)
            }
        }
    )+};
}

arithmetic_values!(
    i8,
    i16,
    i32,
    i64,
    u8,
    u16,
    u32,
    u64,
    f32,
    f64,
    crate::numeric::Decimal
);

struct Changes<M> {
    pending: Pending<Assignments<M>>,
    arithmetic: Vec<ColumnArithmetic>,
}

impl<M: Model> Changes<M> {
    fn new(caller: &'static Location<'static>) -> Self {
        Self {
            pending: Pending::new(caller),
            arithmetic: Vec::new(),
        }
    }

    fn arithmetic<T: FillValue<T>>(
        &mut self,
        column: Column<M, T>,
        operator: ArithmeticOperator,
        amount: T,
    ) {
        self.pending.assign(|_| {
            let column = column.name();
            T::__validate_column::<M>(column)?;
            self.arithmetic.push(ColumnArithmetic {
                column,
                operator,
                amount: amount.fill_value()?,
            });
            Ok(())
        });
    }
}

/// 声明式模型的创建操作，在等待时解析当前连接并写入。
#[doc(hidden)]
pub struct CreateBuilder<M: Model> {
    pending: Pending<CreateFields<M>>,
    factory: Option<FactoryCreate<M>>,
    factory_scope: Option<FactoryBuildScope>,
    context: Option<CreateContext<M>>,
    attachments: Vec<CreateAttachment<M>>,
    columns: &'static [&'static str],
    required: &'static [&'static str],
    quietly: bool,
}

struct FactoryCreate<M: Model> {
    source: Box<Factory<M>>,
    row: Box<DatabaseResult<EvaluatedFactoryRow<M>>>,
}

#[doc(hidden)]
pub trait CreateModel: Model {
    type Builder: From<CreateBuilder<Self>>
        + IntoFuture<Output = DatabaseResult<Self>>
        + IntoCreate<Self>;
}

#[derive(Default)]
pub(super) struct CreateAttributes {
    pub(super) values: Attributes,
    // 普通 SQL 条件仍可提供插入默认值，钩子只读取带类型的输入。
    pub(super) untyped: HashSet<&'static str>,
}

impl CreateAttributes {
    pub(super) fn new(values: Attributes) -> Self {
        Self {
            values,
            ..Self::default()
        }
    }

    pub(super) fn insert(&mut self, column: &'static str, value: Value, typed: bool) {
        self.values.insert(column.into(), value);
        if typed {
            self.untyped.remove(column);
        } else {
            self.untyped.insert(column);
        }
    }

    pub(super) fn extend(&mut self, values: Attributes) {
        self.untyped.retain(|name| !values.contains_key(*name));
        self.values.extend(values);
    }
}

pub(super) type CreateDraft<M> = (M, CreateAttributes, Vec<&'static str>);
type CreateContext<M> = Box<dyn FnOnce(CreateAttributes) -> DatabaseResult<CreateDraft<M>> + Send>;

type CreateAttachment<M> = Box<
    dyn for<'a> FnOnce(&'a M, &'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<()>> + Send,
>;
type CreateChildGroup<M> = Box<
    dyn for<'a> FnOnce(
            &'a mut M,
            &'a mut Transaction,
            &'a HashSet<&'static str>,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send,
>;

struct NestedChildren<M> {
    groups: Vec<CreateChildGroup<M>>,
    factories: Vec<Box<Relationship<M>>>,
    nonempty: HashSet<&'static str>,
}

impl<M> Default for NestedChildren<M> {
    fn default() -> Self {
        Self {
            groups: Vec::new(),
            factories: Vec::new(),
            nonempty: HashSet::new(),
        }
    }
}

impl<M> NestedChildren<M> {
    fn is_empty(&self) -> bool {
        self.groups.is_empty() && self.factories.is_empty()
    }
}

type HoldParent<M> = Box<dyn FnOnce(&mut M) -> DatabaseResult<()> + Send>;
type ParentAssignment<M> = (Value, HoldParent<M>);
type ExistingParent<M> =
    Arc<dyn Fn(&M, &Connection) -> DatabaseResult<ParentAssignment<M>> + Send + Sync>;
type CreateRelatedParent<M> = Box<
    dyn for<'a> FnOnce(
            &'a M,
            &'a mut Transaction,
        ) -> DatabaseFuture<'a, DatabaseResult<ParentAssignment<M>>>
        + Send,
>;

enum ResolveParent<M> {
    Existing(ExistingParent<M>),
    Create(CreateRelatedParent<M>),
    Factory {
        reuse: ReuseFactoryParent<M>,
        create: CreateRelatedParent<M>,
    },
}

type ReuseFactoryParent<M> = Box<
    dyn FnOnce(&M, &Connection, &[RecycledModel]) -> DatabaseResult<Option<ParentAssignment<M>>>
        + Send,
>;
type RunFactoryOwner<N> =
    Box<dyn for<'a> FnOnce(&'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<N>> + Send>;
type ReuseFactoryOwner<N> = Box<dyn FnOnce(&Connection, &[RecycledModel]) -> Option<N> + Send>;

#[doc(hidden)]
pub struct DeferredFactoryParent<N> {
    pub(super) create: RunFactoryOwner<N>,
    pub(super) reuse: ReuseFactoryOwner<N>,
}

/// `create!` 的类型化字段和待创建的所属模型。
#[doc(hidden)]
pub struct CreateFields<M: Model> {
    columns: Assignments<M>,
    parents: indexmap::IndexMap<&'static str, ResolveParent<M>>,
    children: NestedChildren<M>,
}

impl<M: Model> Default for CreateFields<M> {
    fn default() -> Self {
        Self {
            columns: Assignments::new(),
            parents: indexmap::IndexMap::new(),
            children: NestedChildren::default(),
        }
    }
}

impl<M: Model> CreateFields<M> {
    pub fn __set<F: CreateField<M, V>, V>(&mut self, field: F, value: V) -> DatabaseResult<()> {
        field.__assign(value, self)
    }

    pub fn __fill(&mut self, input: impl Fill<M>) -> DatabaseResult<()> {
        let mut fields = Assignments::new();
        input.__fill(&mut fields)?;
        self.parents.retain(|column, _| !fields.contains(column));
        self.columns.merge(fields);
        Ok(())
    }

    pub(super) async fn into_attributes(self) -> DatabaseResult<Attributes> {
        if !self.parents.is_empty() || !self.children.is_empty() {
            return Err(DatabaseError::InvalidQuery("嵌套创建需要声明式模型"));
        }
        self.columns.resolve(None).await
    }
}

#[doc(hidden)]
pub trait CreateField<M: Model, V> {
    #[track_caller]
    fn __assign(self, value: V, fields: &mut CreateFields<M>) -> DatabaseResult<()>;
}

impl<M: Model, T, V: FillValue<T>> CreateField<M, V> for Column<M, T> {
    fn __assign(self, value: V, fields: &mut CreateFields<M>) -> DatabaseResult<()> {
        fields.columns.__set(self, value)?;
        fields.parents.shift_remove(self.name());
        Ok(())
    }
}

/// 可在创建子模型时指定的所属模型、创建构建器或工厂。
#[diagnostic::on_unimplemented(message = "`{Self}` 不能作为 `{N}` 所属模型")]
pub trait IntoParent<N: Model>: Send {
    #[doc(hidden)]
    fn __parent(self) -> ParentInput<N>;
}

#[doc(hidden)]
pub enum ParentInput<N: Model> {
    Existing(N),
    Create(Box<CreateBuilder<N>>),
    Factory(Box<Factory<N>>),
    Deferred(DeferredFactoryParent<N>),
}

impl<N: Model> IntoParent<N> for N {
    fn __parent(self) -> ParentInput<N> {
        ParentInput::Existing(self)
    }
}

impl<N: Model> IntoParent<N> for &N {
    fn __parent(self) -> ParentInput<N> {
        ParentInput::Existing(N::from_state(self.state().clone()))
    }
}

impl<N: Model> IntoParent<N> for Factory<N> {
    fn __parent(self) -> ParentInput<N> {
        ParentInput::Factory(Box::new(self))
    }
}

#[doc(hidden)]
pub struct CreateParent<M: Model, N: Model> {
    name: &'static str,
    relation: fn() -> super::relations::BelongsTo<M, N>,
}

impl<M: Model, N: Model> CreateParent<M, N> {
    pub const fn new(
        name: &'static str,
        relation: fn() -> super::relations::BelongsTo<M, N>,
    ) -> Self {
        Self { name, relation }
    }
}

impl<M: Model, N: Model, V: IntoParent<N>> CreateField<M, V> for CreateParent<M, N> {
    fn __assign(self, value: V, fields: &mut CreateFields<M>) -> DatabaseResult<()> {
        assign_belongs_to(
            fields,
            Arc::new((self.relation)()),
            Some(self.name),
            value.__parent(),
        )
    }
}

fn assign_belongs_to<M: Model, N: Model>(
    fields: &mut CreateFields<M>,
    relation: Arc<BelongsTo<M, N>>,
    name: Option<&'static str>,
    parent: ParentInput<N>,
) -> DatabaseResult<()> {
    let (column, _) = relation.identity_columns();
    fields.columns.remove(column);
    fields.parents.shift_remove(column);
    let associate = move |model: &M, parent: Arc<N>| -> DatabaseResult<ParentAssignment<M>> {
        let key = relation.association_key(model, &parent)?.clone();
        let relation = Arc::clone(&relation);
        let hold: HoldParent<M> = Box::new(move |model| {
            if let Some(name) = name {
                relation.hold_created_owner(model, parent, name)?;
            }
            Ok(())
        });
        Ok((key, hold))
    };
    let resolve = match parent {
        ParentInput::Existing(parent) => {
            let parent = Arc::new(parent);
            ResolveParent::Existing(Arc::new(move |model, _| associate(model, parent.clone())))
        }
        ParentInput::Create(builder) => {
            ResolveParent::Create(Box::new(move |model, transaction| {
                Box::pin(async move {
                    let parent = builder.run_nested(transaction).await?;
                    associate(model, Arc::new(parent))
                })
            }))
        }
        ParentInput::Factory(factory) => {
            ResolveParent::Create(Box::new(move |model, transaction| {
                Box::pin(async move {
                    let parent = factory.create_as_owner(transaction).await?;
                    associate(model, Arc::new(parent))
                })
            }))
        }
        ParentInput::Deferred(DeferredFactoryParent { create, reuse }) => {
            let reuse_associate = associate.clone();
            ResolveParent::Factory {
                reuse: Box::new(move |model, connection, pool| {
                    reuse(connection, pool)
                        .map(|owner| reuse_associate(model, Arc::new(owner)))
                        .transpose()
                }),
                create: Box::new(move |model, transaction| {
                    Box::pin(async move {
                        let parent = create(transaction).await?;
                        associate(model, Arc::new(parent))
                    })
                }),
            }
        }
    };
    fields.parents.insert(column, resolve);
    Ok(())
}

/// 可用于更新多态所属关系的已存在模型。
#[diagnostic::on_unimplemented(message = "`{Self}` 不能作为 `{E}` 多态所属模型")]
pub trait IntoMorph<E: Morph, const OPTIONAL: bool = false>: Send {
    #[doc(hidden)]
    fn __morph(self) -> Option<E>;
}

impl<E: Morph + Variant<N>, N: Model + Clone, const OPTIONAL: bool> IntoMorph<E, OPTIONAL> for &N {
    fn __morph(self) -> Option<E> {
        Some(E::from(self.clone()))
    }
}

impl<E: Morph> IntoMorph<E, true> for Null {
    fn __morph(self) -> Option<E> {
        None
    }
}

impl<E: Morph> IntoMorph<E, true> for Option<&E> {
    fn __morph(self) -> Option<E> {
        self.cloned()
    }
}

/// 可在创建子模型时指定的多态所属模型、创建构建器或工厂。
#[diagnostic::on_unimplemented(message = "`{Self}` 不能用于创建 `{E}` 多态所属关系")]
pub trait IntoMorphParent<E: Morph, const OPTIONAL: bool = false>: Send {
    #[doc(hidden)]
    fn __morph_parent(self) -> MorphParent<E>;
}

type ResolveMorph<E> =
    Box<dyn FnOnce(&mut Transaction) -> DatabaseFuture<'_, DatabaseResult<E>> + Send>;

#[doc(hidden)]
pub enum MorphParent<E> {
    Existing(Option<E>),
    Create(MorphType<E>, ResolveMorph<E>),
    Deferred(MorphType<E>, DeferredFactoryParent<E>),
}

impl<E: Morph> MorphParent<E> {
    pub fn __create<N: MorphModel>(builder: CreateBuilder<N>) -> Self
    where
        E: Variant<N>,
    {
        Self::Create(
            MorphType::of::<N>(),
            Box::new(|transaction| {
                Box::pin(async move { builder.run_nested(transaction).await.map(E::from) })
            }),
        )
    }
}

impl<E: Morph + Variant<N>, N: Model + Clone, const OPTIONAL: bool> IntoMorphParent<E, OPTIONAL>
    for &N
{
    fn __morph_parent(self) -> MorphParent<E> {
        MorphParent::Existing(Some(E::from(self.clone())))
    }
}

impl<E: Morph + Variant<N>, N: MorphModel, const OPTIONAL: bool> IntoMorphParent<E, OPTIONAL>
    for Factory<N>
{
    fn __morph_parent(self) -> MorphParent<E> {
        MorphParent::Create(
            MorphType::of::<N>(),
            Box::new(|transaction| {
                Box::pin(async move { self.create_as_owner(transaction).await.map(E::from) })
            }),
        )
    }
}

impl<E: Morph> IntoMorphParent<E, true> for Null {
    fn __morph_parent(self) -> MorphParent<E> {
        MorphParent::Existing(None)
    }
}

impl<E: Morph> IntoMorphParent<E, true> for Option<&E> {
    fn __morph_parent(self) -> MorphParent<E> {
        MorphParent::Existing(self.cloned())
    }
}

#[doc(hidden)]
pub struct MorphParentField<M: Model, E, const OPTIONAL: bool> {
    name: &'static str,
    relation: fn() -> MorphTo<M>,
    enumeration: std::marker::PhantomData<fn() -> E>,
}

impl<M: Model, E, const OPTIONAL: bool> MorphParentField<M, E, OPTIONAL> {
    pub const fn new(name: &'static str, relation: fn() -> MorphTo<M>) -> Self {
        Self {
            name,
            relation,
            enumeration: std::marker::PhantomData,
        }
    }
}

fn morph_assignment<M: Model, E: Morph>(
    relation: &MorphTo<M>,
    model: Option<E>,
) -> DatabaseResult<MorphAssignment> {
    match model {
        Some(model) => model.__assignment(relation),
        None => Ok(MorphAssignment::empty()),
    }
}

impl<M: Model, E: Morph, V: IntoMorphParent<E, OPTIONAL>, const OPTIONAL: bool> CreateField<M, V>
    for MorphParentField<M, E, OPTIONAL>
{
    fn __assign(self, value: V, fields: &mut CreateFields<M>) -> DatabaseResult<()> {
        assign_morph_parent(
            fields,
            Arc::new((self.relation)()),
            Some(self.name),
            value.__morph_parent(),
        )
    }
}

fn assign_morph_parent<M: Model, E: Morph>(
    fields: &mut CreateFields<M>,
    relation: Arc<MorphTo<M>>,
    name: Option<&'static str>,
    parent: MorphParent<E>,
) -> DatabaseResult<()> {
    let id = relation.id_column();
    let alias = match &parent {
        MorphParent::Existing(model) => model
            .as_ref()
            .map_or(Value::Null, |value| value.morph().into()),
        MorphParent::Create(alias, _) | MorphParent::Deferred(alias, _) => (*alias).into(),
    };
    fields
        .columns
        .insert_raw(relation.type_column().into(), alias);
    fields.columns.remove(id);
    fields.parents.shift_remove(id);
    let associate = move |model: Option<E>, connection: &Connection| {
        let assignment = morph_assignment(&relation, model)?;
        assignment.check_source(connection)?;
        let key = assignment.key().clone();
        let relation = Arc::clone(&relation);
        let hold: HoldParent<M> = Box::new(move |model| {
            if let Some(name) = name {
                relation.hold_assignment(model, name, &assignment);
            }
            Ok(())
        });
        Ok((key, hold))
    };
    let resolve = match parent {
        MorphParent::Existing(model) => ResolveParent::Existing(Arc::new(move |_, connection| {
            associate(model.clone(), connection)
        })),
        MorphParent::Create(_, create) => ResolveParent::Create(Box::new(move |_, transaction| {
            Box::pin(async move {
                let model = create(transaction).await?;
                associate(Some(model), transaction.get_connection())
            })
        })),
        MorphParent::Deferred(_, DeferredFactoryParent { create, reuse }) => {
            let reuse_associate = associate.clone();
            ResolveParent::Factory {
                reuse: Box::new(move |_, connection, pool| {
                    reuse(connection, pool)
                        .map(|parent| reuse_associate(Some(parent), connection))
                        .transpose()
                }),
                create: Box::new(move |_, transaction| {
                    Box::pin(async move {
                        let parent = create(transaction).await?;
                        associate(Some(parent), transaction.get_connection())
                    })
                }),
            }
        }
    };
    fields.parents.insert(id, resolve);
    Ok(())
}

struct MorphUpdate<M: Model> {
    relation: MorphTo<M>,
    assignment: MorphAssignment,
}

impl<M: Model> MorphUpdate<M> {
    fn matches(&self, attributes: &Attributes) -> bool {
        self.relation
            .assignment_matches(attributes, &self.assignment)
    }
}

fn set_morph_update<M: Model, E: Morph, const OPTIONAL: bool>(
    pending: &mut Pending<Assignments<M>>,
    updates: &mut IndexMap<&'static str, MorphUpdate<M>>,
    field: MorphParentField<M, E, OPTIONAL>,
    value: impl IntoMorph<E, OPTIONAL>,
) {
    pending.assign(|attributes| {
        let relation = (field.relation)();
        let assignment = morph_assignment(&relation, value.__morph())?;
        attributes.insert_raw(relation.type_column().into(), assignment.alias());
        attributes.insert_raw(relation.id_column().into(), assignment.key().clone());
        updates.insert(
            field.name,
            MorphUpdate {
                relation,
                assignment,
            },
        );
        Ok(())
    });
}

#[doc(hidden)]
pub struct CreateChildren<M, D> {
    name: &'static str,
    relation: fn() -> D,
    model: std::marker::PhantomData<fn() -> M>,
}

impl<M, D> CreateChildren<M, D> {
    pub const fn new(name: &'static str, relation: fn() -> D) -> Self {
        Self {
            name,
            relation,
            model: std::marker::PhantomData,
        }
    }
}

impl<M: Model, N: Model, V: IntoCreate<N>> CreateField<M, V> for CreateChildren<M, HasOne<M, N>> {
    fn __assign(self, child: V, fields: &mut CreateFields<M>) -> DatabaseResult<()> {
        self.queue_one(child, fields, HasOne::into_create_relation);
        Ok(())
    }
}

impl<M: Model, N: Model, V: IntoCreate<N>> CreateField<M, V> for CreateChildren<M, MorphOne<M, N>> {
    fn __assign(self, child: V, fields: &mut CreateFields<M>) -> DatabaseResult<()> {
        self.queue_one(child, fields, MorphOne::into_create_relation);
        Ok(())
    }
}

impl<M: Model, D> CreateChildren<M, D> {
    #[track_caller]
    fn queue_one<N: Model>(
        self,
        child: impl IntoCreate<N>,
        fields: &mut CreateFields<M>,
        into_relation: fn(D) -> HasMany<M, N>,
    ) where
        D: Relation<Parent = M, Output = Option<Arc<N>>>,
    {
        let child = child.__into_create(Location::caller());
        fields
            .children
            .groups
            .push(Box::new(move |parent, transaction, _| {
                Box::pin(async move {
                    let related = into_relation((self.relation)());
                    let child = related.create_nested(parent, child, transaction).await?;
                    if !parent.relation_loaded(self.name) {
                        parent.set_relation::<D>(self.name, Some(Arc::new(child)));
                    }
                    Ok(())
                })
            }));
    }
}

impl<M: Model, D: NestedCollection<Parent = M>, V: IntoChildCreates<D::Related>> CreateField<M, V>
    for CreateChildren<M, D>
{
    fn __assign(self, children: V, fields: &mut CreateFields<M>) -> DatabaseResult<()> {
        let children = children.__children(Location::caller());
        if !children.is_empty() {
            fields.children.nonempty.insert(self.name);
        }
        fields
            .children
            .groups
            .push(Box::new(move |parent, transaction, nonempty| {
                Box::pin(async move {
                    let mut models = Vec::with_capacity(children.len());
                    for child in children {
                        models.push((self.relation)().write(parent, child, transaction).await?);
                    }
                    (self.relation)().hold(parent, self.name, models, nonempty.contains(self.name))
                })
            }));
        Ok(())
    }
}

trait NestedCollection: 'static {
    type Parent: Model;
    type Related: Model;

    fn write<'a>(
        self,
        parent: &Self::Parent,
        child: CreateBuilder<Self::Related>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<Self::Related>>;

    fn hold(
        self,
        parent: &mut Self::Parent,
        name: &str,
        models: Vec<Self::Related>,
        has_rows: bool,
    ) -> DatabaseResult<()>;
}

pub(super) fn hold_created_collection<
    M: Model,
    N: Model,
    D: Relation<Parent = M, Output = RelatedCollection<N>>,
>(
    parent: &mut M,
    name: &str,
    models: Vec<N>,
) {
    let mut collection = parent
        .get_relation::<RelatedCollection<N>>(name)
        .map_or_else(Vec::new, |models| models.to_vec());
    collection.extend(models.into_iter().map(Arc::new));
    parent.set_relation::<D>(name, RelatedCollection::from_models(collection));
}

impl<M: Model, N: Model> NestedCollection for HasMany<M, N> {
    type Parent = M;
    type Related = N;

    fn write<'a>(
        self,
        parent: &M,
        child: CreateBuilder<N>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<N>> {
        self.create_nested(parent, child, transaction)
    }

    fn hold(
        self,
        parent: &mut M,
        name: &str,
        models: Vec<N>,
        _has_rows: bool,
    ) -> DatabaseResult<()> {
        hold_created_collection::<M, N, Self>(parent, name, models);
        Ok(())
    }
}

impl<M: Model, N: Model> NestedCollection for MorphMany<M, N> {
    type Parent = M;
    type Related = N;

    fn write<'a>(
        self,
        parent: &M,
        child: CreateBuilder<N>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<N>> {
        self.create_nested(parent, child, transaction)
    }

    fn hold(
        self,
        parent: &mut M,
        name: &str,
        models: Vec<N>,
        _has_rows: bool,
    ) -> DatabaseResult<()> {
        hold_created_collection::<M, N, Self>(parent, name, models);
        Ok(())
    }
}

impl<M: Model, N: Model> NestedCollection for BelongsToMany<M, N> {
    type Parent = M;
    type Related = N;

    fn write<'a>(
        self,
        parent: &M,
        child: CreateBuilder<N>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<N>> {
        self.create_nested(parent, child, transaction)
    }

    fn hold(
        self,
        parent: &mut M,
        name: &str,
        models: Vec<N>,
        _has_rows: bool,
    ) -> DatabaseResult<()> {
        hold_created_collection::<M, N, Self>(parent, name, models);
        Ok(())
    }
}

impl<M: Model, N: Model, J: JoinRow> NestedCollection for JoinRelation<M, N, J> {
    type Parent = M;
    type Related = N;

    fn write<'a>(
        self,
        parent: &M,
        child: CreateBuilder<N>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<N>> {
        self.create_nested(parent, child, transaction)
    }

    fn hold(
        self,
        parent: &mut M,
        name: &str,
        _models: Vec<N>,
        has_rows: bool,
    ) -> DatabaseResult<()> {
        if !has_rows {
            self.hold_empty(parent, name)?;
        }
        Ok(())
    }
}

impl<M: Model, N: Model, J: JoinRow> NestedCollection for JoinRelation<M, N, J, false> {
    type Parent = M;
    type Related = N;

    fn write<'a>(
        self,
        parent: &M,
        child: CreateBuilder<N>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<N>> {
        self.create_nested(parent, child, transaction)
    }

    fn hold(
        self,
        parent: &mut M,
        name: &str,
        models: Vec<N>,
        _has_rows: bool,
    ) -> DatabaseResult<()> {
        hold_created_collection::<M, N, Self>(parent, name, models);
        Ok(())
    }
}

/// 可以通过同一个关系创建的一组声明式子模型。
#[doc(hidden)]
pub trait IntoChildCreates<N: Model> {
    fn __children(self, location: &'static Location<'static>) -> Vec<CreateBuilder<N>>;
}

impl<N: CreateModel, V: IntoIterator<Item = N::Builder>> IntoChildCreates<N> for V {
    fn __children(self, location: &'static Location<'static>) -> Vec<CreateBuilder<N>> {
        self.into_iter()
            .map(|child| child.__into_create(location))
            .collect()
    }
}

/// 将查询或关系的写入上下文传给 `create!`。
#[doc(hidden)]
pub trait CreateTarget: Sized {
    type Related: CreateModel;

    #[track_caller]
    fn __create_target(self) -> <Self::Related as CreateModel>::Builder;
}

impl<M: CreateModel> CreateTarget for Factory<M> {
    type Related = M;

    #[track_caller]
    fn __create_target(self) -> M::Builder {
        CreateBuilder::from_factory(self).into()
    }
}

impl<M: Model> CreateBuilder<M> {
    pub(super) fn is_failed(&self) -> bool {
        self.pending.assignments.is_err()
    }

    pub(super) fn with_factory_scope(mut self, scope: &FactoryBuildScope) -> Self {
        self.factory_scope = Some(scope.clone());
        self
    }

    pub(super) fn factory_scope(&mut self) -> FactoryBuildScope {
        self.factory_scope
            .get_or_insert_with(FactoryBuildScope::current)
            .clone()
    }

    pub(super) fn with_factory_relationship(mut self, work: Box<Relationship<M>>) -> Self {
        self.pending.assign(move |fields| {
            fields.children.factories.push(work);
            Ok(())
        });
        self
    }

    pub(super) fn with_factory_children(
        mut self,
        children: impl for<'a> FnOnce(
            &'a mut M,
            &'a mut Transaction,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + 'static,
    ) -> Self {
        self.pending.assign(move |fields| {
            fields
                .children
                .groups
                .push(Box::new(move |model, transaction, _| {
                    children(model, transaction)
                }));
            Ok(())
        });
        self
    }

    pub(super) fn with_belongs_to<N: Model>(
        mut self,
        relation: BelongsTo<M, N>,
        parent: ParentInput<N>,
    ) -> Self {
        let name = relation.factory_name();
        self.pending
            .assign(move |fields| assign_belongs_to(fields, Arc::new(relation), name, parent));
        self
    }

    pub(super) fn with_morph_parent<E: Morph>(
        mut self,
        relation: MorphTo<M>,
        parent: MorphParent<E>,
    ) -> Self {
        let name = relation.factory_name();
        self.pending
            .assign(move |fields| assign_morph_parent(fields, Arc::new(relation), name, parent));
        self
    }

    pub(super) fn with_factory_lifecycle(
        mut self,
        configure: impl FnOnce(&mut Factory<M>),
    ) -> Self {
        let factory = self.factory.get_or_insert_with(|| FactoryCreate {
            source: Box::new(Factory::new(Attributes::new)),
            row: Box::new(Ok(EvaluatedFactoryRow::default())),
        });
        configure(&mut factory.source);
        self
    }

    #[track_caller]
    pub(super) fn from_factory(factory: Factory<M>) -> Self {
        let row = factory.evaluate_one();
        let mut create = M::__create_builder();
        create.factory = Some(FactoryCreate {
            source: Box::new(factory),
            row: Box::new(row),
        });
        create
    }

    #[track_caller]
    pub fn __new(columns: &'static [&'static str], required: &'static [&'static str]) -> Self {
        Self {
            pending: Pending::new(Location::caller()),
            factory: None,
            factory_scope: None,
            context: None,
            attachments: Vec::new(),
            columns,
            required,
            quietly: false,
        }
    }

    pub fn __set<T>(mut self, column: Column<M, T>, value: impl FillValue<T>) -> Self {
        self.pending
            .assign(|assignments| assignments.__set(column, value));
        self
    }

    pub fn __with_assignments(mut self, assignments: DatabaseResult<CreateFields<M>>) -> Self {
        self.pending.assign(|fields| {
            let overrides = assignments?;
            fields
                .parents
                .retain(|name, _| !overrides.columns.contains(name));
            fields.columns.merge(overrides.columns);
            for (name, parent) in overrides.parents {
                fields.columns.remove(name);
                fields.parents.shift_remove(name);
                fields.parents.insert(name, parent);
            }
            fields.children.groups.extend(overrides.children.groups);
            fields
                .children
                .factories
                .extend(overrides.children.factories);
            fields.children.nonempty.extend(overrides.children.nonempty);
            Ok(())
        });
        self
    }

    pub fn fill(mut self, input: impl Fill<M>) -> Self {
        self.pending.assign(|assignments| assignments.__fill(input));
        self
    }

    #[track_caller]
    pub fn __set_field<F: CreateField<M, V>, V>(mut self, field: F, value: V) -> Self {
        self.pending.assign(|fields| field.__assign(value, fields));
        self
    }

    pub fn quietly(mut self) -> Self {
        self.quietly = true;
        self
    }

    /// 在同一个创建事务中通过关系运行子模型工厂。
    #[track_caller]
    #[must_use]
    pub fn has<N: Model, I, K>(
        self,
        relation: impl FactoryChildInput<M, N, I, K>,
        children: I,
    ) -> Self {
        relation.__configure_builder(children, self)
    }

    /// 让本次工厂创建及嵌套工厂复用同一连接上的已有模型。
    ///
    /// # Panics
    ///
    /// 从普通模型而非工厂开始创建时会触发 panic。
    #[track_caller]
    #[must_use]
    pub fn recycle<N: Model>(mut self, models: impl IntoModels<N>) -> Self {
        let Some(factory) = &mut self.factory else {
            let name = std::any::type_name::<M>();
            let name = name.rsplit("::").next().unwrap_or(name);
            panic!("`recycle` 需要从 `{name}::factory()` 开始创建");
        };
        factory.source.add_recycled(models.__models());
        self
    }

    pub(super) fn in_context(
        mut self,
        context: impl FnOnce(CreateAttributes) -> DatabaseResult<CreateDraft<M>> + Send + 'static,
    ) -> Self {
        self.context = Some(Box::new(context));
        self
    }

    pub(super) fn run_nested(
        self,
        transaction: &mut Transaction,
    ) -> DatabaseFuture<'_, DatabaseResult<M>> {
        Box::pin(async move {
            self.prepare_on(Some(transaction.get_connection()))?
                .run(Some(transaction))
                .await
        })
    }

    pub(super) fn attaching(
        mut self,
        attach: impl for<'a> FnOnce(
            &'a M,
            &'a mut Transaction,
        ) -> DatabaseFuture<'a, DatabaseResult<()>>
        + Send
        + 'static,
    ) -> Self {
        self.attachments.push(Box::new(attach));
        self
    }

    #[track_caller]
    pub fn __save_attributes(
        attributes: Attributes,
        columns: &'static [&'static str],
        required: &'static [&'static str],
    ) -> DatabaseFuture<'static, DatabaseResult<M>> {
        Box::pin(with_query_caller(
            Location::caller(),
            persistence::create_declared(
                M::from_state(ModelState::default()),
                CreateAttributes::new(attributes),
                columns,
                required,
                None,
                true,
            ),
        ))
    }

    fn prepare(self) -> DatabaseResult<PreparedCreate<M>> {
        self.prepare_on(None)
    }

    pub(super) async fn into_factory_insert(self) -> DatabaseResult<M> {
        let mut create = self.prepare()?;
        if !create.children.is_empty() || !create.attachments.is_empty() {
            return Err(DatabaseError::InvalidQuery(
                "工厂 insert 无法写入关联记录，请改用 create",
            ));
        }
        if let Some((factory, _)) = &create.factory {
            factory.validate_insert()?;
        }
        let connection = create.model.get_connection()?;
        create.resolve_passwords(&connection).await?;
        let pool = create
            .factory
            .as_ref()
            .map_or_else(current_recycled_models, |(factory, _)| {
                factory.nested_recycle_pool()
            });
        for (column, parent) in create.parents {
            let assignment = match parent {
                ResolveParent::Existing(parent) => Some(parent(&create.model, &connection)?),
                ResolveParent::Factory { reuse, .. } => reuse(&create.model, &connection, &pool)?,
                ResolveParent::Create(_) => None,
            };
            let (key, _) = assignment.ok_or(DatabaseError::InvalidQuery(
                "工厂 insert 需要已有的所属模型",
            ))?;
            create.attributes.insert(column, key, true);
        }
        if let Some((factory, definition)) = create.factory {
            return factory
                .build_model(
                    &connection,
                    &pool,
                    FactoryAttributes {
                        model: create.model,
                        definition,
                    },
                    create.attributes,
                    FactoryBuild::Insert,
                )
                .await;
        }
        create
            .model
            .force_fill_async(create.attributes.values)
            .await?;
        Ok(create.model)
    }

    fn prepare_on(self, inherited: Option<&Connection>) -> DatabaseResult<PreparedCreate<M>> {
        self.prepare_with(inherited, CreateAttributes::default(), || {
            let mut model = M::from_state(ModelState::default());
            if let Some(connection) = inherited
                && model.resolve_connection_name()?.is_none()
            {
                model.state_mut().connection = Some(connection.clone());
            }
            Ok(model)
        })
    }

    fn prepare_with(
        self,
        inherited: Option<&Connection>,
        mut attributes: CreateAttributes,
        draft: impl FnOnce() -> DatabaseResult<M>,
    ) -> DatabaseResult<PreparedCreate<M>> {
        let CreateFields {
            columns,
            mut parents,
            children,
        } = self.pending.assignments?;
        let factory = self
            .factory
            .map(|input| -> DatabaseResult<_> { Ok((input.source, (*input.row)?)) })
            .transpose()?;
        let (values, mut passwords) = columns.split();
        attributes.extend(values);
        let (mut model, attributes, protected) = match self.context {
            Some(context) => context(attributes)?,
            None => (draft()?, attributes, Vec::new()),
        };
        for column in protected {
            parents.shift_remove(column);
            passwords.remove(column);
        }
        let connection = match &factory {
            Some((factory, _)) => {
                let bound = model.state().connection.as_ref();
                let connection = factory.resolve_create_connection(bound.or(inherited))?;
                if bound.is_some_and(|bound| !bound.same_query_source(&connection)) {
                    return Err(DatabaseError::InvalidQuery("工厂连接与创建目标连接不一致"));
                }
                connection
            }
            None => model.get_connection()?,
        };
        model.state_mut().connection = Some(connection);
        Ok(PreparedCreate {
            model,
            factory,
            attributes,
            passwords,
            parents,
            children,
            attachments: self.attachments,
            columns: self.columns,
            required: self.required,
            quietly: self.quietly,
            caller: self.pending.caller,
        })
    }
}

struct PreparedCreate<M: Model> {
    model: M,
    factory: Option<(Box<Factory<M>>, EvaluatedFactoryRow<M>)>,
    attributes: CreateAttributes,
    passwords: BTreeMap<String, PendingPassword>,
    parents: indexmap::IndexMap<&'static str, ResolveParent<M>>,
    children: NestedChildren<M>,
    attachments: Vec<CreateAttachment<M>>,
    columns: &'static [&'static str],
    required: &'static [&'static str],
    quietly: bool,
    caller: &'static Location<'static>,
}

impl<M: Model> PreparedCreate<M> {
    async fn resolve_passwords(&mut self, connection: &Connection) -> DatabaseResult<()> {
        let values =
            super::fill::resolve_passwords(std::mem::take(&mut self.passwords), Some(connection))
                .await?;
        self.attributes.extend(values);
        Ok(())
    }

    fn run(
        mut self,
        transaction: Option<&mut Transaction>,
    ) -> DatabaseFuture<'_, DatabaseResult<M>> {
        let quietly = self.quietly;
        let work = with_query_caller(self.caller, async move {
            if !self.passwords.is_empty() {
                let connection = self.model.get_connection()?;
                self.resolve_passwords(&connection).await?;
            }
            let writes_relations = !self.attachments.is_empty()
                || !self.parents.is_empty()
                || !self.children.is_empty();
            if self.columns.is_empty()
                && !writes_relations
                && let Some((factory, definition)) = self.factory
            {
                // 手写模型的普通工厂创建沿用原有保存和事务边界。
                let connection = self.model.get_connection()?;
                return factory
                    .create_evaluated(&connection, self.model, definition, self.attributes)
                    .await;
            }
            let needs_transaction = writes_relations || self.factory.is_some();
            if !needs_transaction || transaction.is_some() {
                return self.persist_scoped(transaction).await;
            }
            let mut transaction = self.model.get_connection()?.begin_transaction().await?;
            let result = transaction
                .scope_work(|transaction| self.persist_scoped(Some(transaction)))
                .await;
            persistence::finish_transaction(&mut transaction, result).await
        });
        if quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
    }

    fn persist_scoped(
        mut self,
        transaction: Option<&mut Transaction>,
    ) -> DatabaseFuture<'_, DatabaseResult<M>> {
        let Some((factory, definition)) = self.factory.take() else {
            return if self.children.factories.is_empty() {
                Box::pin(self.persist(transaction))
            } else {
                Box::pin(async move {
                    let transaction = transaction.ok_or(DatabaseError::TransactionClosed)?;
                    if !transaction.belongs_to(&self.model.get_connection()?) {
                        return Err(DatabaseError::InvalidQuery(
                            "子模型工厂与创建事务连接不一致",
                        ));
                    }
                    with_nested_transaction(transaction, current_recycled_models(), |transaction| {
                        Box::pin(self.persist(Some(transaction)))
                    })
                    .await
                })
            };
        };
        Box::pin(async move {
            let transaction = transaction.ok_or(DatabaseError::TransactionClosed)?;
            if !transaction.belongs_to(&self.model.get_connection()?) {
                return Err(DatabaseError::InvalidQuery("工厂连接与创建目标连接不一致"));
            }
            let pool = factory.nested_recycle_pool();
            with_nested_transaction(transaction, pool.clone(), |transaction| {
                Box::pin(async move {
                    self.persist_factory(&factory, definition, &pool, transaction)
                        .await
                })
            })
            .await
        })
    }

    async fn persist(mut self, mut transaction: Option<&mut Transaction>) -> DatabaseResult<M> {
        let holds = Self::resolve_parents(
            self.parents,
            &self.model,
            &mut self.attributes,
            transaction.as_deref_mut(),
        )
        .await?;
        let mut model = persistence::create_declared(
            self.model,
            self.attributes,
            self.columns,
            self.required,
            transaction.as_deref_mut(),
            self.attachments.is_empty(),
        )
        .await?;
        Self::finish_relations(
            &mut model,
            self.attachments,
            self.children,
            holds,
            transaction,
        )
        .await?;
        Ok(model)
    }

    async fn persist_factory(
        mut self,
        factory: &Factory<M>,
        definition: EvaluatedFactoryRow<M>,
        pool: &[RecycledModel],
        transaction: &mut Transaction,
    ) -> DatabaseResult<M> {
        let connection = self.model.get_connection()?;
        let pending = FactoryAttributes {
            model: self.model,
            definition,
        };
        let holds = Self::resolve_parents(
            self.parents,
            &pending.model,
            &mut self.attributes,
            Some(transaction),
        )
        .await?;
        let mut model = factory
            .make_declared(&connection, pool, pending, self.attributes)
            .await?;
        if self.columns.is_empty() {
            if !persistence::save_with_touch(
                &mut model,
                Some(transaction),
                self.attachments.is_empty(),
            )
            .await?
            {
                return Err(DatabaseError::InvalidQuery("模型创建已被取消"));
            }
        } else {
            persistence::save_declared(
                &mut model,
                self.columns,
                self.required,
                Some(transaction),
                self.attachments.is_empty(),
            )
            .await?;
        }
        factory
            .create_declared_children(&connection, &mut model, pool)
            .await?;
        Self::finish_relations(
            &mut model,
            self.attachments,
            self.children,
            holds,
            Some(transaction),
        )
        .await?;
        factory.after_declared(&mut model).await?;
        Ok(model)
    }

    async fn resolve_parents(
        parents: IndexMap<&'static str, ResolveParent<M>>,
        draft: &M,
        attributes: &mut CreateAttributes,
        mut transaction: Option<&mut Transaction>,
    ) -> DatabaseResult<Vec<HoldParent<M>>> {
        // 在子模型写入前创建父模型并解析真实外键。
        let mut holds = Vec::with_capacity(parents.len());
        for (column, parent) in parents {
            let transaction = transaction
                .as_deref_mut()
                .ok_or(DatabaseError::TransactionClosed)?;
            let (key, hold) = match parent {
                ResolveParent::Existing(parent) => parent(draft, transaction.get_connection())?,
                ResolveParent::Create(parent) | ResolveParent::Factory { create: parent, .. } => {
                    parent(draft, transaction).await?
                }
            };
            attributes.insert(column, key, true);
            holds.push(hold);
        }
        Ok(holds)
    }

    async fn finish_relations(
        model: &mut M,
        attachments: Vec<CreateAttachment<M>>,
        children: NestedChildren<M>,
        holds: Vec<HoldParent<M>>,
        mut transaction: Option<&mut Transaction>,
    ) -> DatabaseResult<()> {
        for attach in attachments {
            let transaction = transaction
                .as_deref_mut()
                .ok_or(DatabaseError::TransactionClosed)?;
            attach(model, transaction).await?;
        }
        for create in children.groups {
            let transaction = transaction
                .as_deref_mut()
                .ok_or(DatabaseError::TransactionClosed)?;
            create(model, transaction, &children.nonempty).await?;
        }
        if !children.factories.is_empty() {
            let connection = transaction
                .ok_or(DatabaseError::TransactionClosed)?
                .get_connection()
                .clone();
            let pool = current_recycled_models();
            for factory in children.factories {
                factory(&connection, model, &pool).await?;
            }
        }
        for hold in holds {
            hold(model)?;
        }
        Ok(())
    }
}

impl<M: Model> IntoFuture for CreateBuilder<M> {
    type Output = DatabaseResult<M>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.prepare()?.run(None).await })
    }
}

/// 可以创建某个声明式模型的输入或构建器。
#[diagnostic::on_unimplemented(message = "`{Self}` 不能创建 `{M}` 模型")]
pub trait IntoCreate<M: Model>: Send {
    #[doc(hidden)]
    fn __into_create(self, location: &'static Location<'static>) -> CreateBuilder<M>;
}

impl<M: CreateModel, F: Fill<M>> IntoCreate<M> for F {
    fn __into_create(self, location: &'static Location<'static>) -> CreateBuilder<M> {
        let mut create = M::__create_builder().fill(self);
        create.pending.caller = location;
        create
    }
}

/// 将工厂定义求值的结果交给创建构建器，保留定义阶段的错误。
#[doc(hidden)]
pub trait IntoFactoryDefinition<M: CreateModel, const FALLIBLE: bool> {
    fn __into_definition(self, location: &'static Location<'static>) -> CreateBuilder<M>;
}

impl<M: CreateModel, F: IntoCreate<M>> IntoFactoryDefinition<M, false> for F {
    fn __into_definition(self, location: &'static Location<'static>) -> CreateBuilder<M> {
        self.__into_create(location)
    }
}

impl<M: CreateModel, F: IntoCreate<M>> IntoFactoryDefinition<M, true> for DatabaseResult<F> {
    fn __into_definition(self, location: &'static Location<'static>) -> CreateBuilder<M> {
        match self {
            Ok(input) => input.__into_create(location),
            Err(error) => {
                let mut create = M::__create_builder().__with_assignments(Err(error));
                create.pending.caller = location;
                create
            }
        }
    }
}

/// 等待一个声明式模型的创查操作，可同时获取是否插入了新记录。
#[must_use = "创查操作在等待时执行"]
pub struct FindOrCreate<M>(DatabaseFuture<'static, DatabaseResult<FoundOrCreated<M>>>);

impl<M> FindOrCreate<M> {
    /// 返回模型及本次调用是否插入了该记录。
    pub fn found_or_created(self) -> DatabaseFuture<'static, DatabaseResult<FoundOrCreated<M>>> {
        self.0
    }
}

impl<M: Send + 'static> IntoFuture for FindOrCreate<M> {
    type Output = DatabaseResult<M>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move { self.0.await.map(FoundOrCreated::into_model) })
    }
}

impl<M> fmt::Debug for FindOrCreate<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FindOrCreate")
            .finish_non_exhaustive()
    }
}

/// 已有记录或由本次创查插入的记录。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FoundOrCreated<M> {
    /// 已有记录。`update_or_create` 已应用更新。
    Found(M),
    /// 本次调用插入的记录。
    Created(M),
}

impl<M> FoundOrCreated<M> {
    /// 本次调用是否插入了该记录。
    #[must_use]
    pub const fn was_created(&self) -> bool {
        matches!(self, Self::Created(_))
    }

    /// 借用返回的模型。
    #[must_use]
    pub const fn model(&self) -> &M {
        match self {
            Self::Found(model) | Self::Created(model) => model,
        }
    }

    /// 取出模型。
    #[must_use]
    pub fn into_model(self) -> M {
        match self {
            Self::Found(model) | Self::Created(model) => model,
        }
    }
}

#[doc(hidden)]
#[track_caller]
pub fn __first_or_create<M: Model>(
    condition: impl IntoCondition,
    values: impl IntoCreate<M>,
) -> FindOrCreate<M> {
    find_or_create(condition, values, false)
}

#[doc(hidden)]
#[track_caller]
pub fn __update_or_create<M: Model>(
    condition: impl IntoCondition,
    values: impl IntoCreate<M>,
) -> FindOrCreate<M> {
    find_or_create(condition, values, true)
}

#[track_caller]
fn find_or_create<M: Model>(
    condition: impl IntoCondition,
    values: impl IntoCreate<M>,
    update: bool,
) -> FindOrCreate<M> {
    let caller = Location::caller();
    let conditions = condition.into_condition().unwrap_or_default();
    if conditions.is_empty() {
        return FindOrCreate(Box::pin(async {
            Err(DatabaseError::InvalidQuery("创查需要至少一个查询条件"))
        }));
    }
    let mut defaults = CreateAttributes::default();
    for (name, (value, typed)) in declared_equality_attributes::<M>(&conditions) {
        defaults.insert(name, value, typed);
    }
    let mut create = values.__into_create(caller);
    create.pending.caller = caller;
    let mut query = M::__declared_query().filter(conditions).use_write_pdo();
    let lookup = query.bind_source_connection().map(|connection| {
        let existing = query.first();
        (query, connection, existing)
    });

    FindOrCreate(Box::pin(with_query_caller(caller, async move {
        let (query, connection, existing) = lookup?;
        let existing = existing.await?;
        let (create, update_values) = if update {
            split_create_update(create)?
        } else {
            (create, None)
        };
        if let Some(mut model) = existing {
            if update {
                update_values
                    .ok_or(DatabaseError::InvalidQuery(
                        "更新已有模型时须传入已存在的所属模型",
                    ))?
                    .apply(&mut model, caller)
                    .await?;
            }
            return Ok(FoundOrCreated::Found(model));
        }

        let prepared = create.prepare_with(Some(&connection), defaults, || {
            let mut model = M::from_state(ModelState::default());
            model.state_mut().connection = Some(connection.clone());
            Ok(model)
        })?;
        if update && update_values.is_none() {
            return prepared.run(None).await.map(FoundOrCreated::Created);
        }
        match insert_or_first(prepared, query).await? {
            FoundOrCreated::Found(mut model) => {
                if let Some(update) = update_values {
                    update.apply(&mut model, caller).await?;
                }
                Ok(FoundOrCreated::Found(model))
            }
            created => Ok(created),
        }
    })))
}

async fn insert_or_first<M: Model>(
    create: PreparedCreate<M>,
    query: Builder<'static, M>,
) -> DatabaseResult<FoundOrCreated<M>> {
    let connection = create.model.get_connection()?;
    let created = match crate::database::transaction::joined(Some(&connection))? {
        Some(mut transaction) => {
            transaction
                .transaction(|savepoint| create.run(Some(savepoint)))
                .await
        }
        None => create.run(None).await,
    };
    match created {
        Ok(model) => Ok(FoundOrCreated::Created(model)),
        Err(error) if persistence::is_unique_violation(&error) => query
            .use_write_pdo()
            .shared_lock()
            .first()
            .await?
            .map(FoundOrCreated::Found)
            .ok_or(error),
        Err(error) => Err(error),
    }
}

struct UpdateFromCreate<M> {
    attributes: Assignments<M>,
    parents: Vec<(&'static str, ExistingParent<M>)>,
    quietly: bool,
}

fn split_create_update<M: Model>(
    mut create: CreateBuilder<M>,
) -> DatabaseResult<(CreateBuilder<M>, Option<UpdateFromCreate<M>>)> {
    let fields = std::mem::replace(&mut create.pending.assignments, Ok(CreateFields::default()))?;
    let update = if create.factory.is_none()
        && create.attachments.is_empty()
        && fields.children.is_empty()
    {
        let parents = fields
            .parents
            .iter()
            .map(|(&column, resolve)| match resolve {
                ResolveParent::Existing(parent) => Some((column, parent.clone())),
                ResolveParent::Create(_) | ResolveParent::Factory { .. } => None,
            });
        parents
            .collect::<Option<Vec<_>>>()
            .map(|parents| UpdateFromCreate {
                attributes: fields.columns.clone(),
                parents,
                quietly: create.quietly,
            })
    } else {
        None
    };
    create.pending.assignments = Ok(fields);
    Ok((create, update))
}

impl<M: Model> UpdateFromCreate<M> {
    async fn apply(
        mut self,
        model: &mut M,
        caller: &'static Location<'static>,
    ) -> DatabaseResult<()> {
        let connection = model.get_connection()?;
        let mut holds = Vec::with_capacity(self.parents.len());
        for (column, resolve) in self.parents {
            let (key, hold) = resolve(model, &connection)?;
            self.attributes.insert_raw(column.into(), key);
            holds.push(hold);
        }
        let mut update = UpdateBuilder::__new(model);
        update.pending.caller = caller;
        update.pending.assign(|assignments| {
            assignments.merge(self.attributes);
            Ok(())
        });
        update.quietly = self.quietly;
        update.await?;
        for hold in holds {
            hold(model)?;
        }
        Ok(())
    }
}

/// 在一个事务中按输入顺序创建并回读多个模型。
#[must_use = "批量创建在等待构建器时执行"]
pub struct CreateMany<M: Model> {
    input: CreateManyInput<M>,
    quietly: bool,
}

enum CreateManyInput<M: Model> {
    Rows(Vec<CreateBuilder<M>>),
    Factory {
        factory: Box<Factory<M>>,
        count: usize,
        definitions: DatabaseResult<Vec<EvaluatedFactoryRow<M>>>,
        caller: &'static Location<'static>,
    },
}

impl<M: Model> CreateMany<M> {
    pub(super) fn from_rows(rows: Vec<CreateBuilder<M>>) -> Self {
        Self {
            input: CreateManyInput::Rows(rows),
            quietly: false,
        }
    }

    #[track_caller]
    pub(super) fn from_factory(factory: Factory<M>, count: usize) -> Self {
        let definitions = factory.evaluate_rows(count);
        Self {
            input: CreateManyInput::Factory {
                factory: Box::new(factory),
                count,
                definitions,
                caller: Location::caller(),
            },
            quietly: false,
        }
    }

    /// 沿用模型的静默保存规则。
    pub fn quietly(mut self) -> Self {
        self.quietly = true;
        self
    }
}

impl<M: Model> fmt::Debug for CreateMany<M> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = match &self.input {
            CreateManyInput::Rows(creates) => creates.len(),
            CreateManyInput::Factory { count, .. } => *count,
        };
        formatter
            .debug_struct("CreateMany")
            .field("model", &std::any::type_name::<M>())
            .field("count", &count)
            .field("quietly", &self.quietly)
            .finish()
    }
}

impl<M: Model> IntoFuture for CreateMany<M> {
    type Output = DatabaseResult<Vec<M>>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self { input, quietly } = self;
        let work = async move {
            let creates = match input {
                CreateManyInput::Rows(creates) => creates,
                CreateManyInput::Factory {
                    factory,
                    definitions,
                    caller,
                    ..
                } => {
                    return with_query_caller(caller, factory.run_counted_create(definitions?))
                        .await;
                }
            };
            let mut pending = creates.into_iter();
            let Some(first) = pending.next() else {
                return Ok(Vec::new());
            };
            let first = first.prepare()?;
            let connection = first.model.get_connection()?;
            let mut pending = Some((first, pending));
            connection
                .transaction_boxed(
                    move |transaction| {
                        let (first, creates) = pending.take().expect("创建事务只尝试一次");
                        Box::pin(async move {
                            let mut models = Vec::with_capacity(creates.len() + 1);
                            models.push(first.run(Some(transaction)).await?);
                            for create in creates {
                                models.push(create.prepare()?.run(Some(transaction)).await?);
                            }
                            Ok(models)
                        })
                    },
                    1,
                )
                .await
        };
        if quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
    }
}

#[track_caller]
pub fn __create_many<M: Model, V: IntoCreate<M>>(
    creates: impl IntoIterator<Item = V>,
) -> CreateMany<M> {
    CreateMany::from_rows(create_builders(creates).collect())
}

#[track_caller]
fn create_builders<M: Model, V: IntoCreate<M>>(
    creates: impl IntoIterator<Item = V>,
) -> impl Iterator<Item = CreateBuilder<M>> {
    let location = Location::caller();
    creates
        .into_iter()
        .map(move |input| input.__into_create(location))
}

impl<M: CreateModel> CreateMany<M> {
    #[track_caller]
    pub(super) fn through<V: IntoCreate<M>>(
        creates: impl IntoIterator<Item = V>,
        configure: impl FnMut(CreateBuilder<M>) -> CreateBuilder<M>,
    ) -> Self {
        let creates: Vec<_> = create_builders(creates).collect();
        Self::from_rows(creates.into_iter().map(configure).collect())
    }

    #[track_caller]
    pub(super) fn through_query<V: IntoCreate<M>>(
        creates: impl IntoIterator<Item = V>,
        query: DatabaseResult<Builder<'static, M>>,
    ) -> Self {
        let mut creates: Vec<_> = create_builders(creates).collect();
        let query = match query {
            Ok(query) => std::sync::Arc::new(query),
            Err(error) => {
                if let Some(create) = creates.first_mut() {
                    create.pending.assignments = Err(error);
                }
                return Self::from_rows(creates);
            }
        };
        for create in &mut creates {
            let query = query.clone();
            let previous = create.context.take();
            create.context = Some(Box::new(move |attributes| {
                let (draft, attributes, mut protected) =
                    query.prepare_declared_create(attributes)?;
                let Some(previous) = previous else {
                    return Ok((draft, attributes, protected));
                };
                let (mut model, mut attributes, previous_protected) = previous(attributes)?;
                if !draft
                    .get_connection()?
                    .same_query_source(&model.get_connection()?)
                {
                    return Err(DatabaseError::InvalidQuery(
                        "批量创建的连接与关系连接不一致",
                    ));
                }
                model.state_mut().casts.merge_from(&draft.state().casts);
                query.bind_declared_creation_attributes(&mut model, &mut attributes)?;
                protected.extend(previous_protected);
                Ok((model, attributes, protected))
            }));
        }
        Self::from_rows(creates)
    }
}

/// 声明式模型的批量记录。可使用 `row!` 或为该模型派生 `Fill` 的输入。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是 `{M}` 的批量写入记录")]
pub trait IntoRow<M: Model>: Send {
    #[doc(hidden)]
    fn __into_row(self) -> DatabaseResult<Attributes>;

    #[doc(hidden)]
    fn __into_row_fields(self) -> DatabaseResult<Assignments<M>>
    where
        Self: Sized,
    {
        self.__into_row().map(Assignments::from_raw)
    }
}

impl<M: Model, F: Fill<M>> IntoRow<M> for F {
    fn __into_row(self) -> DatabaseResult<Attributes> {
        self.__into_row_fields()?.__attributes()
    }

    fn __into_row_fields(self) -> DatabaseResult<Assignments<M>> {
        let mut assignments = Assignments::new();
        self.__fill(&mut assignments)?;
        Ok(assignments)
    }
}

#[track_caller]
pub fn __insert_rows<M: Model, V: IntoRow<M>>(
    rows: impl IntoIterator<Item = V>,
    required: &'static [&'static str],
) -> DatabaseFuture<'static, DatabaseResult<u64>> {
    write_rows::<M, V>(rows, required, persistence::BatchWrite::Insert)
}

#[track_caller]
pub fn __upsert_rows<M: Model, V: IntoRow<M>>(
    rows: impl IntoIterator<Item = V>,
    unique_by: impl Columns<M>,
    updates: impl Columns<M>,
    required: &'static [&'static str],
) -> DatabaseFuture<'static, DatabaseResult<u64>> {
    write_rows::<M, V>(
        rows,
        required,
        persistence::BatchWrite::Upsert {
            unique_by: unique_by.names(),
            updates: updates.names(),
        },
    )
}

#[track_caller]
fn write_rows<M: Model, V: IntoRow<M>>(
    rows: impl IntoIterator<Item = V>,
    required: &'static [&'static str],
    write: persistence::BatchWrite,
) -> DatabaseFuture<'static, DatabaseResult<u64>> {
    let rows = rows
        .into_iter()
        .map(IntoRow::__into_row_fields)
        .collect::<DatabaseResult<Vec<_>>>();
    Box::pin(with_query_caller(Location::caller(), async move {
        persistence::write_declared_rows::<M>(rows?, required, write).await
    }))
}

/// 声明式模型的实例更新，等待时将字段写入模型及其连接。
#[doc(hidden)]
pub struct UpdateBuilder<'a, M: Model> {
    model: &'a mut M,
    pending: Pending<Assignments<M>>,
    morph_updates: IndexMap<&'static str, MorphUpdate<M>>,
    arithmetic: Vec<InstanceArithmetic>,
    quietly: bool,
}

pub(super) struct InstanceArithmetic {
    pub(super) sql: ColumnArithmetic,
    pub(super) apply: Box<dyn FnOnce(Value) -> DatabaseResult<Value> + Send>,
}

impl<'a, M: Model> UpdateBuilder<'a, M> {
    #[track_caller]
    pub fn __new(model: &'a mut M) -> Self {
        Self {
            model,
            pending: Pending::new(Location::caller()),
            morph_updates: IndexMap::new(),
            arithmetic: Vec::new(),
            quietly: false,
        }
    }

    pub fn fill(mut self, input: impl Fill<M>) -> Self {
        self.pending.assign(|assignments| input.__fill(assignments));
        self
    }

    pub fn __set_morph<E: Morph, const OPTIONAL: bool>(
        mut self,
        field: MorphParentField<M, E, OPTIONAL>,
        value: impl IntoMorph<E, OPTIONAL>,
    ) -> Self {
        set_morph_update(&mut self.pending, &mut self.morph_updates, field, value);
        self
    }

    pub fn increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.arithmetic(column, ArithmeticOperator::Add, amount, T::add)
    }

    pub fn decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.arithmetic(column, ArithmeticOperator::Subtract, amount, T::sub)
    }

    fn arithmetic<T: FillValue<T> + QueryDecode + Clone + 'static>(
        mut self,
        column: Column<M, T>,
        operator: ArithmeticOperator,
        amount: T,
        apply: fn(T, T) -> T,
    ) -> Self {
        self.pending.assign(|_| {
            let column = column.name();
            T::__validate_column::<M>(column)?;
            let sql = ColumnArithmetic {
                column,
                operator,
                amount: amount.clone().fill_value()?,
            };
            let apply =
                Box::new(move |value| apply(T::decode_query_value(value)?, amount).fill_value());
            self.arithmetic.push(InstanceArithmetic { sql, apply });
            Ok(())
        });
        self
    }

    pub fn quietly(mut self) -> Self {
        self.quietly = true;
        self
    }
}

impl<M: Model> Updates<M> for UpdateBuilder<'_, M> {
    fn __set<T>(mut self, column: Column<M, T>, value: impl FillValue<T>) -> Self {
        self.pending
            .assign(|assignments| assignments.__set(column, value));
        self
    }

    fn __increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.increment(column, amount)
    }

    fn __decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.decrement(column, amount)
    }
}

impl<'a, M: Model> IntoFuture for UpdateBuilder<'a, M> {
    type Output = DatabaseResult<()>;
    type IntoFuture = DatabaseFuture<'a, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            model,
            pending,
            morph_updates,
            arithmetic,
            quietly,
        } = self;
        let work = with_query_caller(pending.caller, async move {
            let assignments = pending.assignments?;
            if !model.state().exists() {
                return Err(DatabaseError::ModelNotFound(model.get_table()));
            }
            if assignments.is_empty() && arithmetic.is_empty() {
                return Ok(());
            }
            let connection = model.get_connection()?;
            let attributes = assignments.resolve(Some(&connection)).await?;
            for update in morph_updates
                .values()
                .filter(|update| update.matches(&attributes))
            {
                update.assignment.check_source(&connection)?;
            }
            let hold = |model: &mut M| {
                for (&name, update) in &morph_updates {
                    update
                        .relation
                        .hold_assignment(model, name, &update.assignment);
                }
            };
            let mut candidate = model.__update_snapshot();
            let mut before = candidate.as_ref().and_then(M::__update_snapshot);
            let updating = candidate.as_mut().unwrap_or(&mut *model);
            let mut written = false;
            let saved = if arithmetic.is_empty() {
                async {
                    updating.force_fill_async(attributes).await?;
                    hold(updating);
                    if persistence::run_declared_update_hook(updating, &mut before).await? {
                        persistence::save_declared_update(updating, before, &mut written).await
                    } else {
                        Ok(true)
                    }
                }
                .await
            } else {
                Box::pin(persistence::update_declared_arithmetic(
                    updating, attributes, arithmetic, hold, before,
                ))
                .await
            };
            if written || matches!(saved, Ok(true)) {
                hold(updating);
                if let Some(candidate) = candidate {
                    *model = candidate;
                }
            }
            if !saved? {
                return Err(DatabaseError::InvalidQuery("模型更新已被取消"));
            }
            Ok(())
        });
        if quietly {
            Box::pin(M::without_events(work))
        } else {
            Box::pin(work)
        }
    }
}

/// 将通用批量执行器连接到宏生成的字段方法。
#[doc(hidden)]
pub trait MassUpdateModel: Model {
    type MassUpdate: From<MassUpdateBuilder<Self>> + IntoFuture<Output = DatabaseResult<u64>>;
}

#[doc(hidden)]
pub struct MassUpdateBuilder<M: Model> {
    query: DatabaseResult<Option<Builder<'static, M>>>,
    changes: Changes<M>,
    morph_updates: IndexMap<&'static str, MorphUpdate<M>>,
}

impl<M: Model> MassUpdateBuilder<M> {
    #[track_caller]
    pub(super) fn new(query: DatabaseResult<Builder<'static, M>>) -> Self {
        Self::for_relation(query.map(Some))
    }

    #[track_caller]
    pub(super) fn for_relation(query: DatabaseResult<Option<Builder<'static, M>>>) -> Self {
        Self {
            query,
            changes: Changes::new(Location::caller()),
            morph_updates: IndexMap::new(),
        }
    }

    pub fn fill(mut self, input: impl Fill<M>) -> Self {
        self.changes
            .pending
            .assign(|assignments| input.__fill(assignments));
        self
    }

    pub fn __set_morph<E: Morph, const OPTIONAL: bool>(
        mut self,
        field: MorphParentField<M, E, OPTIONAL>,
        value: impl IntoMorph<E, OPTIONAL>,
    ) -> Self {
        set_morph_update(
            &mut self.changes.pending,
            &mut self.morph_updates,
            field,
            value,
        );
        self
    }

    pub fn increment<T: Add<Output = T> + FillValue<T>>(
        mut self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.changes
            .arithmetic(column, ArithmeticOperator::Add, amount);
        self
    }

    pub fn decrement<T: Sub<Output = T> + FillValue<T>>(
        mut self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.changes
            .arithmetic(column, ArithmeticOperator::Subtract, amount);
        self
    }
}

impl<M: Model> Updates<M> for MassUpdateBuilder<M> {
    fn __set<T>(mut self, column: Column<M, T>, value: impl FillValue<T>) -> Self {
        self.changes
            .pending
            .assign(|assignments| assignments.__set(column, value));
        self
    }

    fn __increment<T: Add<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.increment(column, amount)
    }

    fn __decrement<T: Sub<Output = T> + FillValue<T> + QueryDecode + Clone + 'static>(
        self,
        column: Column<M, T>,
        amount: T,
    ) -> Self {
        self.decrement(column, amount)
    }
}

impl<M: Model> IntoFuture for MassUpdateBuilder<M> {
    type Output = DatabaseResult<u64>;
    type IntoFuture = DatabaseFuture<'static, Self::Output>;

    fn into_future(self) -> Self::IntoFuture {
        let Self {
            query,
            changes: Changes {
                pending,
                arithmetic,
            },
            morph_updates,
        } = self;
        Box::pin(with_query_caller(pending.caller, async move {
            let assignments = pending.assignments?;
            if assignments.is_empty() && arithmetic.is_empty() {
                return Ok(0);
            }
            let Some(mut query) = query? else {
                return Ok(0);
            };
            let connection = query.bind_source_connection()?;
            let attributes = assignments.resolve(Some(&connection)).await?;
            for update in morph_updates
                .values()
                .filter(|update| update.matches(&attributes))
            {
                update.assignment.check_source(&connection)?;
            }
            query
                .update_value_assignments(Values::from(attributes), arithmetic)
                .await
        }))
    }
}
