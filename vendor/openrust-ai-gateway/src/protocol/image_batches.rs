use crate::protocol::ProtocolResult;

use crate::storage::StorageFeature;

use super::{
    Gateway, HttpError, HttpFuture, HttpResult, Protocol, Request, Response, StatusCode, Str,
    admit, authorize, gemini_batches, json,
};
use openrust::http::Body;
use openrust::support::{
    DateTimezone,
    facades::{Date, Facade},
};
use openrust_ai::{GeminiBatchRequest, ImageAttachment, TextEndpoint};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Write};

use crate::{
    gemini_batch_input, session_affinity,
    usage::{
        UsageStore,
        gemini_batches::{Batch, BatchIdempotency, BatchReplay},
    },
};

const PROTOCOL: Protocol = Protocol::OpenAi;

pub(super) fn models(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(async move {
        let gateway = Gateway::get_facade_root()?;
        let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
            Ok(key) => key,
            Err(response) => return *response,
        };
        let data: Vec<_> = gateway
            .models
            .iter()
            .filter(|(name, _)| key.allows_model(name))
            .flat_map(|(name, model)| {
                [
                    ("gemini_api", model.supports_gemini_image_batches(&key)),
                    ("vertex", model.supports_vertex_image_batches(&key)),
                ]
                .into_iter()
                .filter(|(_, enabled)| *enabled)
                .map(move |(provider, _)| json!({"id":name,"object":"image.batch.model","provider":provider}))
            })
            .collect();
        Response::json(StatusCode::OK, json!({"object":"list","data":data}))
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageBatchInput {
    model: String,
    parent_batch_id: Option<String>,
    #[serde(default)]
    task_name: String,
    provider: Option<String>,
    items: Vec<ImageBatchItem>,
    aspect_ratio: Option<String>,
    image_size: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageBatchItem {
    custom_id: String,
    prompt: String,
    output_count: Option<usize>,
    #[serde(default)]
    reference_images: Vec<ImageReference>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImageReference {
    mime_type: String,
    data: String,
}

pub(super) fn create(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(async move {
        let gateway = Gateway::get_facade_root()?;
        let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
            Ok(key) => key,
            Err(error) => return *error,
        };
        let mut headers = request.headers().get_all("idempotency-key").iter();
        let idempotency_scope = match headers.next() {
            None => None,
            Some(value) => match value.to_str() {
                Ok(value)
                    if !value.is_empty()
                        && value.len() <= 255
                        && value.bytes().all(|byte| byte.is_ascii_graphic())
                        && headers.next().is_none() =>
                {
                    Some(session_affinity::key(&[
                        &gemini_batches::image_owner(&key),
                        value,
                    ]))
                }
                _ => return invalid("Idempotency-Key 格式无效"),
            },
        };
        let bytes = match request.body_bytes().await {
            Ok(bytes) => bytes,
            Err(HttpError::PayloadTooLarge) => return super::request_too_large(PROTOCOL),
            Err(_) => return invalid("无法读取图片批次正文"),
        };
        let Ok(input) = serde_json::from_slice::<ImageBatchInput>(&bytes) else {
            return invalid("图片批次格式无效");
        };
        let vertex = match input.provider.as_deref() {
            None | Some("gemini_api") => false,
            Some("vertex") => true,
            _ => return invalid("图片批次供应商不可用"),
        };
        if !key.allows_model(&input.model)
            || !gateway.models.get(&input.model).is_some_and(|model| {
                if vertex {
                    model.supports_vertex_image_batches(&key)
                } else {
                    model.supports_gemini_image_batches(&key)
                }
            })
        {
            return not_found();
        }
        let Some(store) = gateway.store_for(StorageFeature::GeminiBatches) else {
            return storage_error();
        };
        let (payload, count) = match input.payload() {
            Ok(value) => value,
            Err(message) => return invalid(message),
        };
        let parent = input
            .parent_batch_id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty());
        let idempotency = idempotency_scope.map(|scope| {
            let encoded = payload.to_string();
            let digest = match (vertex, parent) {
                (true, parent) => session_affinity::key(&[
                    "vertex",
                    &input.model,
                    &encoded,
                    parent.unwrap_or_default(),
                ]),
                (false, Some(parent)) => session_affinity::key(&[&input.model, &encoded, parent]),
                (false, None) => session_affinity::key(&[&input.model, &encoded]),
            };
            BatchIdempotency { scope, digest }
        });
        if let Some(idempotency) = &idempotency
            && let Some(response) = replay(&gateway, &key, idempotency).await
        {
            return response;
        }
        let parent_id = if let Some(id) = parent {
            if !gemini_batches::valid_id(id) {
                return not_found();
            }
            match store
                .gemini_batch(&gemini_batches::image_owner(&key), id)
                .await
            {
                Ok(Some(parent)) => Some(parent.parent_id.unwrap_or(parent.id)),
                Ok(None) => return not_found(),
                Err(_) => return storage_error(),
            }
        } else {
            None
        };
        // 保持已有请求摘要稳定。归组字段只用于关联供应商结果。
        let original_ids = input.items.iter().flat_map(|item| {
            std::iter::repeat_n(item.custom_id.as_str(), item.output_count.unwrap_or(1))
        });
        let requests = gemini_batch_input::requests(&payload).expect("已构造图片批次");
        let source_keys: Vec<_> = requests
            .iter()
            .zip(original_ids)
            .map(|(entry, original)| {
                let key = entry["metadata"]["key"].as_str().expect("已构造任务项标识");
                Some(format!("image.{original}.{key}"))
            })
            .collect();
        gemini_batches::submit(
            &gateway,
            &key,
            &input.model,
            TextEndpoint::GeminiBatchGenerateContent,
            &payload,
            count,
            gemini_batches::Presentation::Image {
                vertex,
                task_name: &input.task_name,
                idempotency: idempotency.as_ref(),
                source_keys: &source_keys,
                parent_id: parent_id.as_deref(),
            },
        )
        .await
    })
}

pub(super) async fn replay(
    gateway: &Gateway,
    key: &super::Key,
    idempotency: &BatchIdempotency,
) -> Option<HttpResult> {
    let store = gateway.store_for(StorageFeature::GeminiBatches)?;
    let batch = match store
        .gemini_batch_replay(&gemini_batches::image_owner(key), idempotency)
        .await
    {
        Ok(BatchReplay::New) => return None,
        Ok(BatchReplay::Deleted) => return Some(not_found()),
        Ok(BatchReplay::Conflict) => {
            return Some(PROTOCOL.error(
                StatusCode::CONFLICT,
                "idempotency_conflict",
                "该幂等键已用于其他图片批次请求",
            ));
        }
        Ok(BatchReplay::Pending) => {
            return Some(PROTOCOL.error(
                StatusCode::CONFLICT,
                "batch_submission_pending",
                "原图片批次的提交结果尚未确认",
            ));
        }
        Ok(BatchReplay::Existing(batch)) => batch,
        Err(_) => return Some(storage_error()),
    };
    let Some(target) = gemini_batches::target_for(gateway, key, &batch) else {
        return Some(not_found());
    };
    match admit(key, PROTOCOL).await {
        Ok(Some(response)) => return Some(Ok(response)),
        Err(error) => return Some(Err(error)),
        Ok(None) => {}
    }
    Some(match gemini_batches::read(store, &batch, target).await {
        Ok(job) => {
            respond(
                store,
                &batch,
                &job,
                job["metadata"]["displayName"].as_str().unwrap_or_default(),
            )
            .await
        }
        Err(error) => *error,
    })
}

impl ImageBatchInput {
    fn payload(&self) -> Result<(Value, i32), &'static str> {
        let mut config = json!({"responseModalities":["TEXT","IMAGE"]});
        if let Some(ratio) = &self.aspect_ratio {
            config["imageConfig"]["aspectRatio"] = json!(ratio);
        }
        if let Some(size) = &self.image_size {
            config["imageConfig"]["imageSize"] = json!(size);
        }
        let mut requests = Vec::new();
        let mut custom_ids = HashSet::new();
        let mut ids = HashSet::new();
        let mut reference_count = 0;
        for item in &self.items {
            let copies = item.output_count.unwrap_or(1);
            if !(1..=4).contains(&copies)
                || requests.len() + copies > 200
                || item.custom_id.is_empty()
                || item.custom_id.len() > 128
                || !item
                    .custom_id
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
                || item.prompt.trim().is_empty()
            {
                return Err("图片批次项参数或数量无效");
            }
            if !custom_ids.insert(&item.custom_id) {
                return Err("图片批次项标识重复");
            }
            if item.reference_images.len() > 14 {
                return Err("图片批次项的参考图数量超限");
            }
            reference_count += copies * item.reference_images.len();
            if reference_count > 1000 {
                return Err("图片批次的参考图总数超限");
            }
            let mut parts = vec![json!({"text":item.prompt})];
            for image in &item.reference_images {
                if !matches!(
                    image.mime_type.as_str(),
                    "image/png" | "image/jpeg" | "image/webp"
                ) || !Str::from_base64(&image.data).is_ok_and(|bytes| !bytes.is_empty())
                {
                    return Err("参考图需要受支持的图片类型和内联 Base64 数据");
                }
                parts.push(json!({"inlineData":{"mimeType":image.mime_type,"data":image.data}}));
            }
            for index in 1..=copies {
                let id = if copies == 1 {
                    item.custom_id.clone()
                } else {
                    format!("{}_{index:02}", item.custom_id)
                };
                if !ids.insert(id.clone()) {
                    return Err("图片批次项标识重复");
                }
                requests.push(json!({
                    "request":{"contents":[{"role":"user","parts":parts}],"generationConfig":config},
                    "metadata":{"key":id}
                }));
            }
        }
        if requests.is_empty() {
            return Err("图片批次至少需要一项请求");
        }
        let count = i32::try_from(requests.len()).expect("已限制图片批次项数");
        let mut payload = json!({"inputConfig":{"requests":{"requests":requests}}});
        if !self.task_name.is_empty() {
            payload["displayName"] = json!(self.task_name);
        }
        Ok((payload, count))
    }
}

pub(super) fn get(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Get))
}

