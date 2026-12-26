use std::{
    ops::{Deref, DerefMut},
    sync::Arc,
};

use axum::{extract::FromRequestParts, response::Response as TransportResponse};
use http::request::Parts;
use serde::de::DeserializeOwned;

use crate::http::HttpError;

use super::params_de::{Failure, FailureKind, Parameters};

/// 将匹配的域名与路径参数解析为值、元组或具名结构体。
///
/// 元组按域名、路径的顺序读取。可选参数在没有值时解析为 `None`。
/// 参数值不合法时返回 404，处理器声明与路由参数不匹配时返回 500。
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Params<T>(pub T);

#[derive(Clone)]
pub(crate) struct MatchedParameters(pub(crate) Arc<[(String, String)]>);

#[derive(Clone)]
pub(crate) struct MatchedPathParameters {
    pub(crate) with_defaults: Arc<[(String, String)]>,
    pub(crate) raw: Option<Arc<[(String, String)]>>,
}

pub(crate) fn extract_path<T: DeserializeOwned>(parts: &Parts) -> Result<T, HttpError> {
    T::deserialize(Parameters(path_captures(parts)?)).map_err(path_error)
}

pub(crate) fn extract_optional_path<T: DeserializeOwned>(
    parts: &Parts,
) -> Result<Option<T>, HttpError> {
    let captures = path_captures(parts)?;
    match T::deserialize(Parameters(captures)) {
        Ok(value) => Ok(Some(value)),
        Err(error) if captures.is_empty() && error.kind == FailureKind::Arity => Ok(None),
        Err(error) => Err(path_error(error)),
    }
}

fn path_captures(parts: &Parts) -> Result<&[(String, String)], HttpError> {
    parts
        .extensions
        .get::<MatchedPathParameters>()
        .map(|captures| captures.with_defaults.as_ref())
        .ok_or_else(|| parameter_error("只能在匹配路由后提取 Path"))
}

fn path_error(error: Failure) -> HttpError {
    match error.kind {
        FailureKind::Arity | FailureKind::Unsupported => {
            parameter_error(format!("路由路径参数与处理器的 Path 声明不匹配：{error}"))
        }
        FailureKind::Field | FailureKind::Value => HttpError::InvalidRequest,
    }
}

impl<T: DeserializeOwned> Params<T> {
    fn extract(parts: &Parts) -> Result<Self, HttpError> {
        Self::extract_matched(parts.extensions.get::<MatchedParameters>())
    }

    pub(super) fn extract_matched(
        parameters: Option<&MatchedParameters>,
    ) -> Result<Self, HttpError> {
        let parameters =
            parameters.ok_or_else(|| parameter_error("只能在匹配路由后提取 Params"))?;
        parse(&parameters.0, |error| {
            format!("路由参数与处理器的 Params 声明不匹配：{error}")
        })
        .map(Self)
    }
}

impl<T, S> FromRequestParts<S> for Params<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = TransportResponse;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        Self::extract(parts).map_err(|error| error.bare_response().into())
    }
}

impl<T> Deref for Params<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Params<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

pub(crate) fn parse<T: DeserializeOwned>(
    parameters: &[(String, String)],
    describe: impl FnOnce(&dyn std::fmt::Display) -> String,
) -> Result<T, HttpError> {
    T::deserialize(Parameters(parameters)).map_err(|error| {
        if error.kind != FailureKind::Value {
            parameter_error(describe(&error))
        } else {
            HttpError::NotFound
        }
    })
}

pub(crate) fn parameter_error(message: impl Into<String>) -> HttpError {
    HttpError::Internal {
        source: Box::new(std::io::Error::other(message.into())),
    }
}
