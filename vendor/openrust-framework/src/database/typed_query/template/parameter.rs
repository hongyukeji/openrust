use std::{
    borrow::Cow,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use bigdecimal::BigDecimal;
use serde_json::Value as Json;
use sqlx::{
    Database, Encode, MySql, Postgres, Sqlite, Type,
    encode::IsNull,
    error::BoxDynError,
    postgres::{PgArgumentBuffer, PgTypeInfo, types::Oid},
    types::Json as SqlJson,
};
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};
use ulid::Ulid;
use uuid::Uuid;

use crate::{
    database::{
        DatabaseError, DatabaseResult, Value, Vector,
        query::vector::{validate_components, vector_text},
        value::{enum_text, time_text, timestamp_text},
    },
    numeric::Decimal,
};

use super::{Query, QueryState, TypedQuery};

/// 由驱动编码的查询参数。每个分支保留空值所对应的 SQL 类型。
#[non_exhaustive]
#[derive(Debug)]
pub enum QueryValue<'a> {
    Bool(Option<bool>),
    SmallInteger(Option<i16>),
    Integer(Option<i32>),
    BigInteger(Option<i64>),
    Unsigned(Option<u64>),
    Float(Option<f32>),
    Double(Option<f64>),
    Text(Option<&'a str>),
    TextArray(Option<Vec<&'a str>>),
    OwnedText(Option<String>),
    Ulid(Option<String>),
    Enum(Option<String>),
    Bytes(Option<&'a [u8]>),
    Json(Option<Cow<'a, Json>>),
    #[doc(hidden)]
    RawJson(crate::database::value::RawJson),
    Decimal(Option<BigDecimal>),
    Date(Option<Date>),
    Time(Option<Time>),
    DateTime(Option<PrimitiveDateTime>),
    Timestamp(Option<OffsetDateTime>),
    Uuid(Option<Uuid>),
    Vector(Option<&'a [f32]>),
    #[doc(hidden)]
    Invalid(sqlx::error::BoxDynError),
}

impl QueryValue<'_> {
    pub(super) fn sqlite_temporal(self) -> Self {
        match self {
            Self::Date(value) => Self::OwnedText(value.map(|date| date.to_string())),
            Self::Time(value) => Self::OwnedText(value.map(time_text)),
            Self::DateTime(value) => Self::OwnedText(value.map(timestamp_text)),
            Self::Timestamp(Some(value)) => match value.checked_to_offset(UtcOffset::UTC) {
                Some(utc) => Self::OwnedText(Some(format!(
                    "{}T{}+00:00",
                    utc.date(),
                    time_text(utc.time())
                ))),
                None => Self::Invalid("SQLite 时间戳超出 UTC 日期范围".into()),
            },
            Self::Timestamp(None) => Self::OwnedText(None),
            other => other,
        }
    }

    pub(super) fn truncate_time(self, precision: u8) -> Self {
        let nanos = |fraction| super::super::super::truncate_time_fraction(fraction, precision);
        match self {
            Self::Time(value) => Self::Time(value.map(|time| {
                time.replace_nanosecond(nanos(time.nanosecond()))
                    .expect("截断后仍在同一秒内")
            })),
            Self::DateTime(value) => Self::DateTime(value.map(|date| {
                date.replace_nanosecond(nanos(date.nanosecond()))
                    .expect("截断后仍在同一秒内")
            })),
            Self::Timestamp(value) => Self::Timestamp(value.map(|date| {
                date.replace_nanosecond(nanos(date.nanosecond()))
                    .expect("截断后仍在同一秒内")
            })),
            value => value,
        }
    }

    pub(super) fn postgres_type(&self) -> Option<tokio_postgres::types::Type> {
        use tokio_postgres::types::Type;
        Some(match self {
            Self::Bool(_) => Type::BOOL,
            Self::SmallInteger(_) => Type::INT2,
            Self::Integer(_) => Type::INT4,
            Self::BigInteger(_) | Self::Unsigned(_) => Type::INT8,
            Self::Float(_) => Type::FLOAT4,
            Self::Double(_) => Type::FLOAT8,
            Self::Bytes(_) => Type::BYTEA,
            Self::Decimal(_) => Type::NUMERIC,
            Self::Date(_) => Type::DATE,
            Self::Time(_) => Type::TIME,
            Self::DateTime(_) => Type::TIMESTAMP,
            Self::Timestamp(_) => Type::TIMESTAMPTZ,
            Self::Uuid(_) => Type::UUID,
            Self::OwnedText(_) => Type::TEXT,
            Self::TextArray(_) => Type::TEXT_ARRAY,
            Self::Vector(_) => Type::new(
                "vector".into(),
                0,
                tokio_postgres::types::Kind::Simple,
                String::new(),
            ),
            Self::Text(_)
            | Self::Ulid(_)
            | Self::Enum(_)
            | Self::Json(_)
            | Self::RawJson(_)
            | Self::Invalid(_) => {
                return None;
            }
        })
    }

    pub(in crate::database) fn into_positional(self) -> DatabaseResult<Value> {
        macro_rules! optional {
            ($value:expr, $map:expr) => {
                $value.map_or(Value::Null, $map)
            };
        }
        Ok(match self {
            Self::Bool(value) => optional!(value, Value::Bool),
            Self::SmallInteger(value) => optional!(value, |value| Value::Integer(value.into())),
            Self::Integer(value) => optional!(value, |value| Value::Integer(value.into())),
            Self::BigInteger(value) => optional!(value, Value::Integer),
            Self::Unsigned(value) => optional!(value, Value::Unsigned),
            Self::Float(value) => optional!(value, |value| Value::Real(value.into())),
            Self::Double(value) => optional!(value, Value::Real),
            Self::Text(value) => optional!(value, Value::from),
            Self::TextArray(_) => {
                return Err(DatabaseError::InvalidQuery("文本数组需要 PostgreSQL 查询"));
            }
            Self::OwnedText(value) | Self::Ulid(value) | Self::Enum(value) => {
                optional!(value, Value::Text)
            }
            Self::Bytes(value) => optional!(value, |value| Value::Bytes(value.to_vec())),
            Self::Json(value) => optional!(value, |value| Value::Json(value.into_owned())),
            Self::RawJson(value) => Value::RawJson(value),
            Self::Decimal(value) => optional!(value, |value| Value::Text(
                Decimal::from_bigdecimal(value).to_string()
            )),
            Self::Date(value) => optional!(value, |value| Value::Text(value.to_string())),
            Self::Time(value) => optional!(value, |value| Value::Text(time_text(value))),
            Self::DateTime(value) => optional!(value, |value| Value::Text(timestamp_text(value))),
            Self::Timestamp(value) => optional!(value, |value| Value::Text(value.to_string())),
            Self::Uuid(value) => optional!(value, |value| Value::Text(value.to_string())),
            Self::Vector(None) => Value::Null,
            Self::Vector(Some(components)) => Value::Text(vector_text(components)?),
            Self::Invalid(_) => return Err(DatabaseError::InvalidQuery("SQL 表达式参数编码失败")),
        })
    }
}

/// 可由查询按所选驱动编码的参数。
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

/// 显式将字符串切片绑定为 PostgreSQL text[]，普通切片仍绑定为 JSON。
#[derive(Debug)]
pub struct PgTextArray<'a, T = &'a str>(pub &'a [T]);

impl<T: AsRef<str>> QueryParameter for PgTextArray<'_, T> {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::TextArray(Some(self.0.iter().map(AsRef::as_ref).collect()))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::TextArray(None)
    }
}

pub(super) fn postgres_text_array(items: Vec<&str>) -> Result<Vec<u8>, BoxDynError> {
    use tokio_postgres::types::{ToSql, Type};
    let mut bytes = bytes::BytesMut::new();
    items.to_sql(&Type::TEXT_ARRAY, &mut bytes)?;
    Ok(bytes.to_vec())
}

impl QueryParameter for Vector {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Vector(Some(self))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Vector(None)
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
    i8 => SmallInteger as i16, i16 => SmallInteger, i32 => Integer, i64 => BigInteger,
    u8 => Unsigned as u64, u16 => Unsigned as u64, u32 => Unsigned as u64,
    u64 => Unsigned, usize => Unsigned as u64,
    f32 => Float, f64 => Double,
    Date => Date, Time => Time, PrimitiveDateTime => DateTime, OffsetDateTime => Timestamp,
    Uuid => Uuid,
);

impl QueryParameter for jiff::civil::Date {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Date(Some(driver_date(*self)))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Date(None)
    }
}

impl QueryParameter for jiff::civil::Time {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Time(Some(driver_time(*self)))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Time(None)
    }
}

