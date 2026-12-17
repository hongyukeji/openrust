use std::{collections::BTreeMap, marker::PhantomData};

use serde::de::{self, DeserializeOwned};
use serde_json::{Map, Value};

use crate::http::UploadedFile;

use super::{
    Data, Validate, ValidationError, ValidationResult,
    decoded_input::{
        DecodeFailure, decode_custom, decode_declared_json, decode_form, failed_form_decode,
        json_failure_at,
    },
    error_budget::{MAX_ERROR_BYTES, MAX_FAILED_FIELDS},
    form_value::{FormValue, UploadTarget},
    json_decimal::DeclaredNumbers,
    json_password_trace::{self, ListOrders, Trace},
    path,
};

const MAX_PROBE_VALUES: usize = 4096;

/// 一次解码失败后，检查可独立读取的其他声明字段。
pub struct InputProbe {
    json: bool,
    failures: Vec<DecodeFailure>,
    failure_bytes: usize,
    present: fn(DecodeFailure) -> DecodeFailure,
    prefix: Vec<String>,
    has_initial_failure: bool,
    selection: Option<Selection>,
    remaining: usize,
    uploads: BTreeMap<String, UploadedFile>,
    upload_target: UploadTarget,
    numbers: DeclaredNumbers,
    lists: ListOrders,
}

struct Selection {
    patterns: super::rule_set::FieldSelection,
    prefix: String,
    limited: bool,
}

impl InputProbe {
    pub(super) fn collect<T: Validate>(
        input: &Value,
        json: bool,
        first: DecodeFailure,
        uploads: Option<&BTreeMap<String, UploadedFile>>,
        numbers: &DeclaredNumbers,
        lists: &ListOrders,
    ) -> Vec<DecodeFailure> {
        let inspect = first.root().is_some();
        let mut probe = Self::new::<T>(json, uploads, numbers, lists);
        probe.has_initial_failure = true;
        probe.push(first);
        if inspect
            && probe.available()
            && let Some(fields) = input.as_object()
        {
            T::inspect_input(fields, &mut probe);
        }
        probe.failures
    }

    pub(super) fn collect_selected<T: Validate>(
        data: &Data,
        json: bool,
        patterns: super::rule_set::FieldSelection,
        numbers: &DeclaredNumbers,
        lists: &ListOrders,
    ) -> ValidationResult<Vec<DecodeFailure>> {
        let mut probe = Self::new::<T>(json, Some(data.uploaded_files()), numbers, lists);
        probe.selection = Some(Selection {
            patterns,
            prefix: String::new(),
            limited: false,
        });
        if let Some(fields) = data.as_value().as_object() {
            T::inspect_input(fields, &mut probe);
        }
        if probe
            .selection
            .as_ref()
            .is_some_and(|selection| selection.limited)
        {
            return Err(ValidationError::LimitsExceeded);
        }
        Ok(probe.failures)
    }

    fn new<T: Validate>(
        json: bool,
        uploads: Option<&BTreeMap<String, UploadedFile>>,
        numbers: &DeclaredNumbers,
        lists: &ListOrders,
    ) -> Self {
        Self {
            json,
            failures: Vec::new(),
            failure_bytes: 0,
            present: DecodeFailure::with_presentation::<T>,
            prefix: Vec::new(),
            has_initial_failure: false,
            selection: None,
            remaining: MAX_PROBE_VALUES,
            uploads: uploads.cloned().unwrap_or_default(),
            upload_target: T::accepts_upload,
            numbers: numbers.clone(),
            lists: lists.for_attempt(),
        }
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
        match submitted_field(fields, name, aliases) {
            Some((key, value)) => self.at_field(key, name, |probe| {
                probe.collect_value::<T>(value, children);
            }),
            None => {
                self.remaining -= 1;
                if !default && self.selects(Some(name)) && T::deserialize(MissingField).is_err() {
                    let mut failure = DecodeFailure::missing_field(name);
                    failure.prepend(&self.prefix);
                    self.push(failure);
                }
            }
        }
    }

