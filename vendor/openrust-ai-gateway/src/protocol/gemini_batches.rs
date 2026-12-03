use crate::protocol::ProtocolResult;

use crate::storage::StorageFeature;

mod download;
pub(super) mod upload;

use futures_util::StreamExt;
use openrust::{
    http::{HttpError, HttpFuture, Request, Response, StatusCode},
    log::LogContext,
    routing::{Router, RoutingError},
    support::{Str, facades::Facade},
};
use openrust_ai::{AiError, FileUpload, GeminiBatchRequest, TextEndpoint};
use serde_json::{Map, Value, json};

use super::{
    Admission, AttemptAdmission, CallIdentity, Gateway, HttpResult, Key, Protocol, Target,
    UsageAdmission, account_state_unavailable, admit, authorize, rename_model, resources,
};
use crate::{
    gemini_batch_input,
    usage::{
        Settlement, UsageStore,
        gemini_batches::{Batch, BatchIdempotency},
    },
};

const PROTOCOL: Protocol = Protocol::Gemini;

pub(super) fn routes(router: &mut Router) -> Result<(), RoutingError> {
    router.get("/files/{id}", upload::get_route)?;
    router.delete("/files/{id}", upload::delete_route)?;
    router.get("/batches", list_route)?;
    router.get("/batches/{id}", get_route)?;
    router.post("/batches/{id}", cancel_route)?;
    router.delete("/batches/{id}", delete_route)?;
    Ok(())
}

pub(super) fn download_route(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(download::serve(request))
}

fn list_route(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(list(request))
}

fn get_route(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Get))
}

fn cancel_route(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Cancel))
}

fn delete_route(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Delete))
}

pub(super) async fn create(
    request: &mut Request,
    model: String,
    endpoint: TextEndpoint,
) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(error) => return *error,
    };
    let Some(model_config) = gateway
        .models
        .get(&model)
        .filter(|_| key.allows_model(&model))
    else {
        return not_found();
    };
    if !model_config.supports_for(endpoint, &key) {
        return not_found();
    }
    let Some(store) = gateway.store_for(StorageFeature::GeminiBatches) else {
        return storage_error();
    };
    let body = match request.body_bytes().await {
        Ok(body) => body,
        Err(HttpError::PayloadTooLarge) => return super::request_too_large(PROTOCOL),
        Err(_) => return invalid("无法读取批任务正文"),
    };
    let Ok(mut data) = serde_json::from_slice::<Value>(&body) else {
        return invalid("批任务需要 JSON 对象");
    };
    if data.as_object().is_none_or(|body| body.len() != 1) {
        return invalid("批任务需要 batch 对象");
    }
    let source_keys = match upload::resolve_source(store, &key, &mut data["batch"]).await {
        Ok(keys) => keys,
        Err(error) => return *error,
    };
    let count = match validate_inline(&data["batch"], &model, endpoint) {
        Ok(count) => count,
        Err(message) => return invalid(message),
    };
    if endpoint == TextEndpoint::GeminiBatchGenerateContent
        && gemini_batch_input::requests_image_output(&data["batch"])
        && !model_config.supports_gemini_image_batches(&key)
    {
        return not_found();
    }
    submit(
        &gateway,
        &key,
        &model,
        endpoint,
        &data["batch"],
        count,
        Presentation::Native(source_keys.as_deref()),
    )
    .await
}

pub(super) enum Presentation<'a> {
    Native(Option<&'a [Option<String>]>),
    Image {
        vertex: bool,
        task_name: &'a str,
        idempotency: Option<&'a BatchIdempotency>,
        source_keys: &'a [Option<String>],
        parent_id: Option<&'a str>,
    },
}

