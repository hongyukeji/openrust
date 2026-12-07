use base64::{
    Engine as _,
    alphabet::URL_SAFE,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use serde_json::{Map, Value as Json};

use crate::database::Value;

use super::{PaginationError, PaginationResult};

const DIRECTION: &str = "_pointsToNextItems";
const MAX_ENCODED: usize = 8192;
const CURSOR: GeneralPurpose = GeneralPurpose::new(
    &URL_SAFE,
    GeneralPurposeConfig::new()
        .with_encode_padding(false)
        .with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// Ordered key values and traversal direction, encoded as URL-safe JSON.
#[derive(Clone, Debug)]
pub struct Cursor {
    values: Map<String, Json>,
    next: bool,
    #[cfg(feature = "inertia")]
    requested: Option<String>,
}

impl PartialEq for Cursor {
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values && self.next == other.next
    }
}

impl Cursor {
    pub fn new<K: AsRef<str>>(
        parameters: impl IntoIterator<Item = (K, Value)>,
        points_to_next_items: bool,
    ) -> PaginationResult<Self> {
        let parameters = parameters.into_iter();
        let mut values = Map::new();
        for (name, value) in parameters {
            insert_key(&mut values, name.as_ref(), &value)?;
        }
        Self::from_values(values, points_to_next_items)
    }

    pub fn parameter(&self, name: &str) -> PaginationResult<Value> {
        self.values
            .get(name)
            .and_then(scalar)
            .ok_or(PaginationError::InvalidCursor)
    }

    pub fn parameters(&self, names: &[&str]) -> PaginationResult<Vec<Value>> {
        names.iter().map(|name| self.parameter(name)).collect()
    }

    pub fn from_encoded(encoded: &str) -> PaginationResult<Self> {
        if encoded.len() > MAX_ENCODED {
            return Err(PaginationError::InvalidCursor);
        }
        let raw = CURSOR
            .decode(encoded)
            .map_err(|_| PaginationError::InvalidCursor)?;
        let mut values: Map<String, Json> =
            serde_json::from_slice(&raw).map_err(|_| PaginationError::InvalidCursor)?;
        let next = match values.remove(DIRECTION) {
            Some(Json::Bool(next)) => next,
            _ => return Err(PaginationError::InvalidCursor),
        };
        if values.is_empty() || values.values().any(|value| scalar(value).is_none()) {
            return Err(PaginationError::InvalidCursor);
        }
        Ok(Self {
            values,
            next,
            #[cfg(feature = "inertia")]
            requested: Some(encoded.to_owned()),
        })
    }

    pub fn encode(&self) -> PaginationResult<String> {
        let mut values = self.values.clone();
        values.insert(DIRECTION.into(), Json::Bool(self.next));
        let bytes = serde_json::to_vec(&values).map_err(|_| PaginationError::InvalidCursor)?;
        let encoded = CURSOR.encode(bytes);
        if encoded.len() > MAX_ENCODED {
            return Err(PaginationError::InvalidCursor);
        }
        Ok(encoded)
    }

    #[cfg(feature = "inertia")]
    pub(crate) fn encode_requested(&self) -> PaginationResult<String> {
        self.requested
            .as_ref()
            .map_or_else(|| self.encode(), |text| Ok(text.clone()))
    }

    pub const fn points_to_next_items(&self) -> bool {
        self.next
    }

    pub const fn points_to_previous_items(&self) -> bool {
        !self.next
    }

    pub(crate) fn keys(&self, columns: &[String]) -> PaginationResult<Vec<Value>> {
        if self.values.len() != columns.len() {
            return Err(PaginationError::InvalidCursor);
        }
        self.keys_for_order(columns)
    }

    pub(crate) fn keys_for_order(&self, columns: &[String]) -> PaginationResult<Vec<Value>> {
        columns
            .iter()
            .map(|column| self.parameter(column))
            .collect()
    }

    pub(crate) fn from_keys<'a>(
        keys: impl IntoIterator<Item = (&'a str, &'a Value)>,
        next: bool,
    ) -> PaginationResult<Self> {
        let mut values = Map::new();
        for (name, key) in keys {
            insert_key(&mut values, name, key)?;
        }
        Self::from_values(values, next)
    }

    fn from_values(values: Map<String, Json>, next: bool) -> PaginationResult<Self> {
        if values.is_empty() {
            return Err(PaginationError::InvalidCursor);
        }
        Ok(Self {
            values,
            next,
            #[cfg(feature = "inertia")]
            requested: None,
        })
    }
}

fn insert_key(values: &mut Map<String, Json>, name: &str, key: &Value) -> PaginationResult<()> {
    let value = match key {
        Value::Bool(value) => Json::from(*value),
        Value::Integer(value) => Json::from(*value),
        Value::Unsigned(value) => Json::from(*value),
        Value::Real(value) if value.is_finite() => Json::from(*value),
        Value::Text(value) => Json::from(value.as_str()),
        _ => return Err(PaginationError::InvalidCursor),
    };
    if name == DIRECTION || values.insert(name.into(), value).is_some() {
        return Err(PaginationError::InvalidCursor);
    }
    Ok(())
}

fn scalar(value: &Json) -> Option<Value> {
    match value {
        Json::Bool(value) => Some(Value::Bool(*value)),
        Json::Number(value) => value
            .as_i64()
            .map(Value::Integer)
            .or_else(|| value.as_u64().map(Value::Unsigned))
            .or_else(|| value.as_f64().map(Value::Real)),
        Json::String(value) => Some(Value::Text(value.clone())),
        _ => None,
    }
}
