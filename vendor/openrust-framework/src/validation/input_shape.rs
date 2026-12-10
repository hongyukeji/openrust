use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    num::{
        NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroIsize, NonZeroU8,
        NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize,
    },
};

use indexmap::{IndexMap, IndexSet};
use serde::de::DeserializeOwned;

use super::{InputNumber, Sometimes, Value, nested_input::NestedInput, secret_paths::SecretPaths};

/// 可从请求正文读取的 Rust 类型。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 未声明为类型化请求输入",
    note = "使用 #[openrust::input]，或派生 Deserialize 和 Validate"
)]
pub trait FromInput: DeserializeOwned + InputShape {}

impl<T: DeserializeOwned + InputShape> FromInput for T {}

/// 输入派生和标准容器向解码器提供的形状信息。
#[doc(hidden)]
pub trait InputShape {
    fn inspect_secrets(_value: Option<&Value>, _paths: &mut SecretPaths) {}
}

macro_rules! scalar_shapes {
    ($($ty:ty),+ $(,)?) => {$(impl InputShape for $ty {})+};
}

scalar_shapes!(
    bool, char, String, f32, f64,
    i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize,
    NonZeroI8, NonZeroI16, NonZeroI32, NonZeroI64, NonZeroI128, NonZeroIsize,
    NonZeroU8, NonZeroU16, NonZeroU32, NonZeroU64, NonZeroU128, NonZeroUsize,
    IpAddr, Ipv4Addr, Ipv6Addr, uuid::Uuid, ulid::Ulid,
    jiff::Timestamp, jiff::civil::Date, jiff::civil::DateTime, jiff::civil::Time,
    jiff::Zoned, jiff::SignedDuration, crate::time::ExactDuration,
    crate::numeric::Decimal, InputNumber, crate::http::UploadedFile, Value, serde_json::Map<String, Value>,
);

impl InputShape for crate::hash::Password {
    fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
        <Self as NestedInput>::inspect_secrets(value, paths);
    }
}

macro_rules! transparent_shapes {
    ($($wrapper:ident),+ $(,)?) => {$(
        impl<T: InputShape> InputShape for $wrapper<T> {
            fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
                T::inspect_secrets(value, paths);
            }
        }
    )+};
}

transparent_shapes!(Box, Option, Sometimes);

macro_rules! collection_shapes {
    ($(($collection:ident $(, $other:ident)*)),+ $(,)?) => {$(
        impl<T: InputShape $(, $other)*> InputShape for $collection<T $(, $other)*> {
            fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
                paths.each(value, T::inspect_secrets);
            }
        }
    )+};
}

collection_shapes!((Vec), (BTreeSet), (HashSet, S), (IndexSet, S));

macro_rules! map_shapes {
    ($(($map:ident $(, $hasher:ident)?)),+ $(,)?) => {$(
        impl<K: InputShape, V: InputShape $(, $hasher)?> InputShape for $map<K, V $(, $hasher)?> {
            fn inspect_secrets(value: Option<&Value>, paths: &mut SecretPaths) {
                paths.each(value, V::inspect_secrets);
            }
        }
    )+};
}

map_shapes!((BTreeMap), (HashMap, S), (IndexMap, S));
