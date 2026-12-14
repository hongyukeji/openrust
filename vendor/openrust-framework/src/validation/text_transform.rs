use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, Hash},
};

use indexmap::{IndexMap, IndexSet};
use serde::{Serialize, de::DeserializeOwned};

use super::{
    Rule, Value, collection_members::CollectionInput, form_value::FormValue,
    nested_input::FieldInput, rule::Kind,
};

/// 绑定输入时使用的 Unicode 大小写转换。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransform {
    Lowercase,
    Uppercase,
}

/// 允许输入类型按字段声明转换文本值。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 不是支持大小写转换的文本字段",
    note = "请使用字符串或实现 TransformText 的类型"
)]
pub trait TransformText {
    fn transform_text(&mut self, transform: TextTransform);
}

pub trait ConfirmationRule {
    fn transformed_confirmation(&self, transform: TextTransform, is_set: bool) -> Rule;
}

impl<T: TransformText + DeserializeOwned + Serialize> ConfirmationRule for FieldInput<T> {
    fn transformed_confirmation(&self, transform: TextTransform, is_set: bool) -> Rule {
        TypedConfirmation::transformed::<T>(transform, is_set)
    }
}

pub trait PlainConfirmationRule {
    fn typed_confirmation(&self, is_set: bool) -> Rule;
}

/// 嵌套输入用与主字段相同的验证投影，不要求 DTO 可以序列化。
pub trait ProjectedConfirmation {
    fn projected_confirmation(&self, fallback: Rule) -> Rule;
}

impl<T: DeserializeOwned + super::nested_input::NestedInput> ProjectedConfirmation
    for FieldInput<T>
{
    fn projected_confirmation(&self, _: Rule) -> Rule {
        Rule::new(Kind::TypedConfirmation(TypedConfirmation {
            transform: None,
            order: None,
            set: false,
            normalize: |value, _, form_encoded| {
                TypedConfirmation::decode::<T>(value, form_encoded)?
                    .nested_value()
                    .ok()
                    .flatten()
            },
        }))
    }
}

impl<T> ProjectedConfirmation for &FieldInput<T> {
    fn projected_confirmation(&self, fallback: Rule) -> Rule {
        fallback
    }
}

impl<T: DeserializeOwned + Serialize> PlainConfirmationRule for FieldInput<T> {
    fn typed_confirmation(&self, is_set: bool) -> Rule {
        TypedConfirmation::plain::<T>(is_set)
    }
}

impl<T> PlainConfirmationRule for &FieldInput<T> {
    fn typed_confirmation(&self, _: bool) -> Rule {
        Rule::confirmed()
    }
}

impl<T> ConfirmationRule for &FieldInput<T> {
    fn transformed_confirmation(&self, _: TextTransform, _: bool) -> Rule {
        Rule::confirmed()
    }
}

pub trait ConfirmationCollection {
    fn is_confirmation_set(&self) -> bool;
}

impl<T: CollectionInput> ConfirmationCollection for FieldInput<T> {
    fn is_confirmation_set(&self) -> bool {
        T::REMOVES_DUPLICATES
    }
}

impl<T> ConfirmationCollection for &FieldInput<T> {
    fn is_confirmation_set(&self) -> bool {
        false
    }
}

type NormalizeConfirmation = fn(&Value, Option<TextTransform>, bool) -> Option<Value>;

#[derive(Clone, Debug)]
pub(super) struct TypedConfirmation {
    pub(super) order: Option<fn(&mut Value)>,
    transform: Option<TextTransform>,
    set: bool,
    normalize: NormalizeConfirmation,
}

impl TypedConfirmation {
    pub(super) fn text_transform(&self) -> Option<TextTransform> {
        self.transform
    }

    fn plain<T: DeserializeOwned + Serialize>(set: bool) -> Rule {
        Rule::new(Kind::TypedConfirmation(Self {
            transform: None,
            order: None,
            set,
            normalize: |value, _, form_encoded| {
                serde_json::to_value(Self::decode::<T>(value, form_encoded)?).ok()
            },
        }))
    }

