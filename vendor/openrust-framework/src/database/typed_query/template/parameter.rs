use std::{
    borrow::Cow,
    fmt::Debug,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use bigdecimal::BigDecimal;
use serde_json::Value as Json;
use sqlx::{Database, Encode, Type, types::Json as SqlJson};
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};
use ulid::Ulid;
use uuid::Uuid;

use crate::{database::Value, numeric::Decimal};

use super::{AnyQuery, TypedQuery};

/// 由驱动编码的查询参数。每个分支保留空值所对应的 SQL 类型。
#[non_exhaustive]
pub enum QueryValue<'a> {
    Bool(Option<bool>),
    SmallInteger(Option<i16>),
    Integer(Option<i32>),
    BigInteger(Option<i64>),
    Unsigned(Option<u64>),
    Float(Option<f32>),
    Double(Option<f64>),
    Text(Option<&'a str>),
    OwnedText(Option<String>),
    Bytes(Option<&'a [u8]>),
    Json(Option<Cow<'a, Json>>),
    Decimal(Option<BigDecimal>),
    Date(Option<Date>),
    Time(Option<Time>),
    DateTime(Option<PrimitiveDateTime>),
    Timestamp(Option<OffsetDateTime>),
    Uuid(Option<Uuid>),
    #[doc(hidden)]
    Invalid(sqlx::error::BoxDynError),
}

/// 可在运行时选定的三种 SQLx 驱动上绑定的 Rust 类型。
pub trait QueryParameter {
    fn query_value(&self) -> QueryValue<'_>;
    fn null_query_value() -> QueryValue<'static>;
}

impl<T: QueryParameter + ?Sized> QueryParameter for &T {
    fn query_value(&self) -> QueryValue<'_> {
        (**self).query_value()
    }
    fn null_query_value() -> QueryValue<'static> {
        T::null_query_value()
    }
}

impl<T: QueryParameter> QueryParameter for Option<T> {
    fn query_value(&self) -> QueryValue<'_> {
        match self {
            Some(value) => value.query_value(),
            None => T::null_query_value(),
        }
    }
    fn null_query_value() -> QueryValue<'static> {
        T::null_query_value()
    }
}

macro_rules! copy_parameters {
    ($($rust:ty => $variant:ident $(as $conversion:ty)?),+ $(,)?) => {
        $(impl QueryParameter for $rust {
            fn query_value(&self) -> QueryValue<'_> { QueryValue::$variant(Some(*self $(as $conversion)?)) }
            fn null_query_value() -> QueryValue<'static> { QueryValue::$variant(None) }
        })+
    };
}

copy_parameters!(
    bool => Bool,
    i8 => SmallInteger as i16, u8 => SmallInteger as i16, i16 => SmallInteger,
    u16 => Integer as i32, i32 => Integer,
    u32 => BigInteger as i64, i64 => BigInteger,
    u64 => Unsigned, f32 => Float, f64 => Double,
    Date => Date, Time => Time, PrimitiveDateTime => DateTime, OffsetDateTime => Timestamp,
    Uuid => Uuid,
);

macro_rules! text_parameters {
    ($($rust:ty),+ $(,)?) => {
        $(impl QueryParameter for $rust {
            fn query_value(&self) -> QueryValue<'_> {
                QueryValue::OwnedText(Some(self.to_string()))
            }

            fn null_query_value() -> QueryValue<'static> {
                QueryValue::OwnedText(None)
            }
        })+
    };
}

text_parameters!(Ulid, IpAddr, Ipv4Addr, Ipv6Addr);

macro_rules! borrowed_parameters {
    ($($rust:ty => $variant:ident using $borrow:expr),+ $(,)?) => {
        $(impl QueryParameter for $rust {
            fn query_value(&self) -> QueryValue<'_> { QueryValue::$variant(Some(($borrow)(self))) }
            fn null_query_value() -> QueryValue<'static> { QueryValue::$variant(None) }
        })+
    };
}

borrowed_parameters!(String => Text using String::as_str, Vec<u8> => Bytes using Vec::as_slice);

impl QueryParameter for str {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Text(Some(self))
    }
    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Text(None)
    }
}

impl QueryParameter for [u8] {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Bytes(Some(self))
    }
    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Bytes(None)
    }
}

impl<const N: usize> QueryParameter for [u8; N] {
    fn query_value(&self) -> QueryValue<'_> {
        self.as_slice().query_value()
    }
    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Bytes(None)
    }
}

impl QueryParameter for Json {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Json(Some(Cow::Borrowed(self)))
    }
    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Json(None)
    }
}

impl<T: serde::Serialize> QueryParameter for super::Json<T> {
    fn query_value(&self) -> QueryValue<'_> {
        match serde_json::to_value(&self.0) {
            Ok(value) => QueryValue::Json(Some(Cow::Owned(value))),
            Err(error) => QueryValue::Invalid(error.into()),
        }
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Json(None)
    }
}

