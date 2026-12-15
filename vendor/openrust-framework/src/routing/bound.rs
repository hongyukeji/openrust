use std::{
    any::{TypeId, type_name},
    collections::HashMap,
    future::Future,
    ops::{Deref, DerefMut},
    sync::{Arc, Mutex, OnceLock},
};

use axum::{extract::FromRequestParts, response::Response as TransportResponse};
use serde::de::DeserializeOwned;
use tokio::sync::OnceCell;

use crate::{
    container::ParameterValue,
    database::{
        eloquent::{Column, IntoColumnValue, Model},
        query::Conditions,
    },
    http::{HttpError, Request, RequestParts},
    url::RouteParam,
};

use super::{
    UrlError, UrlResult, UrlValue,
    params::{MatchedParameters, parameter_error, parse},
};

/// 通过路由参数读取记录。处理器可使用 `Bound<T>`，也可从请求按名称读取。
pub trait RouteModel: Clone + Send + Sync + 'static {
    const PARAMETER: &'static str;

    type Key: DeserializeOwned + Send + 'static;

    fn find(key: Self::Key) -> impl Future<Output = Result<Option<Self>, HttpError>> + Send;

    #[doc(hidden)]
    fn __find_in_route<'a>(
        parameter: &'a __Parameter,
        _parents: &'a [__Parameter],
    ) -> impl Future<Output = Result<Option<Self>, HttpError>> + Send + 'a {
        async move {
            if let Some(field) = &parameter.field {
                return Err(parameter_error(format!(
                    "路由模型 `{}` 未声明如何按字段 `{field}` 查找",
                    type_name::<Self>()
                )));
            }

            let key = parse(
                &[(parameter.name.clone(), parameter.value.clone())],
                |error| format!("路由参数 `{}` 与模型键不匹配：{error}", parameter.name),
            )?;
            Self::find(key).await
        }
    }

    #[doc(hidden)]
    fn __find_with_lookup<'a>(
        parameter: &'a __Parameter,
        parents: &'a [__Parameter],
        _lookup: &'a RouteModelLookup,
    ) -> impl Future<Output = Result<Option<Self>, HttpError>> + Send + 'a {
        Self::__find_in_route(parameter, parents)
    }
}

#[doc(hidden)]
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct __Parameter {
    pub name: String,
    pub value: String,
    pub field: Option<String>,
}

#[doc(hidden)]
pub async fn __extract_route_model<T: RouteModel>(parts: &RequestParts) -> Result<T, HttpError> {
    find(parts, T::PARAMETER).await
}

#[doc(hidden)]
pub struct __RouteColumn<M, T>(pub Column<M, T>);

#[doc(hidden)]
pub trait __RouteColumnCondition<T> {
    fn condition(self, parameter: &__Parameter) -> Result<Conditions, HttpError>;

    fn parameter(self, field: &str, value: &T) -> UrlResult<Option<UrlValue<'static>>>;
}

impl<M, T> __RouteColumnCondition<T> for &&__RouteColumn<M, T>
where
    T: DeserializeOwned + RouteParam + IntoColumnValue<T>,
{
    fn condition(self, parameter: &__Parameter) -> Result<Conditions, HttpError> {
        let value: T = parse(
            &[(parameter.name.clone(), parameter.value.clone())],
            |error| format!("路由参数 `{}` 与模型字段不匹配，{error}", parameter.name),
        )?;
        Ok(self.0.eq(value))
    }

    fn parameter(self, field: &str, value: &T) -> UrlResult<Option<UrlValue<'static>>> {
        let value = value
            .__to_route_field(Some(field))
            .map_err(UrlError::ModelRouteField)?;
        Ok(Some(UrlValue::String(value)))
    }
}

impl<M, T> __RouteColumnCondition<T> for &__RouteColumn<M, T> {
    fn condition(self, parameter: &__Parameter) -> Result<Conditions, HttpError> {
        Err(parameter_error(format!(
            "模型字段 `{}` 无法从路由参数 `{}` 读取",
            self.0.name(),
            parameter.name
        )))
    }

    fn parameter(self, field: &str, _: &T) -> UrlResult<Option<UrlValue<'static>>> {
        Err(UrlError::ModelRouteField(format!(
            "路由模型 `{}` 的字段 `{field}` 无法生成 URL 参数",
            type_name::<M>()
        )))
    }
}

#[doc(hidden)]
pub fn __unknown_route_field<M: Model>(field: &str) -> HttpError {
    parameter_error(__unknown_model_field::<M>(field))
}

#[doc(hidden)]
pub fn __unknown_model_field<M: Model>(field: &str) -> String {
    format!("路由模型 `{}` 没有字段 `{field}`", type_name::<M>())
}

/// 已从路由加载的记录。非法键或记录缺失返回 404。
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Bound<T>(pub T);

