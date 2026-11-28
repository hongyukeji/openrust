use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::{Str, facades::Facade},
};
use openrust_ai::XaiVideoOperation;
use serde_json::{Value, json};

use super::{
    Admission, Gateway, HttpResult, Protocol, Target, account_state_unavailable, admit, authorize,
    request_too_large,
};
use crate::{session_affinity, usage::xai_video_tasks::VideoTask};

const PROTOCOL: Protocol = Protocol::OpenAi;

pub(super) fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.post("/videos", generate)?;
    router.post("/videos/generations", generate)?;
    router.post("/videos/edits", edit)?;
    router.post("/videos/extensions", extend)?;
    router.get("/videos/{id}", get)?;
    router.get("/videos/{operation}/{id}", get)?;
    Ok(())
}

fn generate(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(submit(request, "generations", XaiVideoOperation::Generate))
}

fn edit(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(submit(request, "edits", XaiVideoOperation::Edit))
}

fn extend(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(submit(request, "extensions", XaiVideoOperation::Extend))
}

fn get(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(status(request))
}

async fn submit(request: &mut Request, name: &str, operation: XaiVideoOperation) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(response) => return response,
    };
    let Some(store) = &gateway.usage_store else {
        return not_found();
    };
    let bytes = match request.body_bytes().await {
        Ok(bytes) => bytes,
        Err(HttpError::PayloadTooLarge) => return request_too_large(PROTOCOL),
        Err(_) => return invalid("无法读取视频任务请求"),
    };
    let Ok(mut payload) = serde_json::from_slice::<Value>(&bytes) else {
        return invalid("视频任务需要 JSON 对象");
    };
    let Some(model) = payload["model"].as_str().filter(|model| !model.is_empty()) else {
        return invalid("视频任务需要公开模型名");
    };
    if contains_provider_file(&payload) {
        return invalid("视频任务不接受供应商文件标识");
    }
    let model = model.to_owned();
    let Some(config) = gateway
        .models
        .get(&model)
        .filter(|_| key.allows_model(&model))
    else {
        return not_found();
    };
    let Some((target, scope)) = config
        .video_targets(&key)
        .find_map(|target| scope(&model, target).map(|scope| (target, scope)))
    else {
        return not_found();
    };
    if key.live_has_budget_or_quota(target) {
        return invalid("视频任务暂无法验证当前预算或配额");
    }
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let cache = gateway.account_cache_store.as_deref();
    let lease = if let Some(account) = &target.account {
        if let Some(cooldown) = &account.cooldown
            && !matches!(cooldown.remaining(cache).await, Ok(None))
        {
            return account_state_unavailable(PROTOCOL);
        }
        match account.acquire(cache).await {
            Ok(Admission::Allowed(lease)) => lease,
            _ => return account_state_unavailable(PROTOCOL),
        }
    } else {
        None
    };
    let mut task = VideoTask {
        id: Str::ulid().to_string(),
        owner: key.usage_owner().invocation_scope("xai-videos"),
        model,
        scope,
        operation: name.to_owned(),
        upstream_id: String::new(),
    };
    if store.reserve_xai_video(&task).await.is_err() {
        return unavailable();
    }
    payload["model"] = json!(target.upstream_model);
    let video = target.provider.xai_video_gateway().expect("已校验视频连接");
    let result = video.submit_video(operation, &payload).await;
    if let Some(lease) = lease {
        let _ = lease.release().await;
    }
    let Ok(response) = result else {
        return upstream_error();
    };
    if !response.successful() {
        return upstream_error();
    }
    let Some(upstream_id) = response.json::<Value>().ok().and_then(|data| {
        data["request_id"]
            .as_str()
            .filter(|id| valid_upstream_id(id))
            .map(str::to_owned)
    }) else {
        return upstream_error();
    };
    task.upstream_id = upstream_id;
    if store.attach_xai_video(&task).await.is_err() {
        return unavailable();
    }
    Response::json(StatusCode::OK, json!({"request_id":task.id}))
}

async fn status(request: &mut Request) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(response) => return response,
    };
    let (Some(store), Some(id)) = (
        &gateway.usage_store,
        request.route("id").filter(|id| Str::is_ulid(id)),
    ) else {
        return not_found();
    };
    let owner = key.usage_owner().invocation_scope("xai-videos");
    let task = match store.xai_video(&owner, id).await {
        Ok(Some(task)) => task,
        Ok(None) => return not_found(),
        Err(_) => return unavailable(),
    };
    if request
        .route("operation")
        .is_some_and(|operation| operation != task.operation)
    {
        return not_found();
    }
    let Some(model) = gateway
        .models
        .get(&task.model)
        .filter(|_| key.allows_model(&task.model))
    else {
        return not_found();
    };
    let Some(target) = model
        .video_targets(&key)
        .find(|target| scope(&task.model, target).as_deref() == Some(&task.scope))
    else {
        return not_found();
    };
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let video = target.provider.xai_video_gateway().expect("已校验视频连接");
    let Ok(response) = video.get_video(&task.upstream_id).await else {
        return upstream_error();
    };
    if !response.successful() {
        return upstream_error();
    }
    let Ok(data) = response.json::<Value>() else {
        return upstream_error();
    };
    let Some(state @ ("pending" | "done" | "expired" | "failed")) = data["status"].as_str() else {
        return upstream_error();
    };
    let mut result = json!({"request_id":task.id,"status":state,"model":task.model});
    if let Some(duration) = data["video"]["duration"].as_u64() {
        result["video"] = json!({"duration":duration});
    }
    Response::json(StatusCode::OK, result)
}

fn scope(model: &str, target: &Target) -> Option<String> {
    let upstream = target.provider.xai_video_gateway()?.video_scope().ok()?;
    Some(session_affinity::key(&[
        model,
        &target.affinity_key,
        &upstream,
    ]))
}

fn contains_provider_file(value: &Value) -> bool {
    match value {
        Value::Object(fields) => {
            fields.contains_key("file_id") || fields.values().any(contains_provider_file)
        }
        Value::Array(items) => items.iter().any(contains_provider_file),
        _ => false,
    }
}

fn valid_upstream_id(id: &str) -> bool {
    (1..=128).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn invalid(message: &str) -> HttpResult {
    PROTOCOL.error(StatusCode::BAD_REQUEST, "invalid_request", message)
}

fn unavailable() -> HttpResult {
    PROTOCOL.error(
        StatusCode::SERVICE_UNAVAILABLE,
        "usage_unavailable",
        "视频任务持久化暂不可用",
    )
}

fn not_found() -> HttpResult {
    PROTOCOL.error(StatusCode::NOT_FOUND, "not_found", "视频任务或模型不可用")
}

fn upstream_error() -> HttpResult {
    PROTOCOL.error(
        StatusCode::BAD_GATEWAY,
        "upstream_error",
        "上游视频任务请求失败",
    )
}
