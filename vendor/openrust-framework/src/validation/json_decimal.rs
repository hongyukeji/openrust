use std::{
    collections::{BTreeMap, BTreeSet},
    ops::{Bound, Range},
    sync::Arc,
};

use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{Number, Value};

use crate::http::{HttpError, Request};

use super::{InputNumber, Validate, decoded_input, json_password_trace::PasswordPaths};

struct DecimalField<'body> {
    number: Number,
    submitted: Option<&'body str>,
}

type DecimalFields<'body> = BTreeMap<Vec<String>, DecimalField<'body>>;

pub(super) async fn prepare<T: Validate>(request: &mut Request) -> Result<(), HttpError> {
    request
        .prepare_json_input(|raw| {
            project_wide_numbers(raw, |path| {
                T::accepts_decimal(path) || T::accepts_input_number(path)
            })
        })
        .await
}

pub(crate) fn has_wide_json_numbers(raw: &[u8]) -> bool {
    project_wide_json_numbers(raw).is_some()
}

pub(crate) fn project_wide_json_numbers(raw: &[u8]) -> Option<Value> {
    project_wide_numbers(raw, |_| true)
}

/// 累计原始键、数组下标的完整路径和非空容器开销，包括重复出现的键。
pub(crate) fn json_key_budget_exceeded(raw: &[u8], limit: usize) -> bool {
    let mut source = NumberSource::new(raw);
    source.remaining_key_bytes = Some(limit);
    let _ = source.scan(&mut Vec::new(), &mut |_, _, _| Some(()));
    source.key_budget_exceeded && serde_json::from_slice::<IgnoredAny>(raw).is_ok()
}

fn project_wide_numbers(raw: &[u8], accepts: impl Fn(&[String]) -> bool) -> Option<Value> {
    // 先校验完整 JSON 语法，不把不合法的数字文本变成有效的字符串字段。
    serde_json::from_slice::<IgnoredAny>(raw).ok()?;
    let mut replacements = Vec::new();
    let mut retained = BTreeMap::new();
    NumberSource::new(raw).scan(&mut Vec::new(), &mut |path, token, range| {
        remove_shadowed(&mut retained, path);
        if token == Token::Number {
            let text = std::str::from_utf8(&raw[range.clone()]).ok()?;
            if serde_json::from_str::<Number>(text).is_err() {
                replacements.push(range);
                retained.insert(path.to_vec(), ());
            }
        }
        Some(())
    })?;
    // 所有宽数字都需要投影才能完成 JSON 解析，只检查最终保留值的类型。
    if replacements.is_empty() || retained.keys().any(|path| !accepts(path)) {
        return None;
    }

    let mut projected = Vec::with_capacity(raw.len());
    let mut previous = 0;
    for range in replacements {
        projected.extend_from_slice(&raw[previous..range.start]);
        projected.push(b'"');
        previous = range.end;
        projected.extend_from_slice(&raw[range]);
        projected.push(b'"');
    }
    projected.extend_from_slice(&raw[previous..]);
    crate::http::parse_json_value(&projected).ok()
}

struct ExactNumber<'a> {
    text: &'a str,
    rounded: Option<Number>,
}

impl ExactNumber<'_> {
    fn matches(&self, value: &Value) -> bool {
        self.rounded.as_ref().map_or_else(
            || value.as_str() == Some(self.text),
            |number| value.as_number() == Some(number),
        )
    }
}

pub(crate) fn decode_exact_json<T: DeserializeOwned>(
    value: &Value,
    original: Option<(&[u8], &[Vec<String>])>,
) -> Result<T, HttpError> {
    decode_json_body(value, original, None)
}

pub(crate) fn decode_json_with_passwords<T: DeserializeOwned>(
    value: &Value,
    original: Option<(&[u8], &[Vec<String>])>,
) -> (Result<T, HttpError>, BTreeSet<Vec<String>>) {
    let paths = PasswordPaths::default();
    let result = decode_json_body(value, original, Some(&paths));
    (result, paths.into_inner())
}

fn decode_json_body<T: DeserializeOwned>(
    value: &Value,
    original: Option<(&[u8], &[Vec<String>])>,
    passwords: Option<&PasswordPaths>,
) -> Result<T, HttpError> {
    let Some((raw, updated)) = original else {
        return decoded_input::decode_json(value, passwords);
    };
    let numbers = exact_numbers(value, raw, updated);
    if numbers.is_empty() {
        return decoded_input::decode_json(value, passwords);
    }
    decoded_input::decode_json_losslessly(
        value,
        |candidate| encode_exact(candidate, &numbers),
        passwords,
    )
}

