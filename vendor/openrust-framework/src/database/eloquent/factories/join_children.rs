use std::sync::Arc;

use crate::database::{
    Connection, DatabaseError, DatabaseResult, Transaction, Values, transaction,
};

use super::super::{
    JoinRow, JoinValues, Model,
    model_write::hold_created_collection,
    relations::{BelongsToMany, JoinRelation, MorphToMany},
};
use super::{
    CreateBuilder, Factory, FactoryBatch, FactoryBuildScope, FactoryChild, FactoryChildren,
    IntoModels, RecycledModel, RelationContext, Relationship, current_recycled_models,
    factory_child_method,
};

use super::typed_children::{IntoTypedChildren, TypedChildRelation, TypedChildren};

#[doc(hidden)]
pub struct FactoryChildOperation<P: Model> {
    pub(in crate::database::eloquent) work: Box<Relationship<P>>,
    pub(super) transactional: bool,
}

/// 关系可接受的 `has` 输入。已有模型与中间表值用于多对多关系。
#[doc(hidden)]
pub trait FactoryChildInput<P: Model, R: Model, I, K> {
    #[track_caller]
    fn __operation(self, input: I) -> FactoryChildOperation<P>;

    #[doc(hidden)]
    #[track_caller]
    fn __configure_builder(self, input: I, row: CreateBuilder<P>) -> CreateBuilder<P>
    where
        Self: Sized,
    {
        row.with_factory_relationship(self.__operation(input).work)
    }

    #[doc(hidden)]
    #[track_caller]
    fn __typed_step(self, input: I) -> FactoryChildStep<P>
    where
        Self: Sized,
    {
        let work: Arc<Relationship<P>> = Arc::from(self.__operation(input).work);
        Box::new(move |row, _| {
            let work = Arc::clone(&work);
            row.with_factory_children(move |parent, transaction| {
                Box::pin(async move {
                    work(
                        transaction.get_connection(),
                        parent,
                        &current_recycled_models(),
                    )
                    .await
                })
            })
        })
    }
}

#[doc(hidden)]
pub type FactoryChildStep<P> =
    Box<dyn Fn(CreateBuilder<P>, &FactoryBuildScope) -> CreateBuilder<P> + Send + Sync>;

#[doc(hidden)]
pub struct ChildFactory;

impl<P, R, I, D> FactoryChildInput<P, R, I, ChildFactory> for D
where
    P: Model,
    R: Model,
    I: Into<FactoryChildren<R>>,
    D: FactoryChild<P, R>,
{
    #[track_caller]
    fn __operation(self, input: I) -> FactoryChildOperation<P> {
        factory_child_method(self, input.into())
    }
}

#[doc(hidden)]
pub struct TypedChildFactory;

impl<P, R, I, F, D> FactoryChildInput<P, R, I, TypedChildFactory> for F
where
    P: Model,
    R: Model,
    I: IntoTypedChildren<R>,
    F: Fn(&P) -> D + Send + Sync + 'static,
    D: TypedChildRelation<P, R>,
{
    #[track_caller]
    fn __configure_builder(self, input: I, mut row: CreateBuilder<P>) -> CreateBuilder<P> {
        let scope = row.factory_scope();
        self.__typed_step(input)(row, &scope)
    }

    fn __operation(self, input: I) -> FactoryChildOperation<P> {
        let children = input.__typed_children();
        assert!(
            !D::__holds_one() || !children.counted(),
            "单条关系需要未计数的工厂"
        );
        FactoryChildOperation {
            transactional: true,
            work: Box::new(move |on, parent, _| {
                let relation = self(parent);
                let rows = children.rows(&FactoryBuildScope::current());
                Box::pin(async move {
                    let mut transaction =
                        transaction::joined(Some(on))?.ok_or(DatabaseError::TransactionClosed)?;
                    relation
                        .write_children(parent, rows, &mut transaction)
                        .await
                })
            }),
        }
    }

    fn __typed_step(self, input: I) -> FactoryChildStep<P> {
        let children = input.__typed_children();
        assert!(
            !D::__holds_one() || !children.counted(),
            "单条关系需要未计数的工厂"
        );
        let relation = Arc::new(self);
        Box::new(move |row, scope| {
            let rows = children.rows(scope);
            let relation = Arc::clone(&relation);
            row.with_factory_children(move |parent, transaction| {
                Box::pin(async move {
                    relation(parent)
                        .write_children(parent, rows, transaction)
                        .await
                })
            })
        })
    }
}