pub(super) async fn submit(
    gateway: &Gateway,
    key: &Key,
    model: &str,
    endpoint: TextEndpoint,
    payload: &Value,
    count: i32,
    presentation: Presentation<'_>,
) -> HttpResult {
    let model_config = &gateway.models[model];
    let store = gateway
        .store_for(StorageFeature::GeminiBatches)
        .expect("已核对批任务持久化");
    let cache_store = gateway.account_cache_store.as_deref();
    for (target, _) in model_config.targets_for(endpoint, key) {
        let vertex = match presentation {
            Presentation::Image { vertex: true, .. } => target.provider.vertex_batch_provider(),
            _ => None,
        };
        let gemini = match presentation {
            Presentation::Image { vertex: true, .. } => None,
            _ => target.provider.gemini_batch_gateway(),
        };
        let Some(scope) = vertex
            .and_then(|provider| provider.batch_scope().ok())
            .or_else(|| gemini.and_then(|provider| provider.batch_scope().ok()))
        else {
            continue;
        };
        if let Some(cooldown) = target
            .account
            .as_ref()
            .and_then(|account| account.cooldown.as_ref())
        {
            match cooldown.remaining(cache_store).await {
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(_) => return account_state_unavailable(PROTOCOL),
            }
        }
        let mut payload = payload.clone();
        let charges = gateway.charge_plan(key, model, target, endpoint, &payload);
        let budget = if matches!(presentation, Presentation::Image { .. }) {
            gateway.image_batch_budget(key, target, count, charges.as_ref())
        } else {
            gateway.budget_reservations(key, target, endpoint, &mut payload, charges.as_ref())
        };
        let Ok(budget) = budget else {
            return PROTOCOL.error(
                StatusCode::BAD_REQUEST,
                "budget_unbounded",
                "无法确认此批任务的货币费用上限",
            );
        };
        let quota = match key.output_reservation(endpoint, target, &mut payload) {
            Ok(quota) => quota,
            Err(message) => return invalid(message),
        };
        rewrite_input_models(&mut payload, &target.upstream_model);
        let source_keys = match presentation {
            Presentation::Native(keys) => keys,
            Presentation::Image { source_keys, .. } => Some(source_keys),
        };
        let upload = match source_keys
            .map(|keys| upload::prepared_source(&payload, keys))
            .transpose()
        {
            Ok(upload) => upload,
            Err(message) => return invalid(message),
        };
        let lease = if let Some(account) = &target.account {
            match account.acquire(cache_store).await {
                Ok(Admission::Allowed(lease)) => lease,
                Ok(Admission::Busy) => continue,
                Err(_) => return account_state_unavailable(PROTOCOL),
            }
        } else {
            None
        };
        if let Some(response) = admit(key, PROTOCOL).await? {
            return Ok(response);
        }
        let request_id = Str::ulid().to_string();
        let identity = CallIdentity {
            request_id: &request_id,
            invocation: None,
        };
        let mut call = match gateway
            .usage(
                key,
                model,
                target,
                (endpoint, endpoint),
                identity,
                AttemptAdmission {
                    input_characters: None,
                    resource_id: None,
                    image_task_id: None,
                    lease,
                    quota,
                    budget,
                    count: 1,
                    charges,
                    operation: endpoint.path(),
                    hide_chat_usage: false,
                },
            )
            .await
        {
            Ok(mut calls) => calls.pop().expect("批任务应登记一次出站尝试"),
            Err(UsageAdmission::BudgetLimited(seconds)) => {
                return limited(seconds, "budget_exceeded");
            }
            Err(UsageAdmission::AccountBudgetLimited(seconds)) => {
                return limited(seconds, "upstream_budget_exceeded");
            }
            Err(UsageAdmission::Limited(seconds)) => {
                return limited(seconds, "output_quota_exceeded");
            }
            Err(UsageAdmission::Unavailable) => return storage_error(),
        };
        let batch = Batch {
            id: call.attempt_id().expect("批任务需要持久化用量").into(),
            owner: match presentation {
                Presentation::Native(_) => owner(key),
                Presentation::Image { .. } => image_owner(key),
            },
            scope,
            provider: target.provider_name.clone(),
            model: model.to_owned(),
            upstream_model: target.upstream_model.clone(),
            upstream_name: None,
            endpoint,
            item_count: count,
            result_keys: match presentation {
                Presentation::Native(_) => None,
                Presentation::Image { source_keys, .. } => {
                    Some(source_keys.iter().flatten().cloned().collect())
                }
            },
            downloaded_at: None,
            output_deleted_at: None,
            parent_id: match presentation {
                Presentation::Native(_) => None,
                Presentation::Image { parent_id, .. } => parent_id.map(str::to_owned),
            },
        };
        let idempotency = match presentation {
            Presentation::Native(_) => None,
            Presentation::Image { idempotency, .. } => idempotency,
        };
        match store.reserve_gemini_batch(&batch, idempotency).await {
            Ok(true) => {}
            Ok(false) if let Some(idempotency) = idempotency => {
                call.release().await;
                return super::image_batches::replay(gateway, key, idempotency)
                    .await
                    .unwrap_or_else(storage_error);
            }
            _ => return storage_error(),
        }
        if let (Some(vertex), Some(upload)) = (vertex, upload.as_ref()) {
            let source = match vertex
                .upload_input(&batch.id, upload.content().to_vec())
                .await
            {
                Ok(source) => source,
                Err(error) => {
                    if idempotency.is_some()
                        && store
                            .release_unsubmitted_gemini_batch(&batch)
                            .await
                            .is_err()
                    {
                        return storage_error();
                    }
                    return driver_error(error);
                }
            };
            if !call.begin_dispatch().await {
                return storage_error();
            }
            call.outcome("batch_submission_unknown");
            let Presentation::Image { task_name, .. } = presentation else {
                unreachable!("Vertex 仅处理图片批次");
            };
            let job = match vertex
                .create_uploaded(&batch.id, &target.upstream_model, task_name, &source)
                .await
            {
                Ok(job) => job,
                Err(error) => return driver_error(error),
            };
            let name = job["name"].as_str().expect("Vertex 已验证任务名");
            if store.attach_gemini_batch(&batch, name).await.is_err() {
                return storage_error();
            }
            call.status(StatusCode::OK);
            call.outcome("batch_submitted");
            call.defer_settlement();
            call.release().await;
            let mut batch = batch;
            batch.upstream_name = Some(name.into());
            return super::image_batches::respond(store, &batch, &vertex_job(&job), task_name)
                .await;
        }
        let provider = gemini.expect("Gemini 批次绑定原生连接");
        if let Some(upload) = upload {
            let file = match provider.upload_batch_input(upload).await {
                Ok(file) if file.id.starts_with("files/") => file,
                result => {
                    if idempotency.is_some()
                        && store
                            .release_unsubmitted_gemini_batch(&batch)
                            .await
                            .is_err()
                    {
                        return storage_error();
                    }
                    return match result {
                        Ok(_) => malformed(),
                        Err(error) => driver_error(error),
                    };
                }
            };
            let fields = payload.as_object_mut().expect("已核对批次对象");
            fields.remove("input_config");
            fields.insert("inputConfig".into(), json!({"fileName":file.id}));
        }
        if !call.begin_dispatch().await {
            return storage_error();
        }
        // 提交结果未确认时只保留原尝试，禁止把请求重发给另一个账号。
        call.outcome("batch_submission_unknown");
        let operation = if endpoint.is_embedding() {
            GeminiBatchRequest::Embed {
                model: &target.upstream_model,
                batch: &payload,
            }
        } else {
            GeminiBatchRequest::Generate {
                model: &target.upstream_model,
                batch: &payload,
            }
        };
        let upstream = match provider.send_batch(operation).await {
            Ok(response) => response,
            Err(error) => return driver_error(error),
        };
        let status = upstream.status();
        call.status(status);
        call.observe_headers(upstream.headers());
        if !call.persist_observation().await {
            return storage_error();
        }
        if !status.is_success() {
            call.outcome("upstream_error");
            if let Some(cooldown) = target
                .account
                .as_ref()
                .and_then(|account| account.cooldown.as_ref())
                && matches!(status.as_u16(), 429 | 503 | 529)
                && let Some(until) = cooldown.deadline(upstream.headers())
                && cooldown.pause(cache_store, until).await.is_err()
            {
                return account_state_unavailable(PROTOCOL);
            }
            return upstream_status(status);
        }
        let Some(job) = upstream
            .json::<Value>()
            .ok()
            .filter(|job| upstream_name(job).is_some())
        else {
            return malformed();
        };
        let upstream_name = upstream_name(&job).expect("已核对上游任务名称");
        if store
            .attach_gemini_batch(&batch, upstream_name)
            .await
            .is_err()
        {
            return storage_error();
        }
        call.outcome("batch_submitted");
        call.defer_settlement();
        call.release().await;
        return match present(store, &batch, job).await {
            Ok(job) => match presentation {
                Presentation::Native(_) => Response::json(status, job),
                Presentation::Image { task_name, .. } => {
                    super::image_batches::respond(store, &batch, &job, task_name).await
                }
            },
            Err(error) => *error,
        };
    }
    account_state_unavailable(PROTOCOL)
}

