use std::sync::Arc;

use crate::{
    contracts::http::Middleware,
    http::{HttpError, HttpFuture, BorrowedNext, Request, Response},
};

/// 普通正文及 multipart 普通字段合计的字节限制。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitBody(Option<usize>);

impl LimitBody {
    #[must_use]
    pub const fn bytes(bytes: usize) -> Self {
        Self(Some(bytes))
    }

    #[must_use]
    pub const fn megabytes(megabytes: usize) -> Self {
        Self::bytes(megabytes.saturating_mul(1024 * 1024))
    }

    #[must_use]
    pub const fn none() -> Self {
        Self(None)
    }
}

impl Middleware for LimitBody {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move { Ok(next.run(request).await) })
    }
}

/// 包括上传文件和边界在内的 multipart 正文字节限制。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LimitUploads(Option<usize>);

impl LimitUploads {
    #[must_use]
    pub const fn bytes(bytes: usize) -> Self {
        Self(Some(bytes))
    }

    #[must_use]
    pub const fn megabytes(megabytes: usize) -> Self {
        Self::bytes(megabytes.saturating_mul(1024 * 1024))
    }

    #[must_use]
    pub const fn none() -> Self {
        Self(None)
    }
}

impl Middleware for LimitUploads {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move { Ok(next.run(request).await) })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BodyLimits {
    body: Option<LimitBody>,
    upload: Option<LimitUploads>,
}

impl BodyLimits {
    pub(crate) fn closest(stack: &[Arc<dyn Middleware>]) -> Self {
        Self {
            body: super::closest_limit(stack),
            upload: super::closest_limit(stack),
        }
    }

    pub(crate) fn or(self, outer: Self) -> Self {
        Self {
            body: self.body.or(outer.body),
            upload: self.upload.or(outer.upload),
        }
    }

    pub(crate) fn body(self) -> Option<Option<usize>> {
        self.body.map(|limit| limit.0)
    }

    pub(crate) fn upload(self) -> Option<Option<usize>> {
        self.upload.map(|limit| limit.0)
    }
}
