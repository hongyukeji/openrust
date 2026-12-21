//! 路由索引使用装配后的路由快照。仅本地开发者可查看简化的处理器标识和接口文档。
use crate::{openapi, operations::unavailable};
use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    support::facades::{App, Facade},
};
use serde_json::{Value, json};

fn short_type(description: &str) -> Option<&str> {
    let short = description.split('<').next()?.rsplit("::").next()?;
    (!short.is_empty()
        && short.len() <= 100
        && short
            .bytes()
            .all(|v| v.is_ascii_alphanumeric() || v == b'_'))
    .then_some(short)
}

pub(super) fn routes(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let app = App::get_facade_root()?;
        let local = super::local_development()?;
        let details = local
            && crate::resources::abilities(request)
                .await?
                .iter()
                .any(|name| name == "admin.routes.inspect");
        let items: Vec<_> = app
            .routes()
            .iter()
            .map(|route| {
                let mut item = json!({"methods":route.methods,"uri":route.uri});
                if details {
                    item["name"] = json!(route.name);
                    item["handler"] = json!(short_type(&route.handler));
                    item["middleware"] = json!(
                        route
                            .middleware
                            .iter()
                            .filter_map(|m| short_type(m))
                            .collect::<Vec<_>>()
                    );
                }
                item
            })
            .collect();
        Response::json(StatusCode::OK, ApiResult::success(items))
    })
}

// 只导出可用操作实际引用的结构，保留嵌套依赖并防止循环引用无限展开。
fn collect_schemas(value: &Value, schemas: &Value, used: &mut std::collections::BTreeSet<String>) {
    match value {
        Value::Array(values) => {
            for value in values {
                collect_schemas(value, schemas, used);
            }
        }
        Value::Object(fields) => {
            if let Some(name) = fields
                .get("$ref")
                .and_then(Value::as_str)
                .and_then(|s| s.strip_prefix("#/components/schemas/"))
                && used.insert(name.to_owned())
            {
                collect_schemas(&schemas[name], schemas, used);
            }
            for field in fields.values() {
                collect_schemas(field, schemas, used);
            }
        }
        _ => {}
    }
}

pub(super) fn docs(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    catalog(request, false)
}

pub(super) fn console(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    catalog(request, true)
}

fn catalog(request: &mut Request, console: bool) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !super::local_development()? {
            return Err(HttpError::NotFound);
        }
        let app = App::get_facade_root()?;
        let abilities = crate::resources::abilities(request)
            .await?
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>();
        if console && !abilities.contains("admin.console.view") {
            return Err(openrust::abort(403).into());
        }
        let mut doc = openapi::document(&app, false).await.map_err(unavailable)?;
        if let Some(paths) = doc["paths"].as_object_mut() {
            paths.retain(|_, value| {
                let Some(operations) = value.as_object_mut() else {
                    return false;
                };
                operations.retain(|_, op| match op.get("x-ability") {
                    Some(Value::String(name)) => {
                        let granted =
                            |key: &Value| key.as_str().is_some_and(|key| abilities.contains(key));
                        abilities.contains(name.as_str())
                            && op.get("x-required-abilities").is_none_or(|required| {
                                required
                                    .as_array()
                                    .is_some_and(|all| all.iter().all(granted))
                            })
                    }
                    Some(_) => false,
                    None => !console,
                });
                operations.keys().any(|method| {
                    matches!(
                        method.as_str(),
                        "get" | "post" | "delete" | "patch" | "put" | "head" | "options"
                    )
                })
            });
        }
        let mut used = std::collections::BTreeSet::new();
        collect_schemas(&doc["paths"], &doc["components"]["schemas"], &mut used);
        if let Some(schemas) = doc["components"]["schemas"].as_object_mut() {
            schemas.retain(|name, _| used.contains(name));
        }
        Response::json(StatusCode::OK, ApiResult::success(doc))
    })
}
