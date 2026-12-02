use std::marker::PhantomData;

use serde::de::{self, DeserializeOwned};
use serde_json::{Map, Value};

use super::{
    Validate,
    decoded_input::{DecodeFailure, decode_detailed},
    form_value::FormValue,
};

const MAX_DECODE_ERRORS: usize = 32;

/// 一次解码失败后，检查可独立读取的其他声明字段。
pub struct InputProbe {
    json: bool,
    failures: Vec<DecodeFailure>,
}

impl InputProbe {
    pub(super) fn collect<T: Validate>(
        input: &Value,
        json: bool,
        first: DecodeFailure,
    ) -> Vec<DecodeFailure> {
        let inspect = first.root().is_some();
        let mut probe = Self {
            json,
            failures: vec![first],
        };
        if inspect && let Some(fields) = input.as_object() {
            T::inspect_input(fields, &mut probe);
        }
        probe
            .failures
            .into_iter()
            .map(DecodeFailure::with_presentation::<T>)
            .collect()
    }

    fn collect_field<T: DeserializeOwned>(
        &mut self,
        fields: &Map<String, Value>,
        name: &str,
        aliases: &[&str],
        default: bool,
    ) {
        if self.failures.len() >= MAX_DECODE_ERRORS
            || self
                .failures
                .iter()
                .filter_map(DecodeFailure::root)
                .any(|root| root == name || aliases.contains(&root))
        {
            return;
        }
        let submitted = std::iter::once(name)
            .chain(aliases.iter().copied())
            .find_map(|key| fields.get(key).map(|value| (key, value)));
        let Some((key, value)) = submitted else {
            if !default && T::deserialize(MissingField).is_err() {
                self.push(DecodeFailure::missing_field(name));
            }
            return;
        };
        let result = if self.json {
            decode_detailed::<T, _>(value)
        } else {
            decode_detailed::<T, _>(FormValue(value.clone()))
        };
        if let Err(mut failure) = result {
            failure.prepend(key);
            self.push(failure);
        }
    }

    fn push(&mut self, failure: DecodeFailure) {
        if !self.failures.iter().any(|first| first.same_path(&failure)) {
            self.failures.push(failure);
        }
    }
}

pub struct DecodeField<T>(PhantomData<fn() -> T>);

impl<T> DecodeField<T> {
    pub const NEW: Self = Self(PhantomData);
}

pub trait CheckField {
    fn inspect(
        &self,
        input: &Map<String, Value>,
        probe: &mut InputProbe,
        name: &str,
        aliases: &[&str],
        default: bool,
    );
}

impl<T: DeserializeOwned> CheckField for DecodeField<T> {
    fn inspect(
        &self,
        input: &Map<String, Value>,
        probe: &mut InputProbe,
        name: &str,
        aliases: &[&str],
        default: bool,
    ) {
        probe.collect_field::<T>(input, name, aliases, default);
    }
}

impl<T> CheckField for &DecodeField<T> {
    fn inspect(&self, _: &Map<String, Value>, _: &mut InputProbe, _: &str, _: &[&str], _: bool) {}
}

// 缺键走 Serde 的选用值语义；与提交显式 null 的输入分开。
struct MissingField;

impl<'de> de::Deserializer<'de> for MissingField {
    type Error = de::value::Error;

    fn deserialize_any<V: de::Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("缺少输入字段"))
    }

    fn deserialize_option<V: de::Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_none()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct newtype_struct seq tuple tuple_struct map
        struct enum identifier ignored_any
    }
}
