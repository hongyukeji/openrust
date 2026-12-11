use std::{
    future::Future,
    ops::{Deref, DerefMut},
};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::{
    contracts::validation::Factory as _,
    http::{Body, HttpError, Request, StatusCode, native_rejection},
    support::{
        MessageBag,
        facades::{Validator, current_container},
    },
};

use super::{
    Data, Factory, RuleSet, Validate, ValidationError, ValidationException, ValidationFuture,
    decode_probe::InputProbe,
    decode_recovery,
    decoded_input::{DecodeFailure, decode_form},
    form_value::FormValue,
    path,
};

/// 约定从 URL 查询参数读取的类型。
#[diagnostic::on_unimplemented(
    message = "`{Self}` 未声明为类型化查询输入",
    note = "使用 #[openrust::query]，或在类型化输入上实现 QueryInput"
)]
pub trait QueryInput: DeserializeOwned + Validate {
    #[doc(hidden)]
    fn lenient_fields() -> &'static [&'static str] {
        &[]
    }

    /// 严格结构保留未知的空参数，由 Serde 拒绝该参数。
    #[doc(hidden)]
    fn drops_empty_parameter(_name: &str) -> bool {
        true
    }
}

/// 已解码及验证的 URL 查询参数，不包含请求正文。
#[derive(Debug)]
pub struct Query<T: QueryInput>(pub T);

impl<T: QueryInput> Deref for Query<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: QueryInput> DerefMut for Query<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<S: Send + Sync, T: QueryInput + Send> axum::extract::FromRequestParts<S> for Query<T> {
    type Rejection = axum::response::Response;

    async fn from_request_parts(
        parts: &mut ::http::request::Parts,
        _: &S,
    ) -> Result<Self, Self::Rejection> {
        let guard = RequestPartsGuard::new(parts);
        guard
            .request
            .as_ref()
            .expect("查询抽取器尚未归还请求部件")
            .query_as()
            .await
            .map(Self)
            .map_err(native_rejection)
    }
}

struct RequestPartsGuard<'a> {
    parts: &'a mut ::http::request::Parts,
    request: Option<Request>,
}

impl<'a> RequestPartsGuard<'a> {
    fn new(parts: &'a mut ::http::request::Parts) -> Self {
        let placeholder = ::http::Request::new(()).into_parts().0;
        let owned = std::mem::replace(parts, placeholder);
        Self {
            parts,
            request: Some(Request::from_parts(owned, Body::empty())),
        }
    }
}

impl Drop for RequestPartsGuard<'_> {
    fn drop(&mut self) {
        // 抽取失败或等待中的规则被取消时，也要归还原始请求部件。
        if let Some(request) = self.request.take() {
            *self.parts = request.into_parts().0;
        }
    }
}

impl Request {
    /// 将查询字符串解码成指定类型，保留原始查询读取接口。
    pub fn query_as<T: QueryInput + Send>(
        &self,
    ) -> impl Future<Output = Result<T, HttpError>> + Send + use<'_, T> {
        let values = self.query(None);
        async move {
            Query::resolve(values?.unwrap_or_default(), self)
                .await
                .map(|query| query.0)
        }
    }
}

