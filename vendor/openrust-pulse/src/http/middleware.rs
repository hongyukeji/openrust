use openrust::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{Config, Facade, Gate},
};
pub struct Authorize;
impl Authorize {
    /// 与仪表盘入口共享环境和 Gate 检查。
    pub async fn allowed(request: &mut Request) -> Result<bool, HttpError> {
        let local = Config::get_facade_root()?.get("app.env") == Some("local".into());
        Ok(local || Gate::allows(request, "viewPulse", &[]).await?)
    }
}
impl Middleware for Authorize {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if !Self::allowed(request).await? {
                return Ok(Response::empty(StatusCode::FORBIDDEN));
            }
            Ok(next.run(request).await)
        })
    }
}
