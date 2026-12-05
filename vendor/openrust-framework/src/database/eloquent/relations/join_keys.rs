use std::marker::PhantomData;

use crate::database::{
    DatabaseError, DatabaseResult, Value, Values,
    eloquent::{Attributes, JoinRow, JoinValues, Joined, Model},
    query::ValueOperand,
};

/// 多对多写入接受关联模型、键、列表，或附带中间表属性的这些输入。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是 `{R}` 的关联键、模型或列表")]
pub trait IntoJoinKeys<R: Model, V, Kind> {
    #[doc(hidden)]
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()>;
}

#[doc(hidden)]
pub trait JoinWriteValues {
    fn into_attributes(self) -> DatabaseResult<Attributes>;
}

impl JoinWriteValues for Values {
    fn into_attributes(self) -> DatabaseResult<Attributes> {
        self.assignments()
            .iter()
            .map(|(column, input)| match input {
                ValueOperand::Value(value) => Ok((column.clone(), value.clone())),
                _ => Err(DatabaseError::UnsupportedOperation(
                    "绑定关系的中间表表达式写入",
                )),
            })
            .collect()
    }
}

impl<J: JoinRow> JoinWriteValues for JoinValues<J> {
    fn into_attributes(self) -> DatabaseResult<Attributes> {
        self.attributes()
    }
}

#[doc(hidden)]
pub struct ModelKey;
#[doc(hidden)]
pub struct ScalarKey;
#[doc(hidden)]
pub struct JoinedKey;
#[doc(hidden)]
pub struct KeyList<K>(PhantomData<fn() -> K>);
#[doc(hidden)]
pub struct KeyValues<K>(PhantomData<fn() -> K>);

impl<R: Model, V> IntoJoinKeys<R, V, ModelKey> for R {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        <&R as IntoJoinKeys<R, V, ModelKey>>::__push_join_keys(&self, model_key, keys)
    }
}

impl<R: Model, V> IntoJoinKeys<R, V, ModelKey> for &R {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        keys.push((model_key(self)?, Attributes::new()));
        Ok(())
    }
}

impl<R: Model, V, J: JoinRow> IntoJoinKeys<R, V, JoinedKey> for Joined<R, J> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        <&R as IntoJoinKeys<R, V, ModelKey>>::__push_join_keys(&self.model, model_key, keys)
    }
}

impl<R: Model, V, J: JoinRow> IntoJoinKeys<R, V, JoinedKey> for &Joined<R, J> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        <&R as IntoJoinKeys<R, V, ModelKey>>::__push_join_keys(&self.model, model_key, keys)
    }
}

impl<R: Model, V, T: Into<Value>> IntoJoinKeys<R, V, ScalarKey> for T {
    fn __push_join_keys(
        self,
        _model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        keys.push((self.into(), Attributes::new()));
        Ok(())
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K>, K, const N: usize> IntoJoinKeys<R, V, KeyList<K>>
    for [T; N]
{
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        Vec::from(self).__push_join_keys(model_key, keys)
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K> + Clone, K, const N: usize>
    IntoJoinKeys<R, V, KeyList<K>> for &[T; N]
{
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        self.as_slice().__push_join_keys(model_key, keys)
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K> + Clone, K> IntoJoinKeys<R, V, KeyList<K>> for &Vec<T> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        self.as_slice().__push_join_keys(model_key, keys)
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K>, K> IntoJoinKeys<R, V, KeyList<K>> for Vec<T> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        for item in self {
            item.__push_join_keys(model_key, keys)?;
        }
        Ok(())
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K> + Clone, K> IntoJoinKeys<R, V, KeyList<K>> for &[T] {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        for item in self.iter().cloned() {
            item.__push_join_keys(model_key, keys)?;
        }
        Ok(())
    }
}

impl<R: Model, V: JoinWriteValues, T: IntoJoinKeys<R, V, K>, W: Into<V>, K>
    IntoJoinKeys<R, V, KeyValues<K>> for (T, W)
{
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Attributes)>,
    ) -> DatabaseResult<()> {
        let start = keys.len();
        let attributes = self.1.into().into_attributes()?;
        self.0.__push_join_keys(model_key, keys)?;
        for (_, row) in &mut keys[start..] {
            row.extend(attributes.clone());
        }
        Ok(())
    }
}
