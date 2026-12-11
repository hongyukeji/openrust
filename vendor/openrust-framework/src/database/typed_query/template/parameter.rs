use std::{
    borrow::Cow,
    fmt::Debug,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use bigdecimal::BigDecimal;
use serde_json::Value as Json;
use sqlx::{
    Arguments as _, Database, Encode, MySql, Postgres, Sqlite, Type,
    encode::IsNull,
    error::BoxDynError,
    postgres::{PgArgumentBuffer, PgArguments, PgTypeInfo, PgTypeKind, types::Oid},
    types::{Json as SqlJson, ipnet::IpNet},
};
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};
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
            Self::Text(_)
            | Self::OwnedText(_)
            | Self::Ulid(_)
            | Self::Enum(_)
            | Self::Json(_)
            | Self::RawJson(_)
            | Self::Vector(_)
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

#[derive(Clone, Debug)]
struct PgInferred<T>(T);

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
        PgTypeInfo::with_oid(Oid(0))
    }
}

impl<T: AsRef<[f32]>> Encode<'_, Postgres> for PgVector<T> {
    fn encode_by_ref(&self, buffer: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        let components = self.0.as_ref();
        validate_components(components)?;
        buffer.extend_from_slice(&u16::try_from(components.len())?.to_be_bytes());
        buffer.extend_from_slice(&[0, 0]);
        for component in components {
            buffer.extend_from_slice(&component.to_be_bytes());
        }
        Ok(IsNull::No)
    }
}

type PostgresEncoder =
    dyn Fn(&mut PgArguments, Option<&PgTypeInfo>) -> Result<(), BoxDynError> + Send + Sync;

pub(in crate::database) struct PostgresParameter {
    pub(super) hint: PgTypeInfo,
    pub(in crate::database) needs_context: bool,
    encoder: Box<PostgresEncoder>,
}

impl PostgresParameter {
    fn typed<T>(value: T) -> Self
    where
        T: for<'v> Encode<'v, Postgres> + Type<Postgres> + Clone + Send + Sync + 'static,
    {
        Self {
            hint: value.produces().unwrap_or_else(T::type_info),
            needs_context: false,
            encoder: Box::new(move |arguments, _| arguments.add(value.clone())),
        }
    }

    pub(super) fn new(value: QueryValue<'_>) -> Result<Self, BoxDynError> {
        Ok(match value {
            QueryValue::Bool(value) => Self::typed(value),
            QueryValue::SmallInteger(value) => Self::typed(value),
            QueryValue::Integer(value) => Self::typed(value),
            QueryValue::BigInteger(value) => Self::typed(value),
            QueryValue::Unsigned(value) => Self::typed(value.map(i64::try_from).transpose()?),
            QueryValue::Float(value) => Self::typed(value),
            QueryValue::Double(value) => Self::typed(value),
            QueryValue::Text(Some(value)) => {
                let value = value.to_owned();
                Self {
                    hint: PgTypeInfo::with_oid(Oid(0)),
                    needs_context: true,
                    encoder: Box::new(move |arguments, kind| {
                        let mut kind = kind;
                        while let Some(PgTypeKind::Domain(base)) = kind.map(PgTypeInfo::kind) {
                            kind = Some(base);
                        }
                        match kind.and_then(PgTypeInfo::oid) {
                            oid if oid == <Uuid as Type<Postgres>>::type_info().oid() => {
                                arguments.add(PgInferred(Uuid::parse_str(&value)?))
                            }
                            oid if oid == <IpNet as Type<Postgres>>::type_info().oid() => arguments
                                .add(PgInferred(
                                    value
                                        .parse::<IpNet>()
                                        .or_else(|_| value.parse::<IpAddr>().map(IpNet::from))?,
                                )),
                            _ => arguments.add(PgInferred(value.as_str())),
                        }
                    }),
                }
            }
            QueryValue::Text(None) => Self::typed(None::<PgInferred<String>>),
            QueryValue::OwnedText(value) => Self::typed(value),
            QueryValue::Ulid(value) | QueryValue::Enum(value) => Self::typed(value.map(PgInferred)),
            QueryValue::Bytes(value) => Self::typed(value.map(<[u8]>::to_vec)),
            QueryValue::Json(value) => {
                Self::typed(value.map(|value| PgInferred(SqlJson(value.into_owned()))))
            }
            QueryValue::RawJson(value) => Self::typed(PgInferred(SqlJson(value.0))),
            QueryValue::Decimal(value) => Self::typed(value),
            QueryValue::Date(value) => Self::typed(value),
            QueryValue::Time(value) => Self::typed(value),
            QueryValue::DateTime(value) => Self::typed(value),
            QueryValue::Timestamp(value) => Self::typed(value),
            QueryValue::Uuid(value) => Self::typed(value),
            QueryValue::Vector(value) => {
                if let Some(components) = value {
                    validate_components(components)?;
                    u16::try_from(components.len())?;
                }
                Self::typed(value.map(|value| PgVector(value.to_vec())))
            }
            QueryValue::Invalid(error) => return Err(error),
        })
    }

