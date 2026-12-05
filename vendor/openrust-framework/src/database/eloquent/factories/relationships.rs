use std::{future::Future, sync::Arc};

use crate::database::{DatabaseFuture, DatabaseResult};

use super::super::{
    Attributes, ChildQuery, Model, Morph, MorphQuery, Variant,
    model_write::hold_created_collection,
    relations::{
        BelongsTo, HasMany, HasOne, MorphMany, MorphOne, MorphTo, NestedRelation, Relation,
    },
};

type SaveFactoryChild<P, R> =
    dyn for<'a> Fn(&'a P, &'a mut R) -> DatabaseFuture<'a, DatabaseResult<bool>> + Send;
type HoldFactoryChildren<P, R> = dyn FnOnce(&mut P, Vec<R>) + Send;

#[doc(hidden)]
pub struct PreparedFactoryChild<P, R> {
    pub(super) attributes: (Attributes, Attributes),
    pub(super) save: Box<SaveFactoryChild<P, R>>,
    pub(super) hold: Box<HoldFactoryChildren<P, R>>,
}

/// A factory relationship that saves a generated child of a persisted model.
pub trait FactoryChild<P: Model, R: Model>: Send + Sync + 'static {
    #[doc(hidden)]
    fn attributes(&self, _parent: &P) -> DatabaseResult<(Attributes, Attributes)> {
        Ok((Attributes::new(), Attributes::new()))
    }

    fn save(&self, parent: &P, child: &mut R) -> impl Future<Output = DatabaseResult<bool>> + Send;

    #[doc(hidden)]
    fn __holds_one() -> bool {
        false
    }

    #[doc(hidden)]
    fn __requires_transaction() -> bool {
        false
    }

    #[doc(hidden)]
    fn __hold(&self, _parent: &mut P, _children: Vec<R>) {}

    #[doc(hidden)]
    fn __prepare(self: Arc<Self>, parent: &P) -> DatabaseResult<PreparedFactoryChild<P, R>> {
        let attributes = self.attributes(parent)?;
        let save = self.clone();
        Ok(PreparedFactoryChild {
            attributes,
            save: Box::new(move |parent, child| {
                let relation = save.clone();
                Box::pin(async move { relation.save(parent, child).await })
            }),
            hold: Box::new(move |parent, children| self.__hold(parent, children)),
        })
    }
}

impl<P, R, F, D> FactoryChild<P, R> for F
where
    P: Model,
    R: Model,
    F: Fn(&P) -> D + Send + Sync + 'static,
    D: FactoryChild<P, R>,
{
    fn attributes(&self, parent: &P) -> DatabaseResult<(Attributes, Attributes)> {
        self(parent).attributes(parent)
    }

    async fn save(&self, parent: &P, child: &mut R) -> DatabaseResult<bool> {
        self(parent).save(parent, child).await
    }

    fn __holds_one() -> bool {
        D::__holds_one()
    }

    fn __requires_transaction() -> bool {
        true
    }

    fn __prepare(self: Arc<Self>, parent: &P) -> DatabaseResult<PreparedFactoryChild<P, R>> {
        Arc::new(self(parent)).__prepare(parent)
    }
}

fn hold_factory_one<P, R, D>(parent: &mut P, name: &str, children: Vec<R>)
where
    P: Model,
    R: Model,
    D: Relation<Parent = P, Output = Option<Arc<R>>>,
{
    if !parent.relation_loaded(name) {
        parent.set_relation::<D>(name, children.into_iter().next().map(Arc::new));
    }
}

macro_rules! factory_children {
    ($($relation:ident => $one:literal, $hold:ident);+ $(;)?) => {
        $(impl<P: Model, R: Model> FactoryChild<P, R> for $relation<P, R> {
            fn attributes(&self, parent: &P) -> DatabaseResult<(Attributes, Attributes)> {
                self.factory_attributes(parent)
            }

            fn save(&self, parent: &P, child: &mut R) -> impl Future<Output = DatabaseResult<bool>> + Send {
                self.save_factory_child(parent, child)
            }

            fn __holds_one() -> bool { $one }

            fn __hold(&self, parent: &mut P, children: Vec<R>) {
                if let Some(name) = self.factory_name() {
                    $hold::<P, R, Self>(parent, name, children);
                }
            }
        })+
    };
}

