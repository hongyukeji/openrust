use std::ops::{Deref, DerefMut};

use serde::{Serialize, de::DeserializeOwned};
use serde_path_to_error::Segment;

use crate::{support::MessageBag, validation::ValidationException};

use super::{Body, HeaderMap, HttpError, Request, Response, ResponseOutput, StatusCode, abort};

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
        Self::from_body(&mut request.into()).await.map_err(|error| {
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
        })
    }
}

impl Request {
    /// 从 JSON 正文反序列化一个值，不合并查询参数。
    pub async fn json_as<T: DeserializeOwned>(&mut self) -> Result<T, HttpError> {
        let value = self.json_body_value().await?;
        decode_json(value)
    }
}

fn decode_json<T: DeserializeOwned>(value: &serde_json::Value) -> Result<T, HttpError> {
    serde_path_to_error::deserialize(value).map_err(|error| {
        let mut path = Vec::new();
        for segment in error.path() {
            match segment {
                Segment::Map { key } => path.push(key.clone()),
                Segment::Seq { index } => path.push(index.to_string()),
                Segment::Enum { variant } => path.push(variant.clone()),
                Segment::Unknown => {}
            }
        }
        let message = error.inner().to_string();
        // Serde 的结构体缺字段错误通常绑定在父对象路径。
        let missing = message
            .strip_prefix("missing field `")
            .and_then(|field| field.strip_suffix('`'));
        if let Some(field) = missing {
            path.push(field.to_owned());
        }
        let key = if path.is_empty() {
            "body".into()
        } else {
            path.join(".")
        };
        let mut errors = MessageBag::default();
        let message = if missing.is_some() {
            format!("{key} 字段不能为空。")
        } else {
            format!("{key} 字段不符合预期类型。")
        };
        errors.add(key, message);
        HttpError::Validation(Box::new(ValidationException::new(errors).render_inline()))
    })
}
