use std::collections::BTreeMap;

use serde::de::{self, DeserializeOwned};
use serde_json::Value;
use serde_path_to_error::Segment;

use crate::{
    http::{HttpError, UploadedFile},
    support::MessageBag,
};

use super::{
    Validate,
    error_budget::ErrorBudget,
    form_value::FormValue,
    json_decimal::DeclaredNumbers,
    json_password_trace::{self, ListOrders, PasswordPaths},
    path, validator,
};

pub(super) fn decode_input<T: DeserializeOwned + Validate>(
    input: &Value,
    json: bool,
    uploads: Option<&BTreeMap<String, UploadedFile>>,
    numbers: &DeclaredNumbers,
    lists: &ListOrders,
) -> Result<T, DecodeFailure> {
    let attempt = lists.for_attempt();
    let lists = &attempt;
    let result = if json {
        decode_declared_json(input, numbers, &[], lists)
    } else {
        let value = input.clone();
        let source = match uploads {
            Some(files) => FormValue::with_uploads(value, files, String::new(), T::accepts_upload),
            None => FormValue::new(value),
        };
        decode_form(source, input, lists)
    };
    result.map_err(|mut failure| {
        failure.enum_hint = lists.enum_hint();
        failure.with_presentation::<T>()
    })
}

pub(super) fn decode_declared_json<T: DeserializeOwned>(
    input: &Value,
    numbers: &DeclaredNumbers,
    prefix: &[String],
    lists: &ListOrders,
) -> Result<T, DecodeFailure> {
    let Some(json) = numbers.encode(input, prefix) else {
        return decode_json_value(input, None, lists);
    };
    let mut decoder = serde_json::Deserializer::from_str(&json);
    serde_path_to_error::deserialize(json_password_trace::decoder(
        &mut decoder,
        input,
        None,
        lists,
        true,
    ))
    .map_err(|error| json_failure_at(error.path(), error.inner(), (input, lists)))
}

pub(super) fn json_failure_at(
    location: &serde_path_to_error::Path,
    inner: &serde_json::Error,
    indexed: (&Value, &ListOrders),
) -> DecodeFailure {
    let message = inner.to_string();
    let suffix = format!(" at line {} column {}", inner.line(), inner.column());
    let message = message.strip_suffix(&suffix).unwrap_or(&message);
    let (input, lists) = indexed;
    failed_decode_at(location, message, Some(input), Some(lists))
}

fn decode_json_value<T: DeserializeOwned>(
    input: &Value,
    passwords: Option<&PasswordPaths>,
    lists: &ListOrders,
) -> Result<T, DecodeFailure> {
    serde_path_to_error::deserialize(json_password_trace::decoder(
        input, input, passwords, lists, false,
    ))
    .map_err(|error| json_failure_at(error.path(), error.inner(), (input, lists)))
}

pub(super) fn decode_json<T: DeserializeOwned>(
    source: &Value,
    passwords: Option<&PasswordPaths>,
) -> Result<T, HttpError> {
    let lists = ListOrders::default();
    let decode = |candidate: &Value| decode_json_value::<T>(candidate, passwords, &lists);
    let first = match decode(source) {
        Ok(value) => return Ok(value),
        Err(failure) => failure,
    };
    Err(json_decode_error(
        source,
        first,
        passwords.is_none(),
        decode,
    ))
}

pub(super) fn decode_json_losslessly<T: DeserializeOwned>(
    source: &Value,
    encode: impl Fn(&Value) -> String,
    passwords: Option<&PasswordPaths>,
) -> Result<T, HttpError> {
    let lists = ListOrders::default();
    let decode = |candidate: &Value| {
        let json = encode(candidate);
        let mut decoder = serde_json::Deserializer::from_str(&json);
        let decoded = serde_path_to_error::deserialize(json_password_trace::decoder(
            &mut decoder,
            candidate,
            passwords,
            &lists,
            true,
        ));
        decoded.map_err(|error| {
            let inner = error.inner();
            (
                json_failure_at(error.path(), inner, (candidate, &lists)),
                inner.is_syntax(),
            )
        })
    };
    let first = match decode(source) {
        Ok(value) => return Ok(value),
        Err((_, true)) => return Err(HttpError::InvalidRequest),
        Err((failure, false)) => failure,
    };
    Err(json_decode_error(source, first, false, |candidate| {
        decode(candidate).map_err(|(failure, _)| failure)
    }))
}

