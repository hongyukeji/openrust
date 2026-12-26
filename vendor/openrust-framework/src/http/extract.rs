use std::future::Future;

use http::{HeaderMap, Method, Uri, Version};
use serde::de::DeserializeOwned;

use crate::{
    config::{ConfigSection, Section},
    container::{__ServiceDependency, Container, Inject},
    contracts::container::BindingResolutionError,
};

use super::{Body, HttpError, HttpResponseException, Request, RequestParts};

/// 提取器只使用发起请求的应用，不回退到其他应用的全局容器。
#[derive(Clone)]
pub(crate) struct RequestServices(pub(crate) std::sync::Weak<Container>);

async fn service_from_parts<T: __ServiceDependency>(parts: &RequestParts) -> Result<T, HttpError> {
    let container = parts
        .extensions
        .get::<RequestServices>()
        .and_then(|services| services.0.upgrade())
        .ok_or(BindingResolutionError::FacadeNotSet)?;
    T::resolve(&container).await.map_err(Into::into)
}

impl<S, T> axum::extract::FromRequestParts<S> for Inject<T>
where
    S: Send + Sync,
    T: ?Sized + Send + Sync + 'static,
{
    type Rejection = axum::response::Response;

    async fn from_request_parts(parts: &mut RequestParts, _: &S) -> Result<Self, Self::Rejection> {
        service_from_parts(parts)
            .await
            .map_err(super::native_rejection)
    }
}

impl<S: Send + Sync, T: ConfigSection> axum::extract::FromRequestParts<S> for Section<T> {
    type Rejection = axum::response::Response;

    async fn from_request_parts(parts: &mut RequestParts, _: &S) -> Result<Self, Self::Rejection> {
        service_from_parts(parts)
            .await
            .map_err(super::native_rejection)
    }
}

/// 从当前请求的元数据提取处理器参数。
pub trait FromRequestParts: Send + Sized + 'static {
    fn from_request_parts(
        parts: &mut RequestParts,
    ) -> impl Future<Output = Result<Self, HttpError>> + Send;
}

/// 从当前请求提取处理器参数，可读取正文。正文抽取器只放在参数末尾。
pub trait FromRequest: Send + Sized + 'static {
    /// 是否在 Precognition 请求中执行抽取。处理器动作仍会跳过。
    const VALIDATES: bool = false;

    fn from_request(request: &mut Request) -> impl Future<Output = Result<Self, HttpError>> + Send;
}

/// 将 Axum 的请求部件抽取器接入原生路由。
pub struct AxumParts<T>(pub T);

impl<T: axum::extract::FromRequestParts<()> + Send + 'static> FromRequestParts for AxumParts<T> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        super::axum_path::install(&mut parts.extensions).await?;
        axum_parts(parts).await.map(Self)
    }
}

/// 在应用的正文大小限制内执行 Axum 正文抽取器。
pub struct AxumBody<T>(pub T);

/// 临时借用请求部件，在完成或取消后归还。
pub(crate) struct RequestPartsGuard<'a> {
    parts: &'a mut RequestParts,
    request: Option<Request>,
}

impl<'a> RequestPartsGuard<'a> {
    pub(crate) fn new(parts: &'a mut RequestParts) -> Self {
        let placeholder = ::http::Request::new(()).into_parts().0;
        let owned = std::mem::replace(parts, placeholder);
        Self {
            parts,
            request: Some(Request::from_parts(owned, Body::empty())),
        }
    }

    pub(crate) fn request(&mut self) -> &mut Request {
        self.request.as_mut().expect("抽取器尚未归还请求部件")
    }
}

impl Drop for RequestPartsGuard<'_> {
    fn drop(&mut self) {
        if let Some(request) = self.request.take() {
            *self.parts = request.into_parts().0;
        }
    }
}

impl<T: axum::extract::FromRequest<()> + Send + 'static> FromRequest for AxumBody<T> {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        axum_body(request, true).await.map(Self)
    }
}

