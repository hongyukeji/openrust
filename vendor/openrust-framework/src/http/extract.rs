use std::future::Future;

use super::{HttpError, Request, RequestParts};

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
