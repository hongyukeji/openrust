use openrust::notifications::{
    Notifiable, Notification, NotificationResult, messages::DatabaseMessage,
};
use openrust::{
    contracts::http::Middleware,
    http::{ApiResult, BorrowedNext, HttpError, HttpFuture, Request, Response, StatusCode},
};
use openrust_activitylog::{Subject, facades::Activitylog};
use serde_json::{Value, json};

pub(crate) struct Audit;

#[derive(Clone)]
struct Targets(Vec<String>);

/// 复用本次请求的审计行。一条批量操作可以关联多条记录。
pub(crate) fn targets<R: crate::Resource>(
    request: &mut Request,
    ids: impl IntoIterator<Item = i64>,
) {
    let keys = ids
        .into_iter()
        .map(|id| format!("{}:{id}", R::PATH))
        .collect();
    request.parts_mut().extensions.insert(Targets(keys));
}

pub(crate) async fn history<R: crate::Resource>(id: i64) -> Result<Value, HttpError> {
    let rows = Activitylog::repository()?
        .query()
        .in_log("admin")
        .where_property_contains("targets", json!(format!("{}:{id}", R::PATH)))
        .map_err(|_| openrust::abort(500))?
        .limit(20)
        .get()
        .await
        .map_err(|_| openrust::abort(500))?;
    // 不回传整份属性、操作者 IP 或批次中的其他记录编号。
    Ok(Value::Array(
        rows.into_iter()
            .map(|row| {
                json!({
                    "id":row.id,
                    "event":row.event,
                    "actor":row.causer.map(|s|s.id),
                    "created_at":row.created_at,
                    "status":row.properties["status"],
                    "action":row.properties["action"],
                })
            })
            .collect(),
    ))
}

/// 标头只区分后台客户端；身份及结果以宿主处理后的会话和准入检查为准。
pub(crate) struct HostAudit;

// OAuth 跳转无法附加客户端标头。仅关联同一会话发起的登录，绑定账号的回调不计登录。
async fn provider_login(request: &mut Request, next: BorrowedNext<'_>) -> Response {
    use openrust::contracts::session::Session as _;
    const KEY: &str = "admin.social_login";
    let provider = request.route("provider").unwrap_or_default().to_owned();
    if request.route_name() == Some("user.providers.redirect") {
        let admin = request.query(Some("from_admin")).ok().flatten() == Some(json!("1"));
        if let Ok(session) = request.session_mut() {
            session.pull(KEY);
            if admin {
                let _ = session.put(KEY, json!(provider));
            }
        }
        return next.run(request).await;
    }
    let started = request.session_mut().ok().and_then(|s| s.pull(KEY));
    if started != Some(json!(provider)) || identity(request).await.is_some() {
        return next.run(request).await;
    }
    let response = next.run(request).await;
    if response.status().is_redirection()
        && let Some(actor) = identity(request).await
        && crate::session::allowed(request).await.unwrap_or(false)
    {
        let properties = json!({"action":"socialite","platform":platform(request), "ip":request.get_client_ip(), "status":response.status().as_u16()});
        if record("admin.api.login", Some(actor), properties)
            .await
            .is_err()
        {
            openrust::report(std::io::Error::other("后台第三方登录审计写入失败"));
        }
    }
    response
}