    fn transformed<T: TransformText + DeserializeOwned + Serialize>(
        transform: TextTransform,
        set: bool,
    ) -> Rule {
        Rule::new(Kind::TypedConfirmation(Self {
            transform: Some(transform),
            order: None,
            set,
            normalize: |value, transform, form_encoded| {
                let mut value = Self::decode::<T>(value, form_encoded)?;
                value.transform_text(transform?);
                serde_json::to_value(value).ok()
            },
        }))
    }

    fn decode<T: DeserializeOwned>(value: &Value, form_encoded: bool) -> Option<T> {
        if form_encoded {
            T::deserialize(FormValue::new(value.clone())).ok()
        } else {
            T::deserialize(value).ok()
        }
    }

    pub(super) fn matches(&self, value: &Value, confirmation: &Value, form_encoded: bool) -> bool {
        let Some(mut other) = (self.normalize)(confirmation, self.transform, form_encoded) else {
            return false;
        };
        if value == &other {
            return true;
        }
        if let Some(order) = self.order
            && (value.is_array() || value.is_object())
        {
            let mut left = value.clone();
            order(&mut left);
            order(&mut other);
            return left == other;
        }
        if self.set
            && let (Some(left), Some(right)) = (value.as_array(), other.as_array())
        {
            left.len() == right.len() && left.iter().all(|item| right.contains(item))
        } else {
            value == &other
        }
    }
}

impl TransformText for String {
    fn transform_text(&mut self, transform: TextTransform) {
        *self = match transform {
            TextTransform::Lowercase => self.to_lowercase(),
            TextTransform::Uppercase => self.to_uppercase(),
        };
    }
}

impl<T: TransformText> TransformText for Option<T> {
    fn transform_text(&mut self, transform: TextTransform) {
        if let Some(value) = self {
            value.transform_text(transform);
        }
    }
}

impl<T: TransformText> TransformText for super::Sometimes<T> {
    fn transform_text(&mut self, transform: TextTransform) {
        if let Self::Present(value) = self {
            value.transform_text(transform);
        }
    }
}

impl<T: TransformText + ?Sized> TransformText for Box<T> {
    fn transform_text(&mut self, transform: TextTransform) {
        self.as_mut().transform_text(transform);
    }
}

impl<T: TransformText> TransformText for [T] {
    fn transform_text(&mut self, transform: TextTransform) {
        self.iter_mut()
            .for_each(|value| value.transform_text(transform));
    }
}

impl<T: TransformText, const N: usize> TransformText for [T; N] {
    fn transform_text(&mut self, transform: TextTransform) {
        self.as_mut_slice().transform_text(transform);
    }
}

impl<T: TransformText> TransformText for Vec<T> {
    fn transform_text(&mut self, transform: TextTransform) {
        self.as_mut_slice().transform_text(transform);
    }
}

macro_rules! transform_map_values {
    ($(($map:ident<$key:ident, $value:ident $(, $hasher:ident)?>)),+ $(,)?) => {$(
        impl<$key, $value $(, $hasher)?> TransformText for $map<$key, $value $(, $hasher)?>
        where
            $value: TransformText,
        {
            fn transform_text(&mut self, transform: TextTransform) {
                self.values_mut().for_each(|value| value.transform_text(transform));
            }
        }
    )+};
}

transform_map_values!((BTreeMap<K, V>), (HashMap<K, V, S>), (IndexMap<K, V, S>));

fn transform_item<T: TransformText>(mut item: T, transform: TextTransform) -> T {
    item.transform_text(transform);
    item
}

impl<T: TransformText + Ord> TransformText for BTreeSet<T> {
    fn transform_text(&mut self, transform: TextTransform) {
        *self = std::mem::take(self)
            .into_iter()
            .map(|value| transform_item(value, transform))
            .collect();
    }
}

impl<T: TransformText + Eq + Hash, S: BuildHasher> TransformText for HashSet<T, S> {
    fn transform_text(&mut self, transform: TextTransform) {
        let values: Vec<_> = self
            .drain()
            .map(|value| transform_item(value, transform))
            .collect();
        self.extend(values);
    }
}

impl<T: TransformText + Eq + Hash, S: BuildHasher> TransformText for IndexSet<T, S> {
    fn transform_text(&mut self, transform: TextTransform) {
        let values: Vec<_> = self
            .drain(..)
            .map(|value| transform_item(value, transform))
            .collect();
        self.extend(values);
    }
}