pub(super) fn list(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(async move {
        let gateway = Gateway::get_facade_root()?;
        let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
            Ok(key) => key,
            Err(error) => return *error,
        };
        let Some(store) = gateway.store_for(StorageFeature::GeminiBatches) else {
            return storage_error();
        };
        let limit = match request.query(Some("limit")) {
            Ok(None) => 20,
            Ok(Some(Value::String(limit))) => match limit.parse::<u64>() {
                Ok(limit @ 1..=100) => limit,
                _ => return invalid("limit 须为 1 至 100"),
            },
            _ => return invalid("limit 无效"),
        };
        let mut cursor = match request.query(Some("cursor")) {
            Ok(None) => None,
            Ok(Some(Value::String(cursor))) if gemini_batches::valid_id(&cursor) => Some(cursor),
            _ => return invalid("cursor 无效"),
        };
        let status_filter = match request.query(Some("status")) {
            Ok(None) => None,
            Ok(Some(Value::String(value))) => match value.trim() {
                "" | "all" => None,
                "queued" | "submitted" => Some("submitted"),
                "running" => Some("running"),
                "completed" => Some("completed"),
                "cancelled" => Some("cancelled"),
                "failed" => Some("failed"),
                "output_deleted" => Some("output_deleted"),
                _ => return invalid("status 无效"),
            },
            _ => return invalid("status 无效"),
        };
        let task_name = match request.query(Some("task_name")) {
            Ok(None) => String::new(),
            Ok(Some(Value::String(value))) => value.trim().to_lowercase(),
            _ => return invalid("task_name 无效"),
        };
        let (Ok(from), Ok(to)) = (list_time(request, "from"), list_time(request, "to")) else {
            return invalid("图片批次列表时间需为 Unix 秒、RFC 3339 或 UTC 日期");
        };
        if matches!((from, to), (Some(from), Some(to)) if from > to) {
            return invalid("图片批次列表开始时间不能晚于结束时间");
        }
        let downloaded = match request.query(Some("downloaded")) {
            Ok(None) => None,
            Ok(Some(Value::String(value))) => match value.trim().to_ascii_lowercase().as_str() {
                "" | "all" => None,
                "true" | "1" | "yes" | "downloaded" => Some(true),
                "false" | "0" | "no" | "not_downloaded" => Some(false),
                _ => return invalid("downloaded 无效"),
            },
            _ => return invalid("downloaded 无效"),
        };
        if let Some(response) = admit(&key, PROTOCOL).await? {
            return Ok(response);
        }
        let mut batches = match store
            .gemini_batch_page(
                &gemini_batches::image_owner(&key),
                cursor.as_deref(),
                limit + 1,
                downloaded,
            )
            .await
        {
            Ok(batches) => batches,
            Err(_) => return storage_error(),
        };
        let has_more = batches.len() as u64 > limit;
        cursor = None;
        if has_more {
            batches.pop();
            cursor = batches.last().map(|batch| batch.id.clone());
        }
        let mut data = Vec::new();
        for batch in batches {
            let created = created_at(&batch);
            if from.is_some_and(|bound| created.is_none_or(|created| created < bound))
                || to.is_some_and(|bound| created.is_none_or(|created| created > bound))
            {
                continue;
            }
            if !gateway
                .models
                .get(&batch.model)
                .is_some_and(|model| supports_batch(model, &key, &batch))
            {
                continue;
            }
            let Some(target) = gemini_batches::target_for(&gateway, &key, &batch) else {
                continue;
            };
            let job = match gemini_batches::read(store, &batch, target).await {
                Ok(job) => job,
                Err(error) => return *error,
            };
            let name = job["metadata"]["displayName"].as_str().unwrap_or_default();
            if status_filter.is_none_or(|filter| public_status(&batch, &job) == filter)
                && name.to_lowercase().contains(&task_name)
            {
                match batch_view(store, &batch, &job, name).await {
                    Ok(view) => data.push(view),
                    Err(error) => return *error,
                }
            }
        }
        Response::json(
            StatusCode::OK,
            json!({
                "object":"list","data":data,"has_more":has_more,"next_cursor":cursor
            }),
        )
    })
}

