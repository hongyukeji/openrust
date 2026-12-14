use std::collections::{BTreeMap, HashMap, HashSet};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::http::UploadedFile;

use super::{
    Data, Validate,
    decoded_input::{DecodeFailure, decode_input},
    error_budget::{MAX_ERROR_BYTES, MAX_FAILED_FIELDS},
    json_decimal::DeclaredNumbers,
    json_password_trace::ListOrders,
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
    numbers: &DeclaredNumbers,
    lists: &ListOrders,
) -> Option<Recovered<T>> {
    recover_unknown_fields(
        source,
        first,
        json && numbers.is_empty(),
        |input| decode_input::<T>(input, json, uploads, numbers, lists),
        failures,
    )
}

pub(super) fn diagnose_unknown_fields<T: DeserializeOwned + Validate>(
    source: &Value,
    json: bool,
    uploads: Option<&BTreeMap<String, UploadedFile>>,
    first: &DecodeFailure,
    failures: &mut Vec<DecodeFailure>,
    numbers: &DeclaredNumbers,
    lists: &ListOrders,
) {
    let _ = recover_unknown_fields(
        source,
        first,
        json && numbers.is_empty(),
        |input| decode_input::<T>(input, json, uploads, numbers, lists).map(drop),
        failures,
    );
}

fn recover_unknown_fields<T>(
    source: &Value,
    first: &DecodeFailure,
    skip_sequences: bool,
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
    recover_with(source, first, skip_sequences, decode, |failure| {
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
    skip_sequences: bool,
    mut decode: impl FnMut(&Value) -> Result<T, DecodeFailure>,
    mut report: impl FnMut(DecodeFailure) -> bool,
) -> Option<Recovered<T>> {
    if first.path().is_empty() {
        return None;
    }
    let mut input_bytes = input_cost(source);
    if input_bytes > MAX_READ_BYTES {
        return None;
    }
    let mut budget = RetryBudget {
        reads: 1,
        remaining_bytes: MAX_READ_BYTES,
    };
    let mut input = source.clone();
    let mut replaced = HashSet::new();
    let mut failure = first.clone();
    let mut full_sequences = HashSet::<Vec<String>>::new();
    let mut accepted_texts = HashMap::new();
    while replaced.len() < MAX_REPLACED_FIELDS && replaced.insert(failure.path().to_vec()) {
        let remove_unknown = failure.is_unknown_field();
        let repeated_field = (!remove_unknown)
            .then(|| failure.repeated_field())
            .flatten();
        let mut preferred = failure.enum_hint.or_else(|| {
            repeated_field
                .as_ref()
                .and_then(|field| accepted_texts.get(field).copied())
        });
        let mut sequence = failure.settled_sequence().filter(|(prefix, _)| {
            skip_sequences && !remove_unknown && !full_sequences.contains(*prefix)
        });
        failure = 'retry: loop {
            let probed_candidates = sequence.is_some();
            for (value, text) in candidates(preferred) {
                let (removed, inserted) = update(
                    &mut input,
                    failure.path(),
                    (!remove_unknown).then_some(value),
                )?;
                input_bytes = input_bytes - removed + inserted;
                let mut speculative_failure = None;
                if let Some((prefix, start)) = sequence
                    && let Some(prefix_values) = remove_sequence_prefix(&mut input, prefix, start)
                {
                    let attempt = budget.read(input_bytes, &input, &mut decode);
                    at_path_mut(&mut input, prefix)?
                        .as_array_mut()?
                        .splice(..0, prefix_values);
                    if let Err(mut error) = attempt?
                        && error.restore_sequence_index(prefix, start)
                    {
                        // 新的错误路径须通过完整输入确认。
                        if error.same_path(&failure) {
                            continue;
                        }
                        speculative_failure = Some(error);
                    }
                }
                let result = budget.read(input_bytes, &input, &mut decode)?;
                if let Some((prefix, _)) = sequence
                    && result.as_ref().is_err_and(|error| {
                        !speculative_failure
                            .as_ref()
                            .is_some_and(|speculative| speculative.same_path(error))
                    })
                {
                    full_sequences.insert(prefix.to_vec());
                    sequence = None;
                }
                match result {
                    Ok(value) => return Some(Recovered { value, replaced }),
                    Err(next) if !next.path().is_empty() && !replaced.contains(next.path()) => {
                        // 仅在完整候选成功读过该字段后，记下同一序列字段可用的占位文本。
                        if let (Some(field), Some(text)) = (&repeated_field, text) {
                            accepted_texts.entry(field.clone()).or_insert(text);
                        }
                        if !report(next.clone()) {
                            return None;
                        }
                        break 'retry next;
                    }
                    Err(_) if remove_unknown => return None,
                    // 缺失字段首次没有进入枚举解码器，补入候选值后才能获知变体。
                    Err(next)
                        if preferred.is_none()
                            && next.same_path(&failure)
                            && next.enum_hint.is_some() =>
                    {
                        preferred = next.enum_hint;
                        continue 'retry;
                    }
                    Err(_) => {}
                }
            }
            if !probed_candidates {
                return None;
            }
            if let Some((prefix, _)) = sequence.take() {
                full_sequences.insert(prefix.to_vec());
            }
        };
    }
    None
}

struct RetryBudget {
    reads: usize,
    remaining_bytes: usize,
}

impl RetryBudget {
    fn read<T>(
        &mut self,
        bytes: usize,
        input: &Value,
        decode: &mut impl FnMut(&Value) -> Result<T, DecodeFailure>,
    ) -> Option<Result<T, DecodeFailure>> {
        if self.reads >= MAX_TOTAL_READS {
            return None;
        }
        self.remaining_bytes = self.remaining_bytes.checked_sub(bytes)?;
        self.reads += 1;
        Some(decode(input))
    }
}

fn remove_sequence_prefix(input: &mut Value, path: &[String], len: usize) -> Option<Vec<Value>> {
    let values = at_path_mut(input, path)?.as_array_mut()?;
    (len < values.len()).then(|| values.drain(..len).collect())
}

fn candidates(
    preferred: Option<&'static str>,
) -> impl Iterator<Item = (Value, Option<&'static str>)> {
    fn text(value: &'static str) -> (Value, Option<&'static str>) {
        (Value::from(value), Some(value))
    }
    // 按输入类型提供零值，包括固定基线使用的日期、标识符和地址。
    let values = [
        Value::Null,
        Value::from(0),
        Value::from(false),
        Value::Array(Vec::new()),
        Value::Object(Map::new()),
        Value::from(1),
    ];
    let texts = [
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
    ];
    preferred.into_iter().map(text).chain(
        values.into_iter().map(|value| (value, None)).chain(
            texts
                .into_iter()
                .filter(move |value| Some(*value) != preferred)
                .map(text),
        ),
    )
}

fn update(input: &mut Value, path: &[String], value: Option<Value>) -> Option<(usize, usize)> {
    let (field, parent) = path.split_last()?;
    Some(match (at_path_mut(input, parent)?, value) {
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

fn at_path_mut<'a>(mut input: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    for part in path {
        input = match input {
            Value::Object(fields) => fields.get_mut(part)?,
            Value::Array(items) => items.get_mut(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(input)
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
