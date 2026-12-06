use crate::database::{DatabaseFuture, DatabaseResult, Transaction};

use super::super::{
    ChildQuery,
    model_write::CreateModel,
    relations::{HasMany, HasOne, MorphMany, MorphOne, NestedRelation},
};
use super::{
    CreateBuilder, FactoryBuildScope, FactoryChild, Model, TypedFactory, TypedFactoryBatch,
};

type BuildChildren<N> = Box<dyn Fn(&FactoryBuildScope) -> Vec<CreateBuilder<N>> + Send + Sync>;

/// 保留类型化子草稿的具名工厂或工厂批次。
#[doc(hidden)]
pub struct TypedChildren<N: Model> {
    build: BuildChildren<N>,
    counted: bool,
}

impl<N: Model> TypedChildren<N> {
    pub(super) fn rows(&self, scope: &FactoryBuildScope) -> Vec<CreateBuilder<N>> {
        (self.build)(scope)
    }

    pub(super) fn counted(&self) -> bool {
        self.counted
    }
}

#[doc(hidden)]
pub trait IntoTypedChildren<N: Model> {
    fn __typed_children(self) -> TypedChildren<N>;
}

impl<N: CreateModel> IntoTypedChildren<N> for TypedFactory<N> {
    fn __typed_children(self) -> TypedChildren<N> {
        TypedChildren {
            build: Box::new(move |scope| vec![self.single_child(scope)]),
            counted: false,
        }
    }
}

impl<N: CreateModel> IntoTypedChildren<N> for TypedFactoryBatch<N> {
    fn __typed_children(self) -> TypedChildren<N> {
        TypedChildren {
            build: Box::new(move |scope| self.rows_in(scope)),
            counted: true,
        }
    }
}

pub(super) trait TypedChildRelation<P: Model, N: Model>: FactoryChild<P, N> + Sized {
    fn write_child<'a>(
        &self,
        parent: &P,
        row: CreateBuilder<N>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<N>>;

    fn write_children<'a>(
        self,
        parent: &'a mut P,
        rows: Vec<CreateBuilder<N>>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            let mut children = Vec::with_capacity(rows.len());
            for row in rows {
                children.push(self.write_child(parent, row, transaction).await?);
            }
            self.__hold(parent, children);
            Ok(())
        })
    }
}

macro_rules! typed_relation {
    ($relation:ident $(, $conversion:ident)?) => {
        impl<P: Model, N: Model> TypedChildRelation<P, N> for $relation<P, N> {
            fn write_child<'a>(&self, parent: &P, row: CreateBuilder<N>, transaction: &'a mut Transaction) -> DatabaseFuture<'a, DatabaseResult<N>> {
                self.clone()$(.$conversion())?.create_nested(parent, row, transaction)
            }
        }
    };
}

typed_relation!(HasOne, into_create_relation);
typed_relation!(MorphOne, into_create_relation);
typed_relation!(HasMany);
typed_relation!(MorphMany);

impl<P: Model, N: Model, D> TypedChildRelation<P, N> for ChildQuery<D>
where
    D: NestedRelation<Parent = P, Related = N> + TypedChildRelation<P, N> + Clone,
{
    fn write_child<'a>(
        &self,
        parent: &P,
        row: CreateBuilder<N>,
        transaction: &'a mut Transaction,
    ) -> DatabaseFuture<'a, DatabaseResult<N>> {
        self.descriptor().write_child(parent, row, transaction)
    }
}