fn json_decode_error<T>(
    source: &Value,
    first: DecodeFailure,
    skip_sequences: bool,
    decode: impl FnMut(&Value) -> Result<T, DecodeFailure>,
) -> HttpError {
    let mut errors = MessageBag::default();
    let mut budget = ErrorBudget::default();
    first.append_to(&mut errors, &mut budget);
    // 占位值只用于诊断其他字段，实际处理器仍只接收首次正常解码成功的结果。
    if !budget.is_full(&errors) {
        let mut decode = decode;
        let _ = super::decode_recovery::recover_with(
            source,
            &first,
            skip_sequences,
            |input| decode(input).map(drop),
            |failure| {
                failure.append_to(&mut errors, &mut budget);
                !budget.is_full(&errors)
            },
        );
    }
    HttpError::Validation(Box::new(
        super::ValidationException::new(errors).render_inline(),
    ))
}

#[derive(Clone)]
pub(super) struct DecodeFailure {
    pub(super) enum_hint: Option<&'static str>,
    path: Vec<String>,
    sequences: Vec<(usize, usize)>,
    kind: FailureKind,
    message: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FailureKind {
    Missing,
    UnknownField,
    UnknownVariant,
    Invalid,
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

    pub(super) fn invalid_key(path: &[String]) -> Self {
        Self {
            path: path.to_vec(),
            enum_hint: None,
            sequences: Vec::new(),
            kind: FailureKind::Invalid,
            message: None,
        }
    }

    pub(super) fn missing_field(name: &str) -> Self {
        Self {
            path: vec![name.to_owned()],
            enum_hint: None,
            sequences: Vec::new(),
            kind: FailureKind::Missing,
            message: None,
        }
    }

    pub(super) fn is_unknown_field(&self) -> bool {
        self.kind == FailureKind::UnknownField
    }

    pub(super) fn message_rule(&self) -> Option<&'static str> {
        if self.message.is_some() {
            return None;
        }
        match self.kind {
            FailureKind::Missing => Some("required"),
            FailureKind::UnknownField => Some("prohibited"),
            FailureKind::UnknownVariant => Some("enum"),
            FailureKind::Invalid => None,
        }
    }

    pub(super) fn set_message(&mut self, message: String) {
        self.message = Some(message);
    }

    pub(super) fn prepend(&mut self, prefix: &[String]) {
        let mut path = prefix.to_vec();
        path.append(&mut self.path);
        self.path = path;
        for (depth, _) in &mut self.sequences {
            *depth += prefix.len();
        }
    }

    pub(super) fn sequence_start(&self, prefix: &[String]) -> usize {
        if !self.path.starts_with(prefix) {
            return 0;
        }
        self.sequences
            .iter()
            .find(|&&(depth, _)| depth == prefix.len())
            .map_or(0, |&(_, index)| index)
    }

    pub(super) fn settled_sequence(&self) -> Option<(&[String], usize)> {
        let &(depth, index) = self.sequences.iter().rev().find(|&&(_, index)| index > 0)?;
        Some((&self.path[..depth], index))
    }

    pub(super) fn repeated_field(&self) -> Option<Vec<Option<String>>> {
        if self.sequences.is_empty() {
            return None;
        }
        let mut field = self.path.iter().cloned().map(Some).collect::<Vec<_>>();
        for &(depth, _) in &self.sequences {
            field[depth] = None;
        }
        Some(field)
    }

