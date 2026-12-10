use std::collections::{BTreeMap, HashSet};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::http::UploadedFile;

use super::{
    Data, Validate,
    decoded_input::{DecodeFailure, decode_input},
    error_budget::{MAX_ERROR_BYTES, MAX_FAILED_FIELDS},
};

// 补齐普通字段的替代值时，限制整棵输入树的累计重读成本。
const MAX_READS: usize = 256;
const MAX_READ_BYTES: usize = 32 * 1024 * 1024;

pub(super) struct Recovered<T> {
    pub(super) value: T,
    replaced: HashSet<Vec<String>>,
}

impl<T: Validate> Recovered<T> {
    pub(super) fn overlay_projection(&self, data: &mut Data, failures: &[DecodeFailure]) {
        let failed = self
            .replaced
            .iter()
            .map(Vec::as_slice)
            .chain(failures.iter().map(DecodeFailure::path))
            .map(|path| data.canonical_segments(path))
            .collect::<Option<Vec<_>>>();
        if let Some(failed) = failed
            && let Some(projection) = self.value.recovered_validation_data()
        {
            // 未解码字段仍使用原始提交值，不将恢复用的占位值交给声明规则。
            let _ = data.overlay_projection_except(projection, &failed);
        }
    }
}

pub(super) fn recover<T: DeserializeOwned + Validate>(
    source: &Value,
    json: bool,
    uploads: Option<&BTreeMap<String, UploadedFile>>,
    first: &DecodeFailure,
    failures: &mut Vec<DecodeFailure>,
) -> Option<Recovered<T>> {
    let mut bytes = if failures.is_empty() {
        first.estimated_bytes()
    } else {
        failures.iter().map(DecodeFailure::estimated_bytes).sum()
    };
    if bytes >= MAX_ERROR_BYTES || failures.len() >= MAX_FAILED_FIELDS {
        return None;
    }
    recover_with(
        source,
        first,
        |input| decode_input::<T>(input, json, uploads),
        |failure| {
            if failure.is_unknown_field() {
                bytes += failure.estimated_bytes();
                failures.push(failure);
            }
            bytes < MAX_ERROR_BYTES && failures.len() < MAX_FAILED_FIELDS
        },
    )
}

pub(super) fn recover_with<T>(
    source: &Value,
    first: &DecodeFailure,
    mut decode: impl FnMut(&Value) -> Result<T, DecodeFailure>,
    mut report: impl FnMut(DecodeFailure) -> bool,
) -> Option<Recovered<T>> {
    let mut path = first.path().to_vec();
    let mut remove_unknown = first.is_unknown_field();
    if path.is_empty() {
        return None;
    }
    let mut reads = (MAX_READ_BYTES / input_cost(source)).min(MAX_READS);
    if reads == 0 {
        return None;
    }
    let mut input = source.clone();
    let mut replaced = HashSet::new();
    while replaced.insert(path.clone()) {
        let mut next_path = None;
        for value in candidates() {
            reads = reads.checked_sub(1)?;
            update(&mut input, &path, (!remove_unknown).then_some(value))?;
            match decode(&input) {
                Ok(value) => return Some(Recovered { value, replaced }),
                Err(next) if !next.path().is_empty() && !replaced.contains(next.path()) => {
                    next_path = Some(next.path().to_vec());
                    remove_unknown = next.is_unknown_field();
                    if !report(next) {
                        return None;
                    }
                    break;
                }
                Err(_) => {}
            }
            if remove_unknown {
                return None;
            }
        }
        path = next_path?;
    }
    None
}

fn candidates() -> impl Iterator<Item = Value> {
    // 按输入类型提供零值，包括固定基线使用的日期、标识符和地址。
    [
        Value::Null,
        Value::from(0),
        Value::from(false),
        Value::Array(Vec::new()),
        Value::Object(Map::new()),
        Value::from(1),
    ]
    .into_iter()
    .chain(
        [
            "",
            "0",
            "1970-01-01",
            "1970-01-01T00:00:00Z",
            "00:00:00",
            "1970-01-01T00:00:00",
            "00000000-0000-0000-0000-000000000000",
            "00000000000000000000000000",
            "0.0.0.0",
            "::",
            "PT0S",
        ]
        .into_iter()
        .map(Value::from),
    )
}

fn update(input: &mut Value, path: &[String], value: Option<Value>) -> Option<()> {
    let (field, parent) = path.split_last()?;
    let mut input = input;
    for part in parent {
        input = match input {
            Value::Object(fields) => fields.get_mut(part)?,
            Value::Array(items) => items.get_mut(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    match (input, value) {
        (Value::Object(fields), Some(value)) => {
            fields.insert(field.clone(), value);
        }
        (Value::Object(fields), None) => {
            fields.shift_remove(field)?;
        }
        (Value::Array(items), Some(value)) => *items.get_mut(field.parse::<usize>().ok()?)? = value,
        _ => return None,
    }
    Some(())
}

fn input_cost(input: &Value) -> usize {
    let children = match input {
        Value::Object(fields) => fields
            .iter()
            .map(|(key, child)| key.len() + input_cost(child))
            .sum(),
        Value::Array(items) => items.iter().map(input_cost).sum(),
        Value::String(value) => value.len(),
        _ => 0,
    };
    std::mem::size_of::<Value>() + children
}
