use aws_lc_rs::hmac;
use openrust::{
    auth::{Auth, AuthIdentifier, SessionGuard},
    contracts::validation::Validator as _,
    contracts::{auth::Authenticatable, session::Session as _},
    database::query::Values,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{App, Config, Db, Facade, Gate, Hash, Url, Validator},
    validation::{Data, RuleSet},
};
use serde_json::json;
use std::{collections::BTreeSet, sync::Arc};

fn standard_provider() -> bool {
    let guard = Config::string_or("auth.defaults.guard", "web");
    Config::string_or(&format!("auth.guards.{guard}.driver"), "") == "session"
        && Config::string_or(&format!("auth.guards.{guard}.provider"), "") == "users"
        && Config::string_or("auth.providers.users.table", "users") == "users"
}

pub(crate) async fn account(request: &mut Request) -> Result<i64, HttpError> {
    if !standard_provider() {
        return Err(HttpError::NotFound);
    }
    account_id(request)
        .await?
        .ok_or_else(|| openrust::auth::unauthenticated().into())
}

// 自定义登录标识不能用于读取 users.id 对应的资料。
async fn account_id(request: &mut Request) -> Result<Option<i64>, HttpError> {
    Ok(openrust::auth::user_id(request)
        .await?
        .filter(|(_, column)| column == "id")
        .and_then(|(id, _)| id.as_i64()))
}

pub(crate) async fn available(request: &mut Request) -> Result<bool, HttpError> {
    Ok(standard_provider() && account_id(request).await?.is_some())
}

pub fn password_path() -> Result<Option<String>, HttpError> {
    if let Ok(path) = Url::route("user-password.update", &[], false) {
        return Ok(
            Some(path).filter(|s| s.starts_with('/') && !s.starts_with("//") && !s.contains('\\'))
        );
    }
    // 自定义认证管线必须自行处理凭据版本、二次验证及令牌撤销。
    if !standard_provider()
        || crate::session::host_login()?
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

async fn operation_key() -> Result<hmac::Key, HttpError> {
    let encrypter = App::make::<openrust::encryption::Encrypter>().await?;
    Ok(hmac::Key::new(hmac::HMAC_SHA256, encrypter.get_key()))
}

struct DeviceOwner {
    id: i64,
    user: Arc<dyn Authenticatable>,
    can_revoke: bool,
}

async fn member_id(request: &mut Request) -> Result<i64, HttpError> {
    Gate::authorize(request, "admin.sessions.view", &[]).await?;
    if password_path()?.as_deref() != Some("me/password") {
        return Err(HttpError::NotFound);
    }
    let id = crate::role_api::id(request, "user")?;
    if account(request).await? == id
        || crate::role_api::administrators()?
            .r#where("admin_role_users.user_id", "=", id)
            .exists()
            .await?
    {
        return Err(openrust::abort(403).into());
    }
    Ok(id)
}

async fn member_owner(request: &mut Request) -> Result<DeviceOwner, HttpError> {
    let id = member_id(request).await?;
    let user = Auth::session_guard(request, None)?
        .get_provider()
        .retrieve_by_id(&AuthIdentifier::Integer(id))
        .await?
        .ok_or(HttpError::NotFound)?;
    if json!(user.get_auth_identifier()).as_i64() != Some(id) {
        return Err(HttpError::NotFound);
    }
    Ok(DeviceOwner {
        id,
        user: user.into(),
        can_revoke: Gate::allows(request, "admin.sessions.revoke", &[]).await?,
    })
}

pub fn member_devices(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let owner = member_owner(request).await?;
        device_list(request, owner, false).await
    })
}

pub fn devices(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if password_path()?.as_deref() != Some("me/password") {
            return Err(HttpError::NotFound);
        }
        let id = account(request).await?;
        let user = Auth::user(request).await?.ok_or(HttpError::NotFound)?;
        device_list(
            request,
            DeviceOwner {
                id,
                user,
                can_revoke: true,
            },
            true,
        )
        .await
    })
}