fn validate_inline(body: &Value, model: &str, endpoint: TextEndpoint) -> Result<i32, &'static str> {
    let object = body.as_object().ok_or("批任务需要 batch 对象")?;
    if object.keys().any(|key| {
        !matches!(
            key.as_str(),
            "displayName" | "display_name" | "inputConfig" | "input_config" | "model"
        )
    }) {
        return Err("批任务含有不支持的字段");
    }
    validate_model(object, model)?;
    let inputs = gemini_batch_input::requests(body).ok_or("共享连接仅支持内联请求批次")?;
    if inputs.is_empty() {
        return Err("批任务至少需要一项请求");
    }
    for entry in inputs {
        let entry = entry.as_object().ok_or("批任务项须为对象")?;
        if entry
            .keys()
            .any(|key| !matches!(key.as_str(), "request" | "metadata"))
        {
            return Err("批任务项含有不支持的字段");
        }
        let request = entry
            .get("request")
            .and_then(Value::as_object)
            .ok_or("批任务项缺少 request")?;
        validate_model(request, model)?;
        if resources::gemini_file_references(request)
            || [
                "cachedContent",
                "cached_content",
                "continuationToken",
                "continuation_token",
            ]
            .iter()
            .any(|field| resources::present_field(request, field))
        {
            return Err("批任务仅支持当前请求中的资源");
        }
        if !resources::gemini_function_tools(request.get("tools")) {
            return Err("批任务只支持客户端函数工具");
        }
        let contents = if endpoint.is_embedding() {
            "content"
        } else {
            "contents"
        };
        if !resources::present_field(request, contents) {
            return Err("批任务项缺少内容");
        }
    }
    i32::try_from(inputs.len()).map_err(|_| "批任务项数超限")
}

fn validate_model(object: &Map<String, Value>, expected: &str) -> Result<(), &'static str> {
    if object.get("model").is_some_and(|model| {
        model
            .as_str()
            .is_none_or(|model| model.strip_prefix("models/").unwrap_or(model) != expected)
    }) {
        return Err("批任务的模型须与公开模型一致");
    }
    Ok(())
}

fn rewrite_input_models(body: &mut Value, upstream: &str) {
    body.as_object_mut().expect("已验证 batch").remove("model");
    let resource = format!(
        "models/{}",
        upstream.strip_prefix("models/").unwrap_or(upstream)
    );
    for item in gemini_batch_input::requests_mut(body).expect("已验证批任务请求") {
        if let Some(model) = item["request"].get_mut("model") {
            *model = json!(resource);
        }
    }
}

enum Action {
    Get,
    Cancel,
    Delete,
}

