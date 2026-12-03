use crate::storage::StorageFeature;

use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::{Str, facades::Facade},
};
use openrust_ai::XaiVideoOperation;
use serde_json::{Value, json};

use super::{
    Admission, Gateway, HttpResult, Protocol, Target, UsageAdmission, account_state_unavailable,
    admit, authorize, request_too_large,
};
use crate::{
    billing::Amount,
    session_affinity,
    usage::{Settlement, xai_video_tasks::VideoTask},
};

const PROTOCOL: Protocol = Protocol::OpenAi;

pub(super) fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.post("/videos", generate)?;
    router.post("/videos/generations", generate)?;
    router.post("/videos/edits", edit)?;
    router.post("/videos/extensions", extend)?;
    router.get("/videos/{id}", get)?;
    router.get("/videos/{id}/content", content)?;
    router.get("/videos/{operation}/{id}", get)?;
    router.get("/videos/{operation}/{id}/content", content)?;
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
    Box::pin(status(request, false))
}

fn content(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(status(request, true))
}

async fn submit(
    request: &mut Request,
    name: &'static str,
    operation: XaiVideoOperation,
) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(response) => return response,
    };
    let Some(store) = gateway.store_for(StorageFeature::XaiVideos) else {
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
    if key.output_quota().is_some() {
        return invalid("视频任务不适用输出 Token 配额");
    }
    let max_seconds = match operation {
        XaiVideoOperation::Generate => 15,
        XaiVideoOperation::Edit => 9,
        XaiVideoOperation::Extend => 25,
    };
    let pricing = match gateway.video_charges(&key, &model, target, Some(max_seconds)) {
        Ok(pricing) => pricing,
        Err(message) => return invalid(message),
    };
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
        if let Some(lease) = lease {
            let _ = lease.release().await;
        }
        return unavailable();
    }
    let mut attempt = match gateway
        .video_usage(
            &key,
            (&task.id, &task.model, "videos"),
            target,
            name,
            lease,
            pricing,
        )
        .await
    {
        Ok(attempt) => attempt,
        Err(UsageAdmission::BudgetLimited(retry)) => {
            return budget_exceeded(
                "budget_exceeded",
                &crate::localization::error("group_budget_exceeded", "分组货币预算不足"),
                retry,
            );
        }
        Err(UsageAdmission::AccountBudgetLimited(retry)) => {
            return budget_exceeded(
                "account_budget_exceeded",
                &crate::localization::error(
                    "upstream_account_budget_exceeded",
                    "上游连接成本预算不足",
                ),
                retry,
            );
        }
        Err(_) => return unavailable(),
    };
    if !attempt.begin_dispatch().await {
        attempt.release().await;
        return unavailable();
    }
    payload["model"] = json!(target.upstream_model);
    let video = target.provider.xai_video_gateway().expect("已校验视频连接");
    let result = video.submit_video(operation, &payload).await;
    attempt.release().await;
    attempt.outcome("upstream_error");
    let Ok(response) = result else {
        return upstream_error();
    };
    attempt.status(response.status());
    attempt.observe_headers(response.headers());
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
    let Some(attempt_id) = attempt.attempt_id() else {
        return unavailable();
    };
    if store.attach_xai_video(&task, attempt_id).await.is_err() {
        return unavailable();
    }
    attempt.outcome("video_pending");
    attempt.defer_settlement();
    Response::json(StatusCode::OK, json!({"request_id":task.id}))
}

async fn status(request: &mut Request, download: bool) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(response) => return response,
    };
    let (Some(store), Some(id)) = (
        gateway.store_for(StorageFeature::XaiVideos),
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
    if let Some(settlement) = video_settlement(&task, state, &data, response.status())
        && store.finish_xai_video(&task, settlement).await.is_err()
    {
        return unavailable();
    }
    let source = data["video"]["url"]
        .as_str()
        .filter(|_| state == "done")
        .and_then(|source| super::trusted_media_url(&gateway.video_task_result_origins, source));
    if download {
        return match source {
            Some(url) => download_video(url).await,
            None => not_found(),
        };
    }
    let mut result = json!({"request_id":task.id,"status":state,"model":task.model});
    if let Some(duration) = data["video"]["duration"].as_u64() {
        result["video"] = json!({"duration":duration});
    }
    if source.is_some() {
        result["video"]["url"] = json!(format!("/v1/videos/{}/content", task.id));
    }
    Response::json(StatusCode::OK, result)
}

