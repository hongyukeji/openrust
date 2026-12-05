use std::{
    fmt,
    hash::{Hash, Hasher},
    marker::PhantomData,
    panic::Location,
};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::database::{
    DatabaseError, DatabaseResult, QueryDecode, Value, events::with_query_caller,
};

use super::{
    ColumnInput, FillValue, Model,
    relations::{MorphAssignment, MorphTarget, MorphTo as MorphDescriptor},
};

/// 一个声明式多态关系允许使用的模型、别名及共享主键类型。
pub trait Morph: Clone + fmt::Debug + Serialize + Send + Sync + Sized + 'static {
    type Key: Serialize + Send + Sync + 'static;

    #[doc(hidden)]
    const __NAMES: &'static [&'static str];

    #[doc(hidden)]
    fn __targets<M: Model>(relation: MorphDescriptor<M>) -> MorphDescriptor<M>;

    #[doc(hidden)]
    fn __from_target(target: &MorphTarget) -> Option<Self>;

    #[doc(hidden)]
    fn __assignment<M: Model>(
        &self,
        relation: &MorphDescriptor<M>,
    ) -> DatabaseResult<MorphAssignment>;

    fn morph(&self) -> MorphType<Self>;
    fn key(&self) -> &Self::Key;
}

/// `#[morph]` 枚举包含模型 `M`。
#[doc(hidden)]
#[diagnostic::on_unimplemented(message = "多态枚举 `{Self}` 未声明模型 `{M}`")]
pub trait Variant<M>: From<M> {}

#[doc(hidden)]
pub trait MorphModel: Model {
    type Key: Serialize + Send + Sync + 'static;
    const __MORPH_NAME: &'static str;

    fn __morph_key(&self) -> &Self::Key;
}

/// 多态类型列中由指定 `#[morph]` 枚举允许的数据库别名。
pub struct MorphType<E> {
    name: &'static str,
    enumeration: PhantomData<fn() -> E>,
}

impl<E> MorphType<E> {
    const fn named(name: &'static str) -> Self {
        Self {
            name,
            enumeration: PhantomData,
        }
    }

    #[must_use]
    pub const fn of<M: MorphModel>() -> Self
    where
        E: Variant<M>,
    {
        Self::named(M::__MORPH_NAME)
    }

    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }

    #[must_use]
    pub fn is<M: MorphModel>(self) -> bool
    where
        E: Variant<M>,
    {
        self.name == M::__MORPH_NAME
    }
}

impl<E: Morph> MorphType<E> {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        E::__NAMES
            .iter()
            .copied()
            .find(|alias| *alias == name)
            .map(Self::named)
    }

    fn unknown(name: &str) -> String {
        format!(
            "多态类型 `{}` 不接受别名 `{name}`，可用值为 {}",
            std::any::type_name::<E>(),
            E::__NAMES.join("、")
        )
    }
}

impl<E: Morph> Default for MorphType<E> {
    fn default() -> Self {
        // 模型的新建草稿需要初始字段值，必填列仍由创建构建器校验。
        Self::named(E::__NAMES[0])
    }
}

impl<E> Clone for MorphType<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Copy for MorphType<E> {}

impl<E> PartialEq for MorphType<E> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<E> Eq for MorphType<E> {}

impl<E> Hash for MorphType<E> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.name.hash(state);
    }
}

impl<E> fmt::Debug for MorphType<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self.name, formatter)
    }
}

impl<E> fmt::Display for MorphType<E> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name)
    }
}

impl<E> Serialize for MorphType<E> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.name)
    }
}

impl<'de, E: Morph> Deserialize<'de> for MorphType<E> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        Self::parse(&name).ok_or_else(|| serde::de::Error::custom(Self::unknown(&name)))
    }
}

impl<E: Morph> QueryDecode for MorphType<E> {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let name = String::decode_query_value(value)?;
        Self::parse(&name).ok_or_else(|| {
            DatabaseError::driver("解码多态类型列")(sqlx::Error::Decode(
                Self::unknown(&name).into(),
            ))
        })
    }
}

impl<E> From<MorphType<E>> for Value {
    fn from(value: MorphType<E>) -> Self {
        value.name().into()
    }
}

impl<E> From<&MorphType<E>> for Value {
    fn from(value: &MorphType<E>) -> Self {
        (*value).into()
    }
}

impl<E> From<&&MorphType<E>> for Value {
    fn from(value: &&MorphType<E>) -> Self {
        (**value).into()
    }
}

impl<E> From<Option<MorphType<E>>> for Value {
    fn from(value: Option<MorphType<E>>) -> Self {
        value.map_or(Self::Null, Into::into)
    }
}

impl<E> ColumnInput<MorphType<E>> for &MorphType<E> {}
impl<E> ColumnInput<Option<MorphType<E>>> for &MorphType<E> {}
impl<E> ColumnInput<MorphType<E>> for &&MorphType<E> {}
impl<E> ColumnInput<Option<MorphType<E>>> for &&MorphType<E> {}

impl<E> FillValue<MorphType<E>> for MorphType<E> {
    fn fill_value(self) -> DatabaseResult<Value> {
        Ok(self.into())
    }
}

impl<E> FillValue<Option<MorphType<E>>> for MorphType<E> {
    fn fill_value(self) -> DatabaseResult<Value> {
        Ok(self.into())
    }
}

impl<E> FillValue<MorphType<E>> for &MorphType<E> {
    fn fill_value(self) -> DatabaseResult<Value> {
        Ok(self.into())
    }
}

impl<E> FillValue<Option<MorphType<E>>> for &MorphType<E> {
    fn fill_value(self) -> DatabaseResult<Value> {
        Ok(self.into())
    }
}

#[doc(hidden)]
pub fn __find_morph<M: MorphModel>(
    key: M::Key,
    caller: &'static Location<'static>,
) -> impl Future<Output = DatabaseResult<Option<M>>> + Send {
    with_query_caller(caller, async move {
        M::find(super::column_aggregate::encode(&key)?).await
    })
}

#[doc(hidden)]
pub const fn __distinct_morphs(names: &[&str]) {
    let mut index = 0;
    while index < names.len() {
        let mut other = index + 1;
        while other < names.len() {
            assert!(
                !same_alias(names[index].as_bytes(), names[other].as_bytes()),
                "多态枚举的模型别名必须互不相同，请使用 #[model(morph = \"…\")] 指定别名"
            );
            other += 1;
        }
        index += 1;
    }
}

const fn same_alias(first: &[u8], second: &[u8]) -> bool {
    if first.len() != second.len() {
        return false;
    }
    let mut index = 0;
    while index < first.len() {
        if first[index] != second[index] {
            return false;
        }
        index += 1;
    }
    true
}
