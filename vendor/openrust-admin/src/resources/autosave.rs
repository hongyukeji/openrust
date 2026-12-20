//! 每个标签页的临时文本独立存放。读取和写入都要检查当前角色、行范围和字段。
use super::{FieldAccess, Operation, Resource, actor, bad_record, invalid, scoped};
use openrust::{
    cache::{Cache, Ttl, Value as Cached},
    http::{ApiResult, HttpError, HttpFuture, Method, Request, Response, StatusCode},
    support::facades::Gate,
};
use serde_json::{Value, json};

fn unavailable(_: impl std::fmt::Debug) -> HttpError {
    openrust::abort(503).into()
}

pub(super) fn handle<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let id = user.as_i64().ok_or_else(|| openrust::abort(403))?;
        let args = request.query(None)?;
        let record = args
            .as_ref()
            .and_then(|a| a.get("record"))
            .map(|v| {
                v.as_str()
                    .and_then(|s| s.parse::<i64>().ok())
                    .filter(|&n| n > 0)
                    .ok_or_else(bad_record)
            })
            .transpose()?;
        let nonce = request
            .route("draft")
            .filter(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            .ok_or_else(bad_record)?;
        let key = format!(
            "admin:draft:{}:{id}:{}:{nonce}",
            R::PATH,
            record.unwrap_or_default()
        );
        if let Some(record) = record {
            for (permission, op) in [("view", Operation::Show), ("update", Operation::Update)] {
                Gate::authorize(request, &format!("{}.{permission}", R::ABILITY), &[]).await?;
                if !scoped::<R>(&user, op)?
                    .r#where("id", "=", record)
                    .use_write_connection()
                    .exists()
                    .await?
                {
                    return Err(bad_record());
                }
            }
        } else {
            Gate::authorize(request, &format!("{}.create", R::ABILITY), &[]).await?;
        }
        if request.method() == Method::DELETE {
            Cache::forget(&key).await.map_err(unavailable)?;
            return Ok(Response::no_content());
        }
        let access = FieldAccess::for_request::<R>(request, true).await?;
        let allowed = |field: &str| {
            R::AUTOSAVE_FIELDS.contains(&field)
                && !access.hidden.contains(field)
                && !access.readonly.contains(field)
        };
        if request.method() == Method::PUT {
            let data = request
                .json_field(None)
                .await?
                .ok_or_else(|| invalid("draft"))?;
            let rev = data["revision"]
                .as_i64()
                .filter(|n| if record.is_some() { *n > 0 } else { *n == 0 })
                .ok_or_else(|| invalid("revision"))?;
            let fields = data["fields"]
                .as_object()
                .filter(|m| !m.is_empty())
                .ok_or_else(|| invalid("fields"))?;
            if !data.as_object().is_some_and(|m| m.len() == 2)
                || fields
                    .iter()
                    .any(|(k, v)| !allowed(k) || (!v.is_null() && !v.is_string()))
                || data.to_string().len() > 512 * 1024
            {
                return Err(invalid("fields"));
            }
            // 冲突稿仍保存原始基线。这里不修改业务表，正式保存继续使用版本锁。
            let value = Cached::Json(json!({"revision":rev,"fields":fields}));
            if !Cache::put(&key, &value, Ttl::Seconds(86400))
                .await
                .map_err(unavailable)?
            {
                return Err(openrust::abort(503).into());
            }
            return Ok(Response::no_content());
        }
        let mut data = match Cache::get(&key).await.map_err(unavailable)? {
            Some(Cached::Json(value)) => value,
            _ => Value::Null,
        };
        if let Some(fields) = data.get_mut("fields").and_then(Value::as_object_mut) {
            fields.retain(|k, _| allowed(k));
            if fields.is_empty() {
                data = Value::Null;
            }
        }
        Response::json(StatusCode::OK, ApiResult::success(json!({"draft":data})))
            .map(|r| r.with_header("cache-control", "private, no-store"))
    })
}
