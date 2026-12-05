use std::marker::PhantomData;

use crate::database::{
    DatabaseError, DatabaseResult, Value, Values,
    eloquent::{JoinRow, JoinValues, Joined, Model},
};

/// 多对多写入接受关联模型、键、列表，或附带中间表属性的这些输入。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是 `{R}` 的关联键、模型或列表")]
pub trait IntoJoinKeys<R: Model, V, Kind> {
    #[doc(hidden)]
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()>;
}

#[doc(hidden)]
pub trait JoinWriteValues {
    fn into_values(self) -> DatabaseResult<Values>;
}

impl JoinWriteValues for Values {
    fn into_values(self) -> DatabaseResult<Values> {
        Ok(self)
    }
}

impl<J: JoinRow> JoinWriteValues for JoinValues<J> {
    fn into_values(self) -> DatabaseResult<Values> {
        self.attributes().map(Values::from)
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
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        <&R as IntoJoinKeys<R, V, ModelKey>>::__push_join_keys(&self, model_key, keys)
    }
}

impl<R: Model, V> IntoJoinKeys<R, V, ModelKey> for &R {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        keys.push((model_key(self)?, Values::new()));
        Ok(())
    }
}

impl<R: Model, V, J: JoinRow> IntoJoinKeys<R, V, JoinedKey> for Joined<R, J> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        <&R as IntoJoinKeys<R, V, ModelKey>>::__push_join_keys(&self.model, model_key, keys)
    }
}

impl<R: Model, V, J: JoinRow> IntoJoinKeys<R, V, JoinedKey> for &Joined<R, J> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        <&R as IntoJoinKeys<R, V, ModelKey>>::__push_join_keys(&self.model, model_key, keys)
    }
}

impl<R: Model, V, T: TryInto<Value>> IntoJoinKeys<R, V, ScalarKey> for T
where
    T::Error: Into<DatabaseError>,
{
    fn __push_join_keys(
        self,
        _model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        keys.push((self.try_into().map_err(Into::into)?, Values::new()));
        Ok(())
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K>, K, const N: usize> IntoJoinKeys<R, V, KeyList<K>>
    for [T; N]
{
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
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
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        self.as_slice().__push_join_keys(model_key, keys)
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K> + Clone, K> IntoJoinKeys<R, V, KeyList<K>> for &Vec<T> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        self.as_slice().__push_join_keys(model_key, keys)
    }
}

impl<R: Model, V, T: IntoJoinKeys<R, V, K>, K> IntoJoinKeys<R, V, KeyList<K>> for Vec<T> {
    fn __push_join_keys(
        self,
        model_key: &impl Fn(&R) -> DatabaseResult<Value>,
        keys: &mut Vec<(Value, Values)>,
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
        keys: &mut Vec<(Value, Values)>,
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
        keys: &mut Vec<(Value, Values)>,
    ) -> DatabaseResult<()> {
        let start = keys.len();
        let values = self.1.into().into_values()?;
        self.0.__push_join_keys(model_key, keys)?;
        for (_, row) in &mut keys[start..] {
            row.extend(values.clone());
        }
        Ok(())
    }
}
