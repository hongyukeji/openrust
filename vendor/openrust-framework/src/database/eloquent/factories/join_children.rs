use std::sync::Arc;

use crate::database::{DatabaseError, DatabaseResult, Values};

use super::super::{
    JoinRow, JoinValues, Model,
    model_write::hold_created_collection,
    relations::{BelongsToMany, JoinRelation, MorphToMany},
};
use super::{
    Factory, FactoryBatch, FactoryChild, FactoryChildren, IntoModels, RelationContext,
    Relationship, factory_child_method,
};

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
}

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
        let operation = Arc::new((self, input.into_join()));
        FactoryChildOperation {
            transactional: true,
            work: Box::new(move |connection, parent, inherited| {
                let operation = operation.clone();
                Box::pin(async move {
                    let (resolve, input) = &*operation;
                    let relation = resolve(parent);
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
                                    return Err(DatabaseError::InvalidQuery(
                                        "关联工厂模型的创建已被取消",
                                    ));
                                }
                                raw.attach_factory_model(parent, model, (input.values)(index)?)
                                    .await?;
                                factory.create_children(&connection, model, &pool).await?;
                                if callbacks_per_row {
                                    factory
                                        .run_after_creating(
                                            std::slice::from_mut(model),
                                            Some(parent),
                                        )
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
                    };
                    if let Some(name) = raw.factory_name() {
                        relation.hold(parent, name, models);
                    }
                    Ok(())
                })
            }),
        }
    }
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
}

impl<R: Model> JoinInput<R> {
    fn new(models: JoinModels<R>) -> Self {
        Self {
            models,
            values: Box::new(|_| Ok(Values::new())),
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