impl Middleware for HostAudit {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if request.method() == openrust::http::Method::GET
                && matches!(
                    request.route_name(),
                    Some("user.providers.redirect" | "user.providers.callback")
                )
            {
                return Ok(provider_login(request, next).await);
            }
            if request.method() != openrust::http::Method::POST
                || request.header("x-openrust-admin") != Some("1")
            {
                return Ok(next.run(request).await);
            }
            let (event, action) = match request.route_name() {
                Some("passkey.login") => ("admin.api.login", "passkey"),
                Some("passkey.store") => ("admin.api.passkeys.store", "passkey"),
                Some("login.store") => ("admin.api.login", "password"),
                Some("two-factor.login.store") => ("admin.api.login", "two_factor"),
                _ => return Ok(next.run(request).await),
            };
            let response = next.run(request).await;
            let login = event == "admin.api.login";
            let actor = if !login || response.status().is_success() {
                identity(request).await
            } else {
                None
            };
            // 密码通过但仍待二次挑战时，尚未完成登录。
            if response.status().is_success()
                && (actor.is_none() || !crate::session::allowed(request).await.unwrap_or(false))
            {
                return Ok(response);
            }
            let mut properties = json!({"action":action,"platform":platform(request),"status":response.status().as_u16()});
            if login {
                properties["ip"] = json!(request.get_client_ip());
            }
            if record(event, actor, properties).await.is_err() {
                openrust::report(std::io::Error::other("后台宿主认证审计写入失败"));
            }
            Ok(response)
        })
    }
}

#[derive(Clone)]
pub struct ActionInfo(pub &'static str, pub Vec<i64>);

/// 只存设备操作计数，不保存会话标识、密码或选择句柄。
#[derive(Clone)]
pub(crate) struct DeviceResults {
    pub revoked: usize,
    pub changed: usize,
}

/// 只记录经过登记校验的资源与策略标识，不记录业务查询内容。
#[derive(Clone)]
pub struct ScopeInfo(pub String, pub String);

/// 非数字作业标识及每项操作的机器可读结果，不保存请求体或异常内容。
#[derive(Clone)]
pub struct OperationResults(pub Vec<(String, &'static str)>);

// 只存客户端自报的平台大类，不保留原始设备字符串或版本号。
fn platform(request: &Request) -> Option<&'static str> {
    let ua = request.user_agent()?;
    ["Android", "iPhone", "iPad", "Windows", "Macintosh", "Linux"]
        .into_iter()
        .find(|name| ua.contains(name))
}

async fn identity(request: &mut Request) -> Option<String> {
    match openrust::auth::user_id(request).await.ok()??.0 {
        Value::Number(id) => Some(id.to_string()),
        Value::String(id) => Some(id),
        _ => None,
    }
}

impl Middleware for Audit {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if request.method().is_safe() {
                return Ok(next.run(request).await);
            }
            let route = request.route_name().unwrap_or("admin.api").to_owned();
            let login = route == "admin.api.login";
            let mut actor = if login { None } else { identity(request).await };
            let mut properties = json!({"platform":platform(request)});
            if login && let Some(ip) = request.get_client_ip() {
                properties["ip"] = json!(ip);
            }
            for name in [
                "role",
                "user",
                "record",
                "department",
                "position",
                "destination",
            ] {
                if let Some(id) = request.route(name).and_then(|v| v.parse::<u64>().ok()) {
                    properties[name] = json!(id);
                }
            }
            let response = next.run(request).await;
            if login && response.status().is_success() {
                actor = identity(request).await;
            }
            properties["status"] = json!(response.status().as_u16());
            if let Some(counts) = request.parts().extensions.get::<DeviceResults>() {
                properties["revoked"] = json!(counts.revoked);
                properties["changed"] = json!(counts.changed);
                properties["action"] = json!(if counts.revoked + counts.changed == 1 {
                    "revoke_device"
                } else {
                    "revoke_devices"
                });
            }
            if let Some(ScopeInfo(resource, mode)) = request.parts().extensions.get::<ScopeInfo>() {
                properties["resource"] = json!(resource);
                properties["mode"] = json!(mode);
            }
            if let Some(OperationResults(results)) =
                request.parts().extensions.get::<OperationResults>()
            {
                properties["results"] = json!(results);
            }
            if let Some(ActionInfo(name, ids)) = request.parts().extensions.get::<ActionInfo>() {
                properties["action"] = json!(name);
                properties["ids"] = json!(ids);
            }
            if response.status().is_success()
                && let Some(Targets(keys)) = request.parts().extensions.get::<Targets>()
            {
                properties["targets"] = json!(keys);
            }
            // 业务操作已结束，审计写入失败交给异常报告器，保留原响应。
            if record(&route, actor, properties).await.is_err() {
                openrust::report(std::io::Error::other("后台操作审计写入失败"));
            }
            Ok(response)
        })
    }
}