async fn manage(request: &mut Request, action: Action) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(error) => return *error,
    };
    let Some(store) = gateway.store_for(StorageFeature::GeminiBatches) else {
        return storage_error();
    };
    let Some(path) = request.route("id") else {
        return not_found();
    };
    let id = match action {
        Action::Cancel => path.strip_suffix(":cancel"),
        _ => Some(path),
    };
    let Some(id) = id.filter(|id| valid_id(id)) else {
        return not_found();
    };
    let batch = match store.gemini_batch(&owner(&key), id).await {
        Ok(Some(batch)) => batch,
        Ok(None) => return not_found(),
        Err(_) => return storage_error(),
    };
    let Some(target) = target_for(&gateway, &key, &batch) else {
        return not_found();
    };
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let name = batch
        .upstream_name
        .as_deref()
        .expect("只读取已分配的批任务");
    let provider = target
        .provider
        .gemini_batch_gateway()
        .expect("已验证批任务连接");
    match action {
        Action::Get => match read(store, &batch, target).await {
            Ok(job) => Response::json(StatusCode::OK, job),
            Err(error) => *error,
        },
        Action::Cancel => {
            let job = match fetch(&batch, target).await {
                Ok(job) => job,
                Err(error) => return *error,
            };
            if job["done"] == true
                || matches!(
                    super::image_batches::status(&job),
                    "completed" | "failed" | "cancelled"
                )
            {
                return Response::json(StatusCode::OK, json!({}));
            }
            let upstream = match provider
                .send_batch(GeminiBatchRequest::Cancel { name })
                .await
            {
                Ok(upstream) => upstream,
                Err(error) => return driver_error(error),
            };
            if !upstream.status().is_success() {
                return upstream_status(upstream.status());
            }
            Response::json(StatusCode::OK, json!({}))
        }
        Action::Delete => {
            // 完成任务先收集结果证据，再执行可能移除该证据的上游操作。
            let job = match fetch(&batch, target).await {
                Ok(job) => job,
                Err(error) => return *error,
            };
            let successful = has_successful_outcome(&job);
            if let Some(file) = download::upstream_file(&job) {
                match download::result_stream(store, &batch, target, file, false).await {
                    Ok(stream) => {
                        futures_util::pin_mut!(stream);
                        while let Some(chunk) = stream.next().await {
                            if chunk.is_err() {
                                return malformed();
                            }
                        }
                    }
                    Err(error) if matches!(error.as_ref(), Ok(response) if response.status() == StatusCode::NOT_FOUND) =>
                        {}
                    Err(error) => return *error,
                }
            } else if let Err(error) = present(store, &batch, job).await {
                return *error;
            }
            if successful {
                match store.gemini_batch_has_settlement(&batch).await {
                    Ok(true) => {}
                    Ok(false) => {
                        return PROTOCOL.error(
                            StatusCode::CONFLICT,
                            "batch_usage_pending",
                            "批任务用量尚未确认",
                        );
                    }
                    Err(_) => return storage_error(),
                }
            }
            let upstream = match provider
                .send_batch(GeminiBatchRequest::Delete { name })
                .await
            {
                Ok(upstream) => upstream,
                Err(error) => return driver_error(error),
            };
            if !upstream.status().is_success() {
                return upstream_status(upstream.status());
            }
            let settlement = Settlement::from_context("batch_deleted", &LogContext::new(), true);
            if store
                .settle_gemini_batch(&batch, settlement, true)
                .await
                .is_err()
            {
                return storage_error();
            }
            Response::json(StatusCode::OK, json!({}))
        }
    }
}

async fn list(request: &mut Request) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(error) => return *error,
    };
    let Some(store) = gateway.store_for(StorageFeature::GeminiBatches) else {
        return storage_error();
    };
    let limit = match request.query(Some("pageSize")) {
        Ok(None) => 20,
        Ok(Some(Value::String(limit))) => match limit.parse::<u64>() {
            Ok(limit @ 1..=100) => limit,
            _ => return invalid("pageSize 须为 1 至 100"),
        },
        _ => return invalid("pageSize 无效"),
    };
    let cursor = match request.query(Some("pageToken")) {
        Ok(None) => None,
        Ok(Some(Value::String(cursor))) if valid_id(&cursor) => Some(cursor),
        _ => return invalid("pageToken 无效"),
    };
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let mut batches = match store
        .gemini_batch_page(&owner(&key), cursor.as_deref(), limit + 1, None)
        .await
    {
        Ok(batches) => batches,
        Err(_) => return storage_error(),
    };
    let more = if batches.len() as u64 > limit {
        batches.pop();
        batches.last().map(|batch| batch.id.clone())
    } else {
        None
    };
    let mut operations = Vec::new();
    for batch in batches {
        if let Some(target) = target_for(&gateway, &key, &batch) {
            match read(store, &batch, target).await {
                Ok(job) => operations.push(job),
                Err(error) => return *error,
            }
        }
    }
    let mut page = json!({"operations":operations});
    if let Some(cursor) = more {
        page["nextPageToken"] = cursor.into();
    }
    Response::json(StatusCode::OK, page)
}

pub(super) async fn read(
    store: &UsageStore,
    batch: &Batch,
    target: &Target,
) -> ProtocolResult<Value> {
    let job = fetch(batch, target).await?;
    if let Some(vertex) = target.provider.vertex_batch_provider()
        && vertex_cancelled_counts(batch, &job)
            .is_some_and(|(success, failed)| success + failed > 0)
        && !store
            .gemini_batch_has_settlement(batch)
            .await
            .map_err(|_| storage_error())?
    {
        let files = vertex.result_files(&batch.id).await.map_err(driver_error)?;
        return present_vertex_results(store, batch, vertex, &files, job).await;
    }
    present(store, batch, job).await
}