#[doc(hidden)]
pub struct JoinFactory<K>(std::marker::PhantomData<K>);

impl<P, R, I, K, F, D> FactoryChildInput<P, R, I, JoinFactory<K>> for F
where
    P: Model,
    R: Model,
    F: Fn(&P) -> D + Send + Sync + 'static,
    D: FactoryJoinRelation<P, R>,
    I: IntoFactoryJoin<R, D::Values, K>,
{
    fn __operation(self, input: I) -> FactoryChildOperation<P> {
        join_operation(Arc::new((self, input.into_join())))
    }

    fn __configure_builder(self, input: I, mut row: CreateBuilder<P>) -> CreateBuilder<P> {
        let operation = Arc::new((self, input.into_join()));
        if matches!(operation.1.models, JoinModels::Typed(_)) {
            let scope = row.factory_scope();
            configure_join_children(row, &scope, operation)
        } else {
            row.with_factory_relationship(join_operation(operation).work)
        }
    }

    fn __typed_step(self, input: I) -> FactoryChildStep<P> {
        let operation = Arc::new((self, input.into_join()));
        Box::new(move |row, scope| configure_join_children(row, scope, Arc::clone(&operation)))
    }
}

fn join_operation<P, R, F, D>(operation: Arc<(F, JoinInput<R>)>) -> FactoryChildOperation<P>
where
    P: Model,
    R: Model,
    F: Fn(&P) -> D + Send + Sync + 'static,
    D: FactoryJoinRelation<P, R>,
{
    FactoryChildOperation {
        transactional: true,
        work: Box::new(move |connection, parent, inherited| {
            let operation = Arc::clone(&operation);
            Box::pin(async move {
                let (resolve, input) = &*operation;
                let rows = input.typed_rows(&FactoryBuildScope::current());
                write_join_children(
                    resolve(parent),
                    input,
                    rows,
                    parent,
                    connection,
                    inherited,
                    None,
                )
                .await
            })
        }),
    }
}

fn configure_join_children<P, R, F, D>(
    row: CreateBuilder<P>,
    scope: &FactoryBuildScope,
    operation: Arc<(F, JoinInput<R>)>,
) -> CreateBuilder<P>
where
    P: Model,
    R: Model,
    F: Fn(&P) -> D + Send + Sync + 'static,
    D: FactoryJoinRelation<P, R>,
{
    let rows = operation.1.typed_rows(scope);
    row.with_factory_children(move |parent, transaction| {
        Box::pin(async move {
            let (resolve, input) = &*operation;
            let connection = transaction.get_connection().clone();
            write_join_children(
                resolve(parent),
                input,
                rows,
                parent,
                &connection,
                &current_recycled_models(),
                Some(transaction),
            )
            .await
        })
    })
}