pub(crate) async fn session_expired(actor: Value) {
    let actor = actor
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| actor.to_string());
    if record(
        "admin.api.session.expired",
        Some(actor),
        json!({"action":"session_timeout","status":401}),
    )
    .await
    .is_err()
    {
        openrust::report(std::io::Error::other("后台会话到期审计写入失败"));
    }
}

const PASSWORD_RESET: &str = "admin.console.password.reset";

pub(crate) async fn password_reset(user: i64) -> openrust_activitylog::Result<()> {
    record(PASSWORD_RESET, None, json!({"user":user,"status":200})).await
}

async fn record(
    route: &str,
    actor: Option<String>,
    mut properties: Value,
) -> openrust_activitylog::Result<()> {
    // 个人动态只为已识别的操作者建索引。匿名失败和无法识别的平台不附加设备信息。
    if (actor.is_none() || properties["platform"].is_null())
        && let Some(map) = properties.as_object_mut()
    {
        map.remove("platform");
    }
    if actor.is_some()
        && let Some(module) = route
            .strip_prefix("admin.api.")
            .and_then(|name| name.split('.').next())
    {
        properties["module"] = json!(module);
    }
    // 登录前的失败、二次挑战中间态和其他操作都不读取登录历史。
    let alert = if route == "admin.api.login"
        && signed_in(&properties)
        && let Some(id) = actor
            .as_deref()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
    {
        login_change(id, &properties).await
    } else {
        None
    };
    let mut logger =
        Activitylog::logger().map_err(|_| openrust_activitylog::Error::InvalidConfiguration)?;
    if let Some(id) = actor {
        logger.by(Subject::new("user", id)?)?;
    } else {
        logger.by_anonymous();
    }
    let saved = logger
        .in_log("admin")
        .event(route)
        .with_properties(properties)
        .log(route)
        .await?;
    if saved.is_some()
        && let Some((recipient, alert)) = alert
        && recipient.notify(&alert).await.is_err()
    {
        openrust::report(std::io::Error::other("后台登录环境变更提醒投递失败"));
    }
    Ok(())
}

fn time_bound(request: &Request, name: &str) -> Result<Option<i64>, HttpError> {
    request
        .query(Some(name))?
        .map(|v| {
            v.as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| (0..=253_402_300_799).contains(n))
                .map(|seconds| seconds * 1000)
                .ok_or_else(|| openrust::abort(422).into())
        })
        .transpose()
}

pub fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    list(request, false)
}

pub(crate) fn personal(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    list(request, true)
}

