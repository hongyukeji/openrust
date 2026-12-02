use std::{collections::BTreeMap, marker::PhantomData};

use serde::de::{self, DeserializeOwned};
use serde_json::{Map, Value};

use crate::http::UploadedFile;

use super::{
    Validate,
    decoded_input::{DecodeFailure, decode_detailed},
    form_value::{FormValue, UploadTarget},
    path,
};

const MAX_DECODE_ERRORS: usize = 32;
const MAX_PROBE_VALUES: usize = 4096;

/// 一次解码失败后，检查可独立读取的其他声明字段。
pub struct InputProbe {
    json: bool,
    failures: Vec<DecodeFailure>,
    prefix: Vec<String>,
    remaining: usize,
    uploads: BTreeMap<String, UploadedFile>,
    upload_target: UploadTarget,
}

impl InputProbe {
    pub(super) fn collect<T: Validate>(
        input: &Value,
        json: bool,
        first: DecodeFailure,
        uploads: Option<&BTreeMap<String, UploadedFile>>,
    ) -> Vec<DecodeFailure> {
        let inspect = first.root().is_some();
        let mut probe = Self {
            json,
            failures: vec![first],
            prefix: Vec::new(),
            remaining: MAX_PROBE_VALUES,
            uploads: uploads.cloned().unwrap_or_default(),
            upload_target: T::accepts_upload,
        };
        if inspect && let Some(fields) = input.as_object() {
            T::inspect_input(fields, &mut probe);
        }
        probe
            .failures
            .into_iter()
            .map(DecodeFailure::with_presentation::<T>)
            .collect()
    }

    fn collect_field<T: DeserializeOwned>(
        &mut self,
        fields: &Map<String, Value>,
        name: &str,
        aliases: &[&str],
        default: bool,
        children: impl FnOnce(&Value, &mut Self),
    ) {
        if !self.available() {
            return;
        }
        let submitted = std::iter::once(name)
            .chain(aliases.iter().copied())
            .find_map(|key| fields.get(key).map(|value| (key, value)));
        let Some((key, value)) = submitted else {
            if !default && T::deserialize(MissingField).is_err() {
                let mut failure = DecodeFailure::missing_field(name);
                failure.prepend(&self.prefix);
                self.push(failure);
            }
            self.remaining -= 1;
            return;
        };
        self.prefix.push(key.to_owned());
        self.collect_value::<T>(value, children);
        self.prefix.pop();
    }

    fn collect_value<T: DeserializeOwned>(
        &mut self,
        value: &Value,
        children: impl FnOnce(&Value, &mut Self),
    ) {
        if !self.available()
            || self
                .failures
                .iter()
                .any(|failure| failure.matches_path(&self.prefix))
        {
            return;
        }
        self.remaining -= 1;
        let found = self
            .failures
            .iter()
            .any(|failure| failure.starts_with(&self.prefix));
        if !found {
            let result = if self.json {
                decode_detailed::<T, _>(value)
            } else {
                let position = if self.uploads.is_empty() {
                    None
                } else {
                    self.prefix
                        .iter()
                        .try_fold(String::new(), |prefix, name| path::join(&prefix, name))
                        .ok()
                };
                let value = value.clone();
                let input = match position {
                    Some(position) => {
                        FormValue::with_uploads(value, &self.uploads, position, self.upload_target)
                    }
                    None => FormValue::new(value),
                };
                decode_detailed::<T, _>(input)
            };
            let Err(mut failure) = result else {
                return;
            };
            let empty = failure.root().is_none();
            failure.prepend(&self.prefix);
            self.push(failure);
            if empty {
                return;
            }
        }
        children(value, self);
    }

    pub fn sequence(&mut self, value: &Value, inspect: impl Fn(&Value, &mut Self)) {
        if let Some(items) = value.as_array() {
            for (index, item) in items.iter().enumerate() {
                if !self.available() {
                    break;
                }
                self.remaining -= 1;
                self.prefix.push(index.to_string());
                inspect(item, self);
                self.prefix.pop();
            }
        }
    }

    pub fn map(&mut self, value: &Value, inspect: impl Fn(&Value, &mut Self)) {
        if let Some(items) = value.as_object() {
            for (key, item) in items {
                if !self.available() {
                    break;
                }
                self.remaining -= 1;
                self.prefix.push(key.clone());
                inspect(item, self);
                self.prefix.pop();
            }
        }
    }

    fn available(&self) -> bool {
        self.remaining > 0 && self.failures.len() < MAX_DECODE_ERRORS && self.prefix.len() < 64
    }

    fn push(&mut self, failure: DecodeFailure) {
        if !self.failures.iter().any(|first| first.same_path(&failure)) {
            self.failures.push(failure);
        }
    }
}

pub struct DecodeField<T>(PhantomData<fn() -> T>);

impl<T> DecodeField<T> {
    pub const NEW: Self = Self(PhantomData);
}

pub trait CheckField {
    fn inspect(
        &self,
        input: &Map<String, Value>,
        probe: &mut InputProbe,
        name: &str,
        aliases: &[&str],
        default: bool,
        children: impl FnOnce(&Value, &mut InputProbe),
    );
    fn inspect_value(
        &self,
        value: &Value,
        probe: &mut InputProbe,
        children: impl FnOnce(&Value, &mut InputProbe),
    );
}

impl<T: DeserializeOwned> CheckField for DecodeField<T> {
    fn inspect(
        &self,
        input: &Map<String, Value>,
        probe: &mut InputProbe,
        name: &str,
        aliases: &[&str],
        default: bool,
        children: impl FnOnce(&Value, &mut InputProbe),
    ) {
        probe.collect_field::<T>(input, name, aliases, default, children);
    }

    fn inspect_value(
        &self,
        value: &Value,
        probe: &mut InputProbe,
        children: impl FnOnce(&Value, &mut InputProbe),
    ) {
        probe.collect_value::<T>(value, children);
    }
}

impl<T> CheckField for &DecodeField<T> {
    fn inspect(
        &self,
        _: &Map<String, Value>,
        _: &mut InputProbe,
        _: &str,
        _: &[&str],
        _: bool,
        _: impl FnOnce(&Value, &mut InputProbe),
    ) {
    }

    fn inspect_value(
        &self,
        _: &Value,
        _: &mut InputProbe,
        _: impl FnOnce(&Value, &mut InputProbe),
    ) {
    }
}

// 缺键走 Serde 的选用值语义；与提交显式 null 的输入分开。
struct MissingField;

impl<'de> de::Deserializer<'de> for MissingField {
    type Error = de::value::Error;

    fn deserialize_any<V: de::Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
        Err(de::Error::custom("缺少输入字段"))
    }

    fn deserialize_option<V: de::Visitor<'de>>(self, visitor: V) -> Result<V::Value, Self::Error> {
        visitor.visit_none()
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string
        bytes byte_buf unit unit_struct newtype_struct seq tuple tuple_struct map
        struct enum identifier ignored_any
    }
}
