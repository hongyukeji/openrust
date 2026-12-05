use std::{any::Any, sync::Arc};

use crate::database::{DatabaseFuture, DatabaseResult, Transaction};

use super::{
    EagerLoads, Model, NamedRelations,
    concerns::has_relationships::EagerLoad,
    named_relations::Descriptor,
    relations::{MorphTo, NestedRelation, Relation as LoadedRelation},
};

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
}

impl<M, R, F> Relation<M> for F
where
    M: Model,
    R: NestedRelation<Parent = M>,
    F: Fn(&M) -> R + Copy + Send + Sync + 'static,
{
    type Related = R::Related;

    fn __eager(self) -> Eager<M, Self::Related> {
        Eager::for_method::<F, R>()
    }
}

type BuildLoader<M, N> = fn(&Descriptor, EagerLoads<N>) -> Box<dyn EagerLoad<M>>;

/// 一个包含子关系的类型化预加载声明。
#[must_use]
pub struct Eager<M: Model, N: Model> {
    name: &'static str,
    descriptor: Arc<Descriptor>,
    build: BuildLoader<M, N>,
    nested: EagerLoads<N>,
}

impl<M: Model, N: Model> Eager<M, N> {
    fn for_method<F: 'static, R: NestedRelation<Parent = M, Related = N>>() -> Self {
        let (name, descriptor) = NamedRelations::<M>::method_descriptor::<F>();
        Self {
            name,
            descriptor,
            build: |descriptor, nested| {
                let relation = relation_from::<R>(descriptor);
                if nested.names().next().is_some() {
                    Box::new(relation.with_nested(nested))
                } else {
                    Box::new(relation)
                }
            },
            nested: EagerLoads::default(),
        }
    }

    /// 追加子关系。重复声明的子关系会合并。
    pub fn with(mut self, relations: impl IntoEager<N>) -> Self {
        self.nested = relations.__with(self.nested);
        self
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
        transaction: Option<&'a mut Transaction>,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        let relation = (self.build)(self.descriptor.as_ref(), self.nested.clone());
        Box::pin(async move { relation.load(name, models, transaction).await })
    }

    fn merge(&self, later: &dyn EagerLoad<M>) -> Option<Arc<dyn EagerLoad<M>>> {
        let later = (later as &dyn Any).downcast_ref::<Self>()?;
        let mut nested = self.nested.clone();
        nested.extend(later.nested.clone());
        Some(Arc::new(Self {
            name: self.name,
            descriptor: self.descriptor.clone(),
            build: self.build,
            nested,
        }))
    }
}

trait EagerMethod<M: Model>: LoadedRelation<Parent = M> {
    fn add<F: 'static>(loads: EagerLoads<M>) -> EagerLoads<M>;
}

impl<M: Model, R: NestedRelation<Parent = M>> EagerMethod<M> for R {
    fn add<F: 'static>(loads: EagerLoads<M>) -> EagerLoads<M> {
        Eager::<M, R::Related>::for_method::<F, R>().__with(loads)
    }
}

impl<M: Model> EagerMethod<M> for MorphTo<M> {
    fn add<F: 'static>(loads: EagerLoads<M>) -> EagerLoads<M> {
        let (name, descriptor) = NamedRelations::<M>::method_descriptor::<F>();
        loads.with(name, relation_from::<Self>(descriptor.as_ref()))
    }
}

fn relation_from<R: LoadedRelation>(descriptor: &Descriptor) -> R {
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
    };
}

tuple_eager!(A a, B b);
tuple_eager!(A a, B b, C c);
tuple_eager!(A a, B b, C c, D d);
tuple_eager!(A a, B b, C c, D d, E e);
tuple_eager!(A a, B b, C c, D d, E e, F f);
tuple_eager!(A a, B b, C c, D d, E e, F f, G g);
tuple_eager!(A a, B b, C c, D d, E e, F f, G g, H h);
