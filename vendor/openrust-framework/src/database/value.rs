use std::{
    fmt,
    sync::{Arc, OnceLock},
};

use sqlx::{
    Column as _, Row as _, TypeInfo as _, ValueRef as _,
    mysql::MySqlRow,
    postgres::{PgRow, PgTypeKind, PgValueFormat, PgValueRef},
    sqlite::SqliteRow,
};

use super::{
    ColumnIndex, DatabaseError, DatabaseResult, QueryDecode, typed_query::template::DriverRow,
};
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
    #[doc(hidden)]
    RawJson(RawJson),
    #[doc(hidden)]
    InvalidJson(JsonEncodingError),
}

impl Value {
    /// 显式编码为 JSON 参数，序列化错误在执行查询时返回。
    pub fn json(value: impl serde::Serialize) -> Self {
        match RawJson::encode(value) {
            Ok(raw) => Self::RawJson(raw),
            Err(error) => Self::InvalidJson(error),
        }
    }
}

/// 已验证且保留数字原文的 JSON 参数或列值。
#[doc(hidden)]
#[derive(Clone, Debug)]
pub struct RawJson(pub(crate) Box<serde_json::value::RawValue>);

impl RawJson {
    pub(super) fn encode(value: impl serde::Serialize) -> Result<Self, JsonEncodingError> {
        serde_json::value::to_raw_value(&value)
            .map(Self)
            .map_err(|error| JsonEncodingError(Arc::new(error)))
    }
}

#[doc(hidden)]
#[derive(Clone)]
pub struct JsonEncodingError(Arc<serde_json::Error>);

impl fmt::Debug for JsonEncodingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON 参数序列化失败")
    }
}

impl fmt::Display for JsonEncodingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, f)
    }
}

impl std::error::Error for JsonEncodingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

impl PartialEq for JsonEncodingError {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl PartialEq for RawJson {
    fn eq(&self, other: &Self) -> bool {
        self.0.get() == other.0.get()
    }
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
pub struct Row(RowStorage, bool);

#[derive(Clone)]
enum RowStorage {
    Materialized(
        Vec<(String, Value)>,
        Option<Box<[(usize, CursorValueKind)]>>,
    ),
    Driver(Arc<LazyRow>),
}

type Columns = Vec<(String, Value)>;

struct LazyRow {
    driver: DriverRow,
    columns: OnceLock<Result<Columns, Arc<DatabaseError>>>,
    values: OnceLock<Box<[OnceLock<Option<Value>>]>>,
}

impl fmt::Debug for Row {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0 {
            RowStorage::Materialized(columns, _) => {
                formatter.debug_tuple("Row").field(columns).finish()
            }
            RowStorage::Driver(row) => formatter
                .debug_struct("Row")
                .field("columns", &row.driver.len())
                .finish_non_exhaustive(),
        }
    }
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        if let (RowStorage::Driver(left), RowStorage::Driver(right)) = (&self.0, &other.0)
            && Arc::ptr_eq(left, right)
        {
            return true;
        }
        matches!((self.columns(), other.columns()), (Ok(left), Ok(right)) if left == right)
    }
}

impl Row {
    pub(super) fn from_columns(columns: Vec<(String, Value)>) -> Self {
        Self(RowStorage::Materialized(columns, None), false)
    }

    pub(super) fn from_sqlite_columns(columns: Vec<(String, Value)>) -> Self {
        Self(RowStorage::Materialized(columns, None), true)
    }

    pub(super) fn from_driver(driver: impl Into<DriverRow>) -> Self {
        let driver = driver.into();
        let sqlite = matches!(&driver, DriverRow::Sqlite(_));
        Self(
            RowStorage::Driver(Arc::new(LazyRow {
                driver,
                columns: OnceLock::new(),
                values: OnceLock::new(),
            })),
            sqlite,
        )
    }

    pub(super) fn driver(&self) -> Option<&DriverRow> {
        match &self.0 {
            RowStorage::Driver(row) => Some(&row.driver),
            RowStorage::Materialized(..) => None,
        }
    }

