use std::{
    borrow::Cow,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use sqlx::{
    Column as _, Row as SqlxRow, TypeInfo as _, ValueRef as _,
    mysql::MySqlRow,
    postgres::{PgRow, PgTypeKind, PgValueFormat},
};
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};
use ulid::Ulid;
use uuid::Uuid;

use crate::{
    database::{
        Connection, CursorValueKind, DatabaseError, DatabaseResult, RawJson, Row, Value, value,
    },
    numeric::Decimal,
};

pub(in crate::database) enum DriverRow {
    Postgres(PgRow),
    NativePostgres(tokio_postgres::Row),
    MySql(MySqlRow),
    NativeMysql(mysql_async::Row),
}

macro_rules! driver_rows {
    ($($driver:ident($row:ty)),+ $(,)?) => {
        $(impl From<$row> for DriverRow {
            fn from(row: $row) -> Self {
                Self::$driver(row)
            }
        })+
    };
}

driver_rows!(
    Postgres(PgRow),
    MySql(MySqlRow),
    NativeMysql(mysql_async::Row),
);

/// 结果行的列名或从零开始的列序号。
#[derive(Debug)]
pub enum ColumnIndex<'a> {
    Position(usize),
    Name(Cow<'a, str>),
}

impl From<usize> for ColumnIndex<'_> {
    fn from(index: usize) -> Self {
        Self::Position(index)
    }
}

impl<'a> From<&'a str> for ColumnIndex<'a> {
    fn from(name: &'a str) -> Self {
        Self::Name(name.into())
    }
}

impl From<String> for ColumnIndex<'_> {
    fn from(name: String) -> Self {
        Self::Name(name.into())
    }
}

macro_rules! dispatch_row {
    ($source:expr, $row:ident => $operation:expr) => {
        match $source {
            DriverRow::Postgres($row) => $operation,
            DriverRow::NativePostgres($row) => $operation,
            DriverRow::MySql($row) => $operation,
            DriverRow::NativeMysql(_) => unreachable!("原生 MySQL 由调用方读取"),
        }
    };
}

impl DriverRow {
    pub(in crate::database) fn is_decimal(&self, index: usize) -> bool {
        match self {
            Self::Postgres(row) => row.columns()[index].type_info().name() == "NUMERIC",
            Self::NativePostgres(row) => {
                *row.columns()[index].type_() == tokio_postgres::types::Type::NUMERIC
            }
            Self::MySql(row) => row.columns()[index].type_info().name() == "DECIMAL",
            Self::NativeMysql(row) => matches!(
                crate::database::mysql_native::cursor_kind(&row.columns_ref()[index]),
                Some(CursorValueKind::Decimal)
            ),
        }
    }

    pub(in crate::database) fn len(&self) -> usize {
        if let Self::NativeMysql(row) = self {
            return row.len();
        }
        dispatch_row!(self, row => row.len())
    }

    pub(in crate::database) fn column_names(&self) -> Vec<&str> {
        if let Self::NativeMysql(row) = self {
            return row
                .columns_ref()
                .iter()
                .map(|column| std::str::from_utf8(column.name_ref()).unwrap_or_default())
                .collect();
        }
        dispatch_row!(self, row => row.columns().iter().map(|column| column.name()).collect())
    }

    pub(in crate::database) fn index_of(&self, name: &str) -> Option<usize> {
        if let Self::NativeMysql(row) = self {
            return row
                .columns_ref()
                .iter()
                .position(|column| column.name_ref() == name.as_bytes());
        }
        dispatch_row!(self, row => row.columns().iter().position(|column| column.name() == name))
    }

    pub(in crate::database) fn read(&self, index: usize) -> DatabaseResult<Value> {
        match self {
            Self::Postgres(row) => read_column(row, index, Value::Null, value::postgres_value),
            Self::NativePostgres(row) => {
                crate::database::postgres_native::decode(row, index, false)
            }
            Self::MySql(row) => read_column(row, index, Value::Null, value::mysql_value),
            Self::NativeMysql(row) => crate::database::mysql_native::decode(row, index, false),
        }
    }

