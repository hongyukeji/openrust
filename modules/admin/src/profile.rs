use aws_lc_rs::hmac;
use openrust::{
    auth::SessionGuard,
    contracts::session::Session as _,
    contracts::validation::Validator as _,
    database::query::Values,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{App, Config, Db, Facade, Hash, Url, Validator},
    validation::{Data, RuleSet},
};
use serde_json::json;

fn standard_provider() -> bool {
    let guard = Config::string_or("auth.defaults.guard", "web");
    Config::string_or(&format!("auth.guards.{guard}.driver"), "") == "session"
        && Config::string_or(&format!("auth.guards.{guard}.provider"), "") == "users"
        && Config::string_or("auth.providers.users.table", "users") == "users"
}

async fn account(request: &mut Request) -> Result<i64, HttpError> {
    if !standard_provider() {
        return Err(HttpError::NotFound);
    }
    openrust::auth::user_id(request)
        .await?
        .filter(|(_, column)| column == "id")
        .and_then(|(id, _)| id.as_i64())
        .ok_or_else(|| openrust::auth::unauthenticated().into())
}

pub fn password_path() -> Result<Option<String>, HttpError> {
    if let Ok(path) = Url::route("user-password.update", &[], false) {
        return Ok(
            Some(path).filter(|s| s.starts_with('/') && !s.starts_with("//") && !s.contains('\\'))
        );
    }
    // 自定义认证管线必须自行处理凭据版本、二次验证及令牌撤销。
    if !standard_provider()
        || Config::get_facade_root()?.get("fortify").is_some()
        || Url::route("login.store", &[], false).is_ok()
        || Config::get("auth.session_credential_version_attribute")?.is_some()
        || !matches!(
            Config::string_or("auth.providers.users.driver", "").as_str(),
            "database" | "eloquent"
        )
    {
        return Ok(None);
    }
    Ok(Some("me/password".into()))
}

// 句柄仅用于当前登录会话内选择设备，不能作为会话凭据或跨账号复用。
fn device_handle(key: &hmac::Key, user: i64, current: &str, target: &str) -> String {
    let input = format!("admin:device:v1:{user}:{current}:{target}");
    hmac::sign(key, input.as_bytes())
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

async fn device_key() -> Result<hmac::Key, HttpError> {
    let encrypter = App::make::<openrust::encryption::Encrypter>().await?;
    Ok(hmac::Key::new(hmac::HMAC_SHA256, encrypter.get_key()))
}

pub fn devices(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if password_path()?.as_deref() != Some("me/password") {
            return Err(HttpError::NotFound);
        }
        let id = account(request).await?;
        let mut items = vec![json!({"current":true,"ip":request.get_client_ip(),
            "agent":request.user_agent(),"last_activity":null})];
        let listed = Config::string_or("session.driver", "") == "database";
        if listed {
            let user = openrust::auth::Auth::user(request)
                .await?
                .ok_or(HttpError::NotFound)?;
            let manager = App::make::<openrust::session::SessionManager>().await?;
            let key = device_key().await?;
            let guard = Config::string_or("auth.defaults.guard", "web");
            let config = Config::get_facade_root()?;
            let current = request.session()?.get_id();
            for row in manager.database_handler()?.sessions_for(id.into()).await? {
                if row.id == current {
                    continue;
                }
                // 索引只用于定位候选，还须核对守卫身份与当前凭据指纹。
                let attributes = manager.read_database_session(&row.id).await?;
                if SessionGuard::session_belongs_to_user(
                    config.as_ref(),
                    &guard,
                    user.as_ref(),
                    &attributes,
                )? {
                    let mut item = json!({"current":false,"ip":row.ip_address,"agent":row.user_agent,
                        "last_activity":row.last_activity});
                    if !SessionGuard::session_has_other_guard(&guard, &attributes) {
                        item["device"] = json!(device_handle(&key, id, current, &row.id));
                    }
                    items.push(item);
                }
            }
        }
        Ok(Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"listed":listed,"items":items})),
        )?
        .with_header("cache-control", "private, no-store"))
    })
}

pub fn logout_device(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if password_path()?.as_deref() != Some("me/password")
            || Config::string_or("session.driver", "") != "database"
        {
            return Err(HttpError::NotFound);
        }
        let id = account(request).await?;
        let body = request.json_field(None).await?.unwrap_or_default();
        let device = body["device"]
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| openrust::abort(422))?
            .to_owned();
        if body.as_object().is_none_or(|fields| fields.len() != 2)
            || body["current_password"]
                .as_str()
                .is_none_or(|s| s.is_empty() || s.len() > 4096)
        {
            return Err(openrust::abort(422).into());
        }
        Validator::make(
            Data::new(body)?,
            RuleSet::parse([("current_password", "required|string|current_password")])?,
        )?
        .validate_request(request)
        .await?;
        let user = openrust::auth::Auth::user(request)
            .await?
            .ok_or(HttpError::NotFound)?;
        let current = request.session()?.get_id();
        let manager = App::make::<openrust::session::SessionManager>().await?;
        let key = device_key().await?;
        let target = manager
            .database_handler()?
            .sessions_for(id.into())
            .await?
            .into_iter()
            .find(|row| row.id != current && device_handle(&key, id, current, &row.id) == device)
            .ok_or(HttpError::NotFound)?;
        let guard = Config::string_or("auth.defaults.guard", "web");
        let config = Config::get_facade_root()?;
        let deleted = manager
            .destroy_database_session_if(&target.id, id.into(), |attributes| {
                !SessionGuard::session_has_other_guard(&guard, attributes)
                    && SessionGuard::session_belongs_to_user(
                        config.as_ref(),
                        &guard,
                        user.as_ref(),
                        attributes,
                    )
                    .unwrap_or(false)
            })
            .await?;
        if !deleted {
            return Err(HttpError::NotFound);
        }
        Ok(Response::no_content())
    })
}