async fn device_list(
    request: &mut Request,
    owner: DeviceOwner,
    personal: bool,
) -> Result<Response, HttpError> {
    let DeviceOwner {
        id,
        user,
        can_revoke,
    } = owner;
    let mut items = Vec::new();
    if personal {
        items.push(json!({"current":true,"ip":request.get_client_ip(),
                "agent":request.user_agent(),"last_activity":null}));
    }
    let listed = Config::string_or("session.driver", "").eq_ignore_ascii_case("database");
    if listed {
        let manager = App::make::<openrust::session::SessionManager>().await?;
        let key = operation_key().await?;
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
                if can_revoke && !SessionGuard::session_has_other_guard(&guard, &attributes) {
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
}

pub fn revoke_member_devices(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Gate::authorize(request, "admin.sessions.revoke", &[]).await?;
        member_id(request).await?;
        let handles = device_proof(request, true).await?;
        // 密码复核后重新读取目标身份和权限，旧页面不能撤销新任管理员的设备。
        let owner = member_owner(request).await?;
        if !owner.can_revoke {
            return Err(openrust::abort(403).into());
        }
        let revoked = remove_devices(request, &owner, &handles).await?;
        let changed = handles.len() - revoked;
        #[cfg(feature = "activitylog")]
        request
            .parts_mut()
            .extensions
            .insert(crate::audit::DeviceResults { revoked, changed });
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"revoked":revoked,"changed":changed})),
        )
    })
}

pub fn logout_device(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if password_path()?.as_deref() != Some("me/password") {
            return Err(HttpError::NotFound);
        }
        let id = account(request).await?;
        let handles = device_proof(request, false).await?;
        let user = Auth::user(request).await?.ok_or(HttpError::NotFound)?;
        remove_devices(
            request,
            &DeviceOwner {
                id,
                user,
                can_revoke: true,
            },
            &handles,
        )
        .await?;
        Ok(Response::no_content())
    })
}

async fn device_proof(request: &mut Request, team: bool) -> Result<BTreeSet<String>, HttpError> {
    if !Config::string_or("session.driver", "").eq_ignore_ascii_case("database") {
        return Err(HttpError::NotFound);
    }
    let body = request.json_field(None).await?.unwrap_or_default();
    let values = if team {
        body["devices"]
            .as_array()
            .filter(|v| !v.is_empty() && v.len() <= 100)
            .ok_or_else(|| openrust::abort(422))?
            .as_slice()
    } else {
        std::slice::from_ref(&body["device"])
    };
    let mut handles = BTreeSet::new();
    for value in values {
        let handle = value
            .as_str()
            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(|| openrust::abort(422))?;
        if !handles.insert(handle.to_owned()) {
            return Err(openrust::abort(422).into());
        }
    }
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
    Ok(handles)
}

async fn remove_devices(
    request: &mut Request,
    owner: &DeviceOwner,
    handles: &BTreeSet<String>,
) -> Result<usize, HttpError> {
    let id = owner.id;
    let current = request.session()?.get_id();
    let manager = App::make::<openrust::session::SessionManager>().await?;
    let key = operation_key().await?;
    let targets: Vec<_> = manager
        .database_handler()?
        .sessions_for(id.into())
        .await?
        .into_iter()
        .filter(|row| {
            row.id != current && handles.contains(&device_handle(&key, id, current, &row.id))
        })
        .collect();
    if targets.len() != handles.len() {
        return Err(HttpError::NotFound);
    }
    let guard = Config::string_or("auth.defaults.guard", "web");
    let config = Config::get_facade_root()?;
    let mut revoked = 0;
    for target in targets {
        let deleted = manager
            .destroy_database_session_if(&target.id, id.into(), |attributes| {
                !SessionGuard::session_has_other_guard(&guard, attributes)
                    && SessionGuard::session_belongs_to_user(
                        config.as_ref(),
                        &guard,
                        owner.user.as_ref(),
                        attributes,
                    )
                    .unwrap_or(false)
            })
            .await?;
        revoked += usize::from(deleted);
    }
    if revoked == 0 {
        return Err(HttpError::NotFound);
    }
    Ok(revoked)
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

// 不将凭据或其裸摘要发送给客户端。复核标识仅适用于当前操作者会话和目标密码版本。
async fn reset_snapshot(request: &mut Request) -> Result<(i64, String, String), HttpError> {
    if !crate::role_api::local_accounts()? {
        return Err(HttpError::NotFound);
    }
    let actor = account(request).await?;
    let target = crate::role_api::id(request, "user")?;
    let admins = crate::role_api::administrators()?
        .where_in(
            "admin_role_users.user_id",
            vec![actor.into(), target.into()],
        )
        .pluck::<i64>("user_id")
        .await?;
    let roles = Db::table("admin_role_users")?
        .r#where("user_id", "=", target)
        .pluck::<i64>("role_id")
        .await?;
    let assignable = crate::role_api::assignable_roles(request).await?;
    if actor == target
        || admins != [actor]
        || roles.is_empty()
        || roles.iter().any(|r| !assignable.contains_key(r))
    {
        return Err(openrust::abort(403).into());
    }
    let hash = Db::table("users")?
        .select(["password"])
        .r#where("id", "=", target)
        .first_row()
        .await?
        .ok_or(HttpError::NotFound)?
        .try_get::<Option<String>>("password")?
        .filter(|h| !h.is_empty())
        .ok_or(HttpError::NotFound)?;
    let input = format!(
        "admin:password:v1:{actor}:{target}:{}:{hash}",
        request.session()?.get_id()
    );
    let revision = hmac::sign(&operation_key().await?, input.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((target, hash, revision))
}

pub fn password_review(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (_, _, revision) = reset_snapshot(request).await?;
        let policy = crate::security::current().await?;
        let review = json!({
            "revision":revision,
            "password_min":policy.password_min,
            "password_composition":policy.password_composition,
        });
        Ok(Response::json(StatusCode::OK, ApiResult::success(review))?
            .with_header("cache-control", "private, no-store"))
    })
}

