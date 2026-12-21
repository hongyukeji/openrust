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
    router.push_middleware_to_group("web", std::sync::Arc::new(crate::audit::HostAudit).into());
    router.group_with(crate::web_group(), |router| {
        router
            .get("/session", session)
            .name("admin.api.session")
            .middleware_name("auth.session");
        router
            .delete("/session/locale", clear_locale)
            .name("admin.api.session.locale.clear");
        router
            .post("/login/captcha", super::captcha::issue)
            .name("admin.api.login.captcha")
            .middleware_name("throttle:15,1,admin-captcha");
        router
            .post("/login/code", crate::login_code::issue)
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
pub(crate) struct CheckSuspension;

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
            if !host_login()?
                && expired(request, crate::security::current().await?.session_minutes).await?
            {
                return Err(HttpError::Unauthenticated);
            }
            Ok(next.run(request).await)
        })
    }
}

const START: &str = "admin.session_start";

// 绝对期限不随请求续期。旧会话从升级后首次获准访问起计，缩短期限使用原起点。
async fn expired(request: &mut Request, minutes: u64) -> Result<bool, HttpError> {
    let Some((actor, _)) = openrust::auth::user_id(request).await? else {
        return Ok(false);
    };
    let now = openrust::support::Date::now(None)
        .map_err(|_| openrust::abort(500))?
        .as_date_time()
        .timestamp()
        .as_second();
    let session = request.session_mut()?;
    let started = session
        .get(START)
        .filter(|v| v["user"] == actor)
        .and_then(|v| v["at"].as_i64());
    let Some(started) = started else {
        session.put(START, json!({"user":actor,"at":now}))?;
        return Ok(false);
    };
    if minutes == 0 || now.saturating_sub(started) < (minutes * 60) as i64 {
        return Ok(false);
    }
    // 只清除本设备默认 Guard，不能冲掉其他 Guard 或轮换其他设备的记住登录凭据。
    Auth::session_guard(request, None)?
        .logout_current_device()
        .await?;
    let session = request.session_mut()?;
    session.forget(&[START]);
    session.regenerate_token()?;
    #[cfg(feature = "activitylog")]
    crate::audit::session_expired(actor).await;
    Ok(true)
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

pub(crate) fn host_login() -> Result<bool, HttpError> {
    // 宿主接管后，即使扩展停用、配置缺失或回调未就绪也不能回退到后台密码。
    Ok(
        Config::get("admin.oidc_providers")?.is_some_and(|v| !v.is_null())
            || Config::get_facade_root()?.get("fortify").is_some()
            || Url::route("login.store", &[], false).is_ok(),
    )
}

// 账号仍使用邮箱作为 Guard 凭据，登录入口则只匹配部署和管理页共同启用的字段。
pub(crate) fn effective_fields(mode: &str) -> Result<Vec<&'static str>, HttpError> {
    let mut fields = login_fields()?;
    if mode != "configured" {
        fields.retain(|field| mode.split('_').any(|part| part == *field));
    }
    Ok(fields)
}

// 保存策略和实际登录必须在同一组字段中排除跨账号歧义。
async fn resolve_identifier(
    fields: &[&str],
    login: &str,
) -> Result<Option<(i64, String)>, HttpError> {
    let Some((&first, rest)) = fields.split_first() else {
        return Ok(None);
    };
    let mut query =
        Db::table("users")?
            .select(["id", "email"])
            .r#where(first, "=", login.to_owned());
    for field in rest {
        query = query.or_where(field, "=", login.to_owned());
    }
    let rows = query.limit(2).get_rows().await?;
    let [row] = rows.as_slice() else {
        return Ok(None);
    };
    let Some(email) = row
        .try_get::<Option<String>>("email")?
        .filter(|value| !value.trim().is_empty())
    else {
        return Ok(None);
    };
    Ok(Some((row.try_get("id")?, email)))
}