fn list(request: &mut Request, personal: bool) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let mut query = Activitylog::repository()?.query().in_log("admin");
        let from = time_bound(request, "created_from")?;
        let before = time_bound(request, "created_before")?;
        if let (Some(start), Some(end)) = (from, before)
            && start >= end
        {
            return Err(openrust::abort(422).into());
        }
        if let Some(start) = from {
            query = query
                .created_from(start)
                .map_err(|_| openrust::abort(422))?;
        }
        if let Some(end) = before {
            query = query
                .created_before(end)
                .map_err(|_| openrust::abort(422))?;
        }
        if let Some(value) = request.query(Some("status"))? {
            let status = value
                .as_str()
                .and_then(|s| s.parse::<u16>().ok())
                .filter(|n| (100..=599).contains(n))
                .ok_or_else(|| openrust::abort(422))?;
            query = query
                .where_property_contains("status", json!(status))
                .map_err(|_| openrust::abort(422))?;
        }
        if let Some(scope) = request.query(Some("assignment"))? {
            if personal {
                return Err(openrust::abort(422).into());
            }
            use crate::organization_api;
            use openrust::support::facades::{Db, Gate};
            Gate::authorize(request, organization_api::MANAGE, &[]).await?;
            let members = organization_api::filter_members(
                Db::table("users")?.select(["id"]),
                &organization_api::catalog().await?,
                &scope,
            )?;
            // 活动库可独立配置，跨连接只传递本次获准的用户编号，绝不截断统计。
            let mut ids = Vec::new();
            for member in members.limit(1001).get_rows().await? {
                ids.push(member.try_get::<i64>("id")?);
            }
            query = query
                .caused_by_any("user", ids)
                .map_err(|_| openrust::abort(422))?;
        }
        if let Some(value) = request.query(Some("module"))? {
            let module = value
                .as_str()
                .filter(|s| {
                    !s.is_empty()
                        && s.len() <= 128
                        && s.bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
                })
                .ok_or_else(|| openrust::abort(422))?;
            query = query
                .where_property_contains("module", json!(module))
                .map_err(|_| openrust::abort(422))?;
        }
        if let Some(value) = request.query(Some("event"))? {
            let event = value
                .as_str()
                .filter(|name| {
                    (name.starts_with("admin.api.") || *name == PASSWORD_RESET)
                        && name.len() <= 160
                        && name
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'_'))
                })
                .ok_or_else(|| openrust::abort(422))?;
            query = query.for_event(event);
        }
        let actor = request.query(Some("actor"))?;
        if personal {
            if actor.is_some() {
                return Err(openrust::abort(422).into());
            }
            let id = openrust::auth::user_id(request)
                .await?
                .and_then(|(id, _)| id.as_i64())
                .filter(|id| *id > 0)
                .ok_or_else(|| openrust::abort(403))?;
            query = query.caused_by(
                &Subject::new("user", id.to_string()).map_err(|_| openrust::abort(403))?,
            );
        } else if let Some(value) = actor {
            let actor = value
                .as_str()
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|id| *id > 0)
                .ok_or_else(|| openrust::abort(422))?;
            query = query.caused_by(
                &Subject::new("user", actor.to_string()).map_err(|_| openrust::abort(422))?,
            );
        }
        if let Some(value) = request.query(Some("before"))? {
            let before = value
                .as_str()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| openrust::abort(422))?;
            query = query.before(before);
        }
        let mut rows = query
            .limit(21)
            .get()
            .await
            .map_err(|_| openrust::abort(500))?;
        let next = if rows.len() > 20 {
            rows.truncate(20);
            rows.last().and_then(|row| row.id)
        } else {
            None
        };
        let items: Vec<_> = rows.into_iter().map(|row| summary(row, personal)).collect();
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"items":items,"next":next})),
        )
    })
}

fn signed_in(properties: &Value) -> bool {
    matches!(properties["status"].as_u64(), Some(200..=299))
        || (properties["action"] == "socialite"
            && matches!(properties["status"].as_u64(), Some(300..=399)))
}

struct LoginChange {
    network: bool,
    platform: bool,
}

impl Notification for LoginChange {
    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }

    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        let change = match (self.network, self.platform) {
            (true, true) => "网络地址和设备平台",
            (true, _) => "网络地址",
            _ => "设备平台",
        };
        Ok(Some(DatabaseMessage {
            kind: Some("admin.login.changed".into()),
            data: json!({
                "title":"后台登录环境发生变化",
                "body":format!("本次登录的{change}与上一次不同。如非本人操作，请检查登录设备并修改密码。")
            }),
            read_at: None,
        }))
    }
}

