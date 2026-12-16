use serde::{Serialize, de::DeserializeOwned};

use crate::{
    database::{
        DatabaseError, DatabaseResult, QueryDecode, Value,
        query::{Column as Expression, col},
    },
    numeric::Decimal,
};

use super::{Model, RelationAggregate};

/// 声明查询可引用的关联模型或中间表列。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是关联模型 `{M}` 可查询的表")]
pub trait QueryTable<M: Model> {
    /// 关联模型使用查询当前的名称，中间表提供实际联结的表名。
    #[doc(hidden)]
    fn __aggregate_table() -> Option<&'static str>;
}

impl<M: Model> QueryTable<M> for M {
    fn __aggregate_table() -> Option<&'static str> {
        None
    }
}

/// 可用于 `with_sum` 和 `with_avg` 的列类型。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是可求和或求平均值的列类型")]
pub trait Numeric {
    type Sum: QueryDecode + Serialize + DeserializeOwned + Default + Send + 'static;

    #[doc(hidden)]
    fn __decode_sum(value: Value) -> DatabaseResult<Self::Sum> {
        Self::Sum::decode_query_value(value)
    }
}

/// 可用于 `with_min` 和 `with_max` 的列类型。
#[diagnostic::on_unimplemented(message = "`{Self}` 不是可求最值的列类型")]
pub trait Ordered {
    type Value: QueryDecode + Serialize + DeserializeOwned + Send + 'static;

    #[doc(hidden)]
    fn __decode_ordered(value: Value) -> DatabaseResult<Self::Value> {
        Self::Value::decode_query_value(value)
    }
}

macro_rules! numeric {
    ($sum:ty, $decoder:path, $($column:ty),+ $(,)?) => { $(
        impl Numeric for $column {
            type Sum = $sum;

            fn __decode_sum(value: Value) -> DatabaseResult<Self::Sum> {
                $decoder(value)
            }
        }
    )+ };
}

numeric!(i64, sum_integer, i8, i16, i32, i64, u8, u16, u32, u64);
numeric!(f64, floating_value, f32, f64);
numeric!(Decimal, decimal_value, Decimal);

impl<T: Numeric> Numeric for Option<T> {
    type Sum = T::Sum;

    fn __decode_sum(value: Value) -> DatabaseResult<Self::Sum> {
        T::__decode_sum(value)
    }
}

macro_rules! ordered {
    ($($column:ty),+ $(,)?) => { $(
        impl Ordered for $column {
            type Value = Self;
        }
    )+ };
}

ordered!(
    i8,
    i16,
    i32,
    i64,
    u8,
    u16,
    u32,
    u64,
    f32,
    f64,
    String,
    jiff::Timestamp,
    jiff::civil::Date,
    jiff::civil::DateTime,
    jiff::civil::Time
);

impl Ordered for Decimal {
    type Value = Self;

    fn __decode_ordered(value: Value) -> DatabaseResult<Self> {
        decimal_value(value)
    }
}

impl<T: Ordered> Ordered for Option<T> {
    type Value = T::Value;

    fn __decode_ordered(value: Value) -> DatabaseResult<Self::Value> {
        T::__decode_ordered(value)
    }
}

const INVALID: DatabaseError = DatabaseError::InvalidQuery("关系聚合结果与列类型不匹配");

fn sum_integer(value: Value) -> DatabaseResult<i64> {
    match value {
        // PostgreSQL 的 BIGINT 和 MySQL 的整数列求和可以返回 DECIMAL。
        Value::Text(_) => {
            let decimal = Decimal::decode_query_value(value)?;
            if decimal.is_integer() {
                return decimal.to_i64().ok_or(INVALID);
            }
            Err(INVALID)
        }
        value => i64::decode_query_value(value),
    }
}

fn floating_value(value: Value) -> DatabaseResult<f64> {
    match value {
        Value::Real(number) if number.is_finite() => Ok(number),
        value => Decimal::decode_query_value(value)?.to_f64().ok_or(INVALID),
    }
}

