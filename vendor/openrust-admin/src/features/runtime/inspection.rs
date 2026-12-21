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

mod cache;
mod developer;
mod extensions;
mod schema;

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

#[cfg(all(feature = "telescope", feature = "activitylog"))]
mod exceptions;

pub(crate) fn routes(router: &mut Router) {
    #[cfg(all(feature = "telescope", feature = "activitylog"))]
    exceptions::routes(router);
    cache::routes(router);
    schema::routes(router);
    crate::operations::routes(router);
    router
        .post("/dashboard/generator", preview_resource)
        .name("admin.api.generator")
        .can("admin.generator.view", &[]);
    router
        .get("/dashboard/system", system)
        .name("admin.api.system")
        .can("admin.system.view", &[]);
    router
        .get("/dashboard/api-console", developer::console)
        .name("admin.api.console")
        .can("admin.console.view", &[]);
    router
        .get("/dashboard/api-docs", developer::docs)
        .name("admin.api.docs")
        .can("admin.docs.view", &[]);
    router
        .get("/dashboard/routes", developer::routes)
        .name("admin.api.routes")
        .can("admin.routes.view", &[]);
    router
        .get("/dashboard/extensions", extensions::index)
        .name("admin.api.extensions")
        .can("admin.packages.view", &[]);
    router
        .get("/dashboard/packages", packages)
        .name("admin.api.packages")
        .can("admin.packages.view", &[]);
}

fn system(_request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let app = App::get_facade_root()?;
        let config = openrust::support::facades::Config::get_facade_root()?;
        // 只读取公开的版本标识和环境类别，避免诊断中出现任意配置内容。
        let version = config.get("app.version").and_then(|v| {
            let value = v.as_str()?;
            (value.len() <= 64
                && value.starts_with(|c: char| c.is_ascii_digit())
                && value
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-')))
            .then(|| value.to_owned())
        });
        let env = config.get("app.env");
        let environment = env
            .as_ref()
            .and_then(Value::as_str)
            .filter(|name| {
                matches!(
                    *name,
                    "local" | "production" | "staging" | "testing" | "development"
                )
            })
            .unwrap_or("custom");
        let path = app.storage_path("");
        let (metrics, db, cache, mut queue) = tokio::join!(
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
        // 同步连接没有可以检测的独立队列服务。
        if openrust::queue::QueueFacade::manager()
            .is_ok_and(|manager| manager.connection_is_synchronous(None).unwrap_or(false))
        {
            queue["status"] = json!("unconfigured");
        }
        #[cfg(any(
            feature = "pulse",
            feature = "horizon",
            feature = "telescope",
            feature = "chat"
        ))]
        let links = super::monitoring::links(_request).await;
        #[cfg(not(any(
            feature = "pulse",
            feature = "horizon",
            feature = "telescope",
            feature = "chat"
        )))]
        let links: Vec<Value> = Vec::new();
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({
                "links":links,
                "metrics":metrics.ok(),"health":{"database":db,"cache":cache,"queue":queue},"checked_at":openrust::time::Timestamp::now().as_second(),
                "application_version":version,"environment":environment,
                "build":if cfg!(debug_assertions){"debug_assertions"}else{"no_debug_assertions"},
                "os_version":sysinfo::System::os_version(),"framework":app.version(),"admin":env!("CARGO_PKG_VERSION"),
                "os":std::env::consts::OS,"arch":std::env::consts::ARCH,
                "configuration_cached":app.configuration_is_cached(),"routes_cached":app.routes_are_cached(),
                "route_count":app.routes().len(),"package_count":app.package_manifest().packages().len()
            })),
        )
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

pub(crate) fn local_development() -> Result<bool, HttpError> {
    Ok(
        openrust::support::facades::Config::get_facade_root()?.get("app.env")
            == Some("local".into()),
    )
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    model: String,
    module: Option<String>,
    #[serde(default)]
    exclude: Vec<String>,
    search: Option<Vec<String>>,
}

impl Preview {
    fn arguments(&self) -> Result<Vec<String>, HttpError> {
        let identifier = |name: &str| {
            (1..=100).contains(&name.len())
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        };
        let model = |name: &str| {
            identifier(name) && name.as_bytes()[0].is_ascii_uppercase() && !name.contains('_')
        };
        if !model(&self.model)
            || self
                .module
                .as_deref()
                .is_some_and(|s| !identifier(s) || !s.as_bytes()[0].is_ascii_alphabetic())
        {
            return Err(openrust::abort(422).into());
        }
        let mut args = vec![self.model.clone(), "--generate".into()];
        if let Some(module) = &self.module {
            args.push(format!("--module={module}"));
        }
        let mut keys = std::collections::BTreeSet::new();
        for (flag, names) in [
            ("exclude", Some(&self.exclude)),
            ("search", self.search.as_ref()),
        ] {
            let Some(names) = names else { continue };
            if names.len() > 100 || names.iter().any(|s| !identifier(s) || !keys.insert(s)) {
                return Err(openrust::abort(422).into());
            }
            if !names.is_empty() {
                args.push(format!("--{flag}={}", names.join(",")));
            } else if flag == "search" {
                args.push("--no-search".into());
            }
        }
        Ok(args)
    }
}

// 与命令行使用同一个预览入口。禁止浏览器指定命令、原始参数、写入位置或全表授权。
fn preview_resource(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !local_development()? {
            return Err(openrust::abort(404).into());
        }
        let body = request.json_field(None).await?.unwrap_or_default();
        if !body.is_object() {
            return Err(openrust::abort(422).into());
        }
        let preview: Preview = serde_json::from_value(body).map_err(|_| openrust::abort(422))?;
        let mut args = preview.arguments()?;
        let command = format!("./artisan make:admin-resource {}", args.join(" "));
        args.extend(["--dry-run".into(), "--json".into()]);
        let tokens = args
            .into_iter()
            .map(std::ffi::OsString::from)
            .collect::<Vec<_>>();
        let mut output = openrust::console::Output::default();
        let code = openrust::support::facades::Artisan::call_exact(
            "make:admin-resource",
            &tokens,
            &mut output,
        )
        .await
        .map_err(|_| openrust::abort(422))?;
        if code != 0 {
            return Err(openrust::abort(422).into());
        }
        let mut data: Value =
            serde_json::from_str(&output.stdout).map_err(|_| openrust::abort(500))?;
        if preview.exclude.iter().any(|key| {
            !data["fields"]
                .as_array()
                .is_some_and(|columns| columns.iter().any(|col| col["name"].as_str() == Some(key)))
        }) {
            return Err(openrust::abort(422).into());
        }
        data["command"] = json!(command);
        Response::json(StatusCode::OK, ApiResult::success(data))
    })
}
