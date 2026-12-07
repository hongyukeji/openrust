use std::{fmt, future::Future, sync::Arc};

use crate::{
    auth::Authenticatable,
    contracts::{auth::Authenticatable as RequestUser, http::Middleware, routing::Handler},
    http::{HttpError, HttpFuture, Next, Request, Response, StatusCode},
    routing::IntoRouteHandler,
    support::facades::Config,
};

use super::{Feature, Features, Global, HasFeatures};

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