fn decimal_value(value: Value) -> DatabaseResult<Decimal> {
    match value {
        // SQLite 的 NUMERIC 亲和性允许以浮点数存储十进制值。
        Value::Real(number) => number.to_string().parse().map_err(|_| INVALID),
        value => Decimal::decode_query_value(value),
    }
}

type Decode = fn(Value) -> DatabaseResult<Value>;

#[derive(Clone, Copy)]
pub(super) struct AggregateProjection {
    pub operation: RelationAggregate<'static>,
    pub table: Option<&'static str>,
    decode: Decode,
}

impl AggregateProjection {
    pub fn count(existence: bool) -> Self {
        if existence {
            Self {
                operation: RelationAggregate::Exists,
                table: None,
                decode: |value| {
                    if matches!(value, Value::Bool(_)) {
                        return Ok(value);
                    }
                    Ok(Value::Bool(
                        value != Value::Null && u64::decode_query_value(value)? != 0,
                    ))
                },
            }
        } else {
            Self {
                operation: RelationAggregate::Count,
                table: None,
                decode: |value| {
                    if value == Value::Null {
                        Ok(Value::Integer(0))
                    } else {
                        Ok(value)
                    }
                },
            }
        }
    }

    pub fn sum<T: Numeric>(name: &'static str, table: Option<&'static str>) -> Self {
        Self {
            operation: RelationAggregate::Sum(name),
            table,
            decode: |value| {
                if value == Value::Null {
                    encode(T::Sum::default())
                } else {
                    encode(T::__decode_sum(value)?)
                }
            },
        }
    }

    pub fn avg(name: &'static str, table: Option<&'static str>) -> Self {
        Self {
            operation: RelationAggregate::Avg(name),
            table,
            decode: |value| {
                if value == Value::Null {
                    Ok(value)
                } else {
                    floating_value(value).map(Value::Real)
                }
            },
        }
    }

    pub fn extreme<T: Ordered>(
        operation: RelationAggregate<'static>,
        table: Option<&'static str>,
    ) -> Self {
        Self {
            operation,
            table,
            decode: |value| {
                if value == Value::Null {
                    Ok(value)
                } else {
                    encode(T::__decode_ordered(value)?)
                }
            },
        }
    }

    pub fn expression(self, related_table: Option<&str>) -> Expression {
        let (_, name) = self.operation.function();
        let column = if name == "*" || name.contains('.') {
            col(name)
        } else if let Some(table) = self.table.or(related_table) {
            col(format!("{table}.{name}"))
        } else {
            col(name)
        };
        match self.operation {
            RelationAggregate::Count | RelationAggregate::Exists => column.count(),
            RelationAggregate::Sum(_) => column.sum(),
            RelationAggregate::Avg(_) => column.avg(),
            RelationAggregate::Min(_) => column.min(),
            RelationAggregate::Max(_) => column.max(),
        }
    }

    pub fn decode(self, value: Value) -> DatabaseResult<Value> {
        (self.decode)(value)
    }
}

pub(super) fn encode(value: impl Serialize) -> DatabaseResult<Value> {
    use serde_json::Value as Json;

    let json = serde_json::to_value(value).map_err(|error| DatabaseError::Decode {
        operation: "序列化关系聚合结果",
        source: error.into(),
        query: None,
    })?;
    Ok(match json {
        Json::Null => Value::Null,
        Json::Bool(value) => Value::Bool(value),
        Json::String(value) => Value::Text(value),
        Json::Number(value) if value.is_f64() => Value::Real(value.as_f64().ok_or(INVALID)?),
        Json::Number(value) => value
            .as_i64()
            .map(Value::Integer)
            .or_else(|| value.as_u64().map(Value::Unsigned))
            .ok_or(INVALID)?,
        value => Value::Json(value),
    })
}
