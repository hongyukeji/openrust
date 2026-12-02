use std::borrow::Cow;

use serde::de::{self, DeserializeOwned};
use serde_json::Value;
use serde_path_to_error::Segment;

use crate::support::MessageBag;

pub(super) fn decode_request<T: DeserializeOwned>(
    source: Cow<'_, Value>,
    json: bool,
) -> Result<T, MessageBag> {
    if json {
        decode(source.as_ref())
    } else {
        decode(super::form_value::FormValue(source.into_owned()))
    }
}

pub(crate) fn decode<'de, T, D>(source: D) -> std::result::Result<T, MessageBag>
where
    T: DeserializeOwned,
    D: de::Deserializer<'de>,
{
    decode_detailed(source).map_err(|failure| failure.errors)
}

pub(super) struct DecodeFailure {
    pub(super) root: Option<String>,
    pub(super) errors: MessageBag,
}

pub(super) fn decode_detailed<'de, T, D>(source: D) -> Result<T, DecodeFailure>
where
    T: DeserializeOwned,
    D: de::Deserializer<'de>,
{
    serde_path_to_error::deserialize(source).map_err(|error| {
        let mut path = Vec::new();
        for segment in error.path() {
            match segment {
                Segment::Map { key } => path.push(key.clone()),
                Segment::Seq { index } => path.push(index.to_string()),
                Segment::Enum { variant } => path.push(variant.clone()),
                Segment::Unknown => {}
            }
        }
        let message = error.inner().to_string();
        // Serde 的结构体缺字段错误通常绑定在父对象路径。
        let missing = message
            .strip_prefix("missing field `")
            .and_then(|field| field.strip_suffix('`'));
        if let Some(field) = missing {
            path.push(field.to_owned());
        }
        let root = path.first().cloned();
        let key = if path.is_empty() {
            "body".into()
        } else {
            path.join(".")
        };
        let mut errors = MessageBag::default();
        let message = if missing.is_some() {
            format!("{key} 字段不能为空。")
        } else {
            format!("{key} 字段不符合预期类型。")
        };
        errors.add(key, message);
        DecodeFailure { root, errors }
    })
}
