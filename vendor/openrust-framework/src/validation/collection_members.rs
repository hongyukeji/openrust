use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use indexmap::{IndexMap, IndexSet};
use serde::{Serialize, de::DeserializeOwned};

use super::{
    Rule, Sometimes, Value, nested_input::FieldInput, rule::Kind, typed_values::normalize_value,
};

/// 供派生规则取得集合的成员类型。
pub trait CollectionInput {
    type Item;
    const REMOVES_DUPLICATES: bool = false;
}

impl<T> CollectionInput for Vec<T> {
    type Item = T;
}

impl<T, const N: usize> CollectionInput for [T; N] {
    type Item = T;
}

impl CollectionInput for Value {
    type Item = Value;
}

impl CollectionInput for serde_json::Map<String, Value> {
    type Item = Value;
}

macro_rules! collection_members {
    ($sets:literal; $( $collection:ident < $($parameter:ident),+ > => $item:ident ),+ $(,)?) => {
        $(
            impl<$($parameter),+> CollectionInput for $collection<$($parameter),+> {
                type Item = $item;
                const REMOVES_DUPLICATES: bool = $sets;
            }
        )+
    };
}

collection_members!(false;
    BTreeMap<K, V> => V,
    HashMap<K, V, S> => V,
    IndexMap<K, V, S> => V,
);
collection_members!(true;
    BTreeSet<T> => T,
    HashSet<T, S> => T,
    IndexSet<T, S> => T,
);

macro_rules! wrapped_collection {
    ($($wrapper:ident),+ $(,)?) => {
        $(
            impl<C: CollectionInput> CollectionInput for $wrapper<C> {
                type Item = C::Item;
                const REMOVES_DUPLICATES: bool = C::REMOVES_DUPLICATES;
            }
        )+
    };
}

wrapped_collection!(Option, Sometimes, Box);

pub fn typed_members<C: CollectionInput>(expected: Vec<Value>, contains: bool) -> Rule
where
    C::Item: DeserializeOwned + Serialize,
{
    let expected = expected
        .into_iter()
        .map(normalize_value::<C::Item>)
        .collect();
    Rule::new(Kind::TypedMembers {
        expected,
        contains,
        matcher: None,
    })
}

pub trait MemberField {
    fn member_rule(&self, expected: Vec<Value>, contains: bool) -> Rule;
}

impl<C: CollectionInput> MemberField for FieldInput<C>
where
    C::Item: super::typed_condition::ConditionOperand,
{
    fn member_rule(&self, expected: Vec<Value>, contains: bool) -> Rule {
        use super::typed_condition::ConditionOperand;
        Rule::new(Kind::TypedMembers {
            expected: expected.into_iter().map(Some).collect(),
            contains,
            matcher: Some(C::Item::matches_member),
        })
    }
}

// 未声明类型化比较的自定义成员仍使用 Serde 解码候选。
impl<C: CollectionInput> MemberField for &FieldInput<C>
where
    C::Item: DeserializeOwned + Serialize,
{
    fn member_rule(&self, expected: Vec<Value>, contains: bool) -> Rule {
        typed_members::<C>(expected, contains)
    }
}

pub trait CollectionDistinct {
    fn distinct_rule(&self) -> Rule;
}

impl<C: CollectionInput> CollectionDistinct for FieldInput<C> {
    fn distinct_rule(&self) -> Rule {
        Rule::new(Kind::CollectionDistinct {
            set: C::REMOVES_DUPLICATES,
            normalize: None,
        })
    }
}

impl<C> CollectionDistinct for &FieldInput<C> {
    fn distinct_rule(&self) -> Rule {
        Rule::distinct_items()
    }
}

pub(super) fn members(value: &Value) -> Option<impl Iterator<Item = &Value>> {
    (value.is_array() || value.is_object()).then(|| {
        let array = value.as_array().into_iter().flatten();
        let object = value
            .as_object()
            .into_iter()
            .flat_map(serde_json::Map::values);
        array.chain(object)
    })
}