async fn write_join_children<P: Model, R: Model, D: FactoryJoinRelation<P, R>>(
    relation: D,
    input: &JoinInput<R>,
    rows: Option<Vec<CreateBuilder<R>>>,
    parent: &mut P,
    connection: &Connection,
    inherited: &[RecycledModel],
    transaction: Option<&mut Transaction>,
) -> DatabaseResult<()> {
    let raw = relation.raw();
    let models = match &input.models {
        JoinModels::Existing(models) => {
            raw.validate_factory_attachments(parent, models)?;
            let mut attached = Vec::with_capacity(models.len());
            for (index, model) in models.iter().enumerate() {
                raw.attach_factory_model(parent, model, (input.values)(index)?)
                    .await?;
                attached.push(R::from_state(model.state().clone()));
            }
            attached
        }
        JoinModels::Generated(children) => {
            let factory = children.factory();
            let connection = factory.resolve_related_connection(connection)?;
            let pool = factory.recycle_pool(inherited);
            let attributes = raw.factory_defaults(&connection)?;
            let context = Some(RelationContext {
                attributes: Some(&attributes),
                parent,
            });
            let mut models = children.make(&connection, &pool, context).await?;
            let callbacks_per_row = factory.has_async_callbacks();
            for (index, model) in models.iter_mut().enumerate() {
                if !model.save().await? {
                    return Err(DatabaseError::InvalidQuery("关联工厂模型的创建已被取消"));
                }
                raw.attach_factory_model(parent, model, (input.values)(index)?)
                    .await?;
                factory.create_children(&connection, model, &pool).await?;
                if callbacks_per_row {
                    factory
                        .run_after_creating(std::slice::from_mut(model), Some(parent))
                        .await?;
                }
            }
            if !callbacks_per_row {
                factory
                    .run_after_creating(&mut models, Some(parent))
                    .await?;
            }
            models
        }
        JoinModels::Typed(_) => {
            let rows = rows.expect("类型化关联草稿");
            let mut joined;
            let transaction = match transaction {
                Some(transaction) => transaction,
                None => {
                    joined = transaction::joined(Some(connection))?
                        .ok_or(DatabaseError::TransactionClosed)?;
                    &mut joined
                }
            };
            let relation = Arc::new(raw.clone().__bind_model(parent));
            let mut models = Vec::with_capacity(rows.len());
            for (index, row) in rows.into_iter().enumerate() {
                let builder = relation.create_related_values(row, (input.values)(index));
                models.push(builder.run_nested(transaction).await?);
            }
            models
        }
    };
    if let Some(name) = raw.factory_name() {
        relation.hold(parent, name, models);
    }
    Ok(())
}

trait FactoryJoinRelation<P: Model, R: Model>: Send + Sync {
    type Values: IntoPivotValues;

    fn raw(&self) -> &BelongsToMany<P, R>;
    fn hold(&self, _parent: &mut P, _name: &str, _models: Vec<R>) {}
}

impl<P: Model, R: Model> FactoryJoinRelation<P, R> for BelongsToMany<P, R> {
    type Values = Values;

    fn raw(&self) -> &Self {
        self
    }

    fn hold(&self, parent: &mut P, name: &str, models: Vec<R>) {
        hold_created_collection::<P, R, Self>(parent, name, models);
    }
}

impl<P: Model, R: Model> FactoryJoinRelation<P, R> for MorphToMany<P, R> {
    type Values = Values;

    fn raw(&self) -> &BelongsToMany<P, R> {
        self
    }

    fn hold(&self, parent: &mut P, name: &str, models: Vec<R>) {
        hold_created_collection::<P, R, Self>(parent, name, models);
    }
}

impl<P: Model, R: Model, J: JoinRow> FactoryJoinRelation<P, R> for JoinRelation<P, R, J> {
    type Values = JoinValues<J>;

    fn raw(&self) -> &BelongsToMany<P, R> {
        self.factory_relation()
    }
}

impl<P: Model, R: Model, J: JoinRow> FactoryJoinRelation<P, R> for JoinRelation<P, R, J, false> {
    type Values = JoinValues<J>;

    fn raw(&self) -> &BelongsToMany<P, R> {
        self.factory_relation()
    }

    fn hold(&self, parent: &mut P, name: &str, models: Vec<R>) {
        hold_created_collection::<P, R, Self>(parent, name, models);
    }
}

impl<P: Model, R: Model, D: FactoryJoinRelation<P, R>> FactoryJoinRelation<P, R>
    for super::super::relations::ManyToMany<D>
{
    type Values = D::Values;

    fn raw(&self) -> &BelongsToMany<P, R> {
        self.descriptor().raw()
    }

    fn hold(&self, parent: &mut P, name: &str, models: Vec<R>) {
        self.descriptor().hold(parent, name, models);
    }
}

