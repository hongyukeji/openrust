use std::{
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

use sqlx::{
    Column as _, ColumnIndex, Row, TypeInfo as _, ValueRef as _, mysql::MySqlRow, postgres::PgRow,
    sqlite::SqliteRow,
};
use time::{Date, OffsetDateTime, PrimitiveDateTime, Time, UtcOffset};
use ulid::Ulid;
use uuid::Uuid;

use crate::{
    database::{Connection, CursorValueKind, DatabaseError, DatabaseResult, Value, value},
    numeric::Decimal,
};

/// 由数据库驱动读取的结果行。在读取某列时才解码该列。
#[non_exhaustive]
pub enum AnyRow {
    Postgres(PgRow),
    MySql(MySqlRow),
    Sqlite(SqliteRow),
}

impl From<PgRow> for AnyRow {
    fn from(row: PgRow) -> Self {
        Self::Postgres(row)
    }
}

impl From<MySqlRow> for AnyRow {
    fn from(row: MySqlRow) -> Self {
        Self::MySql(row)
    }
}

impl From<SqliteRow> for AnyRow {
    fn from(row: SqliteRow) -> Self {
        Self::Sqlite(row)
    }
}

impl fmt::Debug for AnyRow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AnyRow")
            .field("columns", &self.len())
            .finish_non_exhaustive()
    }
}

/// 结果行的列名或从零开始的列序号。
pub enum QueryColumn<'a> {
    Index(usize),
    Name(&'a str),
}

impl From<usize> for QueryColumn<'_> {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

impl<'a> From<&'a str> for QueryColumn<'a> {
    fn from(name: &'a str) -> Self {
        Self::Name(name)
    }
}

impl AnyRow {
    pub fn len(&self) -> usize {
        match self {
            Self::Postgres(row) => row.len(),
            Self::MySql(row) => row.len(),
            Self::Sqlite(row) => row.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn try_get<'a, T: QueryDecode>(
        &self,
        column: impl Into<QueryColumn<'a>>,
    ) -> DatabaseResult<T> {
        let column = column.into();
        let value = match self {
            Self::Postgres(row) => read_value(row, column, value::postgres_value),
            Self::MySql(row) => read_value(row, column, value::mysql_value),
            Self::Sqlite(row) => read_value(row, column, value::sqlite_value),
        }?;
        T::decode_query_value(value)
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
            Self::MySql(row) => read_cursor_column(row, name, position, |row, index, kind| {
                Ok((
                    value::mysql_value(row, index, kind)?,
                    CursorValueKind::mysql(kind),
                ))
            }),
            Self::Sqlite(row) => read_cursor_column(row, name, position, |row, index, kind| {
                value::sqlite_value(row, index, kind).map(|value| (value, None))
            }),
        }
    }
}

fn read_cursor_column<R: Row>(
    row: &R,
    name: &str,
    position: Option<usize>,
    decode: impl FnOnce(&R, usize, &str) -> DatabaseResult<(Value, Option<CursorValueKind>)>,
) -> DatabaseResult<(Value, Option<CursorValueKind>)>
where
    usize: ColumnIndex<R>,
    for<'a> &'a str: ColumnIndex<R>,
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
    read_column(
        row,
        QueryColumn::Index(position),
        (Value::Null, None),
        decode,
    )
}

fn read_value<R: Row>(
    row: &R,
    column: QueryColumn<'_>,
    decode: impl FnOnce(&R, usize, &str) -> DatabaseResult<Value>,
) -> DatabaseResult<Value>
where
    usize: ColumnIndex<R>,
    for<'a> &'a str: ColumnIndex<R>,
{
    read_column(row, column, Value::Null, decode)
}

fn read_column<R: Row, T>(
    row: &R,
    column: QueryColumn<'_>,
    null: T,
    decode: impl FnOnce(&R, usize, &str) -> DatabaseResult<T>,
) -> DatabaseResult<T>
where
    usize: ColumnIndex<R>,
    for<'a> &'a str: ColumnIndex<R>,
{
    let index = match column {
        QueryColumn::Index(index) => index.index(row),
        QueryColumn::Name(name) => name.index(row),
    }
    .map_err(DatabaseError::driver("resolve neutral query column"))?;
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

    fn decode_query_value(value: Value) -> DatabaseResult<Self>;
}

/// 从 SQL 查询读取的行装配一个应用类型。
pub trait FromRow: Sized {
    fn from_row(row: &AnyRow) -> DatabaseResult<Self>;

    #[doc(hidden)]
    fn __read_from(&mut self, _connection: &Connection) {}
}

impl<T: QueryDecode> FromRow for T {
    fn from_row(row: &AnyRow) -> DatabaseResult<Self> {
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

    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        if value == Value::Null {
            return Ok(None);
        }
        T::decode_query_value(value).map(Some)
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
decode_text!(jiff::civil::Date, jiff::civil::DateTime, jiff::civil::Time);

impl QueryDecode for jiff::Timestamp {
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
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let json = serde_json::Value::decode_query_value(value)?;
        serde_json::from_value(json).map(Self).map_err(|error| {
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
            // SQLite 的十进制列会把带小数的值存为 REAL。
            Value::Real(number) if number.is_finite() => {
                number.to_string().parse().map_err(|_| invalid::<Self>())
            }
            _ => Err(invalid::<Self>()),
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
        Self::parse(
            &text,
            time::macros::format_description!("[hour]:[minute]:[second].[subsecond]"),
        )
        .or_else(|_| {
            Self::parse(
                &text,
                time::macros::format_description!("[hour]:[minute]:[second]"),
            )
        })
        .map_err(|_| invalid::<Self>())
    }
}

impl QueryDecode for PrimitiveDateTime {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        let text = String::decode_query_value(value)?;
        decode_datetime(&text).ok_or_else(invalid::<Self>)
    }
}

impl QueryDecode for OffsetDateTime {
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
