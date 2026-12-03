use crate::storage::StorageFeature;

use openrust::{
    database::{DatabaseError, DatabaseResult},
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    routing::{Router, RoutingError},
    support::{Str, facades::Facade},
};
use serde_json::{Value, json};

use super::{
    Admission, Gateway, HttpResult, Protocol, Target, UsageAdmission, admit, authorize,
    request_too_large,
};
use crate::{
    session_affinity,
    usage::{
        Settlement,
        ark_video_tasks::{ArkVideoTask, ENDPOINT, PENDING},
    },
};

const PROTOCOL: Protocol = Protocol::OpenAi;
const TASKS: &str = "/contents/generations/tasks";

pub(super) fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.post(TASKS, submit)?;
    router.get("/contents/generations/tasks/{id}", get)?;
    router.delete("/contents/generations/tasks/{id}", delete)?;
    Ok(())
}

fn submit(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(create(request))
}

fn get(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(resource(request, false))
}

fn delete(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(resource(request, true))
}

async fn create(request: &mut Request) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(response) => return response,
    };
    let Some(store) = gateway.store_for(StorageFeature::ArkVideos) else {
        return not_found();
    };
    let bytes = match request.body_bytes().await {
        Ok(bytes) => bytes,
        Err(HttpError::PayloadTooLarge) => return request_too_large(PROTOCOL),
        Err(_) => return invalid("无法读取方舟视频任务请求"),
    };
    let Ok(mut payload) = serde_json::from_slice::<Value>(&bytes) else {
        return invalid("方舟视频任务需要 JSON 对象");
    };
    let Some(model) = payload["model"].as_str().map(str::to_owned) else {
        return invalid("方舟视频任务需要公开模型名");
    };
    if payload
        .get("callback_url")
        .is_some_and(|value| !value.is_null())
    {
        return invalid("方舟视频任务请使用网关查询状态");
    }
    let Some(config) = gateway
        .models
        .get(&model)
        .filter(|_| key.allows_model(&model))
    else {
        return not_found();
    };
    let Some((target, scope)) = config
        .ark_video_targets(&key)
        .find_map(|target| scope(&model, target).map(|scope| (target, scope)))
    else {
        return not_found();
    };
    if key.output_quota().is_some() {
        return invalid("方舟视频任务暂无法核定输出 Token 配额");
    }
    let pricing = match gateway.video_charges(&key, &model, target, None) {
        Ok(pricing) => pricing,
        Err(message) => return invalid(message),
    };
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let owner = key.usage_owner().invocation_scope("ark-videos");
    if let Some(content) = payload.get_mut("content").and_then(Value::as_array_mut) {
        for part in content
            .iter_mut()
            .filter(|part| part["type"] == "draft_task")
        {
            let Some(id) = part["draft_task"]["id"]
                .as_str()
                .filter(|id| Str::is_ulid(id))
            else {
                return not_found();
            };
            match store.ark_video(&owner, id).await {
                Ok(Some(draft)) if draft.scope == scope => {
                    part["draft_task"]["id"] = json!(draft.upstream_id)
                }
                Ok(_) => return not_found(),
                Err(_) => return unavailable(),
            }
        }
    }
    let mut task = ArkVideoTask {
        id: Str::ulid().to_string(),
        model,
        scope,
        upstream_id: String::new(),
    };
    let mut attempt = match gateway
        .video_usage(
            &key,
            (&task.id, &task.model, ENDPOINT),
            target,
            ENDPOINT,
            None,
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
    if store.reserve_ark_video(&task, &owner).await.is_err() {
        return unavailable();
    }
    if !attempt.begin_dispatch().await {
        return unavailable();
    }
    attempt.outcome("upstream_error");
    payload["model"] = json!(target.upstream_model);
    let adapter = target
        .provider
        .ark_video_gateway()
        .expect("已校验方舟视频连接");
    let Ok(response) = adapter.create_ark_video(&payload).await else {
        return upstream_error();
    };
    attempt.status(response.status());
    if !response.successful() {
        return provider_error(response.status());
    }
    let Ok(data) = response.json::<Value>() else {
        return upstream_error();
    };
    let Some(id) = data["id"].as_str().filter(|id| {
        (1..=128).contains(&id.len())
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    }) else {
        return upstream_error();
    };
    task.upstream_id = id.to_owned();
    let Some(attempt_id) = attempt.attempt_id() else {
        return unavailable();
    };
    if store.attach_ark_video(&task, attempt_id).await.is_err() {
        return unavailable();
    }
    attempt.outcome(PENDING);
    attempt.defer_settlement();
    Response::json(StatusCode::OK, json!({"id":task.id}))
}

async fn resource(request: &mut Request, delete: bool) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(response) => return response,
    };
    let (Some(store), Some(id)) = (
        gateway.store_for(StorageFeature::ArkVideos),
        request.route("id").filter(|id| Str::is_ulid(id)),
    ) else {
        return not_found();
    };
    let owner = key.usage_owner().invocation_scope("ark-videos");
    let task = match store.ark_video(&owner, id).await {
        Ok(Some(task)) => task,
        Ok(None) => return not_found(),
        Err(_) => return unavailable(),
    };
    let Some(target) = gateway
        .models
        .get(&task.model)
        .filter(|_| key.allows_model(&task.model))
        .into_iter()
        .flat_map(|model| model.ark_video_targets(&key))
        .find(|target| scope(&task.model, target).as_deref() == Some(&task.scope))
    else {
        return not_found();
    };
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let adapter = target
        .provider
        .ark_video_gateway()
        .expect("已校验方舟视频连接");
    let response = if delete {
        adapter.delete_ark_video(&task.upstream_id).await
    } else {
        adapter.get_ark_video(&task.upstream_id).await
    };
    let Ok(response) = response else {
        return upstream_error();
    };
    if !response.successful() {
        return provider_error(response.status());
    }
    if delete {
        return Response::json(StatusCode::OK, json!({}));
    }
    let Ok(mut data) = response.json::<Value>() else {
        return upstream_error();
    };
    if data["id"].as_str() != Some(task.upstream_id.as_str()) {
        return upstream_error();
    }
    if let Some(settlement) = terminal_usage(&task, &data)
        && store.finish_ark_video(&task, settlement).await.is_err()
    {
        return unavailable();
    }
    data["id"] = json!(task.id);
    data["model"] = json!(task.model);
    if data["error"].is_object() {
        data["error"] = json!({"code":"upstream_error","message":"方舟视频任务执行失败"});
    }
    Response::json(StatusCode::OK, data)
}