impl<T> Deref for Bound<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Bound<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T: RouteModel, S: Send + Sync> FromRequestParts<S> for Bound<T> {
    type Rejection = TransportResponse;

    async fn from_request_parts(parts: &mut RequestParts, _: &S) -> Result<Self, Self::Rejection> {
        find(parts, T::PARAMETER)
            .await
            .map(Self)
            .map_err(|error| error.bare_response().into())
    }
}

impl Request {
    /// 按路由参数名查找记录。与同一请求中的其他查找及 `Bound` 共享结果。
    pub fn model<T: RouteModel>(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<T, HttpError>> + Send + use<T> {
        let record = self.resolve_route_record::<T>(name);
        async move { Ok((*record.await?.downcast::<T>()?).clone()) }
    }

    pub(crate) fn resolve_route_record<T: RouteModel>(
        &self,
        name: &str,
    ) -> impl Future<Output = Result<ParameterValue, HttpError>> + Send + use<T> {
        let existing = self.route_binding_value(name).cloned();
        let lookup = RouteModelLookup::from_parts(self.parts()).cloned();
        let name = name.to_owned();
        async move {
            match existing {
                Some(value) => Ok(value),
                None => lookup?.record::<T>(&name).await,
            }
        }
    }
}

async fn find<T: RouteModel>(parts: &RequestParts, name: &str) -> Result<T, HttpError> {
    RouteModelLookup::from_parts(parts)?.find(name).await
}

#[derive(Clone)]
#[doc(hidden)]
pub struct RouteModelLookup(Arc<MatchedModels>);

struct MatchedModels {
    parameters: MatchedParameters,
    fields: Arc<[(String, Option<String>)]>,
    located: OnceLock<Vec<__Parameter>>,
    scope_bindings: Option<bool>,
    loaded: OnceLock<Mutex<LoadedModels>>,
}

#[derive(Default)]
struct LoadedModels {
    bound: HashMap<String, ParameterValue>,
    looked_up: HashMap<(usize, TypeId), Arc<ModelResult>>,
}

type ModelResult = OnceCell<Option<ParameterValue>>;

impl RouteModelLookup {
    pub(crate) fn new(
        parameters: MatchedParameters,
        fields: Arc<[(String, Option<String>)]>,
        scope_bindings: Option<bool>,
    ) -> Self {
        Self(Arc::new(MatchedModels {
            parameters,
            fields,
            located: OnceLock::new(),
            scope_bindings,
            loaded: OnceLock::new(),
        }))
    }

    pub(super) fn from_parts(parts: &RequestParts) -> Result<&Self, HttpError> {
        parts
            .extensions
            .get::<Self>()
            .ok_or_else(|| parameter_error("尚未匹配带参数的路由，无法查找路由模型"))
    }

    fn loaded(&self) -> std::sync::MutexGuard<'_, LoadedModels> {
        self.0
            .loaded
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub(crate) fn set_bound(&self, name: &str, model: &ParameterValue) {
        self.loaded().bound.insert(name.to_owned(), model.clone());
    }

    #[doc(hidden)]
    pub async fn find<T: RouteModel>(&self, name: &str) -> Result<T, HttpError> {
        Ok((*self.record::<T>(name).await?.downcast::<T>()?).clone())
    }

    async fn record<T: RouteModel>(&self, name: &str) -> Result<ParameterValue, HttpError> {
        let parameters = self.0.located.get_or_init(|| {
            self.0
                .parameters
                .0
                .iter()
                .map(|(name, value)| __Parameter {
                    name: name.clone(),
                    value: value.clone(),
                    field: self
                        .0
                        .fields
                        .iter()
                        .find(|(parameter, _)| parameter == name)
                        .and_then(|(_, field)| field.clone()),
                })
                .collect()
        });
        let index = parameters
            .iter()
            .position(|parameter| parameter.name == name)
            .ok_or_else(|| parameter_error(format!("路由没有参数 `{name}`，无法查找模型")))?;

        let entry = {
            let mut loaded = self.loaded();
            if let Some(value) = loaded.bound.get(name) {
                return Ok(value.clone());
            }
            loaded
                .looked_up
                .entry((index, TypeId::of::<T>()))
                .or_default()
                .clone()
        };
        let parameter = &parameters[index];
        let preceding = &parameters[..index];
        let parents = if self.scopes(parameter) {
            let first = preceding
                .iter()
                .rposition(|parent| !self.scopes(parent))
                .unwrap_or(0);
            &preceding[first..]
        } else {
            &[]
        };
        let model = entry
            .get_or_try_init(|| async {
                T::__find_with_lookup(parameter, parents, self)
                    .await
                    .map(|record| record.map(ParameterValue::new))
            })
            .await?
            .as_ref()
            .ok_or(HttpError::NotFound)?;
        Ok(model.clone())
    }

    fn scopes(&self, parameter: &__Parameter) -> bool {
        self.0.scope_bindings.unwrap_or(parameter.field.is_some())
    }
}