fn exact_numbers<'a>(
    value: &Value,
    raw: &'a [u8],
    updated: &[Vec<String>],
) -> BTreeMap<Vec<String>, ExactNumber<'a>> {
    let mut numbers: BTreeMap<Vec<String>, ExactNumber<'a>> = BTreeMap::new();
    let scanned = NumberSource::new(raw).scan(&mut Vec::new(), &mut |path, token, range| {
        // 重复对象键由最后一次出现决定，较早的数值或子树不能覆盖末项。
        remove_shadowed(&mut numbers, path);
        if token == Token::Number
            && !updated.iter().any(|prefix| path.starts_with(prefix))
            && let Some(current) = value_at(value, path)
        {
            let text = std::str::from_utf8(&raw[range]).ok()?;
            let rounded = serde_json::from_str::<Number>(text).ok();
            let number = ExactNumber { text, rounded };
            if number.matches(current)
                && number
                    .rounded
                    .as_ref()
                    .is_none_or(|rounded| rounded.to_string() != number.text)
            {
                numbers.insert(path.to_vec(), number);
            }
        }
        Some(())
    });
    if scanned.is_none() {
        numbers.clear();
    }
    numbers
}

pub(crate) fn request_input_numbers(
    value: &Value,
    original: Option<(&[u8], &[Vec<String>])>,
) -> BTreeMap<Vec<String>, InputNumber> {
    original.map_or_else(BTreeMap::new, |(raw, updated)| {
        exact_numbers(value, raw, updated)
            .into_iter()
            .map(|(path, number)| (path, InputNumber::from_valid_number(number.text.to_owned())))
            .collect()
    })
}

fn remove_shadowed<T>(values: &mut BTreeMap<Vec<String>, T>, path: &[String]) {
    let obsolete: Vec<_> = values
        .range::<[String], _>((Bound::Included(path), Bound::Unbounded))
        .take_while(|(key, _)| key.starts_with(path))
        .map(|(key, _)| key.clone())
        .collect();
    for key in obsolete {
        values.remove(&key);
    }
}

fn value_at<'a>(value: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(value, |value, key| match value {
        Value::Object(items) => items.get(key),
        Value::Array(items) => items.get(key.parse::<usize>().ok()?),
        _ => None,
    })
}

#[derive(Clone, Default)]
pub(super) struct DeclaredNumbers(BTreeMap<Vec<String>, InputNumber>);

impl DeclaredNumbers {
    pub(super) fn for_request<T: Validate>(request: &Request, input: &Value) -> Self {
        let Some((raw, updated)) = request.original_json() else {
            return Self::default();
        };
        Self(
            exact_numbers(input, raw, updated)
                .into_iter()
                .filter(|(path, _)| T::accepts_input_number(path))
                .map(|(path, number)| {
                    (path, InputNumber::from_valid_number(number.text.to_owned()))
                })
                .collect(),
        )
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn encode(&self, candidate: &Value, prefix: &[String]) -> Option<String> {
        if self.is_empty()
            || !self
                .0
                .range(prefix.to_vec()..)
                .next()
                .is_some_and(|(path, _)| path.starts_with(prefix))
        {
            return None;
        }
        Some(encode_number_spellings(candidate, prefix, |path, value| {
            self.0
                .get(path)
                .filter(|number| number.matches_json(value))
                .map(InputNumber::as_str)
        }))
    }
}

fn encode_exact(candidate: &Value, numbers: &BTreeMap<Vec<String>, ExactNumber<'_>>) -> String {
    encode_number_spellings(candidate, &[], |path, value| {
        numbers
            .get(path)
            .filter(|number| number.matches(value))
            .map(|number| number.text)
    })
}

fn encode_number_spellings<'a>(
    candidate: &Value,
    prefix: &[String],
    lookup: impl Fn(&[String], &Value) -> Option<&'a str>,
) -> String {
    let json = candidate.to_string();
    let mut exact = String::with_capacity(json.len());
    let mut previous = 0;
    let scanned =
        NumberSource::new(json.as_bytes()).scan(&mut prefix.to_vec(), &mut |path, token, range| {
            if matches!(token, Token::Number | Token::String)
                && let Some(value) = value_at(candidate, &path[prefix.len()..])
                && let Some(number) = lookup(path, value)
            {
                exact.push_str(&json[previous..range.start]);
                exact.push_str(number);
                previous = range.end;
            }
            Some(())
        });
    if scanned.is_none() || previous == 0 {
        return json;
    }
    exact.push_str(&json[previous..]);
    exact
}

/// 只投影声明为 Decimal 的字段，普通请求输入保留既有 JSON 表示。
pub(super) fn preserve<T: Validate>(request: &Request, input: &mut Arc<Value>) {
    let mut fields = BTreeMap::new();
    decimal_fields::<T>(input, &mut Vec::new(), &mut fields);
    if fields.is_empty() {
        return;
    }
    let (raw, updated) = request.original_json().unwrap_or_default();
    if !raw.is_empty() {
        // 原始正文已由标准 JSON 解析器验证。此处只查找选中字段的数字字面量。
        let mut source = NumberSource::new(raw);
        let _ = source.value(&mut Vec::new(), &mut |path, range| {
            if let Some(field) = fields.get_mut(path) {
                field.submitted = std::str::from_utf8(&raw[range]).ok();
            }
            Some(())
        });
    }
    let input = Arc::make_mut(input);
    for (path, field) in fields {
        let submitted = field.submitted.filter(|text| {
            !updated.iter().any(|prefix| path.starts_with(prefix))
                && serde_json::from_str::<Number>(text).is_ok_and(|parsed| parsed == field.number)
        });
        let value = path.iter().try_fold(&mut *input, |value, key| match value {
            Value::Array(items) => items.get_mut(key.parse::<usize>().ok()?),
            Value::Object(items) => items.get_mut(key),
            _ => None,
        });
        if let Some(value) = value {
            *value =
                Value::String(submitted.map_or_else(|| field.number.to_string(), str::to_owned));
        }
    }
}