// 仅比较两次均有记录的信号，不将共享地址或客户端自报平台作为身份凭据。
async fn login_change(id: i64, current: &Value) -> Option<(crate::AdminRecipient, LoginChange)> {
    let current_ip = current["ip"]
        .as_str()
        .and_then(|s| s.parse::<std::net::IpAddr>().ok());
    let current_platform = current["platform"].as_str();
    if current_ip.is_none() && current_platform.is_none() {
        return None;
    }
    let Ok(repository) = Activitylog::repository() else {
        openrust::report(std::io::Error::other("后台登录审计仓库不可用"));
        return None;
    };
    let rows = repository
        .query()
        .in_log("admin")
        .for_event("admin.api.login")
        .limit(1)
        .latest_per_causer("user", &[id])
        .await;
    let Ok(rows) = rows else {
        openrust::report(std::io::Error::other("后台登录环境变更检查失败"));
        return None;
    };
    let last = rows.first().filter(|r| signed_in(&r.properties))?;
    let network = current_ip
        .zip(login_ip(last))
        .is_some_and(|(a, b)| a.to_canonical() != b.to_canonical());
    let platform = current_platform
        .zip(last.properties["platform"].as_str())
        .is_some_and(|(a, b)| a != b);
    (network || platform).then_some((crate::AdminRecipient(id), LoginChange { network, platform }))
}

fn login_ip(row: &openrust_activitylog::ActivityRecord) -> Option<std::net::IpAddr> {
    row.properties["ip"].as_str()?.parse().ok()
}

/// 用户目录按当前页批量读取内置登录审计，未获审计权限时不查询仓储。
pub async fn latest_logins(
    request: &mut Request,
    ids: &[i64],
) -> Result<Option<std::collections::BTreeMap<i64, Value>>, HttpError> {
    if !openrust::support::facades::Gate::allows(request, "admin.audit.view", &[]).await? {
        return Ok(None);
    }
    let mut logins = std::collections::BTreeMap::new();
    let rows = Activitylog::repository()?
        .query()
        .in_log("admin")
        .for_event("admin.api.login")
        .limit(1000)
        .latest_per_causer("user", ids)
        .await;
    let Ok(rows) = rows else {
        openrust::report(std::io::Error::other("后台最近登录审计读取失败"));
        return Ok(None);
    };
    for row in rows {
        if let Some(id) = row.causer.as_ref().and_then(|c| c.id.parse::<i64>().ok())
            && signed_in(&row.properties)
        {
            logins.insert(id, json!({"created_at":row.created_at,"ip":login_ip(&row)}));
        }
    }
    Ok(Some(logins))
}

fn summary(row: openrust_activitylog::ActivityRecord, personal: bool) -> Value {
    let ip = login_ip(&row);
    let mut item = json!({
        "id": row.id,
        "event": row.event,
        "actor": row.causer.map(|s| s.id),
        "created_at": row.created_at,
    });
    if item["event"] == "admin.api.login" {
        item["ip"] = json!(ip);
    }
    for name in ["status", "record"] {
        if let Some(value) = row.properties[name].as_u64() {
            item[name] = json!(value);
        }
    }
    for key in ["resource", "action", "module"] {
        if let Some(value) = row.properties[key].as_str() {
            item[key] = json!(value);
        }
    }
    if personal {
        if let Some(value) = row.properties["platform"].as_str() {
            item["platform"] = json!(value);
        }
        return item;
    }
    for name in [
        "revoked",
        "changed",
        "role",
        "user",
        "department",
        "position",
        "destination",
    ] {
        if let Some(id) = row.properties[name].as_u64() {
            item[name] = json!(id);
        }
    }
    if let Some(value) = row.properties["mode"].as_str() {
        item["mode"] = json!(value);
    }
    if let Some(results) = row.properties["results"].as_array() {
        let safe: Vec<_> = results
            .iter()
            .filter_map(|entry| {
                let id = entry[0].as_str()?;
                let status = entry[1].as_str()?;
                (id.len() <= 128
                    && id
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
                    && matches!(
                        status,
                        "busy"
                            | "missing"
                            | "mismatch"
                            | "deleted"
                            | "unsupported"
                            | "queued"
                            | "error"
                            | "cancelled"
                            | "succeeded"
                            | "failed"
                            | "skipped"
                    ))
                .then(|| json!({"id":id,"status":status}))
            })
            .collect();
        item["results"] = json!(safe);
    }
    if let Some(ids) = row.properties["ids"].as_array() {
        let ids: Vec<_> = ids.iter().filter_map(Value::as_u64).take(100).collect();
        item["ids"] = json!(ids);
    }
    item
}
