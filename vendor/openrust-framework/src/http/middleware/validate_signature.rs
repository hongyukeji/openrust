use crate::{
    contracts::http::Middleware,
    http::{HttpError, HttpFuture, BorrowedNext, Request, Response},
};

/// 校验绝对签名链接。签名无效或已过期时返回 403。
#[derive(Debug, Clone, Copy, Default)]
pub struct ValidateSignature;

impl ValidateSignature {
    #[must_use]
    pub fn ignore(names: impl IntoIterator<Item = impl Into<String>>) -> ValidateSignatureIgnoring {
        ValidateSignatureIgnoring::default().ignore(names)
    }
}

impl Middleware for ValidateSignature {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        validate(request, next, &[])
    }
}

/// 校验签名时允许指定的查询参数变化。
#[derive(Debug, Clone, Default)]
pub struct ValidateSignatureIgnoring {
    ignored: Vec<String>,
}

impl ValidateSignatureIgnoring {
    #[must_use]
    pub fn ignore(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.ignored.extend(names.into_iter().map(Into::into));
        self
    }
}

impl Middleware for ValidateSignatureIgnoring {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        validate(request, next, &self.ignored)
    }
}

fn validate<'a>(
    request: &'a mut Request,
    next: BorrowedNext<'a>,
    ignored: &'a [String],
) -> HttpFuture<'a, Result<Response, HttpError>> {
    Box::pin(async move {
        request.validate_signature(ignored)?;
        Ok(next.run(request).await)
    })
}