pub(super) async fn read_image_results(
    store: &UsageStore,
    batch: &Batch,
    target: &Target,
) -> ProtocolResult<Value> {
    let job = fetch(batch, target).await?;
    if let Some(vertex) = target.provider.vertex_batch_provider()
        && (vertex_may_have_results(&job)
            || vertex_cancelled_counts(batch, &job)
                .is_some_and(|(success, failed)| success + failed > 0))
    {
        let files = vertex.result_files(&batch.id).await.map_err(driver_error)?;
        return present_vertex_results(store, batch, vertex, &files, job).await;
    }
    let Some(file) = download::upstream_file(&job) else {
        return present(store, batch, job).await;
    };
    let stream = download::result_stream(store, batch, target, file, true).await?;
    futures_util::pin_mut!(stream);
    let mut rows = Vec::new();
    let mut size = 0_usize;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| malformed())?;
        size = size.saturating_add(chunk.len());
        if size > 128 * 1024 * 1024 {
            return Err(Box::new(super::request_too_large(Protocol::OpenAi)));
        }
        rows.push(normalize_image_row(&chunk, false)?);
    }
    let mut job = present(store, batch, job).await?;
    job["response"] = json!({"inlinedResponses":rows});
    Ok(job)
}

async fn present_vertex_results(
    store: &UsageStore,
    batch: &Batch,
    vertex: &openrust_ai::VertexBatchProvider,
    files: &[String],
    mut job: Value,
) -> ProtocolResult<Value> {
    let mut rows = Vec::new();
    let mut size = 0_usize;
    for file in files {
        let mut stream = vertex.download_result(file).await.map_err(driver_error)?;
        let mut line = Vec::new();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|_| malformed())?;
            size = size.saturating_add(chunk.len());
            if size > 128 * 1024 * 1024 {
                return Err(Box::new(super::request_too_large(Protocol::OpenAi)));
            }
            for part in chunk.split_inclusive(|byte| *byte == b'\n') {
                line.extend_from_slice(part);
                if part.ends_with(b"\n") {
                    rows.push(normalize_image_row(&line, true)?);
                    line.clear();
                }
                if rows.len() > batch.item_count as usize {
                    return Err(Box::new(malformed()));
                }
            }
        }
        if !line.is_empty() {
            rows.push(normalize_image_row(&line, true)?);
        }
    }
    let cancelled = job["metadata"]["state"] == "JOB_STATE_CANCELLED";
    if rows.len() > batch.item_count as usize
        || (!cancelled && rows.len() != batch.item_count as usize)
    {
        return Err(Box::new(malformed()));
    }
    let mut keys = std::collections::BTreeSet::new();
    for row in &rows {
        let key = row["metadata"]["key"]
            .as_str()
            .filter(|key| !key.is_empty());
        if !key.is_some_and(|key| {
            keys.insert(key)
                && batch
                    .result_keys
                    .as_ref()
                    .is_none_or(|expected| expected.contains(key))
        }) {
            return Err(Box::new(malformed()));
        }
    }
    job["response"] = json!({"inlinedResponses":rows});
    present(store, batch, job).await
}

fn normalize_image_row(line: &[u8], vertex: bool) -> ProtocolResult<Value> {
    let mut row: Value = serde_json::from_slice(line).map_err(|_| malformed())?;
    let metadata = if vertex {
        // Cloud Storage 在结果行顶层返回 instanceConfig.keyField 指定的值。
        let key = row["key"].as_str().ok_or_else(malformed)?;
        if !row["metadata"]["key"].is_null() && row["metadata"]["key"].as_str() != Some(key) {
            return Err(Box::new(malformed()));
        }
        json!({"key":key})
    } else if row["metadata"]["key"].is_string() {
        row["metadata"].take()
    } else {
        json!({"key":row["key"].take()})
    };
    if !metadata["key"].is_string() {
        return Err(Box::new(malformed()));
    }
    let status = &row["status"];
    let status_ok = status.is_null() || status.as_str() == Some("");
    let failed = status.as_str().is_some_and(|status| !status.is_empty())
        || status.is_object()
        || row["error"].is_object()
        || row["code"].as_i64().is_some_and(|code| code != 0);
    if failed {
        let response_empty = row["response"].is_null()
            || row["response"]
                .as_object()
                .is_some_and(|response| response.is_empty());
        if !response_empty || row["candidates"].is_array() {
            return Err(Box::new(malformed()));
        }
        return Ok(json!({"metadata":metadata,"error":{"message":"上游批任务处理失败"}}));
    }
    if !status_ok || !row["error"].is_null() {
        return Err(Box::new(malformed()));
    }
    if row["response"].is_object() {
        Ok(json!({"metadata":metadata,"response":row["response"].take()}))
    } else if row["candidates"].is_array() {
        Ok(json!({"metadata":metadata,"response":row}))
    } else {
        Err(Box::new(malformed()))
    }
}

