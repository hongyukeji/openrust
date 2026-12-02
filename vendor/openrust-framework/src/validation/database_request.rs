use crate::{
    database::{Value, eloquent::Model, query::ColumnBinding},
    http::{HttpError, HttpFuture, Request},
    routing::RouteModel,
};

use super::ValidationError;

pub(super) type RouteKey =
    fn(&Request, &str) -> HttpFuture<'static, Result<(&'static str, Value), HttpError>>;

pub(super) fn route_key<M: Model + RouteModel>(
    request: &Request,
    parameter: &str,
) -> HttpFuture<'static, Result<(&'static str, Value), HttpError>> {
    let lookup = request.model::<M>(parameter);
    Box::pin(async move {
        let model = lookup.await?;
        let value = model.get_key().cloned().unwrap_or(Value::Null);
        Ok((model.get_key_name(), value))
    })
}

#[doc(hidden)]
pub fn route_filter_key<M: Model + RouteModel>(
    request: &Request,
    parameter: &str,
) -> HttpFuture<'static, Result<ColumnBinding, HttpError>> {
    let key = route_key::<M>(request, parameter);
    Box::pin(async move {
        let (_, key) = key.await?;
        if key == Value::Null {
            return Err(HttpError::NotFound);
        }
        Ok(ColumnBinding(key))
    })
}

/// 将路由或请求错误原样交给 HTTP 处理器。
#[derive(Debug)]
pub(crate) struct RequestRuleError(pub(crate) HttpError);

impl std::fmt::Display for RequestRuleError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(formatter)
    }
}

impl std::error::Error for RequestRuleError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

pub(super) fn request_error(error: HttpError) -> ValidationError {
    ValidationError::Execution {
        source: Box::new(RequestRuleError(error)),
    }
}

pub(super) fn missing_request(rule: &str) -> ValidationError {
    ValidationError::Execution {
        source: std::io::Error::other(format!("规则 {rule} 需要当前 HTTP 请求")).into(),
    }
}
