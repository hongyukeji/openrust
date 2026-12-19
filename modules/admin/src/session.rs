use openrust::{
    auth::{Auth, AuthError, Credentials},
    contracts::{auth::StatefulGuard as _, session::Session as _},
    database::Value,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::facades::{Config, Db, Facade, Gate, Url},
};
use serde_json::json;

pub fn routes(router: &mut Router) -> Result<(), RoutingError> {
    #[cfg(feature = "activitylog")]
    router.push_middleware_to_group("web", std::sync::Arc::new(super::audit::HostAudit).into());
    router.group_with(super::web_group(), |router| {
        router
            .get("/session", session)
            .name("admin.api.session")
            .middleware_name("auth.session");
        router
            .delete("/session/locale", clear_locale)
            .name("admin.api.session.locale.clear");
        router
            .post("/login/code", super::login_code::issue)
            .name("admin.api.login.code")
            .middleware_name("throttle:5,1,admin-send-code");
        router
            .post("/login", login)
            .name("admin.api.login")
            .middleware_name("throttle:10,1");
        router
            .post("/logout", logout)
            .name("admin.api.logout")
            .middleware_name("auth");
        Ok(())
    })
}

fn clear_locale(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        openrust::http::middleware::SetLocale::store_preference(request, None)?;
        Ok(Response::no_content())
    })
}

// 停用仅限制后台入口，宿主自定义 Gate 也须遵守；不注销前台会话。
pub(super) struct CheckSuspension;

impl openrust::contracts::http::Middleware for CheckSuspension {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: openrust::http::BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if suspended(request).await? {
                return Err(openrust::abort(403).into());
            }
            Ok(next.run(request).await)
        })
    }
}

async fn suspended(request: &mut Request) -> Result<bool, HttpError> {
    let Some(id) = openrust::auth::user_id(request)
        .await?
        .and_then(|id| id.0.as_i64())
    else {
        return Ok(false);
    };
    suspended_id(id).await
}

pub(crate) async fn suspended_id(id: i64) -> Result<bool, HttpError> {
    Ok(Db::table("admin_suspensions")?
        .r#where("user_id", "=", id)
        .exists()
        .await?)
}

pub async fn allowed(request: &mut Request) -> Result<bool, HttpError> {
    Ok(Gate::allows(request, "admin.access", &[]).await? && !suspended(request).await?)
}

pub fn login_fields() -> Result<Vec<&'static str>, HttpError> {
    let configured = Config::get("admin.login_fields")?.unwrap_or_default();
    let Some(items) = configured.as_array().filter(|items| !items.is_empty()) else {
        return Ok(vec!["email"]);
    };
    Ok(["email", "username", "phone"]
        .into_iter()
        .filter(|field| items.iter().any(|item| item == field))
        .collect())
}

pub(super) fn host_login() -> Result<bool, HttpError> {
    Ok(Config::get_facade_root()?.get("fortify").is_some()
        || Url::route("login.store", &[], false).is_ok())
}

// 账号仍使用邮箱作为 Guard 凭据，登录入口则只匹配部署和管理页共同启用的字段。
pub(super) fn effective_fields(mode: &str) -> Result<Vec<&'static str>, HttpError> {
    let mut fields = login_fields()?;
    if mode != "configured" {
        fields.retain(|field| mode.split('_').any(|part| part == *field));
    }
    Ok(fields)
}

// 仅暴露宿主已注册的同源命名路由，尊重 Fortify 前缀与 Socialite 提供方清单。
fn host_methods(authenticated: bool, allowed: bool) -> Result<serde_json::Value, HttpError> {
    let path = |name: &str, params: &[openrust::routing::RouteParameter]| {
        Url::route(name, params, false)
            .ok()
            .filter(|s| s.starts_with('/') && !s.starts_with("//") && !s.contains('\\'))
    };
    let mut result = json!({});
    if !authenticated {
        if let (Some(options), Some(submit)) = (
            path("passkey.login-options", &[]),
            path("passkey.login", &[]),
        ) {
            result["passkey"] = json!({"options":options,"submit":submit});
        }
        let providers = Config::get("user.socialite.providers")?.unwrap_or_default();
        let mut links = Vec::new();
        for name in providers
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
        {
            if !name.is_empty()
                && name.len() <= 64
                && name.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_')
                })
                && let Some(url) = path(
                    "user.providers.redirect",
                    &[
                        openrust::routing::RouteParameter::named("provider", name),
                        openrust::routing::RouteParameter::named("from_admin", "1"),
                    ],
                )
            {
                links.push(json!({"name":name,"url":url}));
            }
        }
        result["providers"] = json!(links);
    } else if allowed
        && let (Some(options), Some(submit), Some(confirm)) = (
            path("passkey.registration-options", &[]),
            path("passkey.store", &[]),
            path("password.confirm.store", &[]),
        )
    {
        result["register"] = json!({"options":options,"submit":submit,"confirm":confirm});
    }
    Ok(result)
}

