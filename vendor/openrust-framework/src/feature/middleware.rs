use std::{fmt, future::Future, io, marker::PhantomData, sync::Arc};

use serde_json::Value as Json;

use crate::{
    auth::Authenticatable,
    contracts::{
        auth::Authenticatable as RequestUser, container::Container as _, http::Middleware,
        routing::Handler,
    },
    http::{HttpError, HttpFuture, Next, Request, Response, StatusCode},
    routing::IntoRouteHandler,
    support::facades::{Config, current_container},
};

use super::{Feature, Features, Global, HasFeatures, Memos, any};

/// 路由要求某项特性启用。支持全局特性及当前请求用户的特性。
#[derive(Clone)]
pub struct RequireFeature<F> {
    feature: F,
    otherwise: Option<Arc<dyn Handler>>,
}

impl<F: Feature<Scope: __RequestScope>> RequireFeature<F> {
    #[must_use]
    pub fn new(feature: F) -> Self {
        Self {
            feature,
            otherwise: None,
        }
    }

    /// 特性停用时运行此路由处理器。支持普通路由的请求参数和服务注入。
    #[must_use]
    pub fn otherwise<Args>(mut self, handler: impl IntoRouteHandler<Args>) -> Self {
        self.otherwise = Some(handler.into_route_handler());
        self
    }
}

impl<F: Feature> fmt::Debug for RequireFeature<F> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RequireFeature")
            .field("feature", &F::NAME)
            .field("otherwise", &self.otherwise.is_some())
            .finish()
    }
}

impl<F: Feature<Scope: __RequestScope>> Middleware for RequireFeature<F> {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let user = F::Scope::of(request).await?;
            let features = Features {
                scope: user.as_ref(),
            };
            if features.active(self.feature).await? {
                return Ok(next.run(request).await);
            }
            if let Some(handler) = &self.otherwise {
                return handler.handle(request).await;
            }
            let status = StatusCode::BAD_REQUEST;
            let error = if Config::boolean_with_default("app.debug", false)? {
                crate::abort_with(status, format!("特性 `{}` 尚未启用", F::NAME))
            } else {
                crate::abort(status)
            };
            Err(error.into())
        })
    }
}

#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`RequireFeature` 无法从请求取得 `{Self}` 作用域",
    note = "为其他作用域编写中间件，先解析作用域，再调用 `scope.features().active(..)`"
)]
pub trait __RequestScope: HasFeatures {
    fn of(request: &mut Request) -> impl Future<Output = Result<Option<Self>, HttpError>> + Send;
}

#[diagnostic::do_not_recommend]
impl<U: Authenticatable + RequestUser> __RequestScope for U {
    async fn of(request: &mut Request) -> Result<Option<Self>, HttpError> {
        Ok(request.user_as::<U>(None).await?)
    }
}

impl __RequestScope for Global {
    async fn of(_request: &mut Request) -> Result<Option<Self>, HttpError> {
        Ok(Some(Self))
    }
}

/// 在一个请求内批量加载用户和全局特性，供 Blade 的 `feature(name)` 使用。
pub struct ShareFeatures<U>(PhantomData<fn() -> U>);

impl<U: Authenticatable + RequestUser> ShareFeatures<U> {
    #[must_use]
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

impl<U: Authenticatable + RequestUser> Default for ShareFeatures<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U> fmt::Debug for ShareFeatures<U> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "ShareFeatures<{}>", std::any::type_name::<U>())
    }
}

impl<U: Authenticatable + RequestUser> Middleware for ShareFeatures<U> {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: Next<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let user = U::of(request).await?;
            let values = any::shared_for(user.as_ref()).await?;
            let container = current_container()
                .ok_or(crate::contracts::container::BindingResolutionError::FacadeNotSet)?;
            container.make::<Memos>()?.share(values);
            Ok(next.run(request).await)
        })
    }
}

pub(crate) fn template_value(name: &str) -> io::Result<Json> {
    let value = current_container()
        .and_then(|container| container.make::<Memos>().ok())
        .and_then(|memos| memos.shared_value(name))
        .ok_or_else(|| io::Error::other("Blade 的 feature() 需要当前路由启用 ShareFeatures"))?;
    if let Some(value) = value {
        return Ok(value);
    }
    if any::find(name).is_some() {
        return Err(io::Error::other(format!(
            "特性 `{name}` 不属于当前用户或全局作用域"
        )));
    }
    let normalized = name.replace('-', "_");
    let similar = any::defined().find(|flag| flag.name().replace('-', "_") == normalized);
    Err(io::Error::other(match similar {
        Some(flag) => format!("未知特性 `{name}`，是否指 `{}`？", flag.name()),
        None => format!("未知特性 `{name}`"),
    }))
}
