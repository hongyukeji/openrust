use std::{collections::BTreeMap, ops::Range, sync::Arc};

use serde::de::IgnoredAny;
use serde_json::{Number, Value};

use crate::http::{HttpError, Request};

use super::Validate;

struct DecimalField<'body> {
    number: Number,
    submitted: Option<&'body str>,
}

type DecimalFields<'body> = BTreeMap<Vec<String>, DecimalField<'body>>;

pub(super) async fn prepare<T: Validate>(request: &mut Request) -> Result<(), HttpError> {
    request
        .prepare_json_input(|raw| project_wide_numbers(raw, T::accepts_decimal))
        .await
}

pub(crate) fn has_wide_json_numbers(raw: &[u8]) -> bool {
    project_wide_numbers(raw, |_| true).is_some()
}

fn project_wide_numbers(raw: &[u8], accepts: impl Fn(&[String]) -> bool) -> Option<Value> {
    // 先校验完整 JSON 语法，不把不合法的数字文本变成有效的字符串字段。
    serde_json::from_slice::<IgnoredAny>(raw).ok()?;
    let mut replacements = Vec::new();
    NumberSource { raw, index: 0 }.value(&mut Vec::new(), &mut |path, range| {
        let text = std::str::from_utf8(&raw[range.clone()]).ok()?;
        if serde_json::from_str::<Number>(text).is_err() {
            if !accepts(path) {
                return None;
            }
            replacements.push(range);
        }
        Some(())
    })?;
    if replacements.is_empty() {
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
    serde_json::from_slice(&projected).ok()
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
        let mut source = NumberSource { raw, index: 0 };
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

struct NumberSource<'body> {
    raw: &'body [u8],
    index: usize,
}

impl<'body> NumberSource<'body> {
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
        if path.len() >= 128 {
            return None;
        }
        match self.next_value()? {
            b'{' => self.group(path, record, true),
            b'[' => self.group(path, record, false),
            b'"' => self.quoted().map(|_| ()),
            token => {
                let start = self.index;
                while let Some(byte) = self.raw.get(self.index)
                    && !matches!(byte, b',' | b']' | b'}' | b' ' | b'\r' | b'\n' | b'\t')
                {
                    self.index += 1;
                }
                if matches!(token, b'-' | b'0'..=b'9') {
                    record(path, start..self.index)?;
                }
                (self.index > start).then_some(())
            }
        }
    }

    fn group(
        &mut self,
        path: &mut Vec<String>,
        record: &mut impl FnMut(&[String], Range<usize>) -> Option<()>,
        object: bool,
    ) -> Option<()> {
        self.index += 1;
        let close = if object { b'}' } else { b']' };
        if self.next_value()? == close {
            self.index += 1;
            return Some(());
        }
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
            path.push(name);
            self.value(path, record)?;
            path.pop();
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
