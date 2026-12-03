use std::borrow::Cow;

use super::{ValidationError, Value};

/// 条件规则使用的比较值。列表和对象保留原有 JSON 结构。
#[derive(Clone, Debug)]
pub struct RuleValue(pub(super) Value);

macro_rules! scalar_values {
    ($($value:ty),+ $(,)?) => {
        $(
            impl From<$value> for RuleValue {
                fn from(value: $value) -> Self {
                    Self(Value::from(value))
                }
            }
        )+
    };
}

scalar_values!(
    (), bool, i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64,
    &str, String, Value, serde_json::Number, serde_json::Map<String, Value>,
);

impl From<Cow<'_, str>> for RuleValue {
    fn from(value: Cow<'_, str>) -> Self {
        value.into_owned().into()
    }
}

impl<T: Clone + Into<RuleValue>> From<&T> for RuleValue {
    fn from(value: &T) -> Self {
        value.clone().into()
    }
}

impl<T: Into<RuleValue>> From<Vec<T>> for RuleValue {
    fn from(values: Vec<T>) -> Self {
        Self(Value::Array(
            values.into_iter().map(|value| value.into().0).collect(),
        ))
    }
}

impl<T: Into<RuleValue>, const N: usize> From<[T; N]> for RuleValue {
    fn from(values: [T; N]) -> Self {
        Self(Value::Array(
            values.into_iter().map(|value| value.into().0).collect(),
        ))
    }
}

impl<T: Clone + Into<RuleValue>> From<&[T]> for RuleValue {
    fn from(values: &[T]) -> Self {
        Self(Value::Array(
            values.iter().map(|value| Self::from(value).0).collect(),
        ))
    }
}

impl<T: Into<RuleValue>> From<Option<T>> for RuleValue {
    fn from(value: Option<T>) -> Self {
        Self(value.map_or(Value::Null, |value| value.into().0))
    }
}

impl TryFrom<i128> for RuleValue {
    type Error = ValidationError;

    fn try_from(value: i128) -> Result<Self, Self::Error> {
        serde_json::Number::from_i128(value)
            .map(Self::from)
            .ok_or(ValidationError::InvalidRule)
    }
}

impl TryFrom<u128> for RuleValue {
    type Error = ValidationError;

    fn try_from(value: u128) -> Result<Self, Self::Error> {
        serde_json::Number::from_u128(value)
            .map(Self::from)
            .ok_or(ValidationError::InvalidRule)
    }
}