    pub(in crate::database) fn read_text(&self, index: usize) -> DatabaseResult<Value> {
        match self {
            Self::Postgres(row) => read_column(row, index, Value::Null, |row, index, _| {
                let raw = row
                    .try_get_raw(index)
                    .map_err(DatabaseError::driver("decode"))?;
                let mut ty = row.columns()[index].type_info();
                while let PgTypeKind::Domain(base) = ty.kind() {
                    ty = base;
                }
                let bytes = raw
                    .as_bytes()
                    .map_err(|error| DatabaseError::driver("decode")(sqlx::Error::Decode(error)))?;
                value::postgres_text(
                    ty.oid().map(|oid| oid.0),
                    ty.name(),
                    matches!(ty.kind(), PgTypeKind::Enum(_)),
                    raw.format() == PgValueFormat::Binary,
                    bytes,
                )
                .map(Value::Text)
                .map_err(|error| DatabaseError::driver("decode")(sqlx::Error::Decode(error)))
            }),
            Self::NativePostgres(row) => crate::database::postgres_native::decode_text(row, index),
            _ => self.read(index),
        }
    }

    pub(in crate::database) fn read_json(&self, index: usize) -> DatabaseResult<Value> {
        use serde_json::value::RawValue;
        use sqlx::types::Json as SqlJson;

        match self {
            Self::Postgres(row) => {
                read_column(row, index, Value::Null, |row, index, kind| match kind {
                    "JSON" | "JSONB" => row
                        .try_get::<SqlJson<Box<RawValue>>, _>(index)
                        .map(|value| Value::RawJson(RawJson(value.0)))
                        .map_err(DatabaseError::driver("decode JSON query column")),
                    _ => value::postgres_value(row, index, kind),
                })
            }
            Self::NativePostgres(row) => crate::database::postgres_native::decode(row, index, true),
            Self::NativeMysql(row) => crate::database::mysql_native::decode(row, index, true),
            Self::MySql(row) => {
                read_column(row, index, Value::Null, |row, index, kind| match kind {
                    "JSON" => row
                        .try_get::<SqlJson<Box<RawValue>>, _>(index)
                        .map(|value| Value::RawJson(RawJson(value.0)))
                        .map_err(DatabaseError::driver("decode JSON query column")),
                    _ => value::mysql_value(row, index, kind),
                })
            }
        }
    }

    pub(in crate::database) fn materialize(&self) -> DatabaseResult<Vec<(String, Value)>> {
        self.column_names()
            .into_iter()
            .enumerate()
            .map(|(index, name)| {
                let value = self
                    .read(index)
                    .map_err(|source| DatabaseError::ColumnDecode {
                        column: name.to_owned(),
                        source: Box::new(source),
                    })?;
                Ok((name.to_owned(), value))
            })
            .collect()
    }

    pub(in crate::database) fn cursor_value(
        &self,
        name: &str,
        position: Option<usize>,
    ) -> DatabaseResult<(Value, Option<CursorValueKind>)> {
        match self {
            Self::Postgres(row) => read_cursor_column(row, name, position, |row, index, kind| {
                Ok((
                    value::postgres_value(row, index, kind)?,
                    CursorValueKind::postgres(kind),
                ))
            }),
            Self::NativePostgres(row) => {
                let index = match position {
                    Some(index) => index,
                    None => {
                        let mut matches = row
                            .columns()
                            .iter()
                            .enumerate()
                            .filter(|(_, column)| column.name() == name);
                        matches
                            .next()
                            .filter(|_| matches.next().is_none())
                            .map(|(index, _)| index)
                            .ok_or(crate::pagination::PaginationError::MissingCursorOrder)?
                    }
                };
                let column = row
                    .columns()
                    .get(index)
                    .ok_or(crate::pagination::PaginationError::MissingCursorOrder)?;
                Ok((
                    crate::database::postgres_native::decode(row, index, false)?,
                    CursorValueKind::postgres(&column.type_().name().to_ascii_uppercase()),
                ))
            }
            Self::MySql(row) => read_cursor_column(row, name, position, |row, index, kind| {
                Ok((
                    value::mysql_value(row, index, kind)?,
                    CursorValueKind::mysql(kind),
                ))
            }),
            Self::NativeMysql(row) => {
                let missing = || crate::pagination::PaginationError::MissingCursorOrder;
                let index = match position {
                    Some(index) => index,
                    None => {
                        let mut matches = row
                            .columns_ref()
                            .iter()
                            .enumerate()
                            .filter(|(_, column)| column.name_ref() == name.as_bytes());
                        matches
                            .next()
                            .filter(|_| matches.next().is_none())
                            .map(|(index, _)| index)
                            .ok_or_else(missing)?
                    }
                };
                let column = row.columns_ref().get(index).ok_or_else(missing)?;
                Ok((
                    crate::database::mysql_native::decode(row, index, false)?,
                    crate::database::mysql_native::cursor_kind(column),
                ))
            }
        }
    }
}

