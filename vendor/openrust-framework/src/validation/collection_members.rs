use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use indexmap::{IndexMap, IndexSet};
use serde::{Serialize, de::DeserializeOwned};

use super::{Rule, Sometimes, Value, form_value::FormValue, nested_input::FieldInput, rule::Kind};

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
        .map(normalize_member::<C::Item>)
        .collect();
    Rule::new(Kind::TypedMembers { expected, contains })
}

pub trait CollectionDistinct {
    fn distinct_rule(&self) -> Rule;
}

impl<C: CollectionInput> CollectionDistinct for FieldInput<C> {
    fn distinct_rule(&self) -> Rule {
        Rule::new(Kind::CollectionDistinct {
            set: C::REMOVES_DUPLICATES,
        })
    }
}

impl<C> CollectionDistinct for &FieldInput<C> {
    fn distinct_rule(&self) -> Rule {
        Rule::distinct_items()
    }
}

fn normalize_member<T: DeserializeOwned + Serialize>(value: Value) -> Option<Value> {
    let boolean = match value.as_i64() {
        Some(0) => Some("0"),
        Some(1) => Some("1"),
        _ => None,
    };
    T::deserialize(FormValue(value))
        .ok()
        .and_then(|value| serde_json::to_value(value).ok())
        .or_else(|| {
            let value = T::deserialize(FormValue(Value::from(boolean?))).ok()?;
            serde_json::to_value(value).ok().filter(Value::is_boolean)
        })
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