fn list_time(request: &Request, field: &str) -> Result<Option<i64>, ()> {
    let value = match request.query(Some(field)) {
        Ok(None) => return Ok(None),
        Ok(Some(Value::String(value))) => value,
        _ => return Err(()),
    };
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    if let Ok(seconds) = value.parse::<i64>()
        && seconds > 0
    {
        return Ok(Some(seconds));
    }
    if value.len() == 10 {
        return Date::create_from_format("!Y-m-d", value, Some(DateTimezone::UTC))
            .ok()
            .flatten()
            .map(|date| Some(date.as_date_time().timestamp().as_second()))
            .ok_or(());
    }
    rfc3339_seconds(value).map(Some).ok_or(())
}

fn rfc3339_seconds(value: &str) -> Option<i64> {
    let format = if value.contains('.') {
        "!Y-m-d\\TH:i:s.uP"
    } else {
        "!Y-m-d\\TH:i:sP"
    };
    let normalized = value.strip_suffix('Z').map(|time| format!("{time}+00:00"));
    let date = Date::create_from_format(
        format,
        normalized.as_deref().unwrap_or(value),
        Some(DateTimezone::UTC),
    )
    .ok()??;
    Some(date.as_date_time().timestamp().as_second())
}

fn created_at(batch: &Batch) -> Option<i64> {
    Some(
        Date::create_from_id(batch.id.as_str())
            .ok()?
            .as_date_time()
            .timestamp()
            .as_second(),
    )
}

