use std::{
    collections::{BTreeMap, HashMap},
    marker::PhantomData,
};

use indexmap::IndexMap;
use serde::Serialize;

use super::{__private::InputPresentation, Rule, RuleSet, Sometimes, ValidationResult, Value};

/// 供派生结构体和容器提供子字段规则及投影。
pub trait NestedInput {
    const HAS_CHILD_RULES: bool = true;
    fn nested_rules() -> ValidationResult<RuleSet>;
    fn nested_value(&self) -> ValidationResult<Option<Value>>;
    fn nested_presentation(_path: &[String]) -> Option<InputPresentation> {
        None
    }
}

pub fn nested_rule<T: NestedInput>() -> Rule {
    collection_rule(T::nested_rules as fn() -> ValidationResult<RuleSet>)
}

pub fn declared_bail() -> Rule {
    Rule::new(super::rule::Kind::DeclaredBail)
}

pub fn each_rule(rules: Vec<Rule>) -> Rule {
    collection_rule(move || RuleSet::new().field("*", rules.clone()))
}

fn collection_rule(rules: impl Fn() -> ValidationResult<RuleSet> + Send + Sync + 'static) -> Rule {
    Rule::for_each_context(move |context| {
        // 声明规则使用原输入的实际路径。旧 ForEach 仍保留其字面键与扁平作用域。
        let value = context
            .data
            .attributes(context.attribute)?
            .into_iter()
            .next()
            .and_then(|(_, value)| value);
        if value.is_some_and(|value| value.is_object() || value.is_array()) {
            rules()
        } else {
            Ok(RuleSet::new())
        }
    })
    .into()
}

impl<T: NestedInput> NestedInput for Option<T> {
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        T::nested_rules()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        match self {
            Some(value) => value.nested_value(),
            None => Ok(Some(Value::Null)),
        }
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

impl<T: NestedInput> NestedInput for Sometimes<T> {
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        T::nested_rules()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        self.present().map_or(Ok(None), NestedInput::nested_value)
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

impl<T: NestedInput> NestedInput for Box<T> {
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        T::nested_rules()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        self.as_ref().nested_value()
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

fn item_rules<T: NestedInput>() -> ValidationResult<RuleSet> {
    RuleSet::new().field("*", [nested_rule::<T>()])
}

impl<T: NestedInput> NestedInput for Vec<T> {
    const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
    fn nested_rules() -> ValidationResult<RuleSet> {
        item_rules::<T>()
    }

    fn nested_value(&self) -> ValidationResult<Option<Value>> {
        let values = self
            .iter()
            .map(|value| value.nested_value().map(Option::unwrap_or_default))
            .collect::<ValidationResult<_>>()?;
        Ok(Some(Value::Array(values)))
    }

    fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path.split_first()?.1)
    }
}

macro_rules! nested_map_values {
    ($(($map:ident $(, $hasher:ident)?)),+ $(,)?) => {$(
        impl<T: NestedInput $(, $hasher)?> NestedInput for $map<String, T $(, $hasher)?> {
            const HAS_CHILD_RULES: bool = T::HAS_CHILD_RULES;
            fn nested_rules() -> ValidationResult<RuleSet> {
                item_rules::<T>()
            }

            fn nested_value(&self) -> ValidationResult<Option<Value>> {
                let values = self.iter()
                    .map(|(key, value)| value.nested_value().map(|value| (key.clone(), value.unwrap_or_default())))
                    .collect::<ValidationResult<_>>()?;
                Ok(Some(Value::Object(values)))
            }

            fn nested_presentation(path: &[String]) -> Option<InputPresentation> {
                T::nested_presentation(path.split_first()?.1)
            }
        }
    )+};
}

nested_map_values!((BTreeMap), (HashMap, S), (IndexMap, S));

pub struct FieldInput<T>(PhantomData<fn() -> T>);

impl<T> FieldInput<T> {
    pub const NEW: Self = Self(PhantomData);
}

/// 派生宏优先使用具备子字段规则的类型。
pub trait StructuredField<T> {
    fn child_rule(&self) -> Option<Rule>;
    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>>;
    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation>;
}

impl<T: NestedInput> StructuredField<T> for FieldInput<T> {
    fn child_rule(&self) -> Option<Rule> {
        T::HAS_CHILD_RULES.then(nested_rule::<T>)
    }

    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>> {
        value.nested_value()
    }

    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation> {
        T::nested_presentation(path)
    }
}

/// 普通可序列化字段继续使用既有投影。
pub trait ScalarField<T> {
    fn child_rule(&self) -> Option<Rule>;
    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>>;
    fn child_presentation(&self, path: &[String]) -> Option<InputPresentation>;
}

impl<T: Serialize> ScalarField<T> for &FieldInput<T> {
    fn child_rule(&self) -> Option<Rule> {
        None
    }

    fn field_value(&self, value: &T) -> ValidationResult<Option<Value>> {
        super::__private::field_value(value).map(Some)
    }

    fn child_presentation(&self, _: &[String]) -> Option<InputPresentation> {
        None
    }
}