    pub fn len(&self) -> usize {
        match &self.0 {
            RowStorage::Materialized(columns, _) => columns.len(),
            RowStorage::Driver(row) => row.driver.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn column_names(&self) -> Vec<&str> {
        match &self.0 {
            RowStorage::Materialized(columns, _) => {
                columns.iter().map(|(name, _)| name.as_str()).collect()
            }
            RowStorage::Driver(row) => row.driver.column_names(),
        }
    }

    pub fn try_get<'a, T: QueryDecode>(
        &self,
        column: impl Into<ColumnIndex<'a>>,
    ) -> DatabaseResult<T> {
        let column = column.into();
        let index = match &column {
            ColumnIndex::Position(index) => (*index < self.len()).then_some(*index),
            ColumnIndex::Name(name) => match &self.0 {
                RowStorage::Materialized(columns, _) => {
                    columns.iter().position(|(key, _)| key == name.as_ref())
                }
                RowStorage::Driver(row) => row.driver.index_of(name),
            },
        };
        let value = match (&self.0, index) {
            (RowStorage::Driver(row), Some(index)) if T::POSTGRES_TEXT => {
                row.driver.read_text(index)
            }
            (RowStorage::Driver(row), Some(index)) if T::RAW_JSON => row.driver.read_json(index),
            (RowStorage::Driver(row), Some(index)) => row.driver.read(index),
            (RowStorage::Materialized(columns, _), Some(index)) => Ok(columns[index].1.clone()),
            (_, None) => Err(DatabaseError::InvalidQuery("查询结果缺少指定列")),
        };
        value
            .and_then(|value| {
                // SUM 等聚合可返回精确小数；不能把普通文本列也当作整数。
                if T::INTEGER
                    && let Value::Text(text) = &value
                    && index.is_some_and(|index| self.is_decimal(index))
                {
                    return text
                        .parse::<crate::numeric::Decimal>()
                        .ok()
                        .filter(|number| number.is_integer())
                        .and_then(|number| number.to_i64())
                        .map(Value::Integer)
                        .ok_or(DatabaseError::InvalidQuery("精确小数不是 i64 范围内的整数"));
                }
                Ok(value)
            })
            .and_then(if self.1 {
                T::decode_sqlite_value
            } else {
                T::decode_query_value
            })
            .map_err(|source| DatabaseError::ColumnDecode {
                column: match column {
                    ColumnIndex::Position(index) => index.to_string(),
                    ColumnIndex::Name(name) => name.into_owned(),
                },
                source: Box::new(source),
            })
    }

    fn is_decimal(&self, index: usize) -> bool {
        match &self.0 {
            RowStorage::Driver(row) => row.driver.is_decimal(index),
            RowStorage::Materialized(_, kinds) => kinds.as_ref().is_some_and(|kinds| {
                kinds
                    .iter()
                    .any(|(i, kind)| *i == index && matches!(kind, CursorValueKind::Decimal))
            }),
        }
    }

    pub(in crate::database) fn cursor_value(
        &self,
        name: &str,
        position: Option<usize>,
    ) -> DatabaseResult<(Value, Option<CursorValueKind>)> {
        if let Some(row) = self.driver() {
            return row.cursor_value(name, position);
        }
        let value = match position {
            Some(index) => self.try_get(index)?,
            None => self.try_get(name)?,
        };
        Ok((value, self.cursor_kind(name)))
    }

    pub(crate) fn into_columns(self) -> DatabaseResult<Columns> {
        match self.0 {
            RowStorage::Materialized(columns, _) => Ok(columns),
            RowStorage::Driver(row) => match Arc::try_unwrap(row) {
                Ok(row) => match row.columns.into_inner() {
                    Some(columns) => columns.map_err(DatabaseError::RowDecode),
                    None => row.driver.materialize(),
                },
                Err(row) => row.columns().cloned(),
            },
        }
    }

    pub(super) fn remove_last_column(&mut self) -> DatabaseResult<()> {
        if let RowStorage::Driver(row) = &self.0 {
            self.0 = RowStorage::Materialized(row.columns()?.clone(), None);
        }
        if let RowStorage::Materialized(columns, _) = &mut self.0 {
            columns.pop();
        }
        Ok(())
    }

    /// 按原始顺序读取整行。任一列解码失败时返回错误。
    pub fn columns(&self) -> DatabaseResult<&[(String, Value)]> {
        match &self.0 {
            RowStorage::Materialized(columns, _) => Ok(columns),
            RowStorage::Driver(row) => row.columns().map(Vec::as_slice),
        }
    }

    pub fn get(&self, column: &str) -> Option<&Value> {
        match &self.0 {
            RowStorage::Materialized(columns, _) => columns
                .iter()
                .find(|(name, _)| name == column)
                .map(|(_, value)| value),
            RowStorage::Driver(row) => self.get_at(row.driver.index_of(column)?),
        }
    }
    pub fn get_at(&self, index: usize) -> Option<&Value> {
        match &self.0 {
            RowStorage::Materialized(columns, _) => columns.get(index).map(|(_, value)| value),
            RowStorage::Driver(row) => {
                let values = row
                    .values
                    .get_or_init(|| (0..row.driver.len()).map(|_| OnceLock::new()).collect());
                values
                    .get(index)?
                    .get_or_init(|| row.driver.read(index).ok())
                    .as_ref()
            }
        }
    }
    pub(in crate::database) fn cursor_kind(&self, column: &str) -> Option<CursorValueKind> {
        let RowStorage::Materialized(columns, Some(kinds)) = &self.0 else {
            return self.driver()?.cursor_value(column, None).ok()?.1;
        };
        let index = columns.iter().position(|(name, _)| name == column)?;
        kinds
            .iter()
            .find_map(|(ordinal, kind)| (*ordinal == index).then_some(*kind))
    }
    pub(super) fn scalar(self) -> DatabaseResult<Value> {
        if self.len() != 1 {
            return Err(DatabaseError::InvalidScalar);
        }
        self.try_get(0usize)
    }
}

impl LazyRow {
    fn columns(&self) -> DatabaseResult<&Columns> {
        self.columns
            .get_or_init(|| self.driver.materialize().map_err(Arc::new))
            .as_ref()
            .map_err(|error| DatabaseError::RowDecode(Arc::clone(error)))
    }
}

macro_rules! decode_row {
    ($function:ident, $row:ty, $decode:expr, $kind:expr, $sqlite:literal) => {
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
                RowStorage::Materialized(
                    values,
                    (!cursor_kinds.is_empty()).then(|| cursor_kinds.into_boxed_slice()),
                ),
                $sqlite,
            ))
        }
    };
}