async fn axum_body<T: axum::extract::FromRequest<()>>(
    request: &mut Request,
    with_path: bool,
) -> Result<T, HttpError> {
    let mut transport = request.to_http_request().await?.map(Body::from);
    if with_path {
        super::axum_path::install(transport.extensions_mut()).await?;
    }
    // 请求正文已按框架生效的限额完整读取。
    axum::extract::DefaultBodyLimit::disable().apply(&mut transport);
    T::from_request(transport, &())
        .await
        .map_err(axum_rejection)
}

async fn axum_form<T: axum::extract::FromRequest<()>>(
    request: &mut Request,
) -> Result<T, HttpError> {
    if request.method() == Method::GET {
        let transport = http::Request::from_parts(request.parts().clone(), Body::empty());
        return T::from_request(transport, &())
            .await
            .map_err(axum_rejection);
    }
    axum_body(request, false).await
}

impl<T: DeserializeOwned + Send + 'static> FromRequestParts for axum::extract::Query<T> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for axum::extract::RawQuery {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for axum::extract::OriginalUri {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for axum::extract::MatchedPath {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for Option<axum::extract::MatchedPath> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for axum::extract::NestedPath {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for Method {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for Uri {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for Version {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for HeaderMap {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl FromRequestParts for RequestParts {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        AxumParts::<Self>::from_request_parts(parts)
            .await
            .map(|value| value.0)
    }
}

impl FromRequestParts for http::Extensions {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        AxumParts::<Self>::from_request_parts(parts)
            .await
            .map(|value| value.0)
    }
}

impl<T: axum::extract::FromRef<()> + Send + 'static> FromRequestParts for axum::extract::State<T> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl<T: Clone + Send + Sync + 'static> FromRequestParts for axum::extract::ConnectInfo<T> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl<T: Clone + Send + Sync + 'static> FromRequestParts for axum::Extension<T> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

impl<T: Clone + Send + Sync + 'static> FromRequestParts for Option<axum::Extension<T>> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        axum_parts(parts).await
    }
}

async fn axum_parts<T: axum::extract::FromRequestParts<()>>(
    parts: &mut RequestParts,
) -> Result<T, HttpError> {
    T::from_request_parts(parts, &())
        .await
        .map_err(axum_rejection)
}

impl<T: DeserializeOwned + Send + 'static> FromRequestParts for axum::extract::Path<T> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        crate::routing::params::extract_path(parts).map(Self)
    }
}

impl<T: DeserializeOwned + Send + 'static> FromRequestParts for Option<axum::extract::Path<T>> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        crate::routing::params::extract_optional_path(parts)
            .map(|path| path.map(axum::extract::Path))
    }
}

impl FromRequestParts for axum::extract::RawPathParams {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        AxumParts::<Self>::from_request_parts(parts)
            .await
            .map(|value| value.0)
    }
}

impl<T: DeserializeOwned + Send + 'static> FromRequest for axum::Form<T> {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        axum_form(request).await
    }
}

impl FromRequest for axum::extract::RawForm {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        axum_form(request).await
    }
}

impl<T: DeserializeOwned + Send + 'static> FromRequest for axum::Json<T> {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        axum_body(request, false).await
    }
}

impl FromRequest for axum::body::Bytes {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        axum_body(request, false).await
    }
}

impl FromRequest for bytes::BytesMut {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        axum_body(request, false).await
    }
}

impl FromRequest for String {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        axum_body(request, false).await
    }
}

impl FromRequest for axum::extract::Request {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let mut transport = request.for_transport_handler()?;
        super::axum_path::install(transport.extensions_mut()).await?;
        axum::extract::DefaultBodyLimit::disable().apply(&mut transport);
        Ok(transport)
    }
}

impl FromRequest for Body {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        Ok(request.for_transport_handler()?.into_body())
    }
}

fn axum_rejection(rejection: impl axum::response::IntoResponse) -> HttpError {
    HttpResponseException::from_extractor(rejection.into_response().into()).into()
}