pub(super) fn cancel(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Cancel))
}

pub(super) fn delete(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Delete))
}

pub(super) fn content(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Content))
}

pub(super) fn items(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Items))
}

pub(super) fn download(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::Download))
}

pub(super) fn delete_outputs(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(manage(request, Action::DeleteOutputs))
}

enum Action {
    Get,
    Cancel,
    Delete,
    Content,
    Items,
    Download,
    DeleteOutputs,
}

async fn manage(request: &mut Request, action: Action) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
        Ok(key) => key,
        Err(error) => return *error,
    };
    let Some(id) = request
        .route("id")
        .filter(|id| gemini_batches::valid_id(id))
    else {
        return not_found();
    };
    let Some(store) = gateway.store_for(StorageFeature::GeminiBatches) else {
        return storage_error();
    };
    let mut batch = match store
        .gemini_batch(&gemini_batches::image_owner(&key), id)
        .await
    {
        Ok(Some(batch)) => batch,
        Ok(None) => return not_found(),
        Err(_) => return storage_error(),
    };
    if !gateway
        .models
        .get(&batch.model)
        .is_some_and(|model| supports_batch(model, &key, &batch))
    {
        return not_found();
    }
    let Some(target) = gemini_batches::target_for(&gateway, &key, &batch) else {
        return not_found();
    };
    if let Some(response) = admit(&key, PROTOCOL).await? {
        return Ok(response);
    }
    let reads_output = matches!(action, Action::Content | Action::Items | Action::Download);
    if reads_output && batch.output_deleted_at.is_some() {
        return not_found();
    }
    // 读取与清理都会嵌套查询、下载和结算，避免最大分支撑大整个管理请求的栈帧。
    let result = if matches!(action, Action::DeleteOutputs) && batch.output_deleted_at.is_none() {
        Box::pin(gemini_batches::delete_image_results(store, &batch, target)).await
    } else if reads_output {
        Box::pin(gemini_batches::read_image_results(store, &batch, target)).await
    } else {
        Box::pin(gemini_batches::read(store, &batch, target)).await
    };
    let mut job = match result {
        Ok(job) => job,
        Err(error) => return *error,
    };
    if matches!(action, Action::DeleteOutputs) && batch.output_deleted_at.is_none() {
        batch.output_deleted_at = match store.mark_gemini_batch_output_deleted(&batch).await {
            Ok(Some(timestamp)) => Some(timestamp),
            Ok(None) => return not_found(),
            Err(_) => return storage_error(),
        };
    }
    if matches!(action, Action::Content) {
        return inline_content(request, &job);
    }
    if matches!(action, Action::Items) {
        return inline_items(request, &job);
    }
    if matches!(action, Action::Download) {
        let response = inline_download(request, &batch, &job)?;
        if response.status().is_success()
            && store.mark_gemini_batch_downloaded(&batch).await.is_err()
        {
            return storage_error();
        }
        return Ok(response);
    }
    if matches!(action, Action::Delete) {
        if is_active(&job) {
            return PROTOCOL.error(
                StatusCode::CONFLICT,
                "batch_not_terminal",
                "图片批次结束后才可删除记录",
            );
        }
        let state = status(&job);
        if state == "completed" || (state == "cancelled" && is_vertex(&batch)) {
            match store.gemini_batch_has_settlement(&batch).await {
                Ok(true) => {}
                Ok(false) => {
                    return PROTOCOL.error(
                        StatusCode::CONFLICT,
                        "batch_usage_pending",
                        "图片批次用量尚未确认",
                    );
                }
                Err(_) => return storage_error(),
            }
        }
        return match store.hide_gemini_batch(&batch).await {
            Ok(true) => Ok(Response::empty(StatusCode::NO_CONTENT)),
            Ok(false) => not_found(),
            Err(_) => storage_error(),
        };
    }
    if matches!(action, Action::Cancel) && is_active(&job) {
        let name = batch.upstream_name.as_deref().expect("已验证批次名称");
        let accepted = if let Some(vertex) = target.provider.vertex_batch_provider() {
            vertex.cancel(name).await.is_ok()
        } else {
            target
                .provider
                .gemini_batch_gateway()
                .expect("已验证批任务连接")
                .send_batch(GeminiBatchRequest::Cancel { name })
                .await
                .is_ok_and(|response| response.status().is_success())
        };
        job = match Box::pin(gemini_batches::read(store, &batch, target)).await {
            Ok(job) => job,
            Err(error) => return *error,
        };
        if !accepted && is_active(&job) {
            return PROTOCOL.error(
                StatusCode::BAD_GATEWAY,
                "upstream_error",
                "上游未确认取消图片批次",
            );
        }
    }
    let name = job["metadata"]["displayName"].as_str().unwrap_or_default();
    respond(store, &batch, &job, name).await
}