pub(super) async fn delete_image_results(
    store: &UsageStore,
    batch: &Batch,
    target: &Target,
) -> ProtocolResult<Value> {
    let job = fetch(batch, target).await?;
    if super::image_batches::is_active(&job) {
        return Err(Box::new(Protocol::OpenAi.error(
            StatusCode::CONFLICT,
            "batch_not_terminal",
            "图片批次结束后才可清理结果",
        )));
    }
    if let Some(vertex) = target.provider.vertex_batch_provider() {
        let files = vertex.result_files(&batch.id).await.map_err(driver_error)?;
        let mut job = job;
        let may_have_results = vertex_may_have_results(&job);
        if (job["metadata"]["state"] == "JOB_STATE_CANCELLED" || may_have_results)
            && !store
                .gemini_batch_has_settlement(batch)
                .await
                .map_err(|_| storage_error())?
        {
            if !files.is_empty() || !may_have_results {
                job = present_vertex_results(store, batch, vertex, &files, job).await?;
            }
            if !store
                .gemini_batch_has_settlement(batch)
                .await
                .map_err(|_| storage_error())?
            {
                return Err(Box::new(Protocol::OpenAi.error(
                    StatusCode::CONFLICT,
                    "batch_usage_pending",
                    "图片批次用量尚未确认",
                )));
            }
        }
        for file in files {
            vertex.delete_result(&file).await.map_err(driver_error)?;
        }
        return Ok(job);
    }
    let file = download::upstream_file(&job).map(str::to_owned);
    if let Some(file) = &file
        && !store
            .gemini_batch_has_settlement(batch)
            .await
            .map_err(|_| storage_error())?
    {
        match download::result_stream(store, batch, target, file, true).await {
            Ok(stream) => {
                futures_util::pin_mut!(stream);
                while let Some(row) = stream.next().await {
                    row.map_err(|_| malformed())?;
                }
            }
            Err(error) if matches!(error.as_ref(), Ok(response) if response.status() == StatusCode::NOT_FOUND) =>
                {}
            Err(error) => return Err(error),
        }
    }
    let job = present(store, batch, job).await?;
    if super::image_batches::status(&job) == "completed"
        && !store
            .gemini_batch_has_settlement(batch)
            .await
            .map_err(|_| storage_error())?
    {
        return Err(Box::new(Protocol::OpenAi.error(
            StatusCode::CONFLICT,
            "batch_usage_pending",
            "图片批次用量尚未确认",
        )));
    }
    if let Some(file) = &file {
        let provider = target
            .provider
            .gemini_batch_gateway()
            .expect("已验证批任务连接");
        let response = provider
            .delete_batch_output(file)
            .await
            .map_err(driver_error)?;
        if !response.status().is_success() && response.status() != StatusCode::NOT_FOUND {
            return Err(Box::new(upstream_status(response.status())));
        }
    }
    Ok(job)
}

async fn fetch(batch: &Batch, target: &Target) -> ProtocolResult<Value> {
    let name = batch
        .upstream_name
        .as_deref()
        .expect("只读取已分配的批任务");
    if let Some(vertex) = target.provider.vertex_batch_provider() {
        return vertex
            .get(name)
            .await
            .map(|job| vertex_job(&job))
            .map_err(|error| Box::new(driver_error(error)));
    }
    let provider = target
        .provider
        .gemini_batch_gateway()
        .expect("已验证批任务连接");
    let response = provider
        .send_batch(GeminiBatchRequest::Get { name })
        .await
        .map_err(driver_error)?;
    if !response.status().is_success() {
        return Err(Box::new(upstream_status(response.status())));
    }
    let job = response.json::<Value>().map_err(|_| malformed())?;
    if upstream_name(&job) != Some(name) {
        return Err(Box::new(malformed()));
    }
    Ok(job)
}

fn vertex_job(job: &Value) -> Value {
    json!({
        "name": job["name"],
        "metadata": {
            "state": job["state"],
            "displayName": job["displayName"],
            "createTime": job["createTime"],
            "batchStats": {
                "successfulRequestCount": job["completionStats"]["successfulCount"],
                "failedRequestCount": job["completionStats"]["failedCount"]
            }
        },
        "error": job["error"]
    })
}

pub(super) fn vertex_may_have_results(job: &Value) -> bool {
    matches!(
        job["metadata"]["state"].as_str(),
        Some("JOB_STATE_SUCCEEDED" | "JOB_STATE_PARTIALLY_SUCCEEDED")
    )
}

fn vertex_cancelled_counts(batch: &Batch, job: &Value) -> Option<(usize, usize)> {
    if job["metadata"]["state"] != "JOB_STATE_CANCELLED" {
        return None;
    }
    let stats = &job["metadata"]["batchStats"];
    let count = |field: &str| {
        let value = &stats[field];
        let count = value.as_u64().or_else(|| value.as_str()?.parse().ok())?;
        usize::try_from(count)
            .ok()
            .filter(|count| *count <= batch.item_count as usize)
    };
    let (success, failed) = (
        count("successfulRequestCount")?,
        count("failedRequestCount")?,
    );
    (success + failed <= batch.item_count as usize).then_some((success, failed))
}

async fn present(store: &UsageStore, batch: &Batch, mut job: Value) -> ProtocolResult<Value> {
    if let Some(settlement) = batch_settlement(batch, &job)
        && store
            .settle_gemini_batch(batch, settlement, false)
            .await
            .is_err()
    {
        return Err(Box::new(storage_error()));
    }
    let local = format!("batches/{}", batch.id);
    job["name"] = json!(local);
    if let Some(metadata) = job.get_mut("metadata").and_then(Value::as_object_mut) {
        metadata.remove("inputConfig");
        metadata.remove("input_config");
        if metadata.contains_key("name") {
            metadata.insert("name".into(), json!(local));
        }
        if metadata.contains_key("model") {
            metadata.insert("model".into(), json!(format!("models/{}", batch.model)));
        }
    }
    let has_file = download::upstream_file(&job).is_some();
    for path in ["/response", "/metadata/output"] {
        if let Some(output) = job.pointer_mut(path).and_then(Value::as_object_mut) {
            output.remove("responsesFile");
            output.remove("responses_file");
            for field in ["inlinedResponses", "inlinedEmbedContentResponses"] {
                let Some(items) = output.get_mut(field) else {
                    continue;
                };
                let items = if items.is_array() {
                    items.as_array_mut()
                } else {
                    items["inlinedResponses"].as_array_mut()
                };
                for item in items.into_iter().flatten() {
                    if let Some(response) = item.get_mut("response") {
                        rename_model(response, &batch.model);
                    }
                    if let Some(error) = item.get_mut("error") {
                        redact_error(error);
                    }
                }
            }
        }
    }
    if has_file {
        if !job["response"].is_object() {
            job["response"] = json!({});
        }
        job["response"]["responsesFile"] = json!(download::local_file(batch));
    }
    if let Some(error) = job.get_mut("error").filter(|error| !error.is_null()) {
        redact_error(error);
    }
    Ok(job)
}

