use std::{fmt, marker::PhantomData, ops::Deref};

use crate::database::{DatabaseError, DatabaseResult, events::with_query_caller};

use super::{
    Column, Model, Morph, MorphModel, Variant,
    relations::{MorphMany, MorphOne, MorphTarget, MorphTo as MorphDescriptor, Relation},
};

#[doc(hidden)]
pub struct MorphPair<M, E> {
    name: &'static str,
    kind: &'static str,
    key: &'static str,
    types: PhantomData<fn() -> (M, E)>,
}

impl<M: Model, E: Morph> MorphPair<M, E> {
    pub const fn new(name: &'static str, kind: &'static str, key: &'static str) -> Self {
        Self {
            name,
            kind,
            key,
            types: PhantomData,
        }
    }

    pub fn one<P: MorphModel>(self, local: Column<P, E::Key>) -> MorphOne<P, M>
    where
        E: Variant<P>,
    {
        MorphOne::new(local.name(), self.key, self.kind, P::__MORPH_NAME)
            .__with_nested_inverse(self.name)
    }

    pub fn many<P: MorphModel>(self, local: Column<P, E::Key>) -> MorphMany<P, M>
    where
        E: Variant<P>,
    {
        MorphMany::new(local.name(), self.key, self.kind, P::__MORPH_NAME)
            .__with_nested_inverse(self.name)
    }
}

/// 由 `#[morph_to]` 声明的多态所属模型。
pub struct MorphTo<T> {
    value: Option<Box<T>>,
    name: &'static str,
    loaded: bool,
}

// 安全性：唯一携带泛型的字段是 Box<T>。直接约束 T，避免重复展开关系的存储类型。
unsafe impl<T: Send> Send for MorphTo<T> {}
unsafe impl<T: Sync> Sync for MorphTo<T> {}

#[doc(hidden)]
pub trait MorphSlot: Sized + Send + Sync + 'static {
    fn __value(target: Option<&MorphTarget>) -> Option<Self>;
}

impl<E: Morph> MorphSlot for E {
    fn __value(target: Option<&MorphTarget>) -> Option<Self> {
        target.and_then(E::__from_target)
    }
}

impl<E: Morph> MorphSlot for Option<E> {
    fn __value(target: Option<&MorphTarget>) -> Option<Self> {
        Some(target.and_then(E::__from_target))
    }
}

impl<T> MorphTo<T> {
    #[doc(hidden)]
    pub const fn __unloaded(name: &'static str) -> Self {
        Self {
            value: None,
            name,
            loaded: false,
        }
    }

    pub fn try_loaded(&self) -> Option<&T> {
        self.value.as_deref()
    }

    pub fn is_loaded(&self) -> bool {
        self.value.is_some()
    }
}

impl<T: MorphSlot> MorphTo<T> {
    #[doc(hidden)]
    pub fn __project<M: Model>(model: &M, name: &'static str) -> Self {
        let cached = model.get_relation::<Option<MorphTarget>>(name);
        Self {
            value: cached
                .and_then(|target| T::__value(target.as_ref()))
                .map(Box::new),
            name,
            loaded: cached.is_some(),
        }
    }

    #[doc(hidden)]
    pub fn __validate<M: Model>(&self) -> DatabaseResult<()> {
        if self.loaded && self.value.is_none() {
            return Err(DatabaseError::MissingAttribute {
                model: M::metadata().table,
                attribute: self.name.to_owned(),
            });
        }
        Ok(())
    }
}

impl<T> Default for MorphTo<T> {
    fn default() -> Self {
        Self::__unloaded("")
    }
}

impl<T: Clone> Clone for MorphTo<T> {
    fn clone(&self) -> Self {
        Self {
            value: self.value.clone(),
            name: self.name,
            loaded: self.loaded,
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for MorphTo<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.try_loaded() {
            Some(value) => value.fmt(formatter),
            None => formatter.write_str("NotLoaded"),
        }
    }
}

impl<T: PartialEq> PartialEq for MorphTo<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> Deref for MorphTo<T> {
    type Target = T;

    #[track_caller]
    fn deref(&self) -> &Self::Target {
        self.try_loaded()
            .unwrap_or_else(|| panic!("多态关系 `{}` 尚未加载，请调用 `with` 或 `load`", self.name))
    }
}

/// 已绑定到子模型的声明式多态查询。
#[must_use]
pub struct MorphQuery<M: Model, E: Morph> {
    parent: DatabaseResult<M>,
    descriptor: MorphDescriptor<M>,
    enumeration: PhantomData<fn() -> E>,
}

impl<M: Model, E: Morph> MorphQuery<M, E> {
    pub(super) fn descriptor(&self) -> &MorphDescriptor<M> {
        &self.descriptor
    }

    pub(super) fn into_descriptor(self) -> MorphDescriptor<M> {
        self.descriptor
    }

    #[doc(hidden)]
    pub fn __new(
        parent: &M,
        descriptor: MorphDescriptor<M>,
        kind: impl serde::Serialize,
        key: impl serde::Serialize,
    ) -> Self {
        let parent = (|| {
            let mut state = parent.state().clone();
            state.relations.clear();
            state.detached_autoload = None;
            state.set_attribute(
                descriptor.type_column(),
                super::column_aggregate::encode(kind)?,
            );
            state.set_attribute(
                descriptor.id_column(),
                super::column_aggregate::encode(key)?,
            );
            Ok(M::from_state(state))
        })();
        Self {
            parent,
            descriptor,
            enumeration: PhantomData,
        }
    }

    /// 读取当前类型和主键指向的所属模型。
    #[track_caller]
    pub fn first(self) -> impl Future<Output = DatabaseResult<Option<E>>> + Send {
        with_query_caller(std::panic::Location::caller(), async move {
            let parent = self.parent?;
            self.descriptor
                .get_results(&parent)
                .await
                .map(|target| target.as_ref().and_then(E::__from_target))
        })
    }
}

#[doc(hidden)]
pub struct RegisteredMorphTargets;

#[doc(hidden)]
#[diagnostic::on_unimplemented(message = "该多态关系未声明模型 `{M}`")]
pub trait AcceptsMorphTarget<M: Model> {}

impl<M: Model> AcceptsMorphTarget<M> for RegisteredMorphTargets {}
impl<M: Model, E: Morph + super::Variant<M>> AcceptsMorphTarget<M> for E {}

#[doc(hidden)]
pub trait MorphMethod<M: Model> {
    type Targets;
}

impl<M: Model> MorphMethod<M> for MorphDescriptor<M> {
    type Targets = RegisteredMorphTargets;
}

impl<M: Model, E: Morph> MorphMethod<M> for MorphQuery<M, E> {
    type Targets = E;
}