fn inline_items(request: &Request, job: &Value) -> HttpResult {
    let limit = match request.query(Some("limit")) {
        Ok(None) => 20,
        Ok(Some(Value::String(value))) => match value.parse::<usize>() {
            Ok(limit @ 1..=100) => limit,
            _ => return invalid("limit 须为 1 至 100"),
        },
        _ => return invalid("limit 无效"),
    };
    let offset = match request.query(Some("cursor")) {
        Ok(None) => 0,
        Ok(Some(Value::String(value))) => match value.parse::<usize>() {
            Ok(offset) => offset,
            Err(_) => return invalid("cursor 无效"),
        },
        _ => return invalid("cursor 无效"),
    };
    let filter = match request.query(Some("status")) {
        Ok(None) => None,
        Ok(Some(Value::String(value))) => match value.trim() {
            "" | "all" => None,
            "success" | "succeeded" => Some("succeeded"),
            "pending" => Some("pending"),
            "failed" => Some("failed"),
            _ => return invalid("status 无效"),
        },
        _ => return invalid("status 无效"),
    };
    let Ok(groups) = group_inline_items(job) else {
        return invalid_results();
    };
    let mut data = Vec::new();
    for (id, items) in groups {
        let mut blobs = items.iter().flat_map(|item| image_blobs(item));
        let first = blobs.next();
        let status = if first.is_some() {
            "succeeded"
        } else if items
            .iter()
            .any(|item| item["error"].is_null() && item["response"].is_null())
        {
            "pending"
        } else {
            "failed"
        };
        if filter.is_some_and(|filter| status != filter) {
            continue;
        }
        let mime = first.and_then(|blob| blob["mimeType"].as_str());
        let extension = match mime {
            Some("image/png") => Some("png"),
            Some("image/jpeg") => Some("jpg"),
            Some("image/webp") => Some("webp"),
            _ => None,
        };
        let error = (status == "failed").then(|| {
            json!({
                "code":"image_batch_item_failed","message":"上游未返回可用图片","source":"upstream"
            })
        });
        data.push(json!({
            "custom_id":id, "status":status, "mime_type":mime, "file_extension":extension,
            "image_count":usize::from(first.is_some()) + blobs.count(), "error":error
        }));
    }
    let mut page: Vec<_> = data.into_iter().skip(offset).take(limit + 1).collect();
    let has_more = page.len() > limit;
    if has_more {
        page.pop();
    }
    Response::json(
        StatusCode::OK,
        json!({
            "object":"list", "data":page, "has_more":has_more,
            "next_cursor":has_more.then(|| (offset + limit).to_string())
        }),
    )
}

