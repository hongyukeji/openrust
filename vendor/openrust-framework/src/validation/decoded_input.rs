use std::collections::BTreeMap;

use serde::de::{self, DeserializeOwned};
use serde_json::Value;
use serde_path_to_error::Segment;

use crate::{http::UploadedFile, support::MessageBag};

use super::{Validate, form_value::FormValue, path, validator};

pub(super) fn decode_input<T: DeserializeOwned + Validate>(
    input: &Value,
    json: bool,
    uploads: Option<&BTreeMap<String, UploadedFile>>,
) -> Result<T, DecodeFailure> {
    let result = if json {
        decode_detailed(input)
    } else {
        let value = input.clone();
        let source = match uploads {
            Some(files) => FormValue::with_uploads(value, files, String::new(), T::accepts_upload),
            None => FormValue::new(value),
        };
        decode_detailed(source)
    };
    result.map_err(DecodeFailure::with_presentation::<T>)
}

pub(crate) fn decode<'de, T, D>(source: D) -> std::result::Result<T, MessageBag>
where
    T: DeserializeOwned,
    D: de::Deserializer<'de>,
{
    decode_detailed(source).map_err(DecodeFailure::into_errors)
}

pub(super) struct DecodeFailure {
    path: Vec<String>,
    missing: bool,
    message: Option<String>,
}

impl DecodeFailure {
    pub(super) fn path(&self) -> &[String] {
        &self.path
    }

    pub(super) fn field_path(&self) -> Option<String> {
        self.root()?;
        self.path
            .iter()
            .try_fold(String::new(), |prefix, key| path::join(&prefix, key))
            .ok()
    }

    pub(super) fn missing_field(name: &str) -> Self {
        Self {
            path: vec![name.to_owned()],
            missing: true,
            message: None,
        }
    }

    pub(super) fn prepend(&mut self, prefix: &[String]) {
        let mut path = prefix.to_vec();
        path.append(&mut self.path);
        self.path = path;
    }

    pub(super) fn matches_path(&self, prefix: &[String]) -> bool {
        self.path == prefix
    }

    pub(super) fn starts_with(&self, prefix: &[String]) -> bool {
        self.path.starts_with(prefix)
    }

    pub(super) fn same_path(&self, other: &Self) -> bool {
        self.path == other.path
    }

    pub(super) fn root(&self) -> Option<&str> {
        self.path.first().map(String::as_str)
    }

    pub(super) fn with_presentation<T: Validate>(mut self) -> Self {
        if self.message.is_none()
            && !self.missing
            && let Some(presentation) = T::input_presentation(&self.path)
        {
            let key = self.path.join(".");
            let canonical = self
                .path
                .iter()
                .try_fold(String::new(), |prefix, key| path::join(&prefix, key));
            let label = presentation.label.unwrap_or(&key);
            let labels = [
                ("attribute".into(), label.to_owned()),
                ("Attribute".into(), crate::support::Str::ucfirst(label)),
                ("ATTRIBUTE".into(), crate::support::Str::upper(label)),
            ]
            .into();
            let message = validator::replace(presentation.invalid, &labels);
            let message = if let Ok(path) = canonical {
                super::message_positions::replace(&message, &path)
            } else {
                message
            };
            self.message = Some(message);
        }
        self
    }

    pub(super) fn into_errors(self) -> MessageBag {
        let mut errors = MessageBag::default();
        self.append_to(&mut errors);
        errors
    }

    pub(super) fn append_to(self, errors: &mut MessageBag) {
        let key = if self.path.is_empty() {
            "body".to_owned()
        } else {
            self.path.join(".")
        };
        if errors.has(key.as_str()) {
            return;
        }
        let message = self.message.unwrap_or_else(|| {
            if self.missing {
                format!("{key} 字段不能为空。")
            } else {
                format!("{key} 字段不符合预期类型。")
            }
        });
        errors.add(key, message);
    }

    pub(super) fn is_beneath(&self, canonical: &str) -> bool {
        let Ok(parent) = path::parse(canonical) else {
            return false;
        };
        parent.len() < self.path.len()
            && parent.iter().zip(&self.path).all(
                |(segment, key)| matches!(segment, path::Segment::Key(parent) if parent == key),
            )
    }
}

pub(super) fn decode_detailed<'de, T, D>(source: D) -> Result<T, DecodeFailure>
where
    T: DeserializeOwned,
    D: de::Deserializer<'de>,
{
    serde_path_to_error::deserialize(source)
        .map_err(|error| failed_decode(error.path(), &error.inner().to_string()))
}

pub(super) fn decode_custom<'de, D>(
    source: D,
    decode: impl FnOnce(serde_path_to_error::Deserializer<'_, '_, D>) -> Result<(), D::Error>,
) -> Result<(), DecodeFailure>
where
    D: de::Deserializer<'de>,
{
    let mut track = serde_path_to_error::Track::new();
    decode(serde_path_to_error::Deserializer::new(source, &mut track))
        .map_err(|error| failed_decode(&track.path(), &error.to_string()))
}

fn failed_decode(value: &serde_path_to_error::Path, message: &str) -> DecodeFailure {
    let mut path = Vec::new();
    for segment in value {
        match segment {
            Segment::Map { key } => path.push(key.clone()),
            Segment::Seq { index } => path.push(index.to_string()),
            Segment::Enum { variant } => path.push(variant.clone()),
            Segment::Unknown => {}
        }
    }
    // Serde 的结构体缺字段错误通常绑定在父对象路径。
    let missing = message
        .strip_prefix("missing field `")
        .and_then(|field| field.strip_suffix('`'));
    if let Some(field) = missing {
        path.push(field.to_owned());
    }
    DecodeFailure {
        path,
        missing: missing.is_some(),
        message: None,
    }
}
