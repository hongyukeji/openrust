use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{App, Facade},
};
use serde_json::json;

pub(super) fn routes(router: &mut Router) {
    super::operations::routes(router);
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
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({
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
