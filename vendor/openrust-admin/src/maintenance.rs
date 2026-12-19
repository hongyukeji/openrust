//! 先验证浏览器可带回原生维护通行 Cookie，再切换框架维护驱动。
use openrust::{
    cache::{Cache, Ttl, Value as Cached},
    contracts::session::Session as _,
    foundation::{
        events::{MaintenanceModeDisabled, MaintenanceModeEnabled},
        http::middleware::PreventRequestsDuringMaintenance as Access,
    },
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::{
        Str,
        facades::{Config, Event, Gate, MaintenanceMode, Validator},
    },
    validation::{Data, RuleSet},
};
use serde_json::{Value, json};

const CONTROL: &str = "admin.maintenance.control";
const VIEW: &str = "admin.settings.ui_security.view";
const UPDATE: &str = "admin.settings.ui_security.update";
const PENDING: &str = "admin.maintenance_ticket";

pub(super) fn routes(router: &mut Router, limit: &str) {
    router
        .get("/maintenance", show)
        .name("admin.api.maintenance.show")
        .can(VIEW, &[]);
    router
        .post("/maintenance/prepare", prepare)
        .name("admin.api.maintenance.prepare")
        .can(VIEW, &[])
        .can(UPDATE, &[])
        .can(CONTROL, &[])
        .middleware_name(limit);
    router
        .post("/maintenance", change::<true>)
        .name("admin.api.maintenance.down")
        .can(VIEW, &[])
        .can(UPDATE, &[])
        .can(CONTROL, &[]);
    router
        .delete("/maintenance", change::<false>)
        .name("admin.api.maintenance.up")
        .can(VIEW, &[])
        .can(UPDATE, &[])
        .can(CONTROL, &[]);
}

fn unavailable<E>(_: E) -> HttpError {
    openrust::abort(503).into()
}
fn conflict() -> HttpError {
    openrust::abort(409).into()
}
fn supported(driver: &str) -> Result<bool, HttpError> {
    // 进程内仓储无法由独立的 Artisan 进程恢复，也不能协调多个 Web 进程。
    let durable = |store: &str| {
        matches!(
            Config::string_or(&format!("cache.stores.{store}.driver"), "").as_str(),
            "file" | "database" | "redis"
        )
    };
    let default = Cache::get_default_driver().map_err(unavailable)?;
    Ok(durable(&default)
        && match driver {
            "file" => true,
            "cache" => {
                let store = Config::get("app.maintenance.store")?;
                durable(
                    store
                        .as_ref()
                        .and_then(Value::as_str)
                        .filter(|v| !v.is_empty() && *v != "0")
                        .unwrap_or(&default),
                )
            }
            _ => false,
        })
}

fn show(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let driver = MaintenanceMode::get_default_driver().map_err(unavailable)?;
        let data = MaintenanceMode::data().await.map_err(unavailable)?;
        let active = data.is_some();
        let operation = data
            .as_ref()
            .and_then(|d| d.get("admin_operation"))
            .and_then(Value::as_str);
        let control = supported(&driver)?
            && (!active || operation.is_some())
            && Gate::allows(request, UPDATE, &[]).await?
            && Gate::allows(request, CONTROL, &[]).await?;
        Response::json(
            StatusCode::OK,
            ApiResult::success(
                json!({"driver":driver,"active":active,"control":control,"operation":operation.filter(|_|control)}),
            ),
        )
    })
}

async fn actor(request: &mut Request) -> Result<Value, HttpError> {
    openrust::auth::user_id(request)
        .await?
        .map(|v| v.0)
        .ok_or(HttpError::Unauthenticated)
}

