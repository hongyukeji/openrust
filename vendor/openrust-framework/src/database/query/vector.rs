use std::{fmt::Write as _, ops::Deref};

use crate::database::{Connection, DatabaseError, DatabaseResult, QueryDecode, Value};

use super::{Column, embeddings};

/// 由 PostgreSQL 或 MariaDB 向量列读取的单精度嵌入向量。
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Vector(Vec<f32>);

impl Deref for Vector {
    type Target = [f32];

    fn deref(&self) -> &[f32] {
        &self.0
    }
}

impl From<Vec<f32>> for Vector {
    fn from(components: Vec<f32>) -> Self {
        Self(components)
    }
}

impl From<Vector> for Vec<f32> {
    fn from(vector: Vector) -> Self {
        vector.0
    }
}

impl QueryDecode for Vector {
    fn decode_query_value(value: Value) -> DatabaseResult<Self> {
        Self::try_from(value)
    }
}

impl TryFrom<Value> for Vector {
    type Error = DatabaseError;

    fn try_from(value: Value) -> DatabaseResult<Self> {
        let invalid = || DatabaseError::InvalidQuery("无效的向量返回值");
        let components: Vec<f32> = match value {
            Value::Text(text) => serde_json::from_str(&text).map_err(|_| invalid())?,
            Value::Json(value) => serde_json::from_value(value).map_err(|_| invalid())?,
            Value::Bytes(bytes) => {
                let (components, remainder) = bytes.as_chunks::<4>();
                if !remainder.is_empty() {
                    return Err(invalid());
                }
                components.iter().copied().map(f32::from_le_bytes).collect()
            }
            _ => return Err(invalid()),
        };
        validate_components(&components)?;
        Ok(Self(components))
    }
}

pub(crate) fn validate_components(components: &[f32]) -> DatabaseResult<()> {
    if components.is_empty() || components.iter().any(|value| !value.is_finite()) {
        Err(DatabaseError::InvalidQuery(
            "vector must contain finite values",
        ))
    } else {
        Ok(())
    }
}

pub(crate) fn vector_text(components: &[f32]) -> DatabaseResult<String> {
    validate_components(components)?;
    let mut text = String::from("[");
    for (index, component) in components.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        let _ = write!(text, "{component}");
    }
    text.push(']');
    Ok(text)
}

pub(in crate::database) fn similarity_max_distance(similarity: f64) -> DatabaseResult<f64> {
    if !(0.0..=1.0).contains(&similarity) {
        return Err(DatabaseError::InvalidQuery(
            "vector similarity must be between 0 and 1",
        ));
    }
    Ok(1.0 - similarity)
}

pub(super) fn distance(
    connection: &Connection,
    qualifier: Option<&str>,
    column: &Column,
    vector: &[f64],
    bindings: &mut Vec<Value>,
) -> DatabaseResult<String> {
    if !embeddings::valid(vector) {
        return Err(DatabaseError::InvalidQuery(
            "vector must contain finite values",
        ));
    }
    let mut sql = String::new();
    column.compile(connection, qualifier, &mut sql, bindings, false)?;
    let sql = connection
        .grammar
        .vector_distance(&sql, connection.grammar.vector_literal()?)?;
    let vector = serde_json::to_string(vector)
        .map_err(|_| DatabaseError::InvalidQuery("vector parameter"))?;
    bindings.push(Value::Text(vector));
    Ok(sql)
}

pub(super) fn append_max_distance(
    sql: &mut String,
    bindings: &mut Vec<Value>,
    max_distance: f64,
) -> DatabaseResult<()> {
    validate_max_distance(max_distance)?;
    sql.push_str(" <= ?");
    bindings.push(Value::Real(max_distance));
    Ok(())
}

pub(in crate::database) fn validate_max_distance(max_distance: f64) -> DatabaseResult<()> {
    if !max_distance.is_finite() {
        return Err(DatabaseError::InvalidQuery(
            "vector distance must be finite",
        ));
    }
    Ok(())
}