pub(crate) async fn recover(gateway: &Gateway, limit: u64) -> DatabaseResult<Value> {
    let store = gateway
        .store_for(StorageFeature::ArkVideos)
        .ok_or(DatabaseError::InvalidQuery("未启用网关用量记录"))?;
    let mut claimed = 0;
    let mut terminal = 0;
    for (attempt, id, due) in store.due_ark_videos(limit).await? {
        if !store.claim_ark_video(&attempt, due).await? {
            continue;
        }
        claimed += 1;
        let Some(task) = store.find_ark_video(&id, None).await? else {
            continue;
        };
        let Some(target) = gateway
            .models
            .get(&task.model)
            .into_iter()
            .flat_map(|model| model.ark_video_recovery_targets())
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
        let adapter = target
            .provider
            .ark_video_gateway()
            .expect("已校验方舟视频连接");
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(20),
            adapter.get_ark_video(&task.upstream_id),
        )
        .await;
        if let Some(lease) = lease {
            let _ = lease.release().await;
        }
        let Ok(Ok(response)) = result else { continue };
        if !response.successful() {
            continue;
        }
        let Ok(data) = response.json::<Value>() else {
            continue;
        };
        if data["id"].as_str() == Some(task.upstream_id.as_str())
            && let Some(settlement) = terminal_usage(&task, &data)
            && store.finish_ark_video(&task, settlement).await?
        {
            terminal += 1;
        }
    }
    Ok(json!({"claimed":claimed,"terminal":terminal}))
}

fn terminal_usage(task: &ArkVideoTask, data: &Value) -> Option<Settlement> {
    let outcome = match data["status"].as_str()? {
        "succeeded" => "completed",
        "failed" => "video_failed",
        "expired" => "video_expired",
        "cancelled" => "video_cancelled",
        _ => return None,
    };
    let output = data["usage"]["completion_tokens"]
        .as_i64()
        .filter(|count| *count >= 0);
    if outcome == "completed" && output.is_none() {
        return None;
    }
    let mut context: openrust::log::LogContext = [
        ("upstream_endpoint".into(), json!(ENDPOINT)),
        ("upstream_request_id".into(), json!(task.upstream_id)),
        ("status".into(), json!(StatusCode::OK.as_u16())),
    ]
    .into_iter()
    .collect();
    if let Some(output) = output {
        context.insert("input_tokens".into(), json!(0));
        context.insert("output_tokens".into(), json!(output));
        context.insert("confirmed_error_usage".into(), json!(true));
    }
    let mut settlement = Settlement::from_context(outcome, &context, true);
    // 上游资费随输入素材、模型版本和工具而变，按正式账单核销。
    settlement.cost_pending = true;
    if outcome == "video_cancelled" && output.is_none() {
        settlement.state = "not_generated";
    }
    Some(settlement)
}

fn scope(model: &str, target: &Target) -> Option<String> {
    let upstream = target
        .provider
        .ark_video_gateway()?
        .ark_video_scope()
        .ok()?;
    Some(session_affinity::key(&[
        model,
        &target.affinity_key,
        &upstream,
    ]))
}

fn provider_error(status: StatusCode) -> HttpResult {
    match status {
        StatusCode::NOT_FOUND => not_found(),
        StatusCode::BAD_REQUEST | StatusCode::CONFLICT | StatusCode::UNPROCESSABLE_ENTITY => {
            PROTOCOL.error(status, "invalid_request", "方舟视频任务不接受当前操作")
        }
        StatusCode::TOO_MANY_REQUESTS => {
            PROTOCOL.error(status, "rate_limit", "方舟视频任务请求过多")
        }
        _ => upstream_error(),
    }
}

fn invalid(message: &str) -> HttpResult {
    PROTOCOL.error(StatusCode::BAD_REQUEST, "invalid_request", message)
}

fn budget_exceeded(code: &str, message: &str, retry: u64) -> HttpResult {
    PROTOCOL
        .error(StatusCode::TOO_MANY_REQUESTS, code, message)
        .map(|response| response.header(http::header::RETRY_AFTER, http::HeaderValue::from(retry)))
}

fn not_found() -> HttpResult {
    PROTOCOL.error(
        StatusCode::NOT_FOUND,
        "not_found",
        "方舟视频任务或模型不可用",
    )
}

fn unavailable() -> HttpResult {
    PROTOCOL.error(
        StatusCode::SERVICE_UNAVAILABLE,
        "usage_unavailable",
        "方舟视频任务持久化暂不可用",
    )
}

fn upstream_error() -> HttpResult {
    PROTOCOL.error(
        StatusCode::BAD_GATEWAY,
        "upstream_error",
        "上游方舟视频任务请求失败",
    )
}
