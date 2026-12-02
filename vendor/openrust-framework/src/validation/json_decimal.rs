use std::collections::BTreeMap;

use serde_json::{Number, Value};

use crate::http::Request;

use super::Validate;

struct DecimalField<'input, 'body> {
    value: &'input mut Value,
    submitted: Option<&'body str>,
}

type DecimalFields<'input, 'body> = BTreeMap<Vec<String>, DecimalField<'input, 'body>>;

/// 只投影声明为 Decimal 的字段，普通请求输入保留既有 JSON 表示。
pub(super) fn preserve<T: Validate>(request: &Request, input: &mut Value) {
    let mut fields = BTreeMap::new();
    decimal_fields::<T>(input, &mut Vec::new(), &mut fields);
    if fields.is_empty() {
        return;
    }
    let (raw, updated) = request.original_json().unwrap_or_default();
    if !raw.is_empty() {
        // 原始正文已由标准 JSON 解析器验证。此处只查找选中字段的数字字面量。
        let mut source = NumberSource { raw, index: 0 };
        let _ = source.value(&mut Vec::new(), &mut fields);
    }
    for (path, field) in fields {
        let Value::Number(number) = field.value else {
            continue;
        };
        let submitted = field.submitted.filter(|text| {
            !updated.iter().any(|prefix| path.starts_with(prefix))
                && serde_json::from_str::<Number>(text).is_ok_and(|parsed| parsed == *number)
        });
        *field.value = Value::String(submitted.map_or_else(|| number.to_string(), str::to_owned));
    }
}

fn decimal_fields<'input, T: Validate>(
    value: &'input mut Value,
    path: &mut Vec<String>,
    fields: &mut DecimalFields<'input, '_>,
) {
    match value {
        Value::Number(_) if T::accepts_decimal(path) => {
            fields.insert(
                path.clone(),
                DecimalField {
                    value,
                    submitted: None,
                },
            );
        }
        Value::Array(items) => {
            for (index, item) in items.iter_mut().enumerate() {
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
        fields: &mut DecimalFields<'_, 'body>,
    ) -> Option<()> {
        match self.next_value()? {
            b'{' => self.group(path, fields, true),
            b'[' => self.group(path, fields, false),
            b'"' => self.quoted().map(|_| ()),
            token => {
                let start = self.index;
                while let Some(byte) = self.raw.get(self.index)
                    && !matches!(byte, b',' | b']' | b'}' | b' ' | b'\r' | b'\n' | b'\t')
                {
                    self.index += 1;
                }
                if matches!(token, b'-' | b'0'..=b'9')
                    && let Some(field) = fields.get_mut(path.as_slice())
                {
                    field.submitted = std::str::from_utf8(&self.raw[start..self.index]).ok();
                }
                (self.index > start).then_some(())
            }
        }
    }

    fn group(
        &mut self,
        path: &mut Vec<String>,
        fields: &mut DecimalFields<'_, 'body>,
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
            self.value(path, fields)?;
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