fn read_cursor_column<R: SqlxRow>(
    row: &R,
    name: &str,
    position: Option<usize>,
    decode: impl FnOnce(&R, usize, &str) -> DatabaseResult<(Value, Option<CursorValueKind>)>,
) -> DatabaseResult<(Value, Option<CursorValueKind>)>
where
    usize: sqlx::ColumnIndex<R>,
{
    // 驱动按名取值可能从同名投影中任选一列，游标需要唯一的列位置。
    let position = match position {
        Some(position) => position,
        None => {
            let mut matches = row.columns().iter().filter(|column| column.name() == name);
            matches
                .next()
                .filter(|_| matches.next().is_none())
                .ok_or(crate::pagination::PaginationError::MissingCursorOrder)?
                .ordinal()
        }
    };
    read_column(row, position, (Value::Null, None), decode)
}

fn read_column<R: SqlxRow, T>(
    row: &R,
    index: usize,
    null: T,
    decode: impl FnOnce(&R, usize, &str) -> DatabaseResult<T>,
) -> DatabaseResult<T>
where
    usize: sqlx::ColumnIndex<R>,
{
    let raw = row
        .try_get_raw(index)
        .map_err(DatabaseError::driver("read neutral query column"))?;
    if raw.is_null() {
        return Ok(null);
    }
    decode(row, index, raw.type_info().name())
}

/// 从驱动无关的列值解码 Rust 值。可空列通过 `Option<T>` 解码。
pub trait QueryDecode: Sized {
    /// 排序时，值是否可能为 SQL NULL。
    const NULLABLE: bool = false;

    #[doc(hidden)]
    const RAW_JSON: bool = false;

    #[doc(hidden)]
    const POSTGRES_TEXT: bool = false;

    #[doc(hidden)]
    const INTEGER: bool = false;

    fn decode_query_value(value: Value) -> DatabaseResult<Self>;

    #[doc(hidden)]
    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        Self::decode_query_value(value)
    }
}

/// 从 SQL 查询读取的行装配一个应用类型。
pub trait FromRow: Sized {
    fn from_row(row: &Row) -> DatabaseResult<Self>;

    #[doc(hidden)]
    fn __read_from(&mut self, _connection: &Connection) {}
}

impl<T: QueryDecode> FromRow for T {
    fn from_row(row: &Row) -> DatabaseResult<Self> {
        if row.len() != 1 {
            return Err(DatabaseError::InvalidScalar);
        }
        row.try_get(0usize)
    }
}

fn invalid<T>() -> DatabaseError {
    let message = format!("列值不能解码为 {}", std::any::type_name::<T>());
    DatabaseError::driver("decode neutral query column")(sqlx::Error::Decode(message.into()))
}

impl<T: QueryDecode> QueryDecode for Option<T> {
    const NULLABLE: bool = true;
    const RAW_JSON: bool = T::RAW_JSON;
    const POSTGRES_TEXT: bool = T::POSTGRES_TEXT;
    const INTEGER: bool = T::INTEGER;

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        if value == Value::Null {
            return Ok(None);
        }
        T::decode_query_value(value).map(Some)
    }

    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        if value == Value::Null {
            return Ok(None);
        }
        T::decode_sqlite_value(value).map(Some)
    }
}

impl QueryDecode for Value {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        Ok(value)
    }
}

macro_rules! decode_integers {
    ($($ty:ty),+ $(,)?) => {
        $(impl QueryDecode for $ty {
            const INTEGER: bool = true;

            fn decode_query_value(value: Value) -> DatabaseResult<Self> {
                let number = match value {
                    Value::Integer(number) => i128::from(number),
                    Value::Unsigned(number) => i128::from(number),
                    _ => return Err(invalid::<Self>()),
                };
                Self::try_from(number).map_err(|_| invalid::<Self>())
            }
        })+
    };
}

