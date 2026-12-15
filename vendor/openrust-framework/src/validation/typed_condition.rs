use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    str::FromStr,
};

use indexmap::{IndexMap, IndexSet};

use super::{
    Rule, Sometimes, Value,
    declared::__private::FieldNav,
    nested_input::{JsonConditionMatcher, JsonProjection},
    numeric_rule::number,
    rule::{ConditionParameters, Kind},
    validator::{accepted, declared_condition_matches, declined},
};

pub(super) type ConditionMatcher = fn(&Value, &Value) -> bool;

#[doc(hidden)]
pub trait ConditionField {
    fn condition_rule(self, name: &'static str, field: String, expected: Value) -> Rule;
    fn matches_field(self, actual: &Value, expected: &Value) -> bool;
}

/// 优先识别需要按 JSON 类型比较的字段，其余字段沿用 `ConditionField`。
#[doc(hidden)]
pub trait JsonConditionField {
    fn json_condition_matcher(&self) -> Option<JsonConditionMatcher>;
}

impl<T: JsonProjection> JsonConditionField for FieldNav<T> {
    fn json_condition_matcher(&self) -> Option<JsonConditionMatcher> {
        Some(T::matches_json_condition)
    }
}

impl<T: ?Sized> JsonConditionField for &FieldNav<T> {
    fn json_condition_matcher(&self) -> Option<JsonConditionMatcher> {
        None
    }
}

impl<T: ConditionOperand> ConditionField for FieldNav<T> {
    fn condition_rule(self, name: &'static str, field: String, expected: Value) -> Rule {
        Rule::new(Kind::Conditional {
            name,
            parameters: ConditionParameters::Declared {
                fields: vec![field],
                expected: Some(expected),
                matcher: Some(T::matches),
            },
        })
    }

    fn matches_field(self, actual: &Value, expected: &Value) -> bool {
        operands_match::<T>(actual, expected)
    }
}

impl<T: ?Sized> ConditionField for &FieldNav<T> {
    fn condition_rule(self, name: &'static str, field: String, expected: Value) -> Rule {
        Rule::declared_condition(name, [field], Some(expected))
    }

    fn matches_field(self, actual: &Value, expected: &Value) -> bool {
        declared_condition_matches(actual, expected)
    }
}

#[doc(hidden)]
pub trait ConditionOperand {
    fn matches(actual: &Value, expected: &Value) -> bool;

    fn matches_member(actual: &Value, expected: &Value) -> bool {
        if actual.is_null() || expected.is_null() {
            actual == expected
        } else {
            Self::matches(actual, expected)
        }
    }
}

fn operands_match<T: ConditionOperand>(actual: &Value, expected: &Value) -> bool {
    if actual.is_null() || expected.is_null() {
        actual == expected
    } else {
        T::matches(actual, expected)
    }
}

impl ConditionOperand for Value {
    fn matches_member(actual: &Value, expected: &Value) -> bool {
        super::validator::strict_condition_value_matches(actual, expected, true)
    }

    fn matches(actual: &Value, expected: &Value) -> bool {
        super::validator::json_condition_matches(actual, expected)
    }
}

impl ConditionOperand for serde_json::Map<String, Value> {
    fn matches_member(actual: &Value, expected: &Value) -> bool {
        Value::matches_member(actual, expected)
    }

    fn matches(actual: &Value, expected: &Value) -> bool {
        Value::matches(actual, expected)
    }
}

impl ConditionOperand for String {
    fn matches_member(actual: &Value, expected: &Value) -> bool {
        actual == expected
    }

    fn matches(actual: &Value, expected: &Value) -> bool {
        declared_condition_matches(actual, expected)
    }
}

impl ConditionOperand for bool {
    fn matches(actual: &Value, expected: &Value) -> bool {
        (accepted(Some(expected)) && accepted(Some(actual)))
            || (declined(Some(expected)) && declined(Some(actual)))
    }
}

impl ConditionOperand for crate::numeric::Decimal {
    fn matches(actual: &Value, expected: &Value) -> bool {
        number(actual)
            .zip(number(expected))
            .is_some_and(|(actual, expected)| actual == expected)
    }
}

fn integer_matches(actual: &Value, expected: &Value) -> bool {
    if expected.is_boolean() {
        return declared_condition_matches(actual, expected);
    }
    crate::numeric::Decimal::matches(actual, expected)
}

macro_rules! integer_operands {
    ($($value:ty),+ $(,)?) => {$(
        impl ConditionOperand for $value {
            fn matches(actual: &Value, expected: &Value) -> bool {
                integer_matches(actual, expected)
            }
        }
    )+};
}

super::nested_input::integer_inputs!(integer_operands);

fn float(value: &Value) -> Option<f64> {
    let number = match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    };
    number.filter(|number| number.is_finite())
}

impl ConditionOperand for f32 {
    fn matches(actual: &Value, expected: &Value) -> bool {
        float(actual)
            .zip(float(expected))
            .is_some_and(|(actual, expected)| {
                let actual = actual as f32;
                let expected = expected as f32;
                actual.is_finite() && expected.is_finite() && actual == expected
            })
    }
}

impl ConditionOperand for f64 {
    fn matches(actual: &Value, expected: &Value) -> bool {
        float(actual)
            .zip(float(expected))
            .is_some_and(|(actual, expected)| actual == expected)
    }
}

