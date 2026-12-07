use std::fmt;

use sqlx::{
    Column as _, Row as _, TypeInfo as _, ValueRef as _,
    mysql::MySqlRow,
    postgres::PgRow,
    postgres::{PgValueFormat, PgValueRef},
    sqlite::SqliteRow,
};

use super::{DatabaseError, DatabaseResult};
use crate::support::{ArrayKey, php_integer_cast};

/// An SQL parameter or result value. Exact decimals are represented as text.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Value {
    Null,
    Bool(bool),
    Integer(i64),
    Unsigned(u64),
    Real(f64),
    Text(String),
    Bytes(Vec<u8>),
    Json(serde_json::Value),
}

pub(super) fn enum_text(value: impl serde::Serialize) -> Result<String, sqlx::error::BoxDynError> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(text) => Ok(text),
        _ => Err("Enum 需要序列化为字符串，其他表示请使用 database::Json".into()),
    }
}

#[doc(hidden)]
pub fn __enum_value(value: impl serde::Serialize) -> DatabaseResult<Value> {
    enum_text(value).map(Value::Text).map_err(|error| {
        DatabaseError::driver("encode enum query value")(sqlx::Error::Encode(error))
    })
}

/// 为派生转换保留依赖借用生命周期的约束，允许无 `Value` 转换的内层类型继续派生 `Newtype`。
#[doc(hidden)]
pub trait __NewtypeValue {
    fn __into_value(self) -> Value;
}

impl<T: Into<Value>> __NewtypeValue for (&(), T) {
    fn __into_value(self) -> Value {
        self.1.into()
    }
}

impl<T: Clone + Into<Value>> __NewtypeValue for (&T,) {
    fn __into_value(self) -> Value {
        self.0.clone().into()
    }
}

pub(super) fn pluck_array_key(value: Value) -> DatabaseResult<ArrayKey> {
    match value {
        Value::Integer(value) => Ok(value.into()),
        Value::Unsigned(value) => Ok(value.to_string().into()),
        Value::Real(value) if value.is_finite() => {
            Ok(php_integer_cast(&serde_json::Value::from(value)).into())
        }
        Value::Bool(value) => Ok(value.into()),
        Value::Text(value) => Ok(value.into()),
        Value::Null => Ok("".into()),
        Value::Bytes(value) => String::from_utf8(value)
            .map(Into::into)
            .map_err(|_| DatabaseError::InvalidQuery("列值集合的键必须是有效 UTF-8")),
        _ => Err(DatabaseError::InvalidQuery("列值集合须使用标量作为键")),
    }
}

impl From<&str> for Value {
    fn from(value: &str) -> Self {
        Self::Text(value.to_owned())
    }
}
impl From<String> for Value {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}
impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::Integer(value)
    }
}
impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<&i64> for Value {
    fn from(value: &i64) -> Self {
        Self::from(*value)
    }
}

impl From<&bool> for Value {
    fn from(value: &bool) -> Self {
        Self::from(*value)
    }
}

impl From<&String> for Value {
    fn from(value: &String) -> Self {
        Self::from(value.as_str())
    }
}

impl From<&Value> for Value {
    fn from(value: &Value) -> Self {
        value.clone()
    }
}

impl<T: TryInto<Value, Error: Into<DatabaseError>>> TryFrom<Option<T>> for Value {
    type Error = DatabaseError;

    fn try_from(value: Option<T>) -> DatabaseResult<Self> {
        value.map_or(Ok(Self::Null), |value| value.try_into().map_err(Into::into))
    }
}

impl<'a, T> TryFrom<&'a Option<T>> for Value
where
    &'a T: TryInto<Value, Error: Into<DatabaseError>>,
{
    type Error = DatabaseError;

    fn try_from(value: &'a Option<T>) -> DatabaseResult<Self> {
        value
            .as_ref()
            .map_or(Ok(Self::Null), |value| value.try_into().map_err(Into::into))
    }
}

impl From<uuid::Uuid> for Value {
    fn from(value: uuid::Uuid) -> Self {
        Self::from(&value)
    }
}

