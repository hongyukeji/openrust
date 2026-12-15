use serde::{Serialize, de::DeserializeOwned};

use super::{
    Rule, Value, form_value::FormValue, nested_input::FieldInput, numeric_rule, rule::Kind,
};

#[derive(Clone)]
pub(super) struct Choices {
    pub values: Vec<Value>,
    pub excluded: bool,
    comparison: ChoiceComparison,
}

#[derive(Clone)]
enum ChoiceComparison {
    Exact,
    Parsed(super::typed_condition::ConditionMatcher),
    Decimal(Vec<bigdecimal::BigDecimal>),
    Typed(Vec<Option<Value>>),
}

impl Choices {
    pub(super) fn exact(values: Vec<Value>, excluded: bool) -> Rule {
        Rule::new(Kind::Choices(Self {
            values,
            excluded,
            comparison: ChoiceComparison::Exact,
        }))
    }

    pub(super) fn passes(&self, value: &Value) -> bool {
        let found = match &self.comparison {
            ChoiceComparison::Exact => self.values.contains(value),
            ChoiceComparison::Parsed(matches) => self
                .values
                .iter()
                .any(|candidate| matches(value, candidate)),
            ChoiceComparison::Decimal(candidates) => {
                numeric_rule::number(value).is_some_and(|actual| candidates.contains(&actual))
            }
            ChoiceComparison::Typed(normalized) => {
                normalized
                    .iter()
                    .zip(&self.values)
                    .any(|(candidate, original)| {
                        if let Some(candidate) = candidate {
                            return candidate == value;
                        }
                        value.is_number()
                            && numeric_rule::number(value)
                                .zip(numeric_rule::number(original))
                                .is_some_and(|(actual, expected)| actual == expected)
                    })
            }
        };
        found != self.excluded
    }
}

pub(super) fn raw_scalar_matches(value: &Value, candidate: &Value) -> bool {
    let Some(text) = candidate.as_str() else {
        return value == candidate;
    };
    match value {
        Value::String(value) => value == text,
        Value::Bool(true) => text == "1",
        Value::Bool(false) | Value::Null => text.is_empty(),
        Value::Number(value) if value.is_f64() => value
            .as_f64()
            .is_some_and(|value| crate::support::php_float_string(value) == text),
        Value::Number(value) => value.to_string() == text,
        Value::Object(_) | Value::Array(_) => false,
    }
}

impl<T> FieldInput<T> {
    pub fn decimal_choice_rule(&self, values: Vec<Value>, excluded: bool) -> Rule {
        let candidates = values.iter().filter_map(numeric_rule::number).collect();
        Rule::new(Kind::Choices(Choices {
            values,
            excluded,
            comparison: ChoiceComparison::Decimal(candidates),
        }))
    }
}

pub trait ChoiceField {
    fn choice_rule(self, values: Vec<Value>, excluded: bool) -> Rule;
}

// 优先按字段类型比较；自定义类型沿用 Serde，不能反序列化时才精确比较。
impl<T: super::typed_condition::ParsedChoice> ChoiceField for &&&FieldInput<T> {
    fn choice_rule(self, values: Vec<Value>, excluded: bool) -> Rule {
        Rule::new(Kind::Choices(Choices {
            values,
            excluded,
            comparison: ChoiceComparison::Parsed(T::matches_choice),
        }))
    }
}

impl<T: DeserializeOwned + Serialize> ChoiceField for &&FieldInput<T> {
    fn choice_rule(self, values: Vec<Value>, excluded: bool) -> Rule {
        let comparison =
            ChoiceComparison::Typed(values.iter().cloned().map(normalize_value::<T>).collect());
        Rule::new(Kind::Choices(Choices {
            values,
            excluded,
            comparison,
        }))
    }
}

impl<T> ChoiceField for &FieldInput<T> {
    fn choice_rule(self, values: Vec<Value>, excluded: bool) -> Rule {
        Choices::exact(values, excluded)
    }
}

pub(super) fn normalize_value<T: DeserializeOwned + Serialize>(value: Value) -> Option<Value> {
    let boolean = match value.as_i64() {
        Some(0) => Some("0"),
        Some(1) => Some("1"),
        _ => None,
    };
    T::deserialize(FormValue::new(value))
        .ok()
        .and_then(|value| serde_json::to_value(value).ok())
        .or_else(|| {
            let value = T::deserialize(FormValue::new(Value::from(boolean?))).ok()?;
            serde_json::to_value(value).ok().filter(Value::is_boolean)
        })
}