fn decimal_fields<T: Validate>(
    value: &Value,
    path: &mut Vec<String>,
    fields: &mut DecimalFields<'_>,
) {
    match value {
        Value::Number(number) if T::accepts_decimal(path) => {
            fields.insert(
                path.clone(),
                DecimalField {
                    number: number.clone(),
                    submitted: None,
                },
            );
        }
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                path.push(index.to_string());
                decimal_fields::<T>(item, path, fields);
                path.pop();
            }
        }
        Value::Object(items) => {
            for (name, item) in items {
                path.push(name.clone());
                decimal_fields::<T>(item, path, fields);
                path.pop();
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Number,
    String,
    Other,
}

struct NumberSource<'body> {
    raw: &'body [u8],
    index: usize,
    remaining_key_bytes: Option<usize>,
    key_prefix_bytes: usize,
    key_budget_exceeded: bool,
}

impl<'body> NumberSource<'body> {
    fn new(raw: &'body [u8]) -> Self {
        Self {
            raw,
            index: 0,
            remaining_key_bytes: None,
            key_prefix_bytes: 0,
            key_budget_exceeded: false,
        }
    }

    fn next_value(&mut self) -> Option<u8> {
        while matches!(self.raw.get(self.index), Some(b' ' | b'\r' | b'\n' | b'\t')) {
            self.index += 1;
        }
        self.raw.get(self.index).copied()
    }

    fn value(
        &mut self,
        path: &mut Vec<String>,
        record: &mut impl FnMut(&[String], Range<usize>) -> Option<()>,
    ) -> Option<()> {
        self.scan(path, &mut |path, token, range| {
            if token == Token::Number {
                record(path, range)?;
            }
            Some(())
        })
    }

    fn scan(
        &mut self,
        path: &mut Vec<String>,
        record: &mut impl FnMut(&[String], Token, Range<usize>) -> Option<()>,
    ) -> Option<()> {
        if path.len() >= 128 {
            return None;
        }
        let token = self.next_value()?;
        let start = self.index;
        let kind = match token {
            b'{' | b'[' => {
                record(path, Token::Other, start..start)?;
                return self.group(path, record, token == b'{');
            }
            b'"' => {
                self.quoted()?;
                Token::String
            }
            token => {
                while let Some(byte) = self.raw.get(self.index)
                    && !matches!(byte, b',' | b']' | b'}' | b' ' | b'\r' | b'\n' | b'\t')
                {
                    self.index += 1;
                }
                if self.index == start {
                    return None;
                }
                if matches!(token, b'-' | b'0'..=b'9') {
                    Token::Number
                } else {
                    Token::Other
                }
            }
        };
        record(path, kind, start..self.index)
    }

    fn charge(&mut self, bytes: usize) -> Option<()> {
        if let Some(remaining) = &mut self.remaining_key_bytes {
            let Some(left) = remaining.checked_sub(bytes) else {
                self.key_budget_exceeded = true;
                return None;
            };
            *remaining = left;
        }
        Some(())
    }

    fn group(
        &mut self,
        path: &mut Vec<String>,
        record: &mut impl FnMut(&[String], Token, Range<usize>) -> Option<()>,
        object: bool,
    ) -> Option<()> {
        self.index += 1;
        let close = if object { b'}' } else { b']' };
        if self.next_value()? == close {
            self.index += 1;
            return Some(());
        }
        // 首次插入元素时才为对象或数组分配存储空间。
        self.charge(if object { 512 } else { 128 })?;
        let mut position = 0_usize;
        loop {
            let name = if object {
                let key = self.quoted()?;
                if self.next_value()? != b':' {
                    return None;
                }
                self.index += 1;
                serde_json::from_slice(key).ok()?
            } else {
                let key = position.to_string();
                position += 1;
                key
            };
            let parent_prefix = self.key_prefix_bytes;
            if self.remaining_key_bytes.is_some() {
                let full_length = parent_prefix.saturating_add(name.len());
                self.charge(full_length)?;
                self.key_prefix_bytes = full_length.saturating_add(1);
            }
            path.push(name);
            self.scan(path, record)?;
            path.pop();
            self.key_prefix_bytes = parent_prefix;
            let delimiter = self.next_value()?;
            self.index += 1;
            match delimiter {
                b',' => {
                    self.next_value()?;
                }
                end if end == close => return Some(()),
                _ => return None,
            }
        }
    }

    fn quoted(&mut self) -> Option<&'body [u8]> {
        let start = self.index;
        self.index += 1;
        while let Some(byte) = self.raw.get(self.index) {
            self.index += 1;
            match byte {
                b'\\' => self.index += 1,
                b'"' => return Some(&self.raw[start..self.index]),
                _ => {}
            }
        }
        None
    }
}