decode_integers!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl QueryDecode for bool {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Bool(boolean) => Ok(boolean),
            Value::Integer(number) => Ok(number != 0),
            Value::Unsigned(number) => Ok(number != 0),
            _ => Err(invalid::<Self>()),
        }
    }
}

impl QueryDecode for f64 {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Real(number) => Ok(number),
            _ => Err(invalid::<Self>()),
        }
    }
}

impl QueryDecode for f32 {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let number = f64::decode_query_value(value)?;
        let narrowed = number as Self;
        if number.is_finite() && !narrowed.is_finite() {
            return Err(invalid::<Self>());
        }
        Ok(narrowed)
    }
}

impl QueryDecode for String {
    const POSTGRES_TEXT: bool = true;

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Text(text) => Ok(text),
            _ => Err(invalid::<Self>()),
        }
    }
}

#[doc(hidden)]
pub fn __decode_enum<T: serde::de::DeserializeOwned>(value: Value) -> DatabaseResult<T> {
    let text = String::decode_query_value(value)?;
    serde_json::from_value(serde_json::Value::String(text)).map_err(|error| {
        DatabaseError::driver("decode enum query column")(sqlx::Error::Decode(error.into()))
    })
}

macro_rules! decode_text {
    ($($ty:ty),+ $(,)?) => {
        $(impl QueryDecode for $ty {
            fn decode_query_value(value: Value) -> DatabaseResult<Self> {
                String::decode_query_value(value)?
                    .parse()
                    .map_err(|_| invalid::<Self>())
            }
        })+
    };
}

decode_text!(Uuid, Ulid, IpAddr, Ipv4Addr, Ipv6Addr);
mod sqlite_temporal;

impl QueryDecode for jiff::civil::Date {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        String::decode_query_value(value)?
            .parse()
            .map_err(|_| invalid::<Self>())
    }

    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        sqlite_temporal::date(value).ok_or_else(invalid::<Self>)
    }
}

impl QueryDecode for jiff::civil::DateTime {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        String::decode_query_value(value)?
            .parse()
            .map_err(|_| invalid::<Self>())
    }

    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        sqlite_temporal::datetime(value).ok_or_else(invalid::<Self>)
    }
}

impl QueryDecode for jiff::civil::Time {
    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        sqlite_temporal::time(value).ok_or_else(invalid::<Self>)
    }

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        if let Ok(time) = text.parse() {
            return Ok(time);
        }
        // MySQL 系驱动可返回单数字小时，沿用托管查询的时间解析。
        let time = decode_time(&text).ok_or_else(invalid::<Self>)?;
        Self::new(
            time.hour() as i8,
            time.minute() as i8,
            time.second() as i8,
            time.nanosecond() as i32,
        )
        .map_err(|_| invalid::<Self>())
    }
}

impl QueryDecode for jiff::Timestamp {
    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        sqlite_temporal::timestamp(value).ok_or_else(invalid::<Self>)
    }

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        if let Ok(timestamp) = text.parse() {
            return Ok(timestamp);
        }
        let timestamp = decode_datetime(&text)
            .ok_or_else(invalid::<Self>)?
            .assume_utc();
        Self::new(timestamp.unix_timestamp(), timestamp.nanosecond() as i32)
            .map_err(|_| invalid::<Self>())
    }
}

impl QueryDecode for Vec<String> {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Json(serde_json::Value::Array(items)) => items
                .into_iter()
                .map(|item| match item {
                    serde_json::Value::String(text) => Ok(text),
                    _ => Err(invalid::<Self>()),
                })
                .collect(),
            _ => Err(invalid::<Self>()),
        }
    }
}

impl QueryDecode for Vec<u8> {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Bytes(bytes) => Ok(bytes),
            _ => Err(invalid::<Self>()),
        }
    }
}

impl QueryDecode for serde_json::Value {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Json(json) => Ok(json),
            Value::Text(text) => serde_json::from_str(&text).map_err(|_| invalid::<Self>()),
            _ => Err(invalid::<Self>()),
        }
    }
}