fn prepare(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body = request.json_field(None).await?.unwrap_or_default();
        if body.as_object().is_none_or(|o| o.len() != 1)
            || body["current_password"]
                .as_str()
                .is_none_or(|p| p.is_empty() || p.len() > 4096)
        {
            return Err(openrust::abort(422).into());
        }
        Validator::make(
            Data::new(body)?,
            RuleSet::parse([("current_password", "required|string|current_password")])?,
        )?
        .validate_request(request)
        .await?;
        if !supported(&MaintenanceMode::get_default_driver().map_err(unavailable)?)?
            || MaintenanceMode::active().await.map_err(unavailable)?
        {
            return Err(conflict());
        }
        let ticket = Str::random(40);
        let secret = Str::random(64);
        let owner = actor(request).await?;
        if !Cache::add(
            &format!("admin:maintenance:{ticket}"),
            &Cached::Json(json!({"secret":secret,"owner":owner})),
            Ttl::Seconds(60),
        )
        .await
        .map_err(unavailable)?
        {
            return Err(conflict());
        }
        request.session_mut()?.put(PENDING, json!(ticket))?;
        Access::prepare_bypass(
            Response::json(StatusCode::OK, ApiResult::success(json!({"ticket":ticket})))?,
            &secret,
        )
    })
}

fn change<const DOWN: bool>(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let body = request.json_field(None).await?.unwrap_or_default();
        let field = if DOWN { "ticket" } else { "operation" };
        let id = body[field]
            .as_str()
            .filter(|v| {
                v.len() == 40
                    && v.bytes().all(|c| c.is_ascii_alphanumeric())
                    && body.as_object().is_some_and(|o| o.len() == 1)
            })
            .ok_or_else(|| openrust::abort(422))?;
        if !supported(&MaintenanceMode::get_default_driver().map_err(unavailable)?)? {
            return Err(conflict());
        }
        let mut lock = Cache::lock(
            "admin:maintenance:change",
            Some(std::time::Duration::from_secs(30)),
        )
        .map_err(unavailable)?;
        if !lock.acquire_exclusive().await.map_err(unavailable)? {
            return Err(conflict());
        }
        let result = toggle::<DOWN>(request, id).await;
        if lock.release().await.is_err() {
            openrust::report(std::io::Error::other("释放维护状态锁失败"));
        }
        result
    })
}

async fn toggle<const DOWN: bool>(request: &mut Request, id: &str) -> Result<Response, HttpError> {
    let mode = MaintenanceMode::driver(None).map_err(unavailable)?;
    let data = mode.data().await.map_err(unavailable)?;
    if DOWN {
        if data.is_some() || request.session()?.get(PENDING).and_then(Value::as_str) != Some(id) {
            return Err(conflict());
        }
        let Some(Cached::Json(info)) = Cache::pull(&format!("admin:maintenance:{id}"))
            .await
            .map_err(unavailable)?
        else {
            return Err(conflict());
        };
        request.session_mut()?.forget(&[PENDING]);
        let secret = info["secret"]
            .as_str()
            .filter(|s| s.len() == 64)
            .ok_or_else(conflict)?;
        if info["owner"] != actor(request).await? || !Access::has_bypass(request, secret) {
            return Err(conflict());
        }
        let payload = [
            ("status".into(), json!(503)),
            ("retry".into(), json!(60)),
            ("admin_operation".into(), json!(Str::random(40))),
            ("secret".into(), json!(secret)),
        ]
        .into_iter()
        .collect();
        mode.activate(&payload).await.map_err(unavailable)?;
        Event::dispatch(MaintenanceModeEnabled)
            .await
            .map_err(unavailable)?;
    } else {
        let data = data.ok_or_else(conflict)?;
        if data.get("admin_operation").and_then(Value::as_str) != Some(id)
            || !data
                .get("secret")
                .and_then(Value::as_str)
                .is_some_and(|s| Access::has_bypass(request, s))
        {
            return Err(conflict());
        }
        mode.deactivate().await.map_err(unavailable)?;
        Event::dispatch(MaintenanceModeDisabled)
            .await
            .map_err(unavailable)?;
    }
    Ok(Response::no_content())
}
