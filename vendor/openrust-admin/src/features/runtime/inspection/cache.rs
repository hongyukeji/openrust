//! 只允许管理员按公开别名失效宿主登记的精确缓存键。
use super::check;
use crate::operations::unavailable;
use openrust::{
    cache::Cache,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{App, Config, Facade},
};
use serde_json::json;
use std::collections::BTreeMap;

pub(super) fn routes(router: &mut Router) {
    router
        .get("/dashboard/cache", status)
        .name("admin.api.cache")
        .can("admin.system.view", &[]);
    router
        .get("/dashboard/cache/{scope}/lock", lock_status)
        .name("admin.api.cache.lock")
        .can("admin.system.view", &[]);
    router
        .post("/dashboard/cache/{scope}/invalidate", invalidate)
        .name("admin.api.cache.invalidate")
        .can("admin.system.view", &[])
        .can("admin.cache.invalidate", &[])
        .middleware_name("throttle:10,1,admin-cache-invalidate");
}

fn registry(path: &str) -> Result<BTreeMap<String, String>, HttpError> {
    let Some(settings) = Config::get(path)? else {
        return Ok(BTreeMap::new());
    };
    let registered =
        serde_json::from_value::<BTreeMap<String, String>>(settings).map_err(unavailable)?;
    if registered.iter().any(|(name, key)| {
        name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            || key.trim().is_empty()
            || key.contains('*')
    }) {
        return Err(openrust::abort(503).into());
    }
    Ok(registered)
}

type Registry = BTreeMap<String, String>;

fn scopes() -> Result<(Registry, Registry), HttpError> {
    let items = registry("admin.cache_scopes")?;
    let locks = registry("admin.cache_locks")?;
    let reserved: std::collections::BTreeSet<_> = locks.values().collect();
    if items.values().any(|key| reserved.contains(key)) {
        return Err(openrust::abort(503).into());
    }
    Ok((items, locks))
}

fn lock_status(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let scope = request.route("scope").ok_or(HttpError::NotFound)?;
        let name = registry("admin.cache_locks")?
            .remove(scope)
            .ok_or(HttpError::NotFound)?;
        // 仅查询登记的锁，不获取、续期、释放或返回持有者令牌。
        let mut lock =
            Cache::lock(&name, Some(std::time::Duration::from_secs(30))).map_err(unavailable)?;
        let held = tokio::time::timeout(std::time::Duration::from_secs(3), lock.is_locked())
            .await
            .map_err(unavailable)?
            .map_err(unavailable)?;
        Response::json(StatusCode::OK, ApiResult::success(json!({"locked":held})))
    })
}

fn status(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let app = App::get_facade_root()?;
        let store = Cache::get_facade_root()?
            .default_store_name()
            .map_err(unavailable)?;
        // 只投影配置中的驱动名。运行时注册的仓储可能没有配置，不能从别名推断驱动。
        let driver = Config::get("cache.stores")?.and_then(|stores| {
            stores
                .get(&store)?
                .get("driver")?
                .as_str()
                .map(str::to_owned)
        });
        let (items, locks) = scopes()?;
        let probe = check(async { Cache::get("admin:health:probe").await.is_ok() }).await;
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({
                "store":store,"configured_driver":driver,"probe":probe,"hit_rate":null,
                "configuration_cached":app.configuration_is_cached(),"routes_cached":app.routes_are_cached(),
                "locks":locks.keys().collect::<Vec<_>>(),"scopes":items.keys().collect::<Vec<_>>()
            })),
        )
    })
}

fn invalidate(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if request
            .json_field(None)
            .await?
            .is_some_and(|body| body != json!({}))
            || request.parts().uri.query().is_some_and(|q| !q.is_empty())
        {
            return Err(openrust::abort(422).into());
        }
        let scope = request.route("scope").ok_or(HttpError::NotFound)?;
        let key = scopes()?.0.remove(scope).ok_or(HttpError::NotFound)?;
        Cache::forget(&key).await.map_err(unavailable)?;
        #[cfg(feature = "activitylog")]
        {
            let result = crate::panel::OperationResults(vec![(scope.to_owned(), "invalidated")]);
            request.parts_mut().extensions.insert(result);
        }
        Ok(Response::no_content())
    })
}
