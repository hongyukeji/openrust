use crate::{
    contracts::http::Middleware,
    http::{BodyTimeout, BorrowedNext, HttpError, HttpFuture, Request, Response},
};

/// 在路由匹配前应用 POST 请求的方法覆写。
#[derive(Clone, Copy, Debug, Default)]
pub struct SpoofMethods;

#[derive(Clone, Copy)]
pub(crate) struct MethodOverrideApplied;

impl Middleware for SpoofMethods {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if request.extension::<MethodOverrideApplied>().is_none() {
                let timeout = request
                    .extension::<BodyTimeout>()
                    .copied()
                    .unwrap_or_default();
                timeout.within(request.apply_method_override()).await?;
                request.extensions_mut().insert(MethodOverrideApplied);
            }
            Ok(next.run(request).await)
        })
    }
}