fn inline_download(request: &Request, batch: &Batch, job: &Value) -> HttpResult {
    if is_active(job) {
        return PROTOCOL.error(
            StatusCode::CONFLICT,
            "batch_not_terminal",
            "图片批次结束后才可导出",
        );
    }
    let max_items = match request.query(Some("max_items")) {
        Ok(None) => 200,
        Ok(Some(Value::String(value))) => match value.parse::<usize>() {
            Ok(limit @ 1..=200) => limit,
            _ => return invalid("max_items 须为 1 至 200"),
        },
        _ => return invalid("max_items 无效"),
    };
    let Ok(groups) = group_inline_items(job) else {
        return invalid_results();
    };
    if gemini_batches::batch_items(job).is_none() {
        return not_found();
    }
    let item_count = groups.len();
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let mut files = Vec::new();
    let mut errors = Vec::new();
    let mut bytes = 0;
    let mut successful_items = 0;
    for (custom_id, items) in groups {
        let mut written = 0;
        for blob in items.iter().flat_map(|item| image_blobs(item)) {
            let Some(image) = decode_image(blob) else {
                continue;
            };
            bytes += image.content().len();
            if bytes > 128 * 1024 * 1024 {
                return PROTOCOL.error(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "archive_too_large",
                    "图片批次导出超过大小上限",
                );
            }
            if written == 0 {
                successful_items += 1;
                if successful_items > max_items {
                    return PROTOCOL.error(
                        StatusCode::BAD_REQUEST,
                        "batch_export_limit",
                        "成功任务项数量超过导出上限",
                    );
                }
            }
            let extension = match image.mime() {
                "image/png" => "png",
                "image/jpeg" => "jpg",
                _ => "webp",
            };
            let name = format!("images/{successful_items:03}-{written:03}.{extension}");
            if archive.start_file(&name, options).is_err()
                || archive.write_all(image.content()).is_err()
            {
                return invalid_results();
            }
            files.push(json!({"custom_id":custom_id, "image_index":written, "filename":name, "mime_type":image.mime()}));
            written += 1;
        }
        if written == 0 {
            errors.push(
                json!({"custom_id":custom_id, "code":"image_batch_item_failed",
                "message":"上游未返回可用图片"}),
            );
        }
    }
    let manifest = json!({"batch_id":batch.id, "model":batch.model, "item_count":item_count,
        "success_count":successful_items, "fail_count":errors.len(), "files":files});
    if archive.start_file("manifest.json", options).is_err()
        || serde_json::to_writer(&mut archive, &manifest).is_err()
        || archive.start_file("errors.json", options).is_err()
        || serde_json::to_writer(&mut archive, &errors).is_err()
    {
        return invalid_results();
    }
    let Ok(archive) = archive.finish() else {
        return invalid_results();
    };
    Ok(
        Response::new((StatusCode::OK, Body::from(archive.into_inner())))
            .header(
                http::header::CONTENT_TYPE,
                http::HeaderValue::from_static("application/zip"),
            )
            .header(
                http::header::CACHE_CONTROL,
                http::HeaderValue::from_static("private, no-store"),
            )
            .header(
                http::header::X_CONTENT_TYPE_OPTIONS,
                http::HeaderValue::from_static("nosniff"),
            )
            .header(
                http::header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}.zip\"", batch.id)
                    .parse()
                    .expect("已验证批次标识"),
            ),
    )
}

