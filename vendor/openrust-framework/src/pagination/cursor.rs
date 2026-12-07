use base64::{
    Engine as _,
    alphabet::URL_SAFE,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};
use serde_json::{Map, Value as Json};

use crate::{
    database::{CursorValueKind, Value},
    numeric::Decimal,
};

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
            insert_key(&mut values, name.as_ref(), &value, None)?;
        }
        Self::from_values(values, points_to_next_items)
    }

    pub fn parameter(&self, name: &str) -> PaginationResult<Value> {
        self.values
            .get(name)
            .and_then(|value| sql_value(value, false))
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
        if values.is_empty()
            || values
                .values()
                .any(|value| sql_value(value, false).is_none())
        {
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

    pub(crate) fn keys(&self, columns: &[String], mysql: bool) -> PaginationResult<Vec<Value>> {
        if self.values.len() != columns.len() {
            return Err(PaginationError::InvalidCursor);
        }
        self.keys_for_order(columns, mysql)
    }

    pub(crate) fn keys_for_order(
        &self,
        columns: &[String],
        mysql: bool,
    ) -> PaginationResult<Vec<Value>> {
        columns
            .iter()
            .map(|column| {
                self.values
                    .get(column)
                    .and_then(|value| sql_value(value, mysql))
                    .ok_or(PaginationError::InvalidCursor)
            })
            .collect()
    }

    pub(crate) fn from_keys<'a>(
        keys: impl IntoIterator<Item = (&'a str, &'a Value, Option<CursorValueKind>)>,
        next: bool,
    ) -> PaginationResult<Self> {
        let mut values = Map::new();
        for (name, key, kind) in keys {
            insert_key(&mut values, name, key, kind)?;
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

fn insert_key(
    values: &mut Map<String, Json>,
    name: &str,
    key: &Value,
    kind: Option<CursorValueKind>,
) -> PaginationResult<()> {
    let value = match key {
        Value::Bool(value) => Json::from(*value),
        Value::Integer(value) => Json::from(*value),
        Value::Unsigned(value) => Json::from(*value),
        Value::Real(value) if value.is_finite() => Json::from(*value),
        Value::Text(value) => match kind {
            Some(kind) => Json::Object(Map::from_iter([(
                kind.label().to_owned(),
                Json::String(
                    kind.wire_text(value)
                        .ok_or(PaginationError::InvalidCursor)?,
                ),
            )])),
            None => Json::from(value.as_str()),
        },
        _ => return Err(PaginationError::InvalidCursor),
    };
    if name == DIRECTION || values.insert(name.into(), value).is_some() {
        return Err(PaginationError::InvalidCursor);
    }
    Ok(())
}

fn sql_value(value: &Json, mysql: bool) -> Option<Value> {
    match value {
        Json::Bool(value) => Some(Value::Bool(*value)),
        Json::Number(value) => value
            .as_i64()
            .map(Value::Integer)
            .or_else(|| value.as_u64().map(Value::Unsigned))
            .or_else(|| value.as_f64().map(Value::Real)),
        Json::String(value) => Some(Value::Text(value.clone())),
        Json::Object(fields) => {
            let (label, text) = fields.iter().next()?;
            let kind = CursorValueKind::from_label(label)?;
            let text = text.as_str()?;
            let text = match kind {
                CursorValueKind::DateTime => kind.wire_text(text)?.replace('T', " "),
                CursorValueKind::Timestamp => {
                    let timestamp = text.parse::<jiff::Timestamp>().ok()?;
                    if mysql {
                        timestamp
                            .to_zoned(jiff::tz::TimeZone::UTC)
                            .datetime()
                            .to_string()
                            .replace('T', " ")
                    } else {
                        timestamp.to_string()
                    }
                }
                _ => kind.wire_text(text)?,
            };
            Some(Value::Text(text))
        }
        _ => None,
    }
}

impl CursorValueKind {
    fn label(self) -> &'static str {
        match self {
            Self::Date => "date",
            Self::Time => "time",
            Self::DateTime => "datetime",
            Self::Timestamp => "timestamp",
            Self::Decimal => "decimal",
            Self::Uuid => "uuid",
            Self::Ulid => "ulid",
        }
    }

    fn from_label(label: &str) -> Option<Self> {
        Some(match label {
            "date" => Self::Date,
            "time" => Self::Time,
            "datetime" => Self::DateTime,
            "timestamp" => Self::Timestamp,
            "decimal" => Self::Decimal,
            "uuid" => Self::Uuid,
            "ulid" => Self::Ulid,
            _ => return None,
        })
    }

    fn wire_text(self, text: &str) -> Option<String> {
        Some(match self {
            Self::Date => text.parse::<jiff::civil::Date>().ok()?.to_string(),
            Self::Time => text.parse::<jiff::civil::Time>().ok()?.to_string(),
            Self::DateTime => text.parse::<jiff::civil::DateTime>().ok()?.to_string(),
            Self::Timestamp => match text.parse::<jiff::Timestamp>() {
                Ok(value) => value.to_string(),
                Err(_) => text
                    .parse::<jiff::civil::DateTime>()
                    .ok()?
                    .to_zoned(jiff::tz::TimeZone::UTC)
                    .ok()?
                    .timestamp()
                    .to_string(),
            },
            Self::Decimal => text.parse::<Decimal>().ok()?.to_string(),
            Self::Uuid => text.parse::<uuid::Uuid>().ok()?.to_string(),
            Self::Ulid => text.parse::<ulid::Ulid>().ok()?.to_string(),
        })
    }
}