impl QueryParameter for jiff::civil::DateTime {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::DateTime(Some(PrimitiveDateTime::new(
            driver_date(self.date()),
            driver_time(self.time()),
        )))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::DateTime(None)
    }
}

impl QueryParameter for jiff::Timestamp {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Timestamp(Some(driver_timestamp(*self)))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Timestamp(None)
    }
}

impl QueryParameter for jiff::Zoned {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Timestamp(Some(driver_timestamp(self.timestamp())))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Timestamp(None)
    }
}

fn driver_date(date: jiff::civil::Date) -> Date {
    let month = Month::try_from(date.month() as u8).expect("日历月份在 1 到 12 之间");
    Date::from_calendar_date(i32::from(date.year()), month, date.day() as u8)
        .expect("Jiff 日历日期在驱动日期范围内")
}

fn driver_time(time: jiff::civil::Time) -> Time {
    Time::from_hms_nano(
        time.hour() as u8,
        time.minute() as u8,
        time.second() as u8,
        time.subsec_nanosecond() as u32,
    )
    .expect("Jiff 日历时间在驱动时间范围内")
}

fn driver_timestamp(timestamp: jiff::Timestamp) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp_nanos(timestamp.as_nanosecond())
        .expect("Jiff 时间戳在驱动时间戳范围内")
}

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