fn inline_content(request: &Request, job: &Value) -> HttpResult {
    let Some(custom_id) = request.route("custom_id") else {
        return not_found();
    };
    let index = match request.query(Some("image_index")) {
        Ok(None) => 0,
        Ok(Some(Value::String(index))) => match index.parse::<usize>() {
            Ok(index) => index,
            Err(_) => return invalid("image_index 须为非负整数"),
        },
        _ => return invalid("image_index 无效"),
    };
    let Ok(groups) = group_inline_items(job) else {
        return invalid_results();
    };
    let items = groups
        .iter()
        .find(|(id, _)| *id == custom_id)
        .map(|(_, items)| items.as_slice());
    let Some(items) = items else {
        return not_found();
    };
    let Some(blob) = items.iter().flat_map(|item| image_blobs(item)).nth(index) else {
        return not_found();
    };
    let Some(image) = decode_image(blob) else {
        return invalid_results();
    };
    Ok(
        Response::new((StatusCode::OK, Body::from(image.content().to_vec())))
            .header(
                http::header::CONTENT_TYPE,
                image.mime().parse().expect("图片媒体类型"),
            )
            .header(
                http::header::CACHE_CONTROL,
                http::HeaderValue::from_static("no-store"),
            ),
    )
}

fn decode_image(blob: &Value) -> Option<ImageAttachment> {
    let bytes = Str::from_base64(blob["data"].as_str()?).ok()?;
    ImageAttachment::from_bytes(bytes)
        .ok()
        .filter(|image| blob["mimeType"] == image.mime())
}

fn group_inline_items(job: &Value) -> Result<Vec<(&str, Vec<&Value>)>, ()> {
    let mut keys = HashSet::new();
    let mut positions = HashMap::new();
    let mut groups: Vec<(&str, Vec<&Value>)> = Vec::new();
    for item in gemini_batches::batch_items(job).into_iter().flatten() {
        let metadata = &item["metadata"];
        let key = metadata["key"]
            .as_str()
            .filter(|key| !key.is_empty())
            .ok_or(())?;
        if !keys.insert(key) {
            return Err(());
        }
        let id = match metadata.get("original_custom_id") {
            Some(value) => value.as_str().filter(|id| !id.is_empty()).ok_or(())?,
            None => key
                .strip_prefix("image.")
                .and_then(|encoded| encoded.split_once('.'))
                .map_or(key, |(original, _)| original),
        };
        let index = *positions.entry(id).or_insert(groups.len());
        if index == groups.len() {
            groups.push((id, Vec::new()));
        }
        groups[index].1.push(item);
    }
    Ok(groups)
}

fn image_blobs(item: &Value) -> impl Iterator<Item = &Value> {
    response_image_blobs(&item["response"]).filter(|_| item["error"].is_null())
}

