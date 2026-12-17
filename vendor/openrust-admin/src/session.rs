use openrust::{
    auth::{Auth, AuthError, Credentials},
    contracts::{auth::StatefulGuard as _, session::Session as _},
    database::Value,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{RouteGroup, Router, RoutingError},
    support::facades::{Config, Facade, Gate, Url},
};
use serde_json::json;

pub fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.group_with(
        RouteGroup::new().prefix("admin/v1").middleware_name("web"),
        |router| {
            router.get("/session", session).name("admin.api.session");
            router
                .post("/login", login)
                .name("admin.api.login")
                .middleware_name("throttle:10,1");
            router
                .post("/logout", logout)
                .name("admin.api.logout")
                .middleware_name("auth");
            Ok(())
        },
    )
}

fn session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let authenticated = Auth::user(request).await?.is_some();
        let allowed = authenticated && Gate::allows(request, "admin.access", &[]).await?;
        let data = json!({"authenticated":authenticated,"allowed":allowed,"csrf_token":request.session().map_err(AuthError::from)?.token(),
            "login":Url::route("login.store",&[],false).ok(),
            "challenge":Url::route("two-factor.login.store",&[],false).ok()});
        Ok(Response::json(StatusCode::OK, ApiResult::success(data))?
            .with_header("cache-control", "private, no-store"))
    })
}

fn login(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        // 由宿主登录管线执行双因素验证等附加步骤，不能再提供直接密码入口。
        if Config::get_facade_root()?.get("fortify").is_some()
            || Url::route("login.store", &[], false).is_ok()
        {
            return Err(HttpError::NotFound);
        }
        if Auth::user(request).await?.is_some() {
            return Err(openrust::abort(409).into());
        }
        let body = request.json_field(None).await?.unwrap_or_default();
        let email = body["email"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 254)
            .ok_or_else(|| openrust::abort(422))?;
        let password = body["password"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 4096)
            .ok_or_else(|| openrust::abort(422))?;
        let key = format!("admin:{}:{}", request.ip(), email.to_lowercase());
        let credentials = Credentials::new([("email", Value::Text(email.into()))], password);
        if !Auth::session_guard(request, None)?
            .attempt_throttled(&credentials, false, &key, 5, 60)
            .await?
        {
            return Err(openrust::auth::unauthenticated().into());
        }
        if !Gate::allows(request, "admin.access", &[]).await? {
            clear(request).await?;
            return Err(openrust::abort(403).into());
        }
        session(request).await
    })
}

async fn clear(request: &mut Request) -> Result<(), HttpError> {
    Auth::session_guard(request, None)?.logout().await?;
    let session = request.session_mut().map_err(AuthError::from)?;
    session.invalidate().await.map_err(AuthError::from)?;
    session.regenerate_token().map_err(AuthError::from)?;
    Ok(())
}

fn logout(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        clear(request).await?;
        Ok(Response::no_content())
    })
}
