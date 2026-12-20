//! 只为显式选择令牌认证的资源登记独立入口。会话路由和 CSRF 保持不变。
use openrust::{
    contracts::http::Middleware,
    http::{BorrowedNext, HttpError, HttpFuture, Request, Response},
    routing::RouteGroup,
    support::facades::{Auth, Gate},
};

pub(crate) fn group() -> RouteGroup {
    let group = RouteGroup::new()
        .prefix("admin/token/v1")
        .middleware_name("auth:sanctum");
    #[cfg(feature = "activitylog")]
    let group = group.middleware(crate::audit::Audit);
    group.middleware(PersonalToken)
}

struct PersonalToken;
impl Middleware for PersonalToken {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            // 不把第一方会话、其他凭据来源或混合身份当作个人令牌。
            if request.bearer_token().is_none()
                || request.headers().get_all("authorization").iter().count() != 1
                || request.headers().contains_key("cookie")
            {
                return Err(HttpError::Unauthenticated);
            }
            let user = Auth::user(request)
                .await?
                .ok_or(HttpError::Unauthenticated)?;
            Gate::restrict_to_personal_token(request)?;
            // Sanctum 可登记多个模型。不同模型即使主键相同也不得共享后台身份。
            let auth = Auth::manager()?;
            let provider = auth
                .session_guard(request, Some(&auth.get_default_driver()))?
                .get_provider();
            let owner = user.wrapped_auth_user().unwrap_or(user.as_ref());
            if provider.get_model() != Some(owner.type_id())
                || !crate::session::allowed(request).await?
            {
                return Err(openrust::abort(403).into());
            }
            Ok(next.run(request).await)
        })
    }
}