    pub(in crate::database) fn encode(
        &self,
        arguments: &mut PgArguments,
        kind: Option<&PgTypeInfo>,
    ) -> Result<(), BoxDynError> {
        (self.encoder)(arguments, kind)
    }
}

fn bind_postgres_vector<'a>(
    query: TypedQuery<'a, Postgres>,
    value: Option<&[f32]>,
    visible: bool,
) -> TypedQuery<'a, Postgres> {
    bind_value(query, value.map(PgVector), visible)
}

fn bind_mariadb_vector<'a>(
    query: TypedQuery<'a, MySql>,
    value: Option<&[f32]>,
    visible: bool,
) -> TypedQuery<'a, MySql> {
    if !query.source.connection().is_mariadb() {
        return bind_invalid(query, "向量参数需要 PostgreSQL 或 MariaDB".into());
    }
    let encoded = value
        .map(|components| {
            validate_components(components)?;
            Ok::<Vec<_>, crate::database::DatabaseError>(
                components
                    .iter()
                    .flat_map(|value| value.to_le_bytes())
                    .collect(),
            )
        })
        .transpose();
    match encoded {
        Ok(value) => bind_value(query, value, visible),
        Err(error) => bind_invalid(query, error.into()),
    }
}

fn reject_sqlite_vector<'a>(
    query: TypedQuery<'a, Sqlite>,
    _value: Option<&[f32]>,
    _visible: bool,
) -> TypedQuery<'a, Sqlite> {
    bind_invalid(query, "向量参数需要 PostgreSQL 或 MariaDB".into())
}

macro_rules! driver_value {
    ($query:expr, $value:expr, $visible:expr, $integer:expr, $decimal:expr, $timestamp:expr, $uuid:expr, $enum:expr, $vector:expr) => {
        match $value {
            QueryValue::Bool(value) => bind_value($query, value, $visible),
            QueryValue::SmallInteger(value) => bind_value($query, value, $visible),
            QueryValue::Integer(value) => bind_value($query, value, $visible),
            QueryValue::BigInteger(value) => bind_value($query, value, $visible),
            QueryValue::Unsigned(value) => ($integer)($query, value, $visible),
            QueryValue::Float(value) => bind_value($query, value, $visible),
            QueryValue::Double(value) => bind_value($query, value, $visible),
            QueryValue::Text(value) => bind_value($query, value, $visible),
            QueryValue::OwnedText(value) | QueryValue::Ulid(value) => {
                bind_value($query, value, $visible)
            }
            QueryValue::Enum(value) => bind_value($query, ($enum)(value), $visible),
            QueryValue::Bytes(value) => bind_value($query, value, $visible),
            QueryValue::Json(value) => bind_value($query, value.map(SqlJson), $visible),
            QueryValue::RawJson(value) => bind_value($query, SqlJson(value.0), $visible),
            QueryValue::Decimal(value) => bind_value($query, ($decimal)(value), $visible),
            QueryValue::Date(value) => bind_value($query, value, $visible),
            QueryValue::Time(value) => bind_value($query, value, $visible),
            QueryValue::DateTime(value) => bind_value($query, value, $visible),
            QueryValue::Timestamp(value) => bind_value($query, ($timestamp)(value), $visible),
            QueryValue::Uuid(value) => bind_value($query, ($uuid)(value), $visible),
            QueryValue::Vector(value) => ($vector)($query, value, $visible),
            QueryValue::Invalid(error) => bind_invalid($query, error),
        }
    };
}

pub(super) fn bind<'a>(query: Query<'a>, value: QueryValue<'_>, visible: bool) -> Query<'a> {
    match query.0 {
        QueryState::NativePostgres(_) => unreachable!("原生查询使用中立参数"),
        QueryState::Postgres(query) => match value {
            QueryValue::Text(value) => bind_value(query, value.map(PgInferred), visible),
            QueryValue::Ulid(value) | QueryValue::Enum(value) => {
                bind_value(query, value.map(PgInferred), visible)
            }
            QueryValue::Json(value) => bind_value(
                query,
                value.map(|value| PgInferred(SqlJson(value))),
                visible,
            ),
            QueryValue::RawJson(value) => bind_value(query, PgInferred(SqlJson(value.0)), visible),
            value => driver_value!(
                query,
                value,
                visible,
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
            visible,
            bind_value,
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
            visible,
            bind_signed,
            |value: Option<BigDecimal>| value
                .map(|value| Decimal::from_bigdecimal(value).to_string()),
            std::convert::identity,
            uuid_text,
            std::convert::identity,
            reject_sqlite_vector
        )
        .into(),
        failure @ QueryState::Failed(_) => Query(failure),
    }
}