impl From<&uuid::Uuid> for Value {
    fn from(value: &uuid::Uuid) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<ulid::Ulid> for Value {
    fn from(value: ulid::Ulid) -> Self {
        Self::from(&value)
    }
}

impl From<&ulid::Ulid> for Value {
    fn from(value: &ulid::Ulid) -> Self {
        Self::Text(value.to_string())
    }
}

macro_rules! integer_values {
    ($kind:ident, $storage:ty; $($integer:ty),+ $(,)?) => {
        $(
            impl From<$integer> for Value {
                fn from(value: $integer) -> Self {
                    Self::$kind(<$storage>::from(value))
                }
            }

            impl From<&$integer> for Value {
                fn from(value: &$integer) -> Self {
                    Self::from(*value)
                }
            }
        )+
    };
}

integer_values!(Integer, i64; i8, i16, i32);
integer_values!(Unsigned, u64; u8, u16, u32, u64);

/// 以文本保存的原生 SQL 类型，用于保留游标的排序键类型。
#[derive(Clone, Copy, Debug)]
pub(crate) enum CursorValueKind {
    Date,
    Time,
    DateTime,
    Timestamp,
    Decimal,
    Uuid,
    Ulid,
}

impl CursorValueKind {
    pub(super) fn postgres(kind: &str) -> Option<Self> {
        match kind {
            "TIMESTAMP" => Some(Self::DateTime),
            "TIMESTAMPTZ" => Some(Self::Timestamp),
            "NUMERIC" => Some(Self::Decimal),
            "UUID" => Some(Self::Uuid),
            kind => Self::calendar(kind),
        }
    }

    pub(super) fn mysql(kind: &str) -> Option<Self> {
        match kind {
            "DATETIME" => Some(Self::DateTime),
            "TIMESTAMP" => Some(Self::Timestamp),
            "DECIMAL" => Some(Self::Decimal),
            kind => Self::calendar(kind),
        }
    }