pub(super) trait ParsedChoice: ConditionOperand {
    fn matches_choice(actual: &Value, expected: &Value) -> bool {
        Self::matches(actual, expected)
    }
}

impl ParsedChoice for Value {
    fn matches_choice(actual: &Value, expected: &Value) -> bool {
        super::typed_values::raw_scalar_matches(actual, expected)
    }
}

fn parsed<T: FromStr + PartialEq>(actual: &Value, expected: &Value) -> bool {
    actual
        .as_str()
        .and_then(|value| value.parse::<T>().ok())
        .zip(expected.as_str().and_then(|value| value.parse::<T>().ok()))
        .is_some_and(|(actual, expected)| actual == expected)
}

macro_rules! parsed_operands {
    ($($value:ty),+ $(,)?) => {$(
        impl ParsedChoice for $value {}

        impl ConditionOperand for $value {
            fn matches(actual: &Value, expected: &Value) -> bool {
                parsed::<Self>(actual, expected)
            }
        }
    )+};
}

parsed_operands!(
    uuid::Uuid,
    std::net::IpAddr,
    std::net::Ipv4Addr,
    std::net::Ipv6Addr,
    jiff::civil::Date,
    jiff::civil::DateTime,
    jiff::civil::Time,
    jiff::Timestamp,
    jiff::Zoned,
    jiff::SignedDuration,
);

impl ParsedChoice for ulid::Ulid {}
impl ParsedChoice for crate::time::ExactDuration {}
impl ParsedChoice for f32 {}
impl ParsedChoice for f64 {}

impl ConditionOperand for ulid::Ulid {
    fn matches(actual: &Value, expected: &Value) -> bool {
        expected.as_str().is_some_and(crate::support::Str::is_ulid)
            && parsed::<Self>(actual, expected)
    }
}

impl ConditionOperand for crate::time::ExactDuration {
    fn matches(_: &Value, _: &Value) -> bool {
        // 精确时长的调试文本不是条件规则接受的输入格式。
        false
    }
}

macro_rules! wrapped_operands {
    ($($wrapper:ident),+ $(,)?) => {$(
        impl<T: ParsedChoice> ParsedChoice for $wrapper<T> {
            fn matches_choice(actual: &Value, expected: &Value) -> bool {
                T::matches_choice(actual, expected)
            }
        }

        impl<T: ConditionOperand> ConditionOperand for $wrapper<T> {
            fn matches_member(actual: &Value, expected: &Value) -> bool {
                T::matches_member(actual, expected)
            }

            fn matches(actual: &Value, expected: &Value) -> bool {
                T::matches(actual, expected)
            }
        }
    )+};
}

wrapped_operands!(Option, Box, Sometimes);

fn ordered<T: ConditionOperand>(actual: &Value, expected: &Value) -> bool {
    actual
        .as_array()
        .zip(expected.as_array())
        .is_some_and(|(actual, expected)| {
            actual.len() == expected.len()
                && actual
                    .iter()
                    .zip(expected)
                    .all(|(actual, expected)| operands_match::<T>(actual, expected))
        })
}

impl<T: ConditionOperand> ConditionOperand for Vec<T> {
    fn matches(actual: &Value, expected: &Value) -> bool {
        ordered::<T>(actual, expected)
    }
}

impl<T: ConditionOperand, const N: usize> ConditionOperand for [T; N] {
    fn matches(actual: &Value, expected: &Value) -> bool {
        ordered::<T>(actual, expected)
    }
}

fn unordered<T: ConditionOperand>(actual: &Value, expected: &Value) -> bool {
    let Some((actual, expected)) = actual.as_array().zip(expected.as_array()) else {
        return false;
    };
    let mut matched = vec![false; actual.len()];
    for expected in expected {
        let mut found = false;
        for (actual, matched) in actual.iter().zip(&mut matched) {
            let equal = operands_match::<T>(actual, expected);
            found |= equal;
            *matched |= equal;
        }
        if !found {
            return false;
        }
    }
    matched.into_iter().all(|matched| matched)
}

macro_rules! set_operands {
    ($($set:ident $(<$hasher:ident>)?),+ $(,)?) => {$(
        impl<T: ConditionOperand $(, $hasher)?> ConditionOperand for $set<T $(, $hasher)?> {
            fn matches(actual: &Value, expected: &Value) -> bool {
                unordered::<T>(actual, expected)
            }
        }
    )+};
}

set_operands!(BTreeSet, HashSet<S>, IndexSet<S>);

fn keyed<T: ConditionOperand>(actual: &Value, expected: &Value) -> bool {
    actual
        .as_object()
        .zip(expected.as_object())
        .is_some_and(|(actual, expected)| {
            actual.len() == expected.len()
                && actual.iter().all(|(key, actual)| {
                    expected
                        .get(key)
                        .is_some_and(|expected| operands_match::<T>(actual, expected))
                })
        })
}

macro_rules! map_operands {
    ($($map:ident $(<$hasher:ident>)?),+ $(,)?) => {$(
        impl<K, T: ConditionOperand $(, $hasher)?> ConditionOperand for $map<K, T $(, $hasher)?> {
            fn matches(actual: &Value, expected: &Value) -> bool {
                keyed::<T>(actual, expected)
            }
        }
    )+};
}

map_operands!(BTreeMap, HashMap<S>, IndexMap<S>);
