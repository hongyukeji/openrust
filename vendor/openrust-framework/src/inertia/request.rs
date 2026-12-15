use crate::http::{Body, HttpError, Request, Response, StatusCode};

use super::{Config, IntoProp, IntoProps, Page, ProtocolInertia, ValidationErrors};

/// 当前 HTTP 请求的 Inertia 状态。克隆共享本次请求的属性、闪存和渲染配置。
#[derive(Clone, Debug)]
pub struct Inertia(pub(super) ProtocolInertia);

impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Inertia {
    type Rejection = ::inertia::axum::MissingInertiaLayer;

    async fn from_request_parts(
        parts: &mut crate::http::RequestParts,
        state: &S,
    ) -> Result<Self, Self::Rejection> {
        if let Some(current) = parts.extensions.get::<Self>() {
            return Ok(current.clone());
        }
        // 独立 Axum 路由由协议层直接安装句柄。
        <ProtocolInertia as axum::extract::FromRequestParts<S>>::from_request_parts(parts, state)
            .await
            .map(Self)
    }
}

impl<S: Send + Sync> axum::extract::OptionalFromRequestParts<S> for Inertia {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut crate::http::RequestParts,
        state: &S,
    ) -> Result<Option<Self>, Self::Rejection> {
        if let Some(current) = parts.extensions.get::<Self>() {
            return Ok(Some(current.clone()));
        }
        <ProtocolInertia as axum::extract::OptionalFromRequestParts<S>>::from_request_parts(
            parts, state,
        )
        .await
        .map(|current| current.map(Self))
    }
}

impl Inertia {
    pub(crate) fn current() -> Result<Self, HttpError> {
        super::current().map(Self)
    }

    pub fn config(&self) -> &Config {
        self.0.config()
    }

    pub fn render(&self, component: impl Into<String>, props: impl IntoProps) -> Page {
        Page(Ok(self.0.render(component, props)), StatusCode::OK)
    }

    pub fn share(&self, key: impl Into<String>, value: impl IntoProp) -> &Self {
        self.0.share(key, value);
        self
    }

    pub fn flash(&self, key: impl Into<String>, value: impl serde::Serialize) -> &Self {
        self.0.flash(key, value);
        self
    }

    pub fn with_errors(&self, errors: impl Into<ValidationErrors>) -> &Self {
        self.0.with_errors(errors);
        self
    }

    pub fn with_errors_in(
        &self,
        bag: impl Into<String>,
        errors: impl Into<ValidationErrors>,
    ) -> &Self {
        self.0.with_errors_in(bag, errors);
        self
    }

    pub fn clear_history(&self) -> &Self {
        self.0.clear_history();
        self
    }

    pub fn preserve_fragment(&self) -> &Self {
        self.0.preserve_fragment();
        self
    }

    pub fn encrypt_history(&self, encrypt: bool) -> &Self {
        self.0.encrypt_history(encrypt);
        self
    }

    pub fn back(&self) -> Response {
        self.0.back().map(Body::from).into()
    }

    pub fn back_with_errors(&self, errors: impl Into<ValidationErrors>) -> Response {
        self.0.back_with_errors(errors).map(Body::from).into()
    }

    pub fn location(&self, url: impl AsRef<str>) -> Response {
        self.0.location(url).map(Body::from).into()
    }
}

impl Request {
    /// 从当前请求读取 Inertia 句柄。未经过对应中间件的路由返回空值。
    pub fn inertia(&self) -> Option<Inertia> {
        self.extensions().get::<Inertia>().cloned()
    }
}