factory_children!(
    HasOne => true, hold_factory_one;
    HasMany => false, hold_created_collection;
    MorphOne => true, hold_factory_one;
    MorphMany => false, hold_created_collection;
);

impl<D, P, R> FactoryChild<P, R> for ChildQuery<D>
where
    D: NestedRelation<Parent = P, Related = R> + FactoryChild<P, R> + Clone,
    P: Model,
    R: Model,
{
    fn attributes(&self, parent: &P) -> DatabaseResult<(Attributes, Attributes)> {
        self.descriptor().attributes(parent)
    }

    async fn save(&self, parent: &P, child: &mut R) -> DatabaseResult<bool> {
        self.descriptor().save(parent, child).await
    }

    fn __holds_one() -> bool {
        D::__holds_one()
    }

    fn __requires_transaction() -> bool {
        D::__requires_transaction()
    }

    fn __hold(&self, parent: &mut P, children: Vec<R>) {
        self.descriptor().__hold(parent, children);
    }

    fn __prepare(self: Arc<Self>, parent: &P) -> DatabaseResult<PreparedFactoryChild<P, R>> {
        Arc::new(self.descriptor().clone()).__prepare(parent)
    }
}

/// A factory relationship that associates the generated model with an owner.
pub trait FactoryParent<M: Model, R: Model>: Send + Sync + 'static {
    fn associate(&self, model: &mut M, owner: &R) -> DatabaseResult<()>;

    #[doc(hidden)]
    fn __prepare(self: Arc<Self>, _model: &M) -> Arc<dyn FactoryParent<M, R>>
    where
        Self: Sized,
    {
        self
    }

    #[doc(hidden)]
    fn factory_foreign_key(&self) -> Option<&str> {
        None
    }

    #[doc(hidden)]
    fn factory_morph_type(&self, _owner: &R) -> DatabaseResult<Option<(&str, &'static str)>> {
        Ok(None)
    }
}

impl<M, R, F, D> FactoryParent<M, R> for F
where
    M: Model,
    R: Model,
    F: Fn(&M) -> D + Send + Sync + 'static,
    D: FactoryParent<M, R>,
{
    fn associate(&self, model: &mut M, owner: &R) -> DatabaseResult<()> {
        self(model).associate(model, owner)
    }

    fn __prepare(self: Arc<Self>, model: &M) -> Arc<dyn FactoryParent<M, R>> {
        Arc::new(self(model)).__prepare(model)
    }
}

impl<M: Model, R: Model> FactoryParent<M, R> for BelongsTo<M, R> {
    fn associate(&self, model: &mut M, owner: &R) -> DatabaseResult<()> {
        Self::associate(self, model, owner)
    }

    fn factory_foreign_key(&self) -> Option<&str> {
        Some(self.identity_columns().0)
    }
}

impl<M: Model, R: Model> FactoryParent<M, R> for MorphTo<M> {
    fn associate(&self, model: &mut M, owner: &R) -> DatabaseResult<()> {
        self.associate(model, self.factory_alias(owner)?, owner)
    }

    fn factory_foreign_key(&self) -> Option<&str> {
        Some(self.id_column())
    }

    fn factory_morph_type(&self, owner: &R) -> DatabaseResult<Option<(&str, &'static str)>> {
        Ok(Some((self.type_column(), self.factory_alias(owner)?)))
    }
}

impl<M: Model, R: Model, E: Morph + Variant<R>> FactoryParent<M, R> for MorphQuery<M, E> {
    fn associate(&self, model: &mut M, owner: &R) -> DatabaseResult<()> {
        FactoryParent::associate(self.descriptor(), model, owner)
    }

    fn factory_foreign_key(&self) -> Option<&str> {
        Some(self.descriptor().id_column())
    }

    fn factory_morph_type(&self, owner: &R) -> DatabaseResult<Option<(&str, &'static str)>> {
        self.descriptor().factory_morph_type(owner)
    }
}