#[cfg(feature = "settings")]
pub(crate) async fn has_password_identifier(
    request: &mut Request,
    mode: &str,
) -> Result<bool, HttpError> {
    let Some(actor) = Auth::user(request).await? else {
        return Ok(false);
    };
    let identity = actor.get_auth_identifier();
    let Some(id) = json!(identity).as_i64() else {
        return Ok(false);
    };
    let fields = effective_fields(mode)?;
    let Some(row) = Db::table("users")?
        .select(fields.iter().copied())
        .r#where("id", "=", id)
        .first_row()
        .await?
    else {
        return Ok(false);
    };
    for &field in &fields {
        let Some(value) = row.try_get::<Option<String>>(field)? else {
            continue;
        };
        let login = value.trim();
        if login.is_empty()
            || login.len() > 254
            || (fields == ["email"] && !openrust::validation::valid_email(login))
        {
            continue;
        }
        if let Some((owner, email)) = resolve_identifier(&fields, login).await?
            && owner == id
        {
            // 与登录相同的 Provider 查找，不试登、不刷新会话、不占用失败次数。
            let credentials = Credentials::new([("email", Value::Text(email))], "");
            let provider = Auth::session_guard(request, None)?.get_provider();
            return Ok(provider
                .retrieve_by_credentials(&credentials)
                .await?
                .is_some_and(|user| {
                    user.get_auth_identifier() == identity
                        && user
                            .get_auth_password()
                            .is_some_and(|hash| !hash.trim().is_empty())
                }));
        }
    }
    Ok(false)
}

// 仅暴露宿主已注册的同源命名路由，尊重 Fortify 前缀与 Socialite 提供方清单。
pub(super) fn host_path(
    name: &str,
    params: &[openrust::routing::RouteParameter],
) -> Option<String> {
    Url::route(name, params, false).ok().filter(|s| {
        s.starts_with('/') && !s.starts_with("//") && !s.contains(['\\', '\r', '\n', '\t'])
    })
}

#[cfg(any(feature = "activitylog", feature = "oidc"))]
pub(crate) fn oidc_names() -> Result<Vec<serde_json::Value>, HttpError> {
    Ok(match Config::get("admin.oidc_providers")? {
        Some(serde_json::Value::Array(names)) => names,
        _ => Vec::new(),
    })
}

#[cfg(feature = "oidc")]
fn oidc_links(request: &mut Request, links: &mut Vec<serde_json::Value>) -> Result<(), HttpError> {
    let names = oidc_names()?;
    for name in names.iter().filter_map(|v| v.as_str()) {
        // 复用提供方的名称、配置和重放存储校验。这里不请求发现文档。
        if openrust_oidc::facades::Oidc::provider(name, request).is_err() {
            continue;
        }
        let Some(callback) = host_path(&format!("oidc.{name}.callback"), &[]) else {
            continue;
        };
        let uri = Config::get(&format!("oidc.providers.{name}.redirect"))?
            .and_then(|v| v.as_str()?.parse::<openrust::http::Uri>().ok());
        if uri.is_some_and(|uri| uri.path() == callback)
            && let Some(url) = host_path(
                &format!("oidc.{name}.redirect"),
                &[openrust::routing::RouteParameter::named("from_admin", "1")],
            )
            && !links.iter().any(|entry| entry["url"] == url)
        {
            links.push(json!({"name":format!("OIDC · {name}"),"url":url}));
        }
    }
    Ok(())
}

