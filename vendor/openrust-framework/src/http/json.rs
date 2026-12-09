use std::ops::{Deref, DerefMut};

use crate::validation::{
    FromInput, ValidationException, decode_exact_json, decode_json_with_passwords,
    secret_paths::SecretPaths,
};
use serde::{Serialize, de::DeserializeOwned};

use super::{Body, HeaderMap, HttpError, Request, Response, ResponseOutput, StatusCode, abort};

mod literal;
pub(crate) use literal::parse_json_value;

/// 类型化 JSON 正文，也可作为路由的 JSON 响应。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[must_use]
pub struct Json<T>(pub T);

impl<T> Deref for Json<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T> DerefMut for Json<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.0
    }
}

impl<T> From<T> for Json<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T: Serialize> ResponseOutput for Json<T> {
    fn into_response(self) -> Result<Response, HttpError> {
        Response::json(StatusCode::OK, self.0)
    }
}

impl<T: Serialize> axum::response::IntoResponse for Json<T> {
    fn into_response(self) -> axum::response::Response {
        ResponseOutput::into_response(self)
            .unwrap_or_else(|error| error.bare_response())
            .into()
    }
}

impl<T: DeserializeOwned> Json<T> {
    pub(crate) async fn from_body(request: &mut Request) -> Result<Self, HttpError> {
        if !request.has_json_content_type() {
            return Err(abort(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "请求正文必须使用 JSON 格式。",
                HeaderMap::new(),
            ));
        }
        request.json_as().await.map(Self)
    }
}

impl<S: Send + Sync, T: DeserializeOwned> axum::extract::FromRequest<S> for Json<T> {
    type Rejection = axum::response::Response;

    async fn from_request(request: ::http::Request<Body>, _: &S) -> Result<Self, Self::Rejection> {
        Self::from_body(&mut request.into())
            .await
            .map_err(native_rejection)
    }
}

pub(crate) fn native_rejection(error: HttpError) -> axum::response::Response {
    if let HttpError::Validation(exception) = &error {
        let data = serde_json::json!({
            "message": exception.message(),
            "errors": exception.errors().messages(),
        });
        return Response::json(error.status(), data)
            .unwrap_or_else(|_| error.bare_response())
            .into();
    }
    error.bare_response().into()
}

impl Request {
    /// 解码已读取的 JSON 正文。借用请求的中间件可先调用 `load_input`。
    pub fn json<T: FromInput>(&self) -> Result<T, HttpError> {
        let input = self.buffered_json_decode_input()?;
        let (decoded, passwords) = decode_json_with_passwords(&input.value, input.original);
        let password_errors = SecretPaths::json_password_errors::<T>(self, &input.value, passwords);
        if password_errors.is_empty() {
            return decoded;
        }
        let mut errors = match decoded {
            Ok(_) => Default::default(),
            Err(HttpError::Validation(exception)) => exception.errors().clone(),
            Err(error) => return Err(error),
        };
        for (field, messages) in password_errors.messages() {
            if !errors.has(field.as_str()) {
                for message in messages {
                    errors.add(field, message);
                }
            }
        }
        Err(HttpError::Validation(Box::new(
            ValidationException::new(errors).render_inline(),
        )))
    }

    /// 从 JSON 正文反序列化一个值，不合并查询参数。
    pub async fn json_as<T: DeserializeOwned>(&mut self) -> Result<T, HttpError> {
        let input = self.json_decode_input().await?;
        decode_exact_json(&input.value, input.original)
    }
}
