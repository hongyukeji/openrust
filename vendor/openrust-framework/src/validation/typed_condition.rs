use std::str::FromStr;

use super::{
    Rule, Sometimes, Value,
    declared::__private::FieldNav,
    rule::{ConditionParameters, Kind},
};

pub(super) type ConditionMatcher = fn(&Value, &Value) -> bool;

#[doc(hidden)]
pub trait ConditionField {
    fn condition_rule(self, name: &'static str, field: String, expected: Value) -> Rule;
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
}

impl<T: ?Sized> ConditionField for &FieldNav<T> {
    fn condition_rule(self, name: &'static str, field: String, expected: Value) -> Rule {
        Rule::declared_condition(name, [field], Some(expected))
    }
}

trait ConditionOperand {
    fn matches(actual: &Value, expected: &Value) -> bool;
}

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

fn parsed<T: FromStr + PartialEq>(actual: &Value, expected: &Value) -> bool {
    actual
        .as_str()
        .and_then(|value| value.parse::<T>().ok())
        .zip(expected.as_str().and_then(|value| value.parse::<T>().ok()))
        .is_some_and(|(actual, expected)| actual == expected)
}

macro_rules! temporal_operands {
    ($($value:ty),+ $(,)?) => {$(
        impl ConditionOperand for $value {
            fn matches(actual: &Value, expected: &Value) -> bool {
                parsed::<Self>(actual, expected)
            }
        }
    )+};
}

temporal_operands!(
    jiff::civil::Date,
    jiff::civil::DateTime,
    jiff::civil::Time,
    jiff::Timestamp,
    jiff::Zoned
);

macro_rules! wrapped_operands {
    ($($wrapper:ident),+ $(,)?) => {$(
        impl<T: ConditionOperand> ConditionOperand for $wrapper<T> {
            fn matches(actual: &Value, expected: &Value) -> bool {
                T::matches(actual, expected)
            }
        }
    )+};
}

wrapped_operands!(Option, Box, Sometimes);
