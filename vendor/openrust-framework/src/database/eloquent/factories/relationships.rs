use std::{future::Future, sync::Arc};

use crate::database::DatabaseResult;

use super::super::{
    Attributes, Model, Morph, MorphQuery, Variant,
    relations::{BelongsTo, HasMany, HasOne, MorphMany, MorphOne, MorphTo},
};

/// A factory relationship that saves a generated child of a persisted model.
pub trait FactoryChild<P: Model, R: Model>: Send + Sync + 'static {
    #[doc(hidden)]
    fn attributes(&self, _parent: &P) -> DatabaseResult<(Attributes, Attributes)> {
        Ok((Attributes::new(), Attributes::new()))
    }

    fn save(&self, parent: &P, child: &mut R) -> impl Future<Output = DatabaseResult<bool>> + Send;
}

macro_rules! factory_children {
    ($($relation:ident),+ $(,)?) => {
        $(impl<P: Model, R: Model> FactoryChild<P, R> for $relation<P, R> {
            fn attributes(&self, parent: &P) -> DatabaseResult<(Attributes, Attributes)> {
                self.factory_attributes(parent)
            }

            fn save(&self, parent: &P, child: &mut R) -> impl Future<Output = DatabaseResult<bool>> + Send {
                self.save_factory_child(parent, child)
            }
        })+
    };
}

factory_children!(HasOne, HasMany, MorphOne, MorphMany);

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