text_parameters!(IpAddr, Ipv4Addr, Ipv6Addr);

impl QueryParameter for Ulid {
    fn query_value(&self) -> QueryValue<'_> {
        QueryValue::Ulid(Some(self.to_string()))
    }

    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Ulid(None)
    }
}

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

#[doc(hidden)]
pub fn __query_enum(value: impl serde::Serialize) -> QueryValue<'static> {
    match enum_text(value) {
        Ok(text) => QueryValue::Enum(Some(text)),
        Err(error) => QueryValue::Invalid(error),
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
            Value::RawJson(value) => QueryValue::RawJson(value.clone()),
            Value::InvalidJson(error) => QueryValue::Invalid(error.clone().into()),
        }
    }
    fn null_query_value() -> QueryValue<'static> {
        QueryValue::Text(None)
    }
}

pub(super) const UNSIGNED_OVERFLOW: &str = "无符号参数超出驱动的有符号整数范围";

fn bind_signed<'a, DB>(query: TypedQuery<'a, DB>, value: Option<u64>) -> TypedQuery<'a, DB>
where
    DB: Database,
    for<'v> Option<i64>: Encode<'v, DB> + Type<DB>,
{
    match value.map(i64::try_from).transpose() {
        Ok(signed) => query.encode(signed),
        Err(_) => bind_invalid(query, UNSIGNED_OVERFLOW.into()),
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

pub(super) fn mysql_timestamp(value: Option<OffsetDateTime>) -> Option<PrimitiveDateTime> {
    value.map(|value| {
        let utc = value.to_offset(UtcOffset::UTC);
        PrimitiveDateTime::new(utc.date(), utc.time())
    })
}

fn uuid_text(value: Option<Uuid>) -> Option<String> {
    value.map(|id| id.to_string())
}

#[derive(Clone, Debug)]
struct PgInferred<T>(T);

#[derive(Debug)]
struct PgText<T>(T);

impl<T> Type<Postgres> for PgText<T> {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_oid(Oid(0))
    }
}

impl<T: AsRef<str>> Encode<'_, Postgres> for PgText<T> {
    fn encode_by_ref(&self, buffer: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        buffer.write_text_argument(self.0.as_ref())
    }
}

impl<T> Type<Postgres> for PgInferred<T> {
    fn type_info() -> PgTypeInfo {
        // OID 0 让服务器按表达式或列的类型推断参数。
        PgTypeInfo::with_oid(Oid(0))
    }
}

impl<'v, T: Encode<'v, Postgres>> Encode<'v, Postgres> for PgInferred<T> {
    fn encode_by_ref(&self, buffer: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        self.0.encode_by_ref(buffer)
    }

    fn size_hint(&self) -> usize {
        self.0.size_hint()
    }
}

#[derive(Clone, Debug)]
struct PgVector<T>(T);

impl<T> Type<Postgres> for PgVector<T> {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_name("vector")
    }
}

pub(super) fn postgres_vector(components: &[f32]) -> Result<Vec<u8>, BoxDynError> {
    validate_components(components)?;
    let dimensions = u16::try_from(components.len())?;
    let mut bytes = Vec::with_capacity(4 + components.len() * 4);
    bytes.extend_from_slice(&dimensions.to_be_bytes());
    bytes.extend_from_slice(&[0, 0]);
    for component in components {
        bytes.extend_from_slice(&component.to_be_bytes());
    }
    Ok(bytes)
}

impl<T: AsRef<[f32]>> Encode<'_, Postgres> for PgVector<T> {
    fn encode_by_ref(&self, buffer: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        buffer.extend_from_slice(&postgres_vector(self.0.as_ref())?);
        Ok(IsNull::No)
    }
}

fn bind_postgres_vector<'a>(
    query: TypedQuery<'a, Postgres>,
    value: Option<&[f32]>,
) -> TypedQuery<'a, Postgres> {
    query.encode(value.map(PgVector))
}