decode_row!(sqlite, SqliteRow, sqlite_value, |_: &str| None, true);
decode_row!(mysql, MySqlRow, mysql_value, CursorValueKind::mysql, false);
decode_row!(
    postgres,
    PgRow,
    postgres_value,
    CursorValueKind::postgres,
    false
);

pub(super) fn postgres_text(
    oid: Option<u32>,
    name: &str,
    is_enum: bool,
    binary: bool,
    bytes: &[u8],
) -> Result<String, sqlx::error::BoxDynError> {
    use tokio_postgres::types::Type;

    let ty = oid.and_then(Type::from_oid);
    let text = matches!(
        ty,
        Some(
            Type::TEXT
                | Type::VARCHAR
                | Type::BPCHAR
                | Type::CHAR
                | Type::NAME
                | Type::JSON
                | Type::JSONB
                | Type::XML
                | Type::UNKNOWN
                | Type::CSTRING
                | Type::REFCURSOR
                | Type::PG_NODE_TREE
        )
    );
    if !text && !is_enum && name != "citext" {
        return Err(format!("Rust 类型 String 无法读取 PostgreSQL 类型 {name}").into());
    }
    let bytes = if binary && ty == Some(Type::JSONB) {
        bytes
            .strip_prefix(&[1])
            .ok_or("不支持的 PostgreSQL JSONB 版本")?
    } else {
        bytes
    };
    Ok(std::str::from_utf8(bytes)?.to_owned())
}

