use serde::Serialize;

use super::{HttpError, Response, ResponseOutput, StatusCode};

/// 将新建资源序列化为 JSON，并返回 HTTP 201。
#[derive(Debug, Clone, Copy, Default)]
#[must_use]
pub struct Created<T>(pub T);

impl<T: Serialize> ResponseOutput for Created<T> {
    fn into_response(self) -> Result<Response, HttpError> {
        Response::json(StatusCode::CREATED, self.0)
    }
}

/// 返回没有正文的 HTTP 204。
#[derive(Debug, Clone, Copy, Default)]
#[must_use]
pub struct NoContent;

impl From<NoContent> for Response {
    fn from(_: NoContent) -> Self {
        Self::no_content()
    }
}
