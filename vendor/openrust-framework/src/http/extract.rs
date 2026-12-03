use std::future::Future;

use serde::de::DeserializeOwned;

use super::{Body, HttpError, HttpResponseException, Request, RequestParts};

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
        T::from_request_parts(parts, &())
            .await
            .map(Self)
            .map_err(axum_rejection)
    }
}

/// 在应用的正文大小限制内执行 Axum 正文抽取器。
pub struct AxumBody<T>(pub T);

impl<T: axum::extract::FromRequest<()> + Send + 'static> FromRequest for AxumBody<T> {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        let mut transport = request.to_http_request().await?.map(Body::from);
        if request.has_explicit_body_limit() {
            // 已按显式路由约束收集完成。避免应用 Axum 固定的默认缓冲限额。
            axum::extract::DefaultBodyLimit::disable().apply(&mut transport);
        }
        T::from_request(transport, &())
            .await
            .map(Self)
            .map_err(axum_rejection)
    }
}

impl<T: DeserializeOwned + Send + 'static> FromRequestParts for axum::extract::Query<T> {
    async fn from_request_parts(parts: &mut RequestParts) -> Result<Self, HttpError> {
        AxumParts::<Self>::from_request_parts(parts)
            .await
            .map(|value| value.0)
    }
}

impl<T: DeserializeOwned + Send + 'static> FromRequest for axum::Form<T> {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        AxumBody::<Self>::from_request(request)
            .await
            .map(|value| value.0)
    }
}

impl<T: DeserializeOwned + Send + 'static> FromRequest for axum::Json<T> {
    async fn from_request(request: &mut Request) -> Result<Self, HttpError> {
        AxumBody::<Self>::from_request(request)
            .await
            .map(|value| value.0)
    }
}

fn axum_rejection(rejection: impl axum::response::IntoResponse) -> HttpError {
    HttpResponseException::from_extractor(rejection.into_response().into()).into()
}