trait IntoPivotValues: Clone + Send + Sync + 'static {
    fn pivot_values(self) -> DatabaseResult<Values>;
}

impl IntoPivotValues for Values {
    fn pivot_values(self) -> DatabaseResult<Values> {
        Ok(self)
    }
}

impl<J: JoinRow> IntoPivotValues for JoinValues<J> {
    fn pivot_values(self) -> DatabaseResult<Values> {
        Ok(self
            .attributes()?
            .into_iter()
            .fold(Values::new(), |values, (name, value)| {
                values.set(name, value)
            }))
    }
}

type JoinValueResolver = dyn Fn(usize) -> DatabaseResult<Values> + Send + Sync;

struct JoinInput<R: Model> {
    models: JoinModels<R>,
    values: Box<JoinValueResolver>,
}

enum JoinModels<R: Model> {
    Generated(Box<FactoryChildren<R>>),
    Existing(Vec<R>),
    Typed(TypedChildren<R>),
}

impl<R: Model> JoinInput<R> {
    fn new(models: JoinModels<R>) -> Self {
        Self {
            models,
            values: Box::new(|_| Ok(Values::new())),
        }
    }

    fn typed_rows(&self, scope: &FactoryBuildScope) -> Option<Vec<CreateBuilder<R>>> {
        match &self.models {
            JoinModels::Typed(children) => Some(children.rows(scope)),
            _ => None,
        }
    }
}

trait IntoFactoryJoin<R: Model, V, K> {
    fn into_join(self) -> JoinInput<R>;
}

#[doc(hidden)]
pub struct ExistingJoin;

#[doc(hidden)]
pub struct GeneratedJoin;

#[doc(hidden)]
pub struct TypedJoin;

#[doc(hidden)]
pub struct SharedJoinValues<K>(std::marker::PhantomData<K>);

#[doc(hidden)]
pub struct IndexedJoinValues<K>(std::marker::PhantomData<K>);

impl<R: Model, V, I: IntoModels<R>> IntoFactoryJoin<R, V, ExistingJoin> for I {
    fn into_join(self) -> JoinInput<R> {
        JoinInput::new(JoinModels::Existing(self.__models()))
    }
}

impl<R: Model, V> IntoFactoryJoin<R, V, GeneratedJoin> for Factory<R> {
    fn into_join(self) -> JoinInput<R> {
        JoinInput::new(JoinModels::Generated(Box::new(self.into())))
    }
}

impl<R: Model, V> IntoFactoryJoin<R, V, GeneratedJoin> for FactoryBatch<R> {
    fn into_join(self) -> JoinInput<R> {
        JoinInput::new(JoinModels::Generated(Box::new(self.into())))
    }
}

impl<R: Model, V, I: IntoTypedChildren<R>> IntoFactoryJoin<R, V, TypedJoin> for I {
    fn into_join(self) -> JoinInput<R> {
        JoinInput::new(JoinModels::Typed(self.__typed_children()))
    }
}

impl<R: Model, V: IntoPivotValues, K, I: IntoFactoryJoin<R, V, K>, W: Into<V>>
    IntoFactoryJoin<R, V, SharedJoinValues<K>> for (I, W)
{
    fn into_join(self) -> JoinInput<R> {
        let mut join = self.0.into_join();
        let values = self.1.into();
        join.values = Box::new(move |_| values.clone().pivot_values());
        join
    }
}

impl<R, V, K, I, F, W> IntoFactoryJoin<R, V, IndexedJoinValues<K>> for (I, F)
where
    R: Model,
    V: IntoPivotValues,
    I: IntoFactoryJoin<R, V, K>,
    F: Fn(usize) -> W + Send + Sync + 'static,
    W: Into<V>,
{
    fn into_join(self) -> JoinInput<R> {
        let mut join = self.0.into_join();
        let values = self.1;
        join.values = Box::new(move |index| values(index).into().pivot_values());
        join
    }
}