pub(super) fn response_image_blobs(response: &Value) -> impl Iterator<Item = &Value> {
    response["candidates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|candidate| candidate["content"]["parts"].as_array())
        .flatten()
        .filter_map(|part| part.get("inlineData"))
        .filter(|blob| {
            matches!(
                blob["mimeType"].as_str(),
                Some("image/png" | "image/jpeg" | "image/webp")
            )
        })
}

fn invalid_results() -> HttpResult {
    PROTOCOL.error(
        StatusCode::BAD_GATEWAY,
        "invalid_upstream_response",
        "供应商图片批次结果无效",
    )
}

pub(super) fn is_active(job: &Value) -> bool {
    matches!(status(job), "submitted" | "running")
}

pub(super) async fn respond(
    store: &UsageStore,
    batch: &Batch,
    job: &Value,
    task_name: &str,
) -> HttpResult {
    match batch_view(store, batch, job, task_name).await {
        Ok(view) => Response::json(StatusCode::OK, view),
        Err(error) => *error,
    }
}

async fn batch_view(
    store: &UsageStore,
    batch: &Batch,
    job: &Value,
    task_name: &str,
) -> ProtocolResult<Value> {
    let billing = store
        .gemini_batch_billing(batch)
        .await
        .map_err(|_| storage_error())?;
    let settled_at = billing.settled_at.filter(|_| !is_active(job));
    let metadata = &job["metadata"];
    let stats = &metadata["batchStats"];
    let count = |field: &str| {
        let value = &stats[field];
        value
            .as_u64()
            .or_else(|| value.as_str()?.parse::<u64>().ok())
            .filter(|count| *count <= batch.item_count as u64)
    };
    let (mut success, mut failed) = (count("successfulRequestCount"), count("failedRequestCount"));
    if matches!((success, failed), (Some(success), Some(failed)) if success + failed > batch.item_count as u64)
    {
        (success, failed) = (None, None);
    }
    let mut view = json!({
        "id":batch.id,"object":"image.batch","task_name":task_name,
        "status":public_status(batch, job),
        "model":batch.model,"provider":if is_vertex(batch) { "vertex" } else { "gemini_api" },
        "item_count":batch.item_count,
        "created_at":created_at(batch),
        "downloaded_at":batch.downloaded_at,
        "settled_at":settled_at,
        "hold_amount":billing.hold_amount,
        "estimated_cost":billing.estimated_cost,
        "actual_cost":billing.actual_cost,
        "currency":billing.currency,
        "output_deleted_at":batch.output_deleted_at,
        "submitted_at":metadata["createTime"].as_str().and_then(rfc3339_seconds),
        "success_count":success,
        "fail_count":failed
    });
    if let Some(parent) = &batch.parent_id {
        view["parent_batch_id"] = json!(parent);
    }
    Ok(view)
}

pub(super) fn is_vertex(batch: &Batch) -> bool {
    batch
        .upstream_name
        .as_deref()
        .is_some_and(|name| name.starts_with("projects/"))
}

fn supports_batch(model: &crate::gateway::Model, key: &super::Key, batch: &Batch) -> bool {
    if is_vertex(batch) {
        model.supports_vertex_image_batches(key)
    } else {
        model.supports_gemini_image_batches(key)
    }
}

fn public_status(batch: &Batch, job: &Value) -> &'static str {
    if batch.output_deleted_at.is_some() {
        "output_deleted"
    } else {
        status(job)
    }
}

pub(super) fn status(job: &Value) -> &'static str {
    match job["metadata"]["state"].as_str() {
        Some("JOB_STATE_RUNNING" | "BATCH_STATE_RUNNING") => "running",
        Some("JOB_STATE_SUCCEEDED" | "JOB_STATE_PARTIALLY_SUCCEEDED" | "BATCH_STATE_SUCCEEDED") => {
            "completed"
        }
        Some("JOB_STATE_CANCELLED" | "BATCH_STATE_CANCELLED") => "cancelled",
        Some(
            "JOB_STATE_FAILED" | "JOB_STATE_EXPIRED" | "BATCH_STATE_FAILED" | "BATCH_STATE_EXPIRED",
        ) => "failed",
        _ if !job["error"].is_null() => "failed",
        _ => "submitted",
    }
}

fn invalid(message: &str) -> HttpResult {
    PROTOCOL.error(StatusCode::BAD_REQUEST, "invalid_request", message)
}

fn not_found() -> HttpResult {
    PROTOCOL.error(StatusCode::NOT_FOUND, "not_found", "图片批次或模型不可用")
}

fn storage_error() -> HttpResult {
    PROTOCOL.error(
        StatusCode::SERVICE_UNAVAILABLE,
        "usage_unavailable",
        "图片批次持久化暂不可用",
    )
}