fn session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let authenticated = Auth::user(request).await?.is_some();
        let allowed = authenticated && allowed(request).await?;
        let login = Url::route("login.store", &[], false).ok();
        let mut methods = Vec::new();
        let mut interval = 0;
        let fields = if host_login()? {
            vec![Config::string_or("fortify.username", "email")]
        } else {
            let policy = super::security::current().await?;
            interval = policy.code_interval;
            let fields = effective_fields(&policy.login_mode)?;
            if policy.password_login && !fields.is_empty() {
                methods.push("password");
            }
            for method in ["sms_code", "email_code"] {
                if super::login_code::enabled(&policy, method).await? {
                    methods.push(method);
                }
            }
            fields.into_iter().map(str::to_owned).collect()
        };
        let data = json!({"authenticated":authenticated,"allowed":allowed,"csrf_token":request.session().map_err(AuthError::from)?.token(),
            "host_methods":if login.is_some(){Some(host_methods(authenticated,allowed)?)}else{None},
            "login":login,"login_fields":fields,"login_methods":methods,"code_interval":interval,
            "password_update":if allowed {super::profile::password_path()?} else {None},
            "challenge":Url::route("two-factor.login.store",&[],false).ok()});
        Ok(Response::json(StatusCode::OK, ApiResult::success(data))?
            .with_header("cache-control", "private, no-store"))
    })
}

fn login(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        // 由宿主登录管线执行双因素验证等附加步骤，不能再提供直接密码入口。
        if host_login()? {
            return Err(HttpError::NotFound);
        }
        if Auth::user(request).await?.is_some() {
            return Err(openrust::abort(409).into());
        }
        let body = request.json_field(None).await?.unwrap_or_default();
        let policy = super::security::current().await?;
        if let Some(method) = body.get("method")
            && method != "password"
        {
            super::login_code::verify(request, &policy, body).await?;
            return session(request).await;
        }
        if !policy.password_login {
            return Err(HttpError::NotFound);
        }
        let fields = effective_fields(&policy.login_mode)?;
        let Some((&first, rest)) = fields.split_first() else {
            return Err(openrust::auth::unauthenticated().into());
        };
        let identifier = body
            .get("login")
            .or_else(|| fields.iter().find_map(|field| body.get(*field)));
        if identifier.is_none()
            && ["email", "username", "phone"]
                .iter()
                .any(|key| body.get(*key).is_some())
        {
            return Err(openrust::auth::unauthenticated().into());
        }
        let identifier = identifier
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 254)
            .ok_or_else(|| openrust::abort(422))?;
        let password = body["password"]
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 4096)
            .ok_or_else(|| openrust::abort(422))?;
        // 始终交给宿主 Guard 校验密码；同一账号的多个入口共享失败次数。
        let email = if first != "email" || !rest.is_empty() {
            let mut query = Db::table("users")?.r#where(first, "=", identifier.to_owned());
            for field in rest {
                query = query.or_where(field, "=", identifier.to_owned());
            }
            let mut matches = query.limit(2).pluck::<String>("email").await?;
            if matches.len() != 1 {
                return Err(openrust::auth::unauthenticated().into());
            }
            matches.remove(0)
        } else {
            identifier.to_owned()
        };
        let key = format!("admin:{}:{}", request.ip(), email.to_lowercase());
        let credentials = Credentials::new([("email", Value::Text(email))], password);
        if !Auth::session_guard(request, None)?
            .attempt_throttled(
                &credentials,
                false,
                &key,
                policy.attempts,
                policy.decay_seconds,
            )
            .await?
        {
            return Err(openrust::auth::unauthenticated().into());
        }
        if !allowed(request).await? {
            clear(request).await?;
            return Err(openrust::abort(403).into());
        }
        session(request).await
    })
}

pub(super) async fn clear(request: &mut Request) -> Result<(), HttpError> {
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
