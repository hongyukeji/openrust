//! 仅为本地开发环境中宿主登记的表提供只读结构，不接受 SQL 或运行时连接参数。
use crate::operations::unavailable;
use openrust::{
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    routing::Router,
    support::facades::{Config, Db},
};
use serde_json::json;
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    table: String,
    connection: Option<String>,
    model: Option<String>,
    module: Option<String>,
}

type Entries = BTreeMap<String, Entry>;

fn registry(request: &Request) -> Result<Entries, HttpError> {
    if !super::local_development()? {
        return Err(HttpError::NotFound);
    }
    // 内置客户端可随请求携带语言参数。表与连接始终由登记项决定。
    let locale = request
        .extensions()
        .get::<openrust::http::middleware::LocaleSelection>()
        .and_then(|selection| selection.query_parameter.as_deref());
    if request.parts().uri.query().is_some_and(|q| !q.is_empty()) {
        let params = request.query(None)?.unwrap_or_default();
        if !params.as_object().is_some_and(|map| {
            map.len() == 1
                && locale.is_some_and(|key| map.get(key).is_some_and(serde_json::Value::is_string))
        }) {
            return Err(openrust::abort(422).into());
        }
    }
    let Some(value) = Config::get("admin.schema_tables")? else {
        return Ok(Entries::new());
    };
    let entries = serde_json::from_value::<Entries>(value).map_err(unavailable)?;
    let identifier = |s: &str| {
        !s.is_empty() && s.len() <= 100 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    for (alias, entry) in &entries {
        if !identifier(alias)
            || !identifier(&entry.table)
            || entry.connection.as_deref().is_some_and(|s| !identifier(s))
            || entry
                .module
                .as_deref()
                .is_some_and(|s| !identifier(s) || !s.as_bytes()[0].is_ascii_alphabetic())
            || entry.model.as_deref().is_some_and(|s| {
                !identifier(s) || !s.as_bytes()[0].is_ascii_uppercase() || s.contains('_')
            })
            || entry.module.is_some() && entry.model.is_none()
        {
            return Err(openrust::abort(503).into());
        }
    }
    Ok(entries)
}

pub(super) fn routes(router: &mut Router) {
    router
        .get("/dashboard/schema", list)
        .name("admin.api.schema")
        .can("admin.schema.view", &[]);
    router
        .get("/dashboard/schema/{entry}", describe)
        .name("admin.api.schema.describe")
        .can("admin.schema.view", &[]);
}

fn list(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let entries = registry(request)?;
        let tables = entries
            .into_iter()
            .map(|(id, entry)| json!({"id":id,"table":entry.table,"connection":entry.connection}))
            .collect::<Vec<_>>();
        Response::json(StatusCode::OK, ApiResult::success(tables))
    })
}

fn describe(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let entries = registry(request)?;
        let entry = request
            .route("entry")
            .and_then(|id| entries.get(id))
            .ok_or(HttpError::NotFound)?;
        let connection = Db::connection(entry.connection.as_deref()).map_err(unavailable)?;
        let mut schema = connection.get_schema_builder();
        let table = &entry.table;
        let columns = schema.get_columns(table).await.map_err(unavailable)?;
        if columns.is_empty() {
            return Err(HttpError::NotFound);
        }
        let columns: Vec<_> = columns.into_iter().map(|col| {
            let name = col.name.to_ascii_lowercase();
            let sensitive = ["password","secret","token","credential","private_key","api_key"]
                .iter().any(|key| name.contains(key));
            let default = if sensitive { None } else { col.default };
            json!({
                "name":col.name,"type":col.full_type,"nullable":col.nullable,"primary":col.primary,
                "default":default,"comment":col.comment,"auto_increment":col.auto_increment
            })
        }).collect();
        let indexes = schema.get_indexes(table).await.map_err(unavailable)?;
        let indexes: Vec<_> = indexes
            .into_iter()
            .map(|index| {
                json!({
                    "name":index.name,"type":index.index_type,"columns":index.columns,
                    "unique":index.unique,"primary":index.primary
                })
            })
            .collect();
        let foreign = schema.get_foreign_keys(table).await.map_err(unavailable)?;
        let foreign: Vec<_> = foreign
            .into_iter()
            .map(|key| {
                // 约束名称也可能包含未登记的目标表名。
                let known = key
                    .foreign_schema
                    .as_deref()
                    .is_none_or(|schema_name| schema_name == schema.get_current_schema_name())
                    && entries.values().any(|target| {
                        target.connection == entry.connection && target.table == key.foreign_table
                    });
                let target =
                    known.then(|| json!({"table":key.foreign_table,"columns":key.foreign_columns}));
                let name = if known { key.name } else { None };
                json!({"name":name,"columns":key.columns,"target":target})
            })
            .collect();
        let generator = entry
            .model
            .as_ref()
            .filter(|_| entry.connection.is_none())
            .map(|model| json!({"model":model,"module":entry.module}));
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"connection":connection.get_name(),"table":table,
            "columns":columns,"indexes":indexes,"foreign_keys":foreign,"generator":generator})),
        )
    })
}