    fn calendar(kind: &str) -> Option<Self> {
        match kind {
            "DATE" => Some(Self::Date),
            "TIME" => Some(Self::Time),
            _ => None,
        }
    }
}

/// Ordered columns from a query. Repeated column names are preserved.
#[derive(Clone)]
pub struct Row(
    Vec<(String, Value)>,
    Option<Box<[(usize, CursorValueKind)]>>,
);

impl fmt::Debug for Row {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_tuple("Row").field(&self.0).finish()
    }
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Row {
    pub(super) fn from_columns(columns: Vec<(String, Value)>) -> Self {
        Self(columns, None)
    }

    pub(crate) fn into_columns(self) -> Vec<(String, Value)> {
        self.0
    }

    pub(super) fn remove_last_column(&mut self) {
        self.0.pop();
    }

    pub fn columns(&self) -> &[(String, Value)] {
        &self.0
    }
    pub fn get(&self, column: &str) -> Option<&Value> {
        self.0
            .iter()
            .find(|(name, _)| name == column)
            .map(|(_, value)| value)
    }
    pub fn get_at(&self, index: usize) -> Option<&Value> {
        self.0.get(index).map(|(_, value)| value)
    }
    pub(in crate::database) fn cursor_kind(&self, column: &str) -> Option<CursorValueKind> {
        let kinds = self.1.as_deref()?;
        let index = self.0.iter().position(|(name, _)| name == column)?;
        kinds
            .iter()
            .find_map(|(ordinal, kind)| (*ordinal == index).then_some(*kind))
    }
    pub(super) fn scalar(mut self) -> DatabaseResult<Value> {
        if self.0.len() != 1 {
            return Err(DatabaseError::InvalidScalar);
        }
        Ok(self.0.pop().expect("checked column count").1)
    }
}

macro_rules! decode_row {
    ($function:ident, $row:ty, $decode:expr, $kind:expr) => {
        pub(super) fn $function(row: $row) -> DatabaseResult<Row> {
            let mut values = Vec::with_capacity(row.len());
            let mut cursor_kinds = Vec::new();
            for (index, column) in row.columns().iter().enumerate() {
                let raw = row
                    .try_get_raw(index)
                    .map_err(DatabaseError::driver("decode"))?;
                let value = if raw.is_null() {
                    Value::Null
                } else {
                    let kind = raw.type_info();
                    let value = $decode(&row, index, kind.name())?;
                    if let Some(cursor_kind) = ($kind)(kind.name()) {
                        cursor_kinds.push((index, cursor_kind));
                    }
                    value
                };
                values.push((column.name().to_owned(), value));
            }
            Ok(Row(
                values,
                (!cursor_kinds.is_empty()).then(|| cursor_kinds.into_boxed_slice()),
            ))
        }
    };
}

decode_row!(sqlite, SqliteRow, sqlite_value, |_: &str| None);
decode_row!(mysql, MySqlRow, mysql_value, CursorValueKind::mysql);
decode_row!(postgres, PgRow, postgres_value, CursorValueKind::postgres);

pub(super) fn postgres_value(row: &PgRow, index: usize, kind: &str) -> DatabaseResult<Value> {
    if kind == "vector" {
        let raw = row
            .try_get_raw(index)
            .map_err(DatabaseError::driver("decode"))?;
        return postgres_vector(raw)
            .map(Value::Text)
            .map_err(|error| DatabaseError::driver("decode")(sqlx::Error::Decode(error)));
    }
    let value = match kind {
        "BOOL" => row.try_get::<bool, _>(index).map(Value::Bool),
        "INT2" => row
            .try_get::<i16, _>(index)
            .map(|value| Value::Integer(i64::from(value))),
        "INT4" => row
            .try_get::<i32, _>(index)
            .map(|value| Value::Integer(i64::from(value))),
        "INT8" => row.try_get::<i64, _>(index).map(Value::Integer),
        "NUMERIC" => row
            .try_get::<bigdecimal::BigDecimal, _>(index)
            .map(|value| Value::Text(value.to_string())),
        "FLOAT4" => row
            .try_get::<f32, _>(index)
            .map(|value| Value::Real(f64::from(value))),
        "FLOAT8" => row.try_get::<f64, _>(index).map(Value::Real),
        "BYTEA" => row.try_get::<Vec<u8>, _>(index).map(Value::Bytes),
        "UUID" => row
            .try_get::<uuid::Uuid, _>(index)
            .map(|uuid| Value::Text(uuid.to_string())),
        "TSVECTOR" | "tsvector" => row.try_get_unchecked::<Vec<u8>, _>(index).map(Value::Bytes),
        "JSON" | "JSONB" => row
            .try_get::<sqlx::types::Json<serde_json::Value>, _>(index)
            .map(|value| Value::Json(value.0)),
        "TIMESTAMP" => row
            .try_get::<time::PrimitiveDateTime, _>(index)
            .map(|value| Value::Text(timestamp_text(value))),
        "TIMESTAMPTZ" => row.try_get::<time::OffsetDateTime, _>(index).map(|value| {
            Value::Text(format!(
                "{}T{}+00:00",
                value.date(),
                time_text(value.time())
            ))
        }),
        "DATE" => row
            .try_get::<time::Date, _>(index)
            .map(|value| Value::Text(value.to_string())),
        "TIME" => row
            .try_get::<time::Time, _>(index)
            .map(|value| Value::Text(time_text(value))),
        _ if row
            .try_get_raw(index)
            .is_ok_and(|raw| raw.format() == PgValueFormat::Text) =>
        {
            // Simple queries do not perform a separate lookup for extension and custom types.
            row.try_get_unchecked::<String, _>(index).map(Value::Text)
        }
        _ => row.try_get::<String, _>(index).map(Value::Text),
    };
    value.map_err(DatabaseError::driver("decode"))
}

fn postgres_vector(raw: PgValueRef<'_>) -> Result<String, sqlx::error::BoxDynError> {
    if raw.format() == PgValueFormat::Text {
        return Ok(raw.as_str()?.to_owned());
    }
    // pgvector sends a big-endian dimension and reserved field, then float32 values.
    let (header, body) = raw
        .as_bytes()?
        .split_at_checked(4)
        .ok_or("missing vector header")?;
    let dimensions = usize::from(u16::from_be_bytes([header[0], header[1]]));
    if header[2..] != [0, 0] || dimensions == 0 || body.len() != dimensions * 4 {
        return Err("invalid vector payload".into());
    }
    let values = body
        .as_chunks::<4>()
        .0
        .iter()
        .map(|bytes| f32::from_be_bytes(*bytes))
        .collect::<Vec<_>>();
    Ok(serde_json::to_string(&values)?)
}

pub(super) fn sqlite_value(row: &SqliteRow, index: usize, kind: &str) -> DatabaseResult<Value> {
    let value = match kind {
        "INTEGER" => row.try_get_unchecked::<i64, _>(index).map(Value::Integer),
        "BOOLEAN" => row.try_get_unchecked::<bool, _>(index).map(Value::Bool),
        "REAL" => row.try_get_unchecked::<f64, _>(index).map(Value::Real),
        "TEXT" => row.try_get_unchecked::<Vec<u8>, _>(index).map(|bytes| {
            String::from_utf8(bytes)
                .map(Value::Text)
                .unwrap_or_else(|error| Value::Bytes(error.into_bytes()))
        }),
        "DATE" | "TIME" | "DATETIME" => row.try_get_unchecked::<String, _>(index).map(Value::Text),
        "BLOB" => row.try_get_unchecked::<Vec<u8>, _>(index).map(Value::Bytes),
        _ => return Err(DatabaseError::UnsupportedColumnType(kind.to_owned())),
    };
    value.map_err(DatabaseError::driver("decode"))
}

pub(super) fn mysql_value(row: &MySqlRow, index: usize, kind: &str) -> DatabaseResult<Value> {
    let value = match kind {
        "BOOLEAN" => row.try_get_unchecked::<bool, _>(index).map(Value::Bool),
        "TINYINT" | "SMALLINT" | "MEDIUMINT" | "INT" | "BIGINT" => {
            row.try_get_unchecked::<i64, _>(index).map(Value::Integer)
        }
        "TINYINT UNSIGNED" | "SMALLINT UNSIGNED" | "MEDIUMINT UNSIGNED" | "INT UNSIGNED"
        | "BIGINT UNSIGNED" | "BIT" | "YEAR" => {
            row.try_get_unchecked::<u64, _>(index).map(Value::Unsigned)
        }
        "FLOAT" => row
            .try_get_unchecked::<f32, _>(index)
            .map(|value| Value::Real(f64::from(value))),
        "DOUBLE" => row.try_get_unchecked::<f64, _>(index).map(Value::Real),
        "DECIMAL" | "CHAR" | "VARCHAR" | "TINYTEXT" | "TEXT" | "MEDIUMTEXT" | "LONGTEXT"
        | "ENUM" | "SET" => row.try_get_unchecked::<String, _>(index).map(Value::Text),
        "BINARY" | "VARBINARY" | "TINYBLOB" | "BLOB" | "MEDIUMBLOB" | "LONGBLOB" | "GEOMETRY" => {
            // MySQL 的 JSON_UNQUOTE 投影带 BINARY 标志，排序规则仍可指明文本。
            if <String as sqlx::Type<sqlx::MySql>>::compatible(row.columns()[index].type_info()) {
                row.try_get_unchecked::<String, _>(index).map(Value::Text)
            } else {
                row.try_get_unchecked::<Vec<u8>, _>(index).map(Value::Bytes)
            }
        }
        "JSON" => row
            .try_get_unchecked::<sqlx::types::Json<serde_json::Value>, _>(index)
            .map(|value| Value::Json(value.0)),
        "DATE" => row
            .try_get_unchecked::<time::Date, _>(index)
            .map(|value| Value::Text(value.to_string())),
        "DATETIME" | "TIMESTAMP" => row
            .try_get_unchecked::<time::PrimitiveDateTime, _>(index)
            .map(|value| Value::Text(timestamp_text(value))),
        "TIME" => row
            .try_get_unchecked::<sqlx::mysql::types::MySqlTime, _>(index)
            .map(|value| Value::Text(value.to_string())),
        _ => return Err(DatabaseError::UnsupportedColumnType(kind.to_owned())),
    };
    value.map_err(DatabaseError::driver("decode"))
}

// Keep SQL result text stable across native driver representations.
pub(super) fn timestamp_text(value: time::PrimitiveDateTime) -> String {
    format!("{} {}", value.date(), time_text(value.time()))
}

pub(super) fn time_text(value: time::Time) -> String {
    let mut text = format!(
        "{:02}:{:02}:{:02}",
        value.hour(),
        value.minute(),
        value.second()
    );
    let nanos = value.nanosecond();
    if nanos != 0 {
        use std::fmt::Write as _;
        if nanos.is_multiple_of(1_000_000) {
            write!(text, ".{:03}", nanos / 1_000_000).expect("write to string");
        } else if nanos.is_multiple_of(1_000) {
            write!(text, ".{:06}", nanos / 1_000).expect("write to string");
        } else {
            write!(text, ".{nanos:09}").expect("write to string");
        }
    }
    text
}
