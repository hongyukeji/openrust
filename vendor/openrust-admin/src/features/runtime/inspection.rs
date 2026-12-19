use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{App, Facade},
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

fn sample(path: PathBuf) -> Value {
    let mut system = sysinfo::System::new();
    system.refresh_cpu_usage();
    std::thread::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL);
    system.refresh_cpu_usage();
    system.refresh_memory();
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let disk = disks
        .iter()
        .filter(|d| path.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count());
    json!({"cores":system.cpus().len(),"cpu_percent":(!system.cpus().is_empty()).then(||system.global_cpu_usage()),"memory_total":system.total_memory(),"memory_used":system.used_memory(),"disk_total":disk.map(|d|d.total_space()),"disk_available":disk.map(|d|d.available_space()),"uptime":sysinfo::System::uptime()})
}

async fn check(probe: impl Future<Output = bool>) -> Value {
    let start = Instant::now();
    let status = match tokio::time::timeout(Duration::from_secs(3), probe).await {
        Ok(true) => "ok",
        Ok(false) => "error",
        Err(_) => "timeout",
    };
    json!({"status":status,"ms":start.elapsed().as_millis()})
}

pub(crate) fn routes(router: &mut Router) {
    crate::operations::routes(router);
    router
        .get("/dashboard/system", system)
        .name("admin.api.system")
        .can("admin.system.view", &[]);
    router
        .get("/dashboard/routes", route_list)
        .name("admin.api.routes")
        .can("admin.routes.view", &[]);
    router
        .get("/dashboard/packages", packages)
        .name("admin.api.packages")
        .can("admin.packages.view", &[]);
}

fn system(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let app = App::get_facade_root()?;
        let path = app.storage_path("");
        let (metrics, db, cache, queue) = tokio::join!(
            tokio::task::spawn_blocking(move || sample(path)),
            check(async {
                let Ok(query) = openrust::support::facades::Db::table("admin_roles") else {
                    return false;
                };
                query.first_row().await.is_ok()
            }),
            check(async {
                openrust::cache::Cache::get("admin:health:probe")
                    .await
                    .is_ok()
            }),
            check(async {
                let Ok(manager) = openrust::queue::QueueFacade::manager() else {
                    return false;
                };
                let name = manager.default_connection();
                let Ok(connection) = manager.connection(Some(name)) else {
                    return false;
                };
                match manager.connection_is_direct_worker_queue(name) {
                    Ok(true) => manager
                        .sizes(name, connection.default_queue())
                        .await
                        .is_ok(),
                    Ok(false) => manager
                        .connection_is_synchronous(Some(name))
                        .unwrap_or(false),
                    Err(_) => false,
                }
            })
        );
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({
                "metrics":metrics.ok(),"health":{"database":db,"cache":cache,"queue":queue},"checked_at":openrust::time::Timestamp::now().as_second(),
                "framework":app.version(),"admin":env!("CARGO_PKG_VERSION"),
                "os":std::env::consts::OS,"arch":std::env::consts::ARCH,
                "configuration_cached":app.configuration_is_cached(),"routes_cached":app.routes_are_cached(),
                "route_count":app.routes().len(),"package_count":app.package_manifest().packages().len()
            })),
        )
    })
}

fn route_list(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let app = App::get_facade_root()?;
        // 仅返回路由模板，不公开处理器路径或中间件参数。
        let items: Vec<_> = app
            .routes()
            .iter()
            .map(|route| json!({"methods":route.methods,"uri":route.uri}))
            .collect();
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}

fn packages(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        let app = App::get_facade_root()?;
        let items: Vec<_> = app
            .package_manifest()
            .packages()
            .iter()
            .map(|package| json!({"name":package.name,"version":package.version}))
            .collect();
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}