    pub(super) fn collect_value<T: DeserializeOwned>(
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
        if !self.selects(None) {
            children(value, self);
            return;
        }
        let found = self
            .failures
            .iter()
            .any(|failure| failure.starts_with(&self.prefix));
        if !found {
            let result = if self.json {
                decode_declared_json::<T>(value, &self.numbers, &self.prefix, &self.lists)
            } else {
                let input = self.form_input(value);
                decode_form::<T>(input, value, &self.lists)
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

    fn form_input(&self, value: &Value) -> FormValue<'_> {
        let position = if self.uploads.is_empty() {
            None
        } else {
            self.prefix
                .iter()
                .try_fold(String::new(), |prefix, name| path::join(&prefix, name))
                .ok()
        };
        let value = value.clone();
        match position {
            Some(position) => {
                FormValue::with_uploads(value, &self.uploads, position, self.upload_target)
            }
            None => FormValue::new(value),
        }
    }

    #[doc(hidden)]
    pub fn custom_field(
        &mut self,
        fields: &Map<String, Value>,
        name: &str,
        aliases: &[&str],
        default: bool,
        json_decoders: (
            impl FnOnce(
                serde_path_to_error::Deserializer<'_, '_, Trace<'_, &Value>>,
            ) -> Result<(), serde_json::Error>,
            impl FnOnce(
                serde_path_to_error::Deserializer<
                    '_,
                    '_,
                    Trace<'_, &mut serde_json::Deserializer<serde_json::de::StrRead<'_>>>,
                >,
            ) -> Result<(), serde_json::Error>,
        ),
        form_decoder: impl FnOnce(
            serde_path_to_error::Deserializer<'_, '_, FormValue<'_>>,
        ) -> Result<(), de::value::Error>,
    ) {
        if !self.available() || !self.selects(Some(name)) {
            return;
        }
        self.remaining -= 1;
        let Some((key, value)) = submitted_field(fields, name, aliases) else {
            // Serde 要求带自定义解码器的字段显式声明默认值，缺键时不调用解码器。
            if !default {
                let mut failure = DecodeFailure::missing_field(name);
                failure.prepend(&self.prefix);
                self.push(failure);
            }
            return;
        };
        self.at_field(key, name, |probe| {
            if !probe
                .failures
                .iter()
                .any(|failure| failure.starts_with(&probe.prefix))
            {
                let result = if probe.json {
                    let (decode_value, decode_text) = json_decoders;
                    let fail = |path: &serde_path_to_error::Path, error: &serde_json::Error| {
                        json_failure_at(path, error, (value, &probe.lists))
                    };
                    match probe.numbers.encode(value, &probe.prefix) {
                        Some(json) => {
                            let mut source = serde_json::Deserializer::from_str(&json);
                            let source = json_password_trace::decoder(
                                &mut source,
                                value,
                                None,
                                &probe.lists,
                                true,
                            );
                            decode_custom(source, decode_text, fail)
                        }
                        None => {
                            let source = json_password_trace::decoder(
                                value,
                                value,
                                None,
                                &probe.lists,
                                false,
                            );
                            decode_custom(source, decode_value, fail)
                        }
                    }
                } else {
                    let form = probe.form_input(value).with_list_orders(&probe.lists);
                    decode_custom(form, form_decoder, |path, error| {
                        failed_form_decode(path, &error.to_string(), value, &probe.lists)
                    })
                };
                if let Err(mut failure) = result {
                    failure.prepend(&probe.prefix);
                    probe.push(failure);
                }
            }
        });
    }

    pub fn sequence(&mut self, value: &Value, inspect: impl Fn(&Value, &mut Self)) {
        if let Some(items) = value.as_array() {
            // 首次解码已成功读取出错位置之前的元素，保留提交时的原始下标。
            let start = if self.has_initial_failure {
                self.failures[0].sequence_start(&self.prefix)
            } else {
                0
            };
            for (index, item) in items.iter().enumerate().skip(start) {
                if !self.available() {
                    break;
                }
                self.remaining -= 1;
                let index = index.to_string();
                self.at_field(&index, &index, |probe| inspect(item, probe));
            }
        } else if let Some(items) = value.as_object()
            && let Some(keys) = self.lists.keys(items)
        {
            // 稀疏表单列表的错误路径记录提交键，不是排序后的位置。
            let start = if self.has_initial_failure {
                self.failures[0]
                    .path()
                    .strip_prefix(self.prefix.as_slice())
                    .and_then(|suffix| suffix.first())
                    .and_then(|failed| keys.iter().position(|key| key == failed))
                    .unwrap_or(0)
            } else {
                0
            };
            for key in keys.iter().skip(start) {
                if !self.available() {
                    break;
                }
                self.remaining -= 1;
                self.at_field(key, key, |probe| inspect(&items[key], probe));
            }
        }
    }

    pub fn map(&mut self, value: &Value, inspect: impl Fn(&Value, &mut Self)) {
        self.typed_map::<String>(value, inspect);
    }

    pub(super) fn typed_map<K: super::nested_input::InputMapKey>(
        &mut self,
        value: &Value,
        inspect: impl Fn(&Value, &mut Self),
    ) {
        if let Some(items) = value.as_object() {
            // 首次解码已读过前面的键值，不再消耗诊断次数。
            let start = if self.has_initial_failure {
                self.failures[0]
                    .path()
                    .strip_prefix(self.prefix.as_slice())
                    .and_then(|suffix| suffix.first())
                    .and_then(|failed| items.keys().position(|key| key == failed))
                    .unwrap_or(0)
            } else {
                0
            };
            for (key, item) in items.iter().skip(start) {
                if !self.available() {
                    break;
                }
                self.remaining -= 1;
                self.at_field(key, key, |probe| {
                    if K::valid_key(key, probe.json) {
                        inspect(item, probe);
                    } else if probe.selects(None) {
                        probe.push(DecodeFailure::invalid_key(&probe.prefix));
                    }
                });
            }
        }
    }

    fn at_field(&mut self, submitted: &str, canonical: &str, inspect: impl FnOnce(&mut Self)) {
        let previous = if let Some(selection) = &mut self.selection {
            match path::join(&selection.prefix, canonical) {
                Ok(prefix) => Some(std::mem::replace(&mut selection.prefix, prefix)),
                Err(_) => {
                    selection.limited = true;
                    return;
                }
            }
        } else {
            None
        };
        self.prefix.push(submitted.to_owned());
        inspect(self);
        self.prefix.pop();
        if let Some(previous) = previous
            && let Some(selection) = &mut self.selection
        {
            selection.prefix = previous;
        }
    }

    fn selects(&mut self, child: Option<&str>) -> bool {
        let Some(selection) = &mut self.selection else {
            return true;
        };
        if let Some(child) = child {
            match path::join(&selection.prefix, child) {
                Ok(path) => selection
                    .patterns
                    .is_match(super::validator::unescape(&path).as_bytes()),
                Err(_) => {
                    selection.limited = true;
                    false
                }
            }
        } else {
            selection
                .patterns
                .is_match(super::validator::unescape(&selection.prefix).as_bytes())
        }
    }

    fn available(&mut self) -> bool {
        if self.failures.len() >= MAX_FAILED_FIELDS || self.failure_bytes >= MAX_ERROR_BYTES {
            return false;
        }
        if self.remaining == 0 || self.prefix.len() >= 64 {
            if let Some(selection) = &mut self.selection {
                selection.limited = true;
            }
            return false;
        }
        true
    }

    fn push(&mut self, failure: DecodeFailure) {
        if !self.failures.iter().any(|first| first.same_path(&failure)) {
            let failure = (self.present)(failure);
            self.failure_bytes += failure.estimated_bytes();
            self.failures.push(failure);
        }
    }
}

fn submitted_field<'a>(
    fields: &'a Map<String, Value>,
    name: &str,
    aliases: &[&str],
) -> Option<(&'a String, &'a Value)> {
    std::iter::once(name)
        .chain(aliases.iter().copied())
        .find_map(|key| fields.get_key_value(key))
}

pub struct DecodeField<T>(PhantomData<fn() -> T>);

impl<T> DecodeField<T> {
    pub const NEW: Self = Self(PhantomData);
}

pub trait CheckMap {
    fn inspect_map(
        &self,
        value: &Value,
        probe: &mut InputProbe,
        inspect: impl Fn(&Value, &mut InputProbe),
    );
}

impl<K: super::nested_input::InputMapKey> CheckMap for DecodeField<K> {
    fn inspect_map(
        &self,
        value: &Value,
        probe: &mut InputProbe,
        inspect: impl Fn(&Value, &mut InputProbe),
    ) {
        probe.typed_map::<K>(value, inspect);
    }
}

// 自定义键只由原始 Serde 解码器判定，不能用字符串解析规则推断。
impl<K> CheckMap for &DecodeField<K> {
    fn inspect_map(
        &self,
        value: &Value,
        probe: &mut InputProbe,
        inspect: impl Fn(&Value, &mut InputProbe),
    ) {
        probe.map(value, inspect);
    }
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