    pub(super) fn restore_sequence_index(&mut self, prefix: &[String], start: usize) -> bool {
        if !self.path.starts_with(prefix) {
            return false;
        }
        let Some((depth, index)) = self
            .sequences
            .iter_mut()
            .find(|(depth, _)| *depth == prefix.len())
        else {
            return false;
        };
        *index += start;
        self.path[*depth] = index.to_string();
        true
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
            && matches!(
                self.kind,
                FailureKind::Invalid | FailureKind::UnknownVariant
            )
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

    pub(super) fn estimated_bytes(&self) -> usize {
        let path_bytes =
            self.path.iter().map(String::len).sum::<usize>() + self.path.len().saturating_sub(1);
        path_bytes + self.message.as_ref().map_or(path_bytes + 32, String::len)
    }

    pub(super) fn append_to(&self, errors: &mut MessageBag, budget: &mut ErrorBudget) {
        let key = if self.path.is_empty() {
            "body".to_owned()
        } else {
            self.path.join(".")
        };
        if errors.messages().contains_key(&key) {
            return;
        }
        let message = self.message.clone().unwrap_or_else(|| {
            let Some(rule) = self.message_rule() else {
                return format!("{key} 字段不符合预期类型。");
            };
            let translation = format!("validation.{rule}");
            let replacements = [("attribute".to_owned(), key.clone())].into();
            crate::localization::Lang::get(&translation, &replacements, None)
                .ok()
                .filter(|message| message != &translation)
                .unwrap_or_else(|| validator::replace(validator::fallback(rule), &replacements))
        });
        budget.add(errors, key, message);
    }
}

pub(super) fn decode_form<T: DeserializeOwned>(
    source: FormValue<'_>,
    submitted: &Value,
    lists: &ListOrders,
) -> Result<T, DecodeFailure> {
    serde_path_to_error::deserialize(source.with_list_orders(lists)).map_err(|error| {
        failed_form_decode(error.path(), &error.inner().to_string(), submitted, lists)
    })
}

pub(super) fn decode_custom<'de, D>(
    source: D,
    decode: impl FnOnce(serde_path_to_error::Deserializer<'_, '_, D>) -> Result<(), D::Error>,
    failure: impl FnOnce(&serde_path_to_error::Path, &D::Error) -> DecodeFailure,
) -> Result<(), DecodeFailure>
where
    D: de::Deserializer<'de>,
{
    let mut track = serde_path_to_error::Track::new();
    decode(serde_path_to_error::Deserializer::new(source, &mut track))
        .map_err(|error| failure(&track.path(), &error))
}

pub(super) fn failed_form_decode(
    value: &serde_path_to_error::Path,
    message: &str,
    submitted: &Value,
    lists: &ListOrders,
) -> DecodeFailure {
    failed_decode_at(value, message, Some(submitted), Some(lists))
}

fn failed_decode_at(
    value: &serde_path_to_error::Path,
    message: &str,
    mut submitted: Option<&Value>,
    lists: Option<&ListOrders>,
) -> DecodeFailure {
    let mut path = Vec::new();
    let mut sequences = Vec::new();
    let mut failure = lists.map(ListOrders::take_map_failure).unwrap_or_default();
    for segment in value {
        match segment {
            Segment::Map { key } | Segment::Enum { variant: key } => {
                if matches!(segment, Segment::Map { .. }) {
                    failure.values.pop();
                }
                submitted = submitted.and_then(|value| value.get(key));
                path.push(key.clone());
            }
            Segment::Seq { index } => {
                if let Some(fields) = submitted.and_then(Value::as_object)
                    && let Some(keys) = lists.and_then(|lists| lists.keys(fields))
                    && let Some(key) = keys.get(*index)
                {
                    path.push(key.clone());
                    submitted = fields.get(key);
                    continue;
                }
                submitted = submitted.and_then(|value| value.get(*index));
                sequences.push((path.len(), *index));
                path.push(index.to_string());
            }
            Segment::Unknown => {
                if let Some(remaining) = failure.values.pop()
                    && let Some(map) = submitted.and_then(Value::as_object)
                    && let Some((key, value)) = map.iter().nth_back(remaining)
                {
                    path.push(key.clone());
                    submitted = Some(value);
                }
            }
        }
    }
    // 缺字段和重复字段的错误由 Serde 结构体访问器报告，路径位于父对象。
    let named_field = |prefix| message.strip_prefix(prefix)?.strip_suffix('`');
    let missing = named_field("missing field `");
    let unknown = message.strip_prefix("unknown field `").and_then(|message| {
        message
            .strip_suffix("`, there are no fields")
            .or_else(|| message.rsplit_once("`, expected ").map(|(field, _)| field))
    });
    if let Some(field) = missing.or_else(|| named_field("duplicate field `")) {
        path.push(field.to_owned());
    } else if let Some(field) = unknown
        && path.last().is_none_or(|current| current != field)
    {
        path.push(field.to_owned());
    } else if unknown.is_none()
        && let Some(remaining) = failure.key
        && let Some(map) = submitted.and_then(Value::as_object)
        && let Some(key) = map.keys().nth_back(remaining)
    {
        path.push(key.clone());
    }
    DecodeFailure {
        enum_hint: None,
        path,
        sequences,
        kind: if missing.is_some() {
            FailureKind::Missing
        } else if unknown.is_some() {
            FailureKind::UnknownField
        } else if message.starts_with("unknown variant `") {
            FailureKind::UnknownVariant
        } else {
            FailureKind::Invalid
        },
        message: None,
    }
}