fn host_methods(
    _request: &mut Request,
    authenticated: bool,
    allowed: bool,
) -> Result<serde_json::Value, HttpError> {
    let mut result = json!({});
    if !authenticated {
        if let Some(url) = host_path("password.request", &[]) {
            result["forgot_password"] = json!(url);
        }
        if let (Some(options), Some(submit)) = (
            host_path("passkey.login-options", &[]),
            host_path("passkey.login", &[]),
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
                && let Some(url) = host_path(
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
        #[cfg(feature = "oidc")]
        oidc_links(_request, &mut links)?;
        result["providers"] = json!(links);
    } else if allowed
        && let (Some(options), Some(submit), Some(confirm)) = (
            host_path("passkey.registration-options", &[]),
            host_path("passkey.store", &[]),
            host_path("password.confirm.store", &[]),
        )
    {
        result["register"] = json!({"options":options,"submit":submit,"confirm":confirm});
    }
    #[cfg(feature = "sanctum")]
    if authenticated
        && allowed
        && let Some(index) = host_path("user.api-tokens.index", &[])
        && host_path("user.api-tokens.store", &[]).is_some()
        && host_path(
            "user.api-tokens.destroy",
            &[openrust::routing::RouteParameter::named("token", "1")],
        )
        .is_some()
    {
        // 只有宿主提供完整的个人令牌管理页面时才显示入口，签发和撤销由宿主授权。
        result["api_tokens"] = json!(index);
    }
    if authenticated
        && allowed
        && let Some(routes) = [
            ("password", "password.confirm.store"),
            ("status", "two-factor.status"),
            ("enable", "two-factor.enable"),
            ("confirm", "two-factor.confirm"),
            ("disable", "two-factor.disable"),
            ("secret", "two-factor.secret-key"),
            ("codes", "two-factor.recovery-codes"),
            ("regenerate", "two-factor.regenerate-recovery-codes"),
        ]
        .into_iter()
        .map(|(key, name)| host_path(name, &[]).map(|url| (key, url)))
        .collect::<Option<std::collections::BTreeMap<_, _>>>()
    {
        result["two_factor"] = json!(routes);
    }
    Ok(result)
}

fn session(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut authenticated = Auth::user(request).await?.is_some();
        let mut allowed = authenticated && allowed(request).await?;
        let login = Url::route("login.store", &[], false).ok();
        let mut methods = Vec::new();
        let mut interval = 0;
        let mut captcha = false;
        let hosted = host_login()?;
        let fields = if hosted {
            vec![Config::string_or("fortify.username", "email")]
        } else {
            let policy = crate::security::current().await?;
            if allowed && expired(request, policy.session_minutes).await? {
                authenticated = false;
                allowed = false;
            }
            interval = policy.code_interval;
            captcha = policy.login_captcha && !authenticated;
            let fields = effective_fields(&policy.login_mode)?;
            if policy.password_login && !fields.is_empty() {
                methods.push("password");
            }
            for method in ["sms_code", "email_code"] {
                if crate::login_code::enabled(&policy, method).await? {
                    methods.push(method);
                }
            }
            fields.into_iter().map(str::to_owned).collect()
        };
        let host = if hosted {
            Some(host_methods(request, authenticated, allowed)?)
        } else {
            None
        };
        let profile = allowed && crate::profile::available(request).await?;
        let password = if allowed {
            crate::profile::password_path()?.filter(|path| profile || path != "me/password")
        } else {
            None
        };
        let data = json!({"authenticated":authenticated,"allowed":allowed,"csrf_token":request.session().map_err(AuthError::from)?.token(),
            "host_methods":host,
            "login":login,"login_fields":fields,"login_methods":methods,"code_interval":interval,"login_captcha":captcha,
            "profile_available":profile,"password_update":password,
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
        #[cfg(feature = "activitylog")]
        crate::audit::login_channel(request, &body);
        let policy = crate::security::current().await?;
        if let Some(method) = body.get("method")
            && method != "password"
        {
            crate::login_code::verify(request, &policy, body).await?;
            request.session_mut()?.forget(&[START]);
            return session(request).await;
        }
        if !policy.password_login {
            return Err(HttpError::NotFound);
        }
        if policy.login_captcha {
            super::captcha::verify(request, &body).await?;
        }
        let fields = effective_fields(&policy.login_mode)?;
        if fields.is_empty() {
            return Err(openrust::auth::unauthenticated().into());
        }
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
        let email = if fields != ["email"] {
            resolve_identifier(&fields, identifier)
                .await?
                .ok_or_else(openrust::auth::unauthenticated)?
                .1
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
        request.session_mut()?.forget(&[START]);
        session(request).await
    })
}

pub(crate) async fn clear(request: &mut Request) -> Result<(), HttpError> {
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
