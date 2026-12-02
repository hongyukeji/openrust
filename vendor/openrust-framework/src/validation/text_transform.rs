use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    hash::{BuildHasher, Hash},
};

use indexmap::{IndexMap, IndexSet};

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