impl QueryParameter for Decimal {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Decimal(Some(self.clone().into()))
    }
    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Decimal(None)
    }
}

impl QueryParameter for Value {
    fn query_value(&self) -> QueryValue<'_> {
        match self {
            Value::Null => Self::null_query_value(),
            Value::Bool(value) => value.query_value(),
            Value::Integer(value) => value.query_value(),
            Value::Unsigned(value) => value.query_value(),
            Value::Real(value) => value.query_value(),
            Value::Text(value) => value.query_value(),
            Value::Bytes(value) => value.query_value(),
            Value::Json(value) => value.query_value(),
        }
    }
    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Text(None)
    }
}

fn bind_value<'q, 'v, DB, T>(
    query: TypedQuery<'q, DB>,
    value: T,
    visible: bool,
) -> TypedQuery<'q, DB>
where
    DB: Database,
    T: Encode<'v, DB> + Type<DB> + Debug,
{
    if visible {
        query.bind_visible(value)
    } else {
        query.bind(value)
    }
}

fn bind_signed<'a, DB>(
    query: TypedQuery<'a, DB>,
    value: Option<u64>,
    visible: bool,
) -> TypedQuery<'a, DB>
where
    DB: Database,
    for<'v> Option<i64>: Encode<'v, DB> + Type<DB>,
{
    match value.map(i64::try_from).transpose() {
        Ok(signed) => bind_value(query, signed, visible),
        Err(_) => bind_invalid(query, "无符号参数超出驱动的有符号整数范围".into()),
    }
}

fn bind_invalid<DB: Database>(
    mut query: TypedQuery<'_, DB>,
    error: sqlx::error::BoxDynError,
) -> TypedQuery<'_, DB> {
    if query.arguments.is_ok() {
        query.arguments = Err(sqlx::Error::Encode(error));
    }
    query
}

fn mysql_timestamp(value: Option<OffsetDateTime>) -> Option<PrimitiveDateTime> {
    value.map(|value| {
        let utc = value.to_offset(UtcOffset::UTC);
        PrimitiveDateTime::new(utc.date(), utc.time())
    })
}

fn uuid_text(value: Option<Uuid>) -> Option<String> {
    value.map(|id| id.to_string())
}

macro_rules! driver_value {
    ($query:expr, $value:expr, $visible:expr, $integer:expr, $decimal:expr, $timestamp:expr, $uuid:expr) => {
        match $value {
            QueryValue::Bool(value) => bind_value($query, value, $visible),
            QueryValue::SmallInteger(value) => bind_value($query, value, $visible),
            QueryValue::Integer(value) => bind_value($query, value, $visible),
            QueryValue::BigInteger(value) => bind_value($query, value, $visible),
            QueryValue::Unsigned(value) => ($integer)($query, value, $visible),
            QueryValue::Float(value) => bind_value($query, value, $visible),
            QueryValue::Double(value) => bind_value($query, value, $visible),
            QueryValue::Text(value) => bind_value($query, value, $visible),
            QueryValue::OwnedText(value) => bind_value($query, value, $visible),
            QueryValue::Bytes(value) => bind_value($query, value, $visible),
            QueryValue::Json(value) => bind_value($query, value.map(SqlJson), $visible),
            QueryValue::Decimal(value) => bind_value($query, ($decimal)(value), $visible),
            QueryValue::Date(value) => bind_value($query, value, $visible),
            QueryValue::Time(value) => bind_value($query, value, $visible),
            QueryValue::DateTime(value) => bind_value($query, value, $visible),
            QueryValue::Timestamp(value) => bind_value($query, ($timestamp)(value), $visible),
            QueryValue::Uuid(value) => bind_value($query, ($uuid)(value), $visible),
            QueryValue::Invalid(error) => bind_invalid($query, error),
        }
    };
}

pub(super) fn bind<'a>(query: AnyQuery<'a>, value: QueryValue<'_>, visible: bool) -> AnyQuery<'a> {
    match query {
        AnyQuery::Postgres(query) => driver_value!(
            query,
            value,
            visible,
            bind_signed,
            std::convert::identity,
            std::convert::identity,
            std::convert::identity
        )
        .into(),
        AnyQuery::MySql(query) => driver_value!(
            query,
            value,
            visible,
            bind_value,
            std::convert::identity,
            mysql_timestamp,
            uuid_text
        )
        .into(),
        AnyQuery::Sqlite(query) => driver_value!(
            query,
            value,
            visible,
            bind_signed,
            |value: Option<BigDecimal>| value.map(|value| value.to_string()),
            std::convert::identity,
            uuid_text
        )
        .into(),
        failure @ AnyQuery::Failed(_) => failure,
    }
}