fn has_successful_outcome(job: &Value) -> bool {
    job["error"].is_null()
        && match job["metadata"]["state"].as_str() {
            Some(
                "JOB_STATE_SUCCEEDED" | "JOB_STATE_PARTIALLY_SUCCEEDED" | "BATCH_STATE_SUCCEEDED",
            ) => true,
            None => job["done"] == true,
            _ => false,
        }
}

fn batch_settlement(batch: &Batch, job: &Value) -> Option<Settlement> {
    let state = job["metadata"]["state"].as_str().unwrap_or_default();
    if state == "JOB_STATE_CANCELLED" && super::image_batches::is_vertex(batch) {
        // Vertex 会返回取消前已完成的请求，并按已完成工作计费。
        let (success, failed) = vertex_cancelled_counts(batch, job)?;
        let mut usage = BatchUsage::new();
        if success + failed == 0 {
            return usage.settlement(batch);
        }
        let items = batch_items(job).filter(|items| items.len() == success + failed)?;
        let mut keys = std::collections::BTreeSet::new();
        let mut observed_success = 0;
        for item in items {
            if !keys.insert(item["metadata"]["key"].as_str()?) {
                return None;
            }
            if let Some(response) = item.get("response").filter(|response| response.is_object()) {
                observed_success += 1;
                usage.observe(batch, response);
            }
        }
        if observed_success != success {
            return None;
        }
        usage.partial = failed > 0;
        return usage.settlement(batch);
    }
    let successful = matches!(
        state,
        "JOB_STATE_SUCCEEDED" | "JOB_STATE_PARTIALLY_SUCCEEDED" | "BATCH_STATE_SUCCEEDED"
    );
    let failed = !job["error"].is_null()
        || matches!(
            state,
            "JOB_STATE_FAILED"
                | "JOB_STATE_CANCELLED"
                | "JOB_STATE_EXPIRED"
                | "BATCH_STATE_FAILED"
                | "BATCH_STATE_CANCELLED"
                | "BATCH_STATE_EXPIRED"
        );
    if job["done"] != true && !successful && !failed {
        return None;
    }
    let mut context = LogContext::new();
    context.insert("upstream_endpoint".into(), json!(batch.endpoint.path()));
    if failed {
        return Some(Settlement::from_context("batch_failed", &context, true));
    }
    // 上游可能先回报终态，结果或最终用量随后才可读。
    let items = batch_items(job)
        .filter(|items| i32::try_from(items.len()).ok() == Some(batch.item_count))?;
    let mut usage = BatchUsage::new();
    for item in items {
        match (item["response"].as_object(), item["error"].as_object()) {
            (Some(_), None) if item["error"].is_null() => usage.observe(batch, &item["response"]),
            (None, Some(_)) if item["response"].is_null() => usage.partial = true,
            _ => return None,
        }
    }
    usage.settlement(batch)
}

const USAGE_FIELDS: [(&str, &str); 4] = [
    ("input_tokens", "promptTokenCount"),
    ("output_tokens", "candidatesTokenCount"),
    ("cached_input_tokens", "cachedContentTokenCount"),
    ("reasoning_tokens", "thoughtsTokenCount"),
];

struct BatchUsage {
    totals: [Option<i64>; USAGE_FIELDS.len()],
    images: Option<i64>,
    reported_model: Option<String>,
    partial: bool,
}

impl BatchUsage {
    fn new() -> Self {
        Self {
            totals: [Some(0); USAGE_FIELDS.len()],
            images: Some(0),
            reported_model: None,
            partial: false,
        }
    }

    fn observe(&mut self, batch: &Batch, response: &Value) {
        if batch.endpoint == TextEndpoint::GeminiBatchGenerateContent {
            let images = super::image_batches::response_image_blobs(response)
                .filter(|blob| blob["data"].as_str().is_some_and(|data| !data.is_empty()))
                .count();
            self.images = self
                .images
                .zip(i64::try_from(images).ok())
                .and_then(|(total, count)| total.checked_add(count));
        }
        for (total, (_, field)) in self.totals.iter_mut().zip(USAGE_FIELDS) {
            *total = total
                .zip(usage_count(&response["usageMetadata"], field))
                .and_then(|(sum, count)| sum.checked_add(count));
        }
        if self.reported_model.is_none()
            && let Some(model) = response["modelVersion"].as_str()
            && !model.is_empty()
            && model.len() <= 255
            && model.bytes().all(|byte| byte.is_ascii_graphic())
            && model.strip_prefix("models/").unwrap_or(model)
                != batch
                    .upstream_model
                    .strip_prefix("models/")
                    .unwrap_or(&batch.upstream_model)
        {
            self.reported_model = Some(model.into());
        }
    }