pub(crate) async fn recover(
    gateway: &Gateway,
    limit: u64,
) -> openrust::database::DatabaseResult<Value> {
    use openrust::database::DatabaseError;
    let store = gateway
        .store_for(StorageFeature::XaiVideos)
        .ok_or(DatabaseError::InvalidQuery("未启用网关用量记录"))?;
    let mut claimed = 0;
    let mut terminal = 0;
    for (attempt, id, due) in store.due_xai_videos(limit).await? {
        if !store.claim_xai_video(&attempt, due).await? {
            continue;
        }
        claimed += 1;
        let Some(task) = store.xai_video_for_recovery(&id).await? else {
            continue;
        };
        let Some(target) = gateway
            .models
            .get(&task.model)
            .into_iter()
            .flat_map(|model| model.video_recovery_targets())
            .find(|target| scope(&task.model, target).as_deref() == Some(&task.scope))
        else {
            continue;
        };
        let cache = gateway.account_cache_store.as_deref();
        let lease = if let Some(account) = &target.account {
            if let Some(cooldown) = &account.cooldown
                && !matches!(cooldown.remaining(cache).await, Ok(None))
            {
                continue;
            }
            match account.acquire(cache).await {
                Ok(Admission::Allowed(lease)) => lease,
                _ => continue,
            }
        } else {
            None
        };
        let video = target.provider.xai_video_gateway().expect("已校验视频连接");
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            video.get_video(&task.upstream_id),
        )
        .await;
        if let Some(lease) = lease {
            let _ = lease.release().await;
        }
        let Ok(Ok(response)) = result else {
            continue;
        };
        let data = if response.status() == StatusCode::GONE {
            json!({"status":"expired"})
        } else if response.successful() {
            let Ok(data) = response.json::<Value>() else {
                continue;
            };
            data
        } else {
            continue;
        };
        if let Some(state) = data["status"].as_str()
            && let Some(settlement) = video_settlement(&task, state, &data, response.status())
        {
            store.finish_xai_video(&task, settlement).await?;
            terminal += 1;
        }
    }
    Ok(json!({"claimed":claimed,"terminal":terminal}))
}

fn video_settlement(
    task: &VideoTask,
    state: &str,
    data: &Value,
    status: StatusCode,
) -> Option<Settlement> {
    let outcome = match state {
        "done" => "completed",
        "failed" => "video_failed",
        "expired" => "video_expired",
        _ => return None,
    };
    let mut context: openrust::log::LogContext = [
        ("upstream_endpoint".into(), json!(task.operation)),
        ("upstream_request_id".into(), json!(task.upstream_id)),
        ("status".into(), json!(status.as_u16())),
    ]
    .into_iter()
    .collect();
    let mut evidence = serde_json::Map::new();
    if let Some(duration) = data["video"]["duration"].as_number()
        && duration.as_f64().is_some_and(|seconds| seconds > 0.0)
    {
        evidence.insert("video_duration_seconds".into(), json!(duration));
    }
    let ticks = data["usage"]["cost_in_usd_ticks"].as_u64();
    if let Some(ticks) = ticks {
        evidence.insert("cost_in_usd_ticks".into(), json!(ticks));
    }
    let has_evidence = !evidence.is_empty();
    if has_evidence {
        context.insert("resource_usage".into(), Value::Object(evidence));
    }
    if let Some(model) = data["model"]
        .as_str()
        .filter(|model| crate::gateway::valid_reported_identifier(model))
    {
        context.insert("reported_model".into(), json!(model));
    }
    let mut settlement = Settlement::from_context(outcome, &context, true);
    if has_evidence {
        settlement.state = "final";
    }
    settlement.reported_cost_usd = ticks.map(Amount::from_usd_ticks);
    Some(settlement)
}

async fn download_video(url: url::Url) -> HttpResult {
    use openrust::http::Body;
    use openrust::support::facades::Http;
    const MAX_VIDEO_BYTES: usize = 128 * 1024 * 1024;

    let Ok(request) = Http::pending_request() else {
        return unavailable();
    };
    let response = request
        .without_redirecting()
        .max_response_bytes(MAX_VIDEO_BYTES)
        .timeout(std::time::Duration::from_secs(60))
        .get(url.as_str())
        .await;
    let Ok(response) = response else {
        return upstream_error();
    };
    if !response.successful() {
        return upstream_error();
    }
    let mime = response
        .headers()
        .get(http::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(str::trim);
    let mime = match mime {
        Some("video/mp4") => "video/mp4",
        Some("video/webm") => "video/webm",
        _ => return upstream_error(),
    };
    let Ok(bytes) = response.body() else {
        return upstream_error();
    };
    if bytes.is_empty() || bytes.len() > MAX_VIDEO_BYTES {
        return upstream_error();
    }
    Ok(Response::new(StatusCode::OK, Body::from(bytes.to_vec()))
        .header(
            http::header::CONTENT_TYPE,
            http::HeaderValue::from_static(mime),
        )
        .header(
            http::header::CACHE_CONTROL,
            http::HeaderValue::from_static("private, no-store"),
        )
        .header(
            http::header::X_CONTENT_TYPE_OPTIONS,
            http::HeaderValue::from_static("nosniff"),
        ))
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

fn budget_exceeded(code: &str, message: &str, retry: u64) -> HttpResult {
    PROTOCOL
        .error(StatusCode::TOO_MANY_REQUESTS, code, message)
        .map(|response| response.header(http::header::RETRY_AFTER, http::HeaderValue::from(retry)))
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
