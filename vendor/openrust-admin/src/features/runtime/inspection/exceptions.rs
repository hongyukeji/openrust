//! 运维视图只按白名单投影异常。后台权限不授予 Telescope 原始日志或任意上下文访问权。
use super::*;
use openrust::support::facades::Config;
use openrust_telescope::{
    EntryResult, EntryType, EntryUpdate,
    storage::{DatabaseEntriesRepository, EntryQueryOptions, ExceptionFilter},
};
use std::sync::Arc;

pub(super) fn routes(router: &mut Router) {
    router
        .get("/audit/exceptions", index)
        .name("admin.api.exceptions.index")
        .can("admin.audit.view", &[])
        .can("admin.exceptions.view", &[]);
    router
        .get("/audit/exceptions/{incident}/trace", trace)
        .name("admin.api.exceptions.trace")
        .can("admin.audit.view", &[])
        .can("admin.exceptions.view", &[])
        .can("admin.exceptions.trace", &[]);
    router
        .post("/audit/exceptions/{incident}/resolve", resolve)
        .name("admin.api.exceptions.resolve")
        .can("admin.audit.view", &[])
        .can("admin.exceptions.view", &[])
        .can("admin.exceptions.resolve", &[]);
}

fn invalid() -> HttpError {
    openrust::abort(422).into()
}
fn failure(e: openrust_telescope::Error) -> HttpError {
    match e {
        openrust_telescope::Error::NotFound => HttpError::NotFound,
        _ => openrust::abort(503).into(),
    }
}

fn enabled() -> Result<bool, HttpError> {
    Ok(Config::get("telescope.enabled")? == Some(json!(true)))
}

async fn repository() -> Result<Arc<DatabaseEntriesRepository>, HttpError> {
    if !enabled()? {
        return Err(HttpError::NotFound);
    }
    Ok(App::make::<DatabaseEntriesRepository>().await?)
}

fn token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 160
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b))
}

fn label(value: &Value) -> Option<&str> {
    value.as_str().filter(|v| token(v))
}

fn field(request: &Request, name: &str) -> Result<Option<String>, HttpError> {
    request
        .query(Some(name))?
        .map(|v| label(&v).map(str::to_owned).ok_or_else(invalid))
        .transpose()
}

fn location(v: &Value) -> Value {
    let file = v["file"]
        .as_str()
        .and_then(|s| s.rsplit(['/', '\\']).next())
        .filter(|s| token(s));
    json!({"file":file,"line":v["line"].as_u64(),"function":label(&v["function"])})
}

fn index(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        if !enabled()? {
            return Response::json(
                StatusCode::OK,
                ApiResult::success(json!({"enabled":false,"items":[],"next":null})),
            );
        }
        let boundary = |key| {
            crate::audit::time_bound(request, key)?
                .map(|ms| jiff::Timestamp::from_millisecond(ms).map_err(|_| invalid()))
                .transpose()
        };
        let from = boundary("created_from")?;
        let until = boundary("created_before")?;
        if matches!((from,until),(Some(a),Some(b)) if a>=b) {
            return Err(invalid());
        }
        let before_sequence = field(request, "before")?
            .map(|s| s.parse::<i64>().ok().filter(|n| *n > 0).ok_or_else(invalid))
            .transpose()?;
        let scope = ExceptionFilter {
            from,
            until,
            before_sequence,
            module: field(request, "module")?,
            class: field(request, "class")?,
        };
        let mut groups = repository()
            .await?
            .exception_groups(scope, 21)
            .await
            .map_err(failure)?;
        let next = if groups.len() > 20 {
            groups.truncate(20);
            groups.last().and_then(|r| r.latest.sequence)
        } else {
            None
        };
        let items=groups.into_iter().map(|g|{
            let row=g.latest;
            let ctx=&row.content["context"];
            json!({"id":row.id,"class":label(&row.content["class"]),"module":label(&ctx["module"]),
                "request_id":label(&ctx["request_id"]).or_else(||label(&row.content["request_id"])),
                "environment":label(&row.content["environment"]).or_else(||label(&ctx["environment"])),
                "first_at":g.first_at,"last_at":g.last_at,"occurrences":g.occurrences,
                "resolved":row.content["resolved_at"].is_string()})
        }).collect::<Vec<_>>();
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"enabled":true,"items":items,"next":next})),
        )
    })
}

async fn sample_entry(
    repo: &DatabaseEntriesRepository,
    request: &Request,
) -> Result<EntryResult, HttpError> {
    let id = request.route("incident").ok_or(HttpError::NotFound)?;
    if id.len() != 36 || !id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return Err(HttpError::NotFound);
    }
    let row = repo.find(id).await.map_err(failure)?;
    if row.r#type != EntryType::Exception {
        return Err(HttpError::NotFound);
    }
    Ok(row)
}

fn trace(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let repo = repository().await?;
        let row = sample_entry(&repo, request).await?;
        let frames = row.content["trace"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|v| v.is_object())
            .take(50)
            .map(location)
            .collect::<Vec<_>>();
        Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"location":location(&row.content),"frames":frames})),
        )
    })
}

fn resolve(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let repo = repository().await?;
        let row = sample_entry(&repo, request).await?;
        let family = row
            .family_hash
            .as_ref()
            .filter(|v| !v.is_empty())
            .ok_or_else(invalid)?;
        let latest = repo
            .get(
                Some(EntryType::Exception),
                EntryQueryOptions::default()
                    .family_hash(Some(family.clone()))
                    .limit(1),
            )
            .await
            .map_err(failure)?;
        if latest.first().is_none_or(|v| v.id != row.id) || row.content["resolved_at"].is_string() {
            return Err(openrust::abort(409).into());
        }
        let now = jiff::Timestamp::now()
            .strftime("%Y-%m-%d %H:%M:%S")
            .to_string();
        let changes = serde_json::Map::from_iter([("resolved_at".to_owned(), json!(now))]);
        let missing = repo
            .update(&[EntryUpdate::make(row.id, EntryType::Exception, changes)])
            .await
            .map_err(failure)?;
        if !missing.is_empty() {
            return Err(HttpError::NotFound);
        }
        Ok(Response::no_content())
    })
}
