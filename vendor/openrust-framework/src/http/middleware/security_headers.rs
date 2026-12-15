use ::http::{HeaderValue, header};

use crate::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
};

/// 为响应补充默认安全头，保留应用显式指定的值。
#[derive(Debug, Clone, Copy, Default)]
pub struct SecurityHeaders;

impl SecurityHeaders {
    pub(crate) fn apply(response: &mut Response) {
        let headers = &mut response.parts_mut().headers;
        headers
            .entry(header::X_FRAME_OPTIONS)
            .or_insert(HeaderValue::from_static("SAMEORIGIN"));
        headers
            .entry(header::X_CONTENT_TYPE_OPTIONS)
            .or_insert(HeaderValue::from_static("nosniff"));
    }
}

impl Middleware for SecurityHeaders {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let mut response = next.run(request).await;
            Self::apply(&mut response);
            Ok(response)
        })
    }
}
