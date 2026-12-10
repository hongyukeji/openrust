use std::collections::{BTreeMap, HashSet};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::http::UploadedFile;

use super::{
    Data, Validate,
    decoded_input::{DecodeFailure, decode_input},
    error_budget::{MAX_ERROR_BYTES, MAX_FAILED_FIELDS},
};

// 将问题字段数、SerDe 调用次数和重读成本分别计入上限。
const MAX_REPLACED_FIELDS: usize = 256;
const MAX_TOTAL_READS: usize = 512;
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
    recover_unknown_fields(
        source,
        first,
        |input| decode_input::<T>(input, json, uploads),
        failures,
    )
}

pub(super) fn diagnose_unknown_fields<T: DeserializeOwned + Validate>(
    source: &Value,
    json: bool,
    uploads: Option<&BTreeMap<String, UploadedFile>>,
    first: &DecodeFailure,
    failures: &mut Vec<DecodeFailure>,
) {
    let _ = recover_unknown_fields(
        source,
        first,
        |input| decode_input::<T>(input, json, uploads).map(drop),
        failures,
    );
}

fn recover_unknown_fields<T>(
    source: &Value,
    first: &DecodeFailure,
    decode: impl FnMut(&Value) -> Result<T, DecodeFailure>,
    failures: &mut Vec<DecodeFailure>,
) -> Option<Recovered<T>> {
    let mut bytes = failures
        .iter()
        .map(DecodeFailure::estimated_bytes)
        .sum::<usize>();
    let mut known = failures
        .iter()
        .map(|failure| failure.path().to_vec())
        .collect::<HashSet<_>>();
    if known.insert(first.path().to_vec()) {
        bytes += first.estimated_bytes();
    }
    if bytes >= MAX_ERROR_BYTES || known.len() >= MAX_FAILED_FIELDS {
        return None;
    }
    recover_with(source, first, decode, |failure| {
        if failure.is_unknown_field() && known.insert(failure.path().to_vec()) {
            bytes += failure.estimated_bytes();
            failures.push(failure);
        }
        bytes < MAX_ERROR_BYTES && known.len() < MAX_FAILED_FIELDS
    })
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
    let mut input_bytes = input_cost(source);
    if input_bytes > MAX_READ_BYTES {
        return None;
    }
    let mut remaining_bytes = MAX_READ_BYTES;
    let mut reads = 1;
    let mut input = source.clone();
    let mut replaced = HashSet::new();
    while replaced.len() < MAX_REPLACED_FIELDS && replaced.insert(path.clone()) {
        let mut next_path = None;
        for value in candidates() {
            if reads >= MAX_TOTAL_READS {
                return None;
            }
            let (removed, inserted) =
                update(&mut input, &path, (!remove_unknown).then_some(value))?;
            input_bytes = input_bytes - removed + inserted;
            remaining_bytes = remaining_bytes.checked_sub(input_bytes)?;
            reads += 1;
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

fn update(input: &mut Value, path: &[String], value: Option<Value>) -> Option<(usize, usize)> {
    let (field, parent) = path.split_last()?;
    let mut input = input;
    for part in parent {
        input = match input {
            Value::Object(fields) => fields.get_mut(part)?,
            Value::Array(items) => items.get_mut(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(match (input, value) {
        (Value::Object(fields), Some(value)) => {
            let inserted = input_cost(&value);
            match fields.insert(field.clone(), value) {
                Some(replaced) => (input_cost(&replaced), inserted),
                None => (0, inserted + field.len()),
            }
        }
        (Value::Object(fields), None) => {
            (input_cost(&fields.shift_remove(field)?) + field.len(), 0)
        }
        (Value::Array(items), Some(value)) => {
            let inserted = input_cost(&value);
            let replaced = std::mem::replace(items.get_mut(field.parse::<usize>().ok()?)?, value);
            (input_cost(&replaced), inserted)
        }
        _ => return None,
    })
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
