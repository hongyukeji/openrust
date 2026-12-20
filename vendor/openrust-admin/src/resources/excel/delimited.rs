//! CSV 与工作簿共用表单、授权、整批写入和导出投影。
use super::{Field, IMPORT_LIMIT, Resource};
use crate::FieldType;
use serde_json::{Value, json};

fn value(field: &Field, text: &str) -> Option<Value> {
    if field.collection_limit().is_some() {
        let value: Value = serde_json::from_str(text).ok()?;
        return value.is_array().then_some(value);
    }
    Some(match field.kind {
        FieldType::Integer => json!(text.parse::<i64>().ok()?),
        FieldType::Boolean => match text {
            "true" | "1" => Value::Bool(true),
            "false" | "0" => Value::Bool(false),
            _ => return None,
        },
        _ => Value::String(text.into()),
    })
}

pub(super) fn records<R: Resource>(bytes: Vec<u8>) -> Option<Vec<Value>> {
    let fields = R::form();
    let mut reader = csv::Reader::from_reader(bytes.as_slice());
    let mut headers = Vec::new();
    for name in reader.headers().ok()? {
        let field = fields.iter().copied().find(|f| f.name == name)?;
        if headers.iter().any(|f: &&Field| f.name == name) {
            return None;
        }
        headers.push(field);
    }
    let mut rows = Vec::new();
    for row in reader.records() {
        if rows.len() >= IMPORT_LIMIT as usize {
            return None;
        }
        let row = row.ok()?;
        let mut record = json!({});
        for (field, text) in headers.iter().zip(&row) {
            if !text.is_empty() {
                record[field.name] = value(field, text)?;
            }
        }
        if record.as_object()?.is_empty() {
            return None;
        }
        rows.push(record);
    }
    (!rows.is_empty()).then_some(rows)
}

fn cell(value: &Value, field: &Field) -> String {
    match value {
        Value::String(s) => {
            // 文本即便有双引号也可能被电子表格解释为公式。
            if s.starts_with(['\t', '\r', '\n'])
                || s.trim_start_matches(|c: char| {
                    c.is_whitespace() || c.is_control() || c == '\u{feff}'
                })
                .starts_with(['=', '+', '-', '@', '＝', '＋', '－', '＠'])
            {
                format!("'{s}")
            } else {
                s.clone()
            }
        }
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        Value::Array(_) if field.collection_limit().is_some() => value.to_string(),
        _ => String::new(),
    }
}

pub(super) fn encode(fields: Vec<&Field>, rows: Vec<Value>) -> Option<Vec<u8>> {
    let mut writer = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .quote_style(csv::QuoteStyle::Always)
        .from_writer(vec![0xef, 0xbb, 0xbf]);
    writer
        .write_record(fields.iter().map(|field| field.name))
        .ok()?;
    for row in rows {
        writer
            .write_record(fields.iter().map(|field| cell(&row[field.name], field)))
            .ok()?;
    }
    writer.into_inner().ok()
}