/// 将应用数据编码为 JSON 参数，或把 JSON 列解码到该类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Json<T>(pub T);

impl<T: serde::de::DeserializeOwned> QueryDecode for Json<T> {
    const RAW_JSON: bool = true;

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::RawJson(raw) => serde_json::from_str(raw.0.get()),
            Value::Text(text) => serde_json::from_str(&text),
            value => serde_json::from_value(serde_json::Value::decode_query_value(value)?),
        }
        .map(Self)
        .map_err(|error| {
            DatabaseError::driver("decode JSON query column")(sqlx::Error::Decode(error.into()))
        })
    }
}

impl QueryDecode for Decimal {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        match value {
            Value::Text(text) => text.parse().map_err(|_| invalid::<Self>()),
            Value::Integer(number) => Ok(number.into()),
            Value::Unsigned(number) => Ok(number.into()),
            Value::Real(number) if number.is_finite() => {
                number.to_string().parse().map_err(|_| invalid::<Self>())
            }
            _ => Err(invalid::<Self>()),
        }
    }

    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        match value {
            // SQLite 的数值亲和性和 SQL 算术会把带小数的值存为 REAL。
            Value::Real(number) if number.is_finite() => format!("{number:.14e}")
                .parse::<Self>()
                .map(|decimal| decimal.normalized())
                .map_err(|_| invalid::<Self>()),
            value => Self::decode_query_value(value),
        }
    }
}

impl QueryDecode for Date {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        Self::parse(
            &text,
            time::macros::format_description!("[year]-[month]-[day]"),
        )
        .map_err(|_| invalid::<Self>())
    }
}

impl QueryDecode for Time {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        decode_time(&text).ok_or_else(invalid::<Self>)
    }
}

fn decode_time(text: &str) -> Option<Time> {
    Time::parse(
        text,
        time::macros::format_description!("[hour padding:none]:[minute]:[second].[subsecond]"),
    )
    .or_else(|_| {
        Time::parse(
            text,
            time::macros::format_description!("[hour padding:none]:[minute]:[second]"),
        )
    })
    .ok()
}

impl QueryDecode for PrimitiveDateTime {
    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        let local = OffsetDateTime::decode_sqlite_value(value)?;
        Ok(Self::new(local.date(), local.time()))
    }

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        decode_datetime(&text).ok_or_else(invalid::<Self>)
    }
}

impl QueryDecode for OffsetDateTime {
    fn decode_sqlite_value(value: Value) -> DatabaseResult<Self> {
        if let Value::Integer(seconds) = value {
            return Self::from_unix_timestamp(seconds).map_err(|_| invalid::<Self>());
        }
        let text = String::decode_query_value(value)?;
        let (day, clock) = text.split_once(['T', ' ']).ok_or_else(invalid::<Self>)?;
        let date = Date::decode_query_value(day.into())?;
        let (clock, offset) = if let Some(index) = clock.find(['+', '-']) {
            let (clock, zone) = clock.split_at(index);
            let offset = UtcOffset::parse(
                zone,
                time::macros::format_description!("[offset_hour sign:mandatory]:[offset_minute]"),
            )
            .map_err(|_| invalid::<Self>())?;
            (clock, offset)
        } else {
            (clock.strip_suffix('Z').unwrap_or(clock), UtcOffset::UTC)
        };
        let time = decode_time(clock)
            .or_else(|| {
                Time::parse(clock, time::macros::format_description!("[hour]:[minute]")).ok()
            })
            .ok_or_else(invalid::<Self>)?;
        Ok(date.with_time(time).assume_offset(offset))
    }

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        if let Ok(timestamp) = Self::parse(&text, &time::format_description::well_known::Rfc3339) {
            return Ok(timestamp.to_offset(UtcOffset::UTC));
        }
        decode_datetime(&text)
            .map(PrimitiveDateTime::assume_utc)
            .ok_or_else(invalid::<Self>)
    }
}

fn decode_datetime(text: &str) -> Option<PrimitiveDateTime> {
    let (day, time) = text.split_once(['T', ' '])?;
    let day = Date::decode_query_value(day.into()).ok()?;
    let time = Time::decode_query_value(time.into()).ok()?;
    Some(PrimitiveDateTime::new(day, time))
}