fn bind_mariadb_vector<'a>(
    query: TypedQuery<'a, MySql>,
    value: Option<&[f32]>,
) -> TypedQuery<'a, MySql> {
    match encode_mariadb_vector(query.source.connection().is_mariadb(), value) {
        Ok(value) => query.encode(value),
        Err(error) => bind_invalid(query, error),
    }
}

pub(super) fn encode_mariadb_vector(
    is_mariadb: bool,
    value: Option<&[f32]>,
) -> Result<Option<Vec<u8>>, BoxDynError> {
    if !is_mariadb {
        return Err("向量参数需要 PostgreSQL 或 MariaDB".into());
    }
    value
        .map(|components| {
            validate_components(components)?;
            Ok::<Vec<_>, crate::database::DatabaseError>(
                components
                    .iter()
                    .flat_map(|value| value.to_le_bytes())
                    .collect(),
            )
        })
        .transpose()
        .map_err(Into::into)
}

fn reject_sqlite_vector<'a>(
    query: TypedQuery<'a, Sqlite>,
    _value: Option<&[f32]>,
) -> TypedQuery<'a, Sqlite> {
    bind_invalid(query, "向量参数需要 PostgreSQL 或 MariaDB".into())
}

macro_rules! driver_value {
    ($query:expr, $value:expr, $integer:expr, $decimal:expr, $timestamp:expr, $uuid:expr, $enum:expr, $vector:expr) => {
        match $value {
            QueryValue::Bool(value) => ($query).encode(value),
            QueryValue::SmallInteger(value) => ($query).encode(value),
            QueryValue::Integer(value) => ($query).encode(value),
            QueryValue::BigInteger(value) => ($query).encode(value),
            QueryValue::Unsigned(value) => ($integer)($query, value),
            QueryValue::Float(value) => ($query).encode(value),
            QueryValue::Double(value) => ($query).encode(value),
            QueryValue::Text(value) => ($query).encode(value),
            QueryValue::OwnedText(value) | QueryValue::Ulid(value) => ($query).encode(value),
            QueryValue::Enum(value) => ($query).encode(($enum)(value)),
            QueryValue::Bytes(value) => ($query).encode(value),
            QueryValue::Json(value) => ($query).encode(value.map(SqlJson)),
            QueryValue::RawJson(value) => ($query).encode(SqlJson(value.0)),
            QueryValue::Decimal(value) => ($query).encode(($decimal)(value)),
            QueryValue::Date(value) => ($query).encode(value),
            QueryValue::Time(value) => ($query).encode(value),
            QueryValue::DateTime(value) => ($query).encode(value),
            QueryValue::Timestamp(value) => ($query).encode(($timestamp)(value)),
            QueryValue::Uuid(value) => ($query).encode(($uuid)(value)),
            QueryValue::Vector(value) => ($vector)($query, value),
            QueryValue::TextArray(_) => bind_invalid($query, "文本数组需要 PostgreSQL 查询".into()),
            QueryValue::Invalid(error) => bind_invalid($query, error),
        }
    };
}

pub(super) fn bind<'a>(query: Query<'a>, value: QueryValue<'_>) -> Query<'a> {
    match query.0 {
        QueryState::NativePostgres(_) => unreachable!("原生查询使用中立参数"),
        QueryState::Postgres(query) => match value {
            QueryValue::TextArray(value) => query.encode(value),
            QueryValue::Text(value) => query.encode(value.map(PgText)),
            QueryValue::Ulid(value) | QueryValue::Enum(value) => query.encode(value.map(PgText)),
            QueryValue::Json(value) => query.encode(value.map(|value| PgInferred(SqlJson(value)))),
            QueryValue::RawJson(value) => query.encode(PgInferred(SqlJson(value.0))),
            value => driver_value!(
                query,
                value,
                bind_signed,
                std::convert::identity,
                std::convert::identity,
                std::convert::identity,
                std::convert::identity,
                bind_postgres_vector
            ),
        }
        .into(),
        QueryState::MySql(query) => driver_value!(
            query,
            value,
            TypedQuery::encode,
            std::convert::identity,
            mysql_timestamp,
            uuid_text,
            std::convert::identity,
            bind_mariadb_vector
        )
        .into(),
        QueryState::Sqlite(query) => driver_value!(
            query,
            value,
            bind_signed,
            |value: Option<BigDecimal>| value
                .map(|value| Decimal::from_bigdecimal(value).to_string()),
            std::convert::identity,
            uuid_text,
            std::convert::identity,
            reject_sqlite_vector
        )
        .into(),
        QueryState::NativePositional(_) => unreachable!("原生 SQLite 绑定在查询入口处理"),
        failure @ QueryState::Failed(_) => Query(failure),
    }
}