pub fn logout_others(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if password_path()?.as_deref() != Some("me/password") {
            return Err(HttpError::NotFound);
        }
        account(request).await?;
        let body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        let password = body["current_password"]
            .as_str()
            .filter(|value| {
                !value.is_empty()
                    && value.len() <= 4096
                    && body.as_object().is_some_and(|m| m.len() == 1)
            })
            .ok_or_else(|| openrust::abort(422))?;
        match openrust::auth::Auth::logout_other_devices(request, password).await {
            Ok(()) => Ok(Response::no_content()),
            Err(openrust::auth::AuthError::InvalidPassword) => Err(openrust::abort(422).into()),
            Err(error) => Err(error.into()),
        }
    })
}

pub fn password(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if password_path()?.as_deref() != Some("me/password") {
            return Err(HttpError::NotFound);
        }
        let id = account(request).await?;
        let body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if !body.as_object().is_some_and(|fields| {
            fields.len() == 3
                && fields.keys().all(|k| {
                    matches!(
                        k.as_str(),
                        "current_password" | "password" | "password_confirmation"
                    )
                })
        }) || body["password"].as_str().is_some_and(|s| s.len() > 72)
            || body["current_password"]
                .as_str()
                .is_some_and(|s| s.len() > 4096)
        {
            return Err(openrust::abort(422).into());
        }
        let user = openrust::auth::Auth::user(request)
            .await?
            .ok_or(HttpError::NotFound)?;
        let previous = user
            .get_auth_password()
            .ok_or(HttpError::NotFound)?
            .to_owned();
        let policy = super::security::current().await?;
        let data = Validator::make(
            Data::new(body)?,
            RuleSet::parse([
                ("current_password", "required|string|current_password"),
                (
                    "password",
                    "required|string|confirmed|different:current_password",
                ),
                ("password_confirmation", "required|string"),
            ])?
            .append_field("password", [policy.password_rule()])?,
        )?
        .validate_request(request)
        .await?
        .into_value();
        let next = data["password"]
            .as_str()
            .ok_or_else(|| openrust::abort(422))?;
        let hash = Hash::make(next, &Default::default())
            .await
            .map_err(|_| openrust::abort(500))?;
        // 旧凭据并发变化时不覆盖其他请求已保存的新密码。
        if Db::table("users")?
            .r#where("id", "=", id)
            .r#where("password", "=", previous)
            .update(
                Values::new()
                    .set("password", hash)
                    .set("remember_token", openrust::database::Value::Null),
            )
            .await?
            != 1
        {
            return Err(openrust::abort(409).into());
        }
        super::session::clear(request).await?;
        Ok(Response::no_content())
    })
}

pub fn editable() -> Result<bool, HttpError> {
    Ok(Config::get_facade_root()?.get("fortify").is_none()
        && Url::route("user-profile-information.update", &[], false).is_err())
}

pub fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = account(request).await?;
        let user = Db::table("users")?
            .select(["name", "email"])
            .r#where("id", "=", id)
            .first_row()
            .await?
            .ok_or(HttpError::NotFound)?;
        let roles = Db::table("admin_roles")?
            .join_columns(
                "admin_role_users",
                "admin_roles.id",
                "=",
                "admin_role_users.role_id",
            )
            .r#where("admin_role_users.user_id", "=", id)
            .order_by_column("admin_roles.id", "asc")
            .pluck::<String>("name")
            .await?;
        let data = json!({"id":id,"name":user.try_get::<String>("name")?,"email":user.try_get::<String>("email")?,"roles":roles,"editable":editable()?});
        Ok(Response::json(StatusCode::OK, ApiResult::success(data))?
            .with_header("cache-control", "private, no-store"))
    })
}

pub fn update(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let id = account(request).await?;
        if !editable()? {
            return Err(HttpError::NotFound);
        }
        let mut body = request
            .json_field(None)
            .await?
            .ok_or_else(|| openrust::abort(422))?;
        if !body
            .as_object()
            .is_some_and(|fields| fields.keys().all(|key| key == "name"))
        {
            return Err(openrust::abort(422).into());
        }
        if let Some(name) = body["name"].as_str() {
            body["name"] = json!(name.trim());
        }
        let input = Validator::make(
            Data::new(body)?,
            RuleSet::parse([("name", "required|string|max:100")])?,
        )?
        .validate()
        .await?
        .into_value();
        let name = input["name"].as_str().ok_or_else(|| openrust::abort(422))?;
        Db::table("users")?
            .r#where("id", "=", id)
            .update(Values::new().set("name", name.to_owned()))
            .await?;
        Ok(Response::no_content())
    })
}
