// JSON 集合元素的约束参考 Laravel Rust 7837d40d8508957fd0e48a25d0087c851095fcc9。
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use serde::Serialize;
use ulid::Ulid;
use uuid::Uuid;

use crate::numeric::Decimal;

use super::{Json, QueryParameter, QueryValue};

/// 可以作为中立 SQL 查询的 JSON 集合元素。
pub trait JsonElement: Serialize {}

macro_rules! elements {
    ($($item:ty),+ $(,)?) => { $(impl JsonElement for $item {})+ };
}

elements!(
    bool,
    i8,
    i16,
    i32,
    i64,
    u16,
    u32,
    u64,
    usize,
    f32,
    f64,
    String,
    str,
    serde_json::Value,
    Decimal,
    Uuid,
    Ulid,
    IpAddr,
    Ipv4Addr,
    Ipv6Addr,
);

impl<T: JsonElement + ?Sized> JsonElement for &T {}
impl<T: Serialize> JsonElement for Option<T> {}
impl<T: Serialize> JsonElement for Vec<T> {}
impl<T: Serialize> JsonElement for [T] {}
impl<T: Serialize, const N: usize> JsonElement for [T; N] where [T; N]: Serialize {}

#[doc(hidden)]
pub fn __query_json(value: impl Serialize) -> QueryValue<'static> {
    match serde_json::value::to_raw_value(&value) {
        Ok(value) => QueryValue::RawJson(crate::database::value::RawJson(value)),
        Err(error) => QueryValue::Invalid(error.into()),
    }
}

impl<T: Serialize> QueryParameter for Json<T> {
    fn query_value(&self) -> QueryValue<'_> {
        __query_json(&self.0)
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Json(None)
    }
}

impl<T: JsonElement> QueryParameter for [T] {
    fn query_value(&self) -> QueryValue<'_> {
        __query_json(self)
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Json(None)
    }
}

impl<T: JsonElement> QueryParameter for Vec<T> {
    fn query_value(&self) -> QueryValue<'_> {
        self.as_slice().query_value()
    }

    fn null_query_value() -> QueryValue<'static> {
        <[T]>::null_query_value()
    }
}

impl<T: JsonElement, const N: usize> QueryParameter for [T; N]
where
    [T; N]: Serialize,
{
    fn query_value(&self) -> QueryValue<'_> {
        self.as_slice().query_value()
    }

    fn null_query_value() -> QueryValue<'static> {
        <[T]>::null_query_value()
    }
}