pub fn reset_password(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let (target, previous, revision) = reset_snapshot(request).await?;
        let values = password_values(request, Some(&revision)).await?;
        // 在慢哈希后重新锁定成员身份，防止覆盖其他设备同时完成的改密。
        let allowed = crate::panel::abilities(request).await?;
        let mut tx = crate::role_api::lock_account(request, target).await?;
        let permissions = tx
            .table("admin_role_users")
            .join_columns(
                "admin_role_permissions",
                "admin_role_permissions.role_id",
                "=",
                "admin_role_users.role_id",
            )
            .r#where("admin_role_users.user_id", "=", target)
            .lock_for_update()
            .pluck::<String>("admin_role_permissions.ability")
            .await?;
        if permissions.iter().any(|ability| !allowed.contains(ability)) {
            return Err(openrust::abort(403).into());
        }
        if tx
            .table("users")
            .r#where("id", "=", target)
            .r#where("password", "=", previous)
            .update(values)
            .await?
            != 1
        {
            return Err(openrust::abort(409).into());
        }
        tx.commit().await?;
        Ok(Response::no_content())
    })
}

async fn password_values(
    request: &mut Request,
    revision: Option<&str>,
) -> Result<Values, HttpError> {
    let mut body = request
        .json_field(None)
        .await?
        .ok_or_else(|| openrust::abort(422))?;
    if let Some(expected) = revision {
        let received = body
            .as_object_mut()
            .and_then(|m| m.remove("revision"))
            .filter(|v| v.as_str().is_some_and(|s| s.len() == 64))
            .ok_or_else(|| openrust::abort(422))?;
        if received != expected {
            return Err(openrust::abort(409).into());
        }
    }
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
    let policy = crate::security::current().await?;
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
    Ok(Values::new()
        .set("password", hash)
        .set("remember_token", openrust::database::Value::Null))
}

pub fn password(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if password_path()?.as_deref() != Some("me/password") {
            return Err(HttpError::NotFound);
        }
        let id = account(request).await?;
        let user = Auth::user(request).await?.ok_or(HttpError::NotFound)?;
        let previous = user
            .get_auth_password()
            .ok_or(HttpError::NotFound)?
            .to_owned();
        let values = password_values(request, None).await?;
        // 旧凭据并发变化时不覆盖其他请求已保存的新密码。
        if Db::table("users")?
            .r#where("id", "=", id)
            .r#where("password", "=", previous)
            .update(values)
            .await?
            != 1
        {
            return Err(openrust::abort(409).into());
        }
        crate::session::clear(request).await?;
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
        let mut fields = super::session::login_fields()?;
        fields.retain(|key| *key != "email");
        let user = Db::table("users")?
            .select(
                ["name", "email"]
                    .into_iter()
                    .chain(fields.iter().copied())
                    .collect::<Vec<_>>(),
            )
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
        let mut data = json!({"id":id,"name":user.try_get::<String>("name")?,"email":user.try_get::<String>("email")?,"roles":roles,"editable":editable()?});
        for field in fields {
            data[field] = json!(user.try_get::<Option<String>>(field)?);
        }
        if data["editable"] == false
            && let Some(url) = super::session::host_path("user.profile", &[])
        {
            data["profile_url"] = json!(url);
        }
        // 只有宿主明确识别为当前邮箱时才能展示验证状态，链接与验证流程均由宿主提供。
        if let Some(current) = Auth::user(request).await?
            && let Some(verification) = current.as_email_verification()
            && data["email"] == verification.get_email_for_verification()
        {
            let verified = verification.has_verified_email();
            data["email_verified"] = json!(verified);
            if !verified && let Some(url) = super::session::host_path("verification.notice", &[]) {
                data["verification_url"] = json!(url);
            }
        }
        if let Some(id) = crate::media::avatars(&[id]).await?.get(&id) {
            data["avatar_id"] = json!(id);
        }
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