// PostgreSQL 二进制日期以 2000 年为纪元，时间戳和时间的单位是微秒。
pub(super) fn postgres_temporal(
    kind: &str,
    raw: &[u8],
) -> Result<String, sqlx::error::BoxDynError> {
    let epoch = time::Date::from_calendar_date(2000, time::Month::January, 1)?;
    let invalid = "PostgreSQL 时间值超出支持的有限范围";
    if kind == "DATE" {
        let days = i32::from_be_bytes(raw.try_into()?);
        let date = epoch
            .checked_add(time::Duration::days(i64::from(days)))
            .ok_or(invalid)?;
        return Ok(date.to_string());
    }
    let micros = i64::from_be_bytes(raw.try_into()?);
    if kind == "TIME" {
        if !(0..86_400_000_000).contains(&micros) {
            return Err(invalid.into());
        }
        return Ok(time_text(
            time::Time::MIDNIGHT + time::Duration::microseconds(micros),
        ));
    }
    let stamp = epoch
        .midnight()
        .checked_add(time::Duration::microseconds(micros))
        .ok_or(invalid)?;
    match kind {
        "TIMESTAMP" => Ok(timestamp_text(stamp)),
        "TIMESTAMPTZ" => Ok(format!(
            "{}T{}+00:00",
            stamp.date(),
            time_text(stamp.time())
        )),
        _ => Err("无法识别 PostgreSQL 时间类型".into()),
    }
}

pub(super) fn postgres_value(row: &PgRow, index: usize, kind: &str) -> DatabaseResult<Value> {
    if matches!(kind, "DATE" | "TIME" | "TIMESTAMP" | "TIMESTAMPTZ") {
        let raw = row
            .try_get_raw(index)
            .map_err(DatabaseError::driver("decode"))?;
        if raw.format() == PgValueFormat::Binary {
            return raw
                .as_bytes()
                .and_then(|bytes| postgres_temporal(kind, bytes))
                .map(Value::Text)
                .map_err(|error| DatabaseError::driver("decode")(sqlx::Error::Decode(error)));
        }
    }
    if kind == "vector" {
        let raw = row
            .try_get_raw(index)
            .map_err(DatabaseError::driver("decode"))?;
        return postgres_vector(raw)
            .map(Value::Text)
            .map_err(|error| DatabaseError::driver("decode")(sqlx::Error::Decode(error)));
    }
    let value = match kind {
        "TEXT[]" | "VARCHAR[]" => row
            .try_get::<Vec<Option<String>>, _>(index)
            .map(|items| Value::Json(items.into())),
        "BOOL" => row.try_get::<bool, _>(index).map(Value::Bool),
        "INT2" => row
            .try_get::<i16, _>(index)
            .map(|value| Value::Integer(i64::from(value))),
        "INT4" => row
            .try_get::<i32, _>(index)
            .map(|value| Value::Integer(i64::from(value))),
        "INT8" => row.try_get::<i64, _>(index).map(Value::Integer),
        // SQLx 会在零系数时丢掉 NUMERIC 的小数位，统一读取原始字段。
        "NUMERIC" => row.try_get_raw(index).and_then(|raw| {
            super::postgres_native::postgres_numeric_text(raw)
                .map(Value::Text)
                .map_err(sqlx::Error::Decode)
        }),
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
        _ if matches!(row.columns()[index].type_info().kind(), PgTypeKind::Enum(_)) => {
            // PostgreSQL 原生枚举的二进制结果也是 UTF-8 标签。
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
    postgres_vector_binary(raw.as_bytes()?)
}

pub(super) fn postgres_vector_binary(raw: &[u8]) -> Result<String, sqlx::error::BoxDynError> {
    // pgvector sends a big-endian dimension and reserved field, then float32 values.
    let (header, body) = raw.split_at_checked(4).ok_or("missing vector header")?;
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