    fn settlement(self, batch: &Batch) -> Option<Settlement> {
        let [input, output, ..] = self.totals;
        if input.is_none() || (output.is_none() && !batch.endpoint.is_embedding()) {
            return None;
        }
        let mut context = LogContext::new();
        context.insert("upstream_endpoint".into(), json!(batch.endpoint.path()));
        for (total, (field, _)) in self.totals.into_iter().zip(USAGE_FIELDS) {
            if let Some(total) = total {
                context.insert(field.into(), json!(total));
            }
        }
        if batch.endpoint == TextEndpoint::GeminiBatchGenerateContent
            && let Some(images) = self.images
        {
            context.insert("output_images".into(), json!(images));
        }
        if let Some(model) = self.reported_model {
            context.insert("reported_model".into(), json!(model));
        }
        let mut settlement = Settlement::from_context("completed", &context, true);
        settlement.cost_pending = self.partial;
        Some(settlement)
    }
}

fn usage_count(usage: &Value, field: &str) -> Option<i64> {
    let nonnegative = |field: &str| usage[field].as_i64().filter(|value| *value >= 0);
    if field == "thoughtsTokenCount" && usage.get(field).is_none() {
        let visible =
            nonnegative("promptTokenCount")?.checked_add(nonnegative("candidatesTokenCount")?)?;
        // 总量与输入和候选的和相同，才能确认省略的推理计数为零。
        return (nonnegative("totalTokenCount")? == visible).then_some(0);
    }
    nonnegative(field)
}

pub(super) fn batch_items(job: &Value) -> Option<&Vec<Value>> {
    ["/response", "/metadata/output"]
        .into_iter()
        .filter_map(|path| job.pointer(path))
        .find_map(|output| {
            ["inlinedResponses", "inlinedEmbedContentResponses"]
                .into_iter()
                .filter_map(|field| output.get(field))
                .find_map(|items| {
                    items
                        .as_array()
                        .or_else(|| items["inlinedResponses"].as_array())
                })
        })
}

fn redact_error(error: &mut Value) {
    *error = json!({"code":error["code"].as_i64().unwrap_or(13), "message":"上游批任务处理失败"});
}

pub(super) fn target_for<'a>(
    gateway: &'a Gateway,
    key: &'a Key,
    batch: &Batch,
) -> Option<&'a Target> {
    if !key.allows_model(&batch.model) {
        return None;
    }
    gateway
        .models
        .get(&batch.model)?
        .targets_for(batch.endpoint, key)
        .map(|(target, _)| target)
        .find(|target| {
            target.provider_name == batch.provider
                && target.upstream_model == batch.upstream_model
                && if batch
                    .upstream_name
                    .as_deref()
                    .is_some_and(|name| name.starts_with("projects/"))
                {
                    target
                        .provider
                        .vertex_batch_provider()
                        .is_some_and(|provider| {
                            provider
                                .batch_scope()
                                .is_ok_and(|scope| scope == batch.scope)
                        })
                } else {
                    target
                        .provider
                        .gemini_batch_gateway()
                        .is_some_and(|provider| {
                            provider
                                .batch_scope()
                                .is_ok_and(|scope| scope == batch.scope)
                        })
                }
        })
}

fn owner(key: &Key) -> String {
    key.usage_owner().invocation_scope("gemini-batches")
}

pub(super) fn image_owner(key: &Key) -> String {
    key.usage_owner().invocation_scope("image-batches")
}

pub(super) fn valid_id(value: &str) -> bool {
    value.len() == 26
        && value
            .bytes()
            .all(|byte| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&byte))
}

fn upstream_name(job: &Value) -> Option<&str> {
    let name = job["name"].as_str()?;
    let id = name.strip_prefix("batches/")?;
    (!id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_')))
    .then_some(name)
}

fn invalid(message: &str) -> HttpResult {
    PROTOCOL.error(StatusCode::BAD_REQUEST, "invalid_request", message)
}

fn not_found() -> HttpResult {
    PROTOCOL.error(StatusCode::NOT_FOUND, "not_found", "批任务或模型不可用")
}

fn storage_error() -> HttpResult {
    PROTOCOL.error(
        StatusCode::SERVICE_UNAVAILABLE,
        "usage_unavailable",
        "批任务持久化暂不可用",
    )
}

fn malformed() -> HttpResult {
    PROTOCOL.error(
        StatusCode::BAD_GATEWAY,
        "invalid_upstream_response",
        "上游批任务响应无效",
    )
}

fn driver_error(error: AiError) -> HttpResult {
    match error {
        AiError::Timeout => PROTOCOL.error(
            StatusCode::GATEWAY_TIMEOUT,
            "upstream_timeout",
            "上游批任务请求超时",
        ),
        _ => malformed(),
    }
}

fn upstream_status(status: StatusCode) -> HttpResult {
    if status.is_client_error() || status.is_server_error() {
        PROTOCOL.error(status, "upstream_error", "上游未能处理批任务请求")
    } else {
        malformed()
    }
}

fn limited(seconds: u64, code: &str) -> HttpResult {
    PROTOCOL
        .error(StatusCode::TOO_MANY_REQUESTS, code, "批任务超出可用额度")
        .map(|response| {
            response.header(http::header::RETRY_AFTER, http::HeaderValue::from(seconds))
        })
}