impl<T: QueryInput + Send> Query<T> {
    async fn resolve(values: Value, request: &Request) -> Result<Self, HttpError> {
        super::secret_paths::remember_input_secrets::<T>(request, &values);
        let mut values = match values {
            Value::Object(values) => values,
            Value::Array(values) if values.is_empty() => Map::new(),
            Value::Null => Map::new(),
            _ => return Err(HttpError::InvalidRequest),
        };
        let lenient = T::lenient_fields();
        let lenient_input_names = lenient
            .iter()
            .copied()
            .chain(
                T::input_aliases()
                    .iter()
                    .filter(|(field, _)| lenient.contains(field))
                    .flat_map(|(_, aliases)| aliases.iter().copied()),
            )
            .collect::<Vec<_>>();
        values.retain(|name, value| {
            let empty =
                value.is_null() || value.as_str().is_some_and(|value| value.trim().is_empty());
            !(empty && T::drops_empty_parameter(name))
        });
        let declared = T::declared_rules()?;
        let lists = super::json_password_trace::ListOrders::default();
        // 解析器一次最多给出一个形状错误。每次重试必须实际删除一个无效参数。
        let mut retries = 32;
        loop {
            let mut data = Data::new(Value::Object(values.clone()))?;
            let (decoded, failures) = match decode_form::<T>(
                FormValue::new(data.as_value().clone()),
                data.as_value(),
                &lists,
            ) {
                Ok(decoded) => {
                    data.normalize_aliases::<T>();
                    data.overlay_projection(decoded.validation_data()?)?;
                    (Some(decoded), Vec::new())
                }
                Err(failure) => {
                    let first = failure.clone();
                    let numbers = super::json_decimal::DeclaredNumbers::default();
                    let mut failures = InputProbe::collect::<T>(
                        data.as_value(),
                        false,
                        failure,
                        None,
                        &numbers,
                        &lists,
                    );
                    if retries > 0 {
                        let mut removed = false;
                        for root in failures.iter().filter_map(DecodeFailure::root) {
                            if lenient_input_names.contains(&root) {
                                removed |= drop_lenient_parameter::<T>(&mut values, root);
                            }
                        }
                        if removed {
                            retries -= 1;
                            continue;
                        }
                    }
                    let partial = decode_recovery::recover::<T>(
                        data.as_value(),
                        false,
                        None,
                        &first,
                        &mut failures,
                        &numbers,
                        &lists,
                    );
                    data.normalize_aliases::<T>();
                    if let Some(partial) = partial {
                        partial.overlay_projection(&mut data, &failures);
                    }
                    (None, failures)
                }
            };
            super::secret_paths::remember_rule_secrets(request, &declared, &data)?;
            let rules = query_rules(declared.clone(), &data, lenient)?;
            match validate_query(data, rules, request, failures).await {
                Ok(()) => {
                    return decoded
                        .map(Self)
                        .ok_or_else(|| bad_query(ValidationException::new(MessageBag::default())));
                }
                Err(ValidationError::Invalid(error)) => {
                    let mut removed = false;
                    if retries > 0 {
                        for key in error.errors().keys() {
                            if let Some(root) = failed_field(key, &lenient_input_names) {
                                removed |= drop_lenient_parameter::<T>(&mut values, root);
                            }
                        }
                    }
                    if !removed {
                        return Err(bad_query(*error));
                    }
                    retries -= 1;
                }
                Err(error) => return Err(error.into()),
            }
        }
    }
}

fn failed_field<'a>(path: &str, lenient: &'a [&str]) -> Option<&'a str> {
    lenient
        .iter()
        .copied()
        .filter(|field| {
            path == *field
                || path
                    .strip_prefix(field)
                    .is_some_and(|suffix| suffix.starts_with('.'))
        })
        .max_by_key(|field| field.len())
}

fn drop_lenient_parameter<T: QueryInput>(values: &mut Map<String, Value>, name: &str) -> bool {
    let (primary, aliases) = T::input_aliases()
        .iter()
        .copied()
        .find(|(primary, aliases)| *primary == name || aliases.contains(&name))
        .unwrap_or((name, &[]));
    let mut removed = values.shift_remove(primary).is_some();
    for alias in aliases {
        removed |= values.shift_remove(*alias).is_some();
    }
    removed
}

fn query_rules(
    mut rules: RuleSet,
    data: &Data,
    lenient: &[&str],
) -> super::ValidationResult<RuleSet> {
    let fields = std::mem::take(&mut rules.fields);
    rules.fields.reserve(fields.len());
    for (field, constraints) in fields {
        if let Some(path::Segment::Key(root)) = path::parse(&field)?.first()
            && lenient.contains(&root.as_str())
            && data.as_value().get(root).is_none()
        {
            continue;
        }
        rules.fields.push((field, constraints));
    }
    Ok(rules)
}

async fn validate_query(
    data: Data,
    rules: RuleSet,
    request: &Request,
    failures: Vec<DecodeFailure>,
) -> Result<(), ValidationError> {
    let mut validator = if current_container().is_some() {
        Validator::make(data, rules)?
    } else {
        Factory::default().make(data, rules, Default::default(), Default::default())?
    };
    validator.enable_query_mode();
    validator.remember_decode_failures(&failures);
    let validation: ValidationFuture<'_, _> = Box::pin(validator.validate_query_request(request));
    let result = validation.await;
    if failures.is_empty() {
        return result.map(|_| ());
    }
    let mut errors = match result {
        Ok(_) => MessageBag::default(),
        Err(ValidationError::Invalid(error)) => error.errors().clone(),
        Err(error) => return Err(error),
    };
    validator.merge_decode_errors(&mut errors, failures);
    Err(ValidationError::Invalid(Box::new(
        ValidationException::new(errors),
    )))
}

fn bad_query(mut error: ValidationException) -> HttpError {
    error.status(StatusCode::BAD_REQUEST);
    HttpError::Validation(Box::new(error.render_inline()))
}
