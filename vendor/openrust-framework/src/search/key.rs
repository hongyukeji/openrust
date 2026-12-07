use serde_json::Value as Json;

use super::{__Schema, Kind};
use crate::database::{DatabaseError, DatabaseResult, Value};

pub(crate) fn lookup_key(schema: __Schema, key: Json) -> DatabaseResult<Value> {
    let invalid = || DatabaseError::InvalidSearch(format!("引擎返回了无效的模型主键 `{key}`"));
    let value = match schema.key_kind {
        Kind::Integer | Kind::Float => {
            let number = match &key {
                Json::Number(number) => number.clone(),
                Json::String(text) => text.parse::<serde_json::Number>().map_err(|_| invalid())?,
                _ => return Err(invalid()),
            };
            number
                .as_i64()
                .map(Value::Integer)
                .or_else(|| number.as_u64().map(Value::Unsigned))
                .or_else(|| {
                    matches!(schema.key_kind, Kind::Float)
                        .then_some(number.as_f64())
                        .flatten()
                        .map(Value::Real)
                })
                .ok_or_else(invalid)?
        }
        Kind::Text | Kind::Id => key.as_str().map(Value::from).ok_or_else(invalid)?,
        Kind::Bool => Value::Bool(key.as_bool().ok_or_else(invalid)?),
        Kind::Date | Kind::Timestamp => match &key {
            Json::String(text) => Value::from(text.as_str()),
            Json::Number(number) => {
                let seconds = number.as_i64().ok_or_else(invalid)?;
                let time = jiff::Timestamp::from_second(seconds).map_err(|_| invalid())?;
                let text = if matches!(schema.key_kind, Kind::Date) {
                    time.to_zoned(jiff::tz::TimeZone::UTC).date().to_string()
                } else {
                    time.to_string()
                };
                Value::Text(text)
            }
            _ => return Err(invalid()),
        },
    };
    (schema.key_json)(value.clone()).map_err(|_| invalid())?;
    Ok(value)
}
