use std::{sync::Arc, time::Duration};

use crate::storage::StorageFeature;

use super::{
    Facade as _, Gateway, HttpFuture, HttpResult, Protocol, Request, Response, StatusCode, Str,
    authorize, image_upload, relay_request, resources,
};
use openrust::{
    contracts::queue::JobHandler,
    database::{DatabaseError, DatabaseResult},
    filesystem::{FilesystemAdapter, Visibility, WriteOptions},
    http::Body,
    queue::{
        DispatchOptions, JobContext, JobOptions, Payload, QueueError, QueueFuture, QueueManager,
        QueueResult,
    },
    support::facades::{Crypt, Http, Queue, Storage},
};
use openrust_ai::{ImageAttachment, TextEndpoint};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const PROTOCOL: Protocol = Protocol::OpenAi;
const JOB_NAME: &str = "ai-gateway:image-task";
const QUEUE_NAME: &str = "ai-gateway-images";
const MAX_RESULT: usize = 32 * 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct ImageRequest {
    id: String,
    token: String,
    body: Value,
    #[serde(default)]
    edit: bool,
    #[serde(default)]
    multipart: Option<Multipart>,
}

#[derive(Serialize, Deserialize)]
struct Multipart {
    content_type: String,
    bytes: String,
}

#[derive(Serialize, Deserialize)]
struct ResultCheckpoint {
    body: Value,
    sha256: Vec<String>,
}

fn directory(id: &str) -> String {
    format!("ai-gateway/image-tasks/{id}")
}

fn valid_id(id: &str) -> bool {
    id.strip_prefix("imgtask_").is_some_and(Str::is_ulid)
}

fn disk(gateway: &Gateway) -> Option<std::sync::Arc<FilesystemAdapter>> {
    Storage::disk(Some(gateway.image_tasks_disk.as_deref()?)).ok()
}

async fn put(disk: &FilesystemAdapter, path: &str, content: impl AsRef<[u8]>) -> bool {
    matches!(
        disk.put_with_options(
            path,
            content,
            WriteOptions {
                visibility: Some(Visibility::Private),
            }
        )
        .await,
        Ok(true)
    )
}

fn not_found() -> HttpResult {
    PROTOCOL.error(
        StatusCode::NOT_FOUND,
        "image_task_not_found",
        &crate::localization::error("image_task_not_found", "未找到图片任务"),
    )
}

fn unavailable() -> HttpResult {
    PROTOCOL.error(
        StatusCode::SERVICE_UNAVAILABLE,
        "usage_unavailable",
        &crate::localization::error("image_task_storage_unavailable", "图片任务存储暂不可用"),
    )
}

pub(super) fn submit(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(submit_task(request, false))
}

pub(super) fn submit_edit(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(submit_task(request, true))
}

async fn submit_task(request: &mut Request, edit: bool) -> HttpResult {
    let gateway = Gateway::get_facade_root()?;
    let (Some(store), Some(disk)) = (
        gateway.store_for(StorageFeature::ImageTasks),
        disk(&gateway),
    ) else {
        return not_found();
    };
    let token = PROTOCOL.token(request).map(str::to_owned);
    let key = match authorize(&gateway, token.as_deref(), PROTOCOL).await {
        Ok(key) => key,
        Err(error) => return error,
    };
    let Ok((queue, connection)) = worker_connection(&gateway) else {
        return unavailable();
    };
    let content_type = (edit && image_upload::is_multipart(request)).then(|| {
        request.headers()[http::header::CONTENT_TYPE]
            .to_str()
            .expect("已识别的媒体类型")
            .to_owned()
    });
    let bytes = match request.body_bytes().await {
        Ok(bytes) => bytes,
        Err(super::HttpError::PayloadTooLarge) => return super::request_too_large(PROTOCOL),
        Err(_) => {
            return PROTOCOL.error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "无法读取任务正文",
            );
        }
    };
    let (body, multipart) = if let Some(content_type) = content_type {
        let raw = http::Request::post("/v1/images/edits")
            .header(http::header::CONTENT_TYPE, &content_type)
            .body(Body::from(bytes.clone()))
            .expect("已校验的编辑头");
        let (parts, body) = raw.into_parts();
        let Ok((fields, _)) = image_upload::parse(&mut Request::from_parts(parts, body)).await
        else {
            return PROTOCOL.error(
                StatusCode::BAD_REQUEST,
                "invalid_multipart",
                &crate::localization::error(
                    "image_task_multipart_invalid",
                    "图片编辑需要有效的原图和遮罩字段",
                ),
            );
        };
        (
            Value::Object(fields),
            Some(Multipart {
                content_type,
                bytes: Str::to_base64(&bytes),
            }),
        )
    } else {
        (
            serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null),
            None,
        )
    };
    let valid = body.as_object().is_some_and(|fields| {
        (body["stream"].is_null()
            || if multipart.is_some() {
                body["stream"] == "false"
            } else {
                body["stream"] == false
            })
            && (body["response_format"].is_null()
                || body["response_format"] == "b64_json"
                || (body["response_format"] == "url"
                    && !gateway.image_task_result_origins.is_empty()))
            && body["file_id"].is_null()
            && !fields.values().any(resources::image_file_references)
            && (!edit
                || multipart.is_some()
                || !body["image"].is_null()
                || !body["images"].is_null())
    });
    if !valid
        || body["prompt"]
            .as_str()
            .is_none_or(|prompt| prompt.trim().is_empty())
    {
        return PROTOCOL.error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            &crate::localization::error(
                "image_task_input_invalid",
                "图片任务需要提示词和有效的非流式输入",
            ),
        );
    }
    let endpoint = if edit {
        TextEndpoint::ImagesEdits
    } else {
        TextEndpoint::ImagesGenerations
    };
    let Some((name, model)) = body["model"]
        .as_str()
        .filter(|name| key.allows_model(name))
        .and_then(|name| Some((name, gateway.models.get(name)?)))
        .filter(|(_, model)| model.supports_for(endpoint, &key))
    else {
        return PROTOCOL.error(
            StatusCode::NOT_FOUND,
            "model_not_found",
            &crate::localization::error("model_unavailable", "模型不可用"),
        );
    };
    let mut budget_error = None;
    let budgets: Vec<_> = model
        .targets_for(endpoint, &key)
        .filter_map(|(target, upstream)| {
            let mut payload = body.clone();
            payload["model"] = target.upstream_model.as_str().into();
            let charges = gateway.charge_plan(&key, name, target, upstream, &payload);
            match gateway.budget_reservations(
                &key,
                target,
                upstream,
                &mut payload,
                charges.as_ref(),
            ) {
                Ok(budget) => Some(budget),
                Err(message) => {
                    budget_error = Some(message);
                    None
                }
            }
        })
        .collect();
    if budgets.is_empty() {
        let message = match budget_error {
            Some(crate::budget::IMAGE_COUNT_UNKNOWN) => crate::localization::error(
                "image_budget_count_unknown",
                crate::budget::IMAGE_COUNT_UNKNOWN,
            ),
            Some(crate::budget::COST_UNKNOWN) => {
                crate::localization::error("image_budget_cost_unknown", crate::budget::COST_UNKNOWN)
            }
            message => message.unwrap_or("无法确认图片任务预算").into(),
        };
        return PROTOCOL.error(StatusCode::BAD_REQUEST, "budget_unbounded", &message);
    }
    if budgets.iter().all(|budget| budget.exceeds_daily_limit()) {
        return PROTOCOL.error(
            StatusCode::TOO_MANY_REQUESTS,
            "budget_exceeded",
            &crate::localization::error(
                "image_task_daily_budget_exceeded",
                "图片任务费用上限超出每日预算",
            ),
        );
    }
    let id = format!("imgtask_{}", Str::ulid());
    let job = ImageRequest {
        id: id.clone(),
        token: token.expect("已鉴权"),
        body: if multipart.is_some() {
            Value::Null
        } else {
            body
        },
        edit,
        multipart,
    };
    let crypt = Crypt::get_facade_root()?;
    let Ok(sealed) = crypt.encrypt_string(&serde_json::to_vec(&job).expect("任务可序列化"))
    else {
        return unavailable();
    };
    let path = format!("{}/request", directory(&id));
    if !put(&disk, &path, sealed).await {
        return unavailable();
    }
    let at = crate::managed_keys::now();
    let owner = key.usage_owner().invocation_scope("image-tasks");
    let mut limited = None;
    let mut queued = false;
    for budget in budgets {
        match store.queue_image_task(&id, &owner, at, budget).await {
            Ok(true) => {
                queued = true;
                break;
            }
            Err(DatabaseError::InvalidQuery(crate::budget::DENIED)) => {
                limited = Some((
                    "budget_exceeded",
                    crate::localization::error("group_budget_exceeded", "分组预算不足"),
                ));
            }
            Err(DatabaseError::InvalidQuery(crate::budget::ACCOUNT_DENIED)) => {
                limited.get_or_insert_with(|| {
                    (
                        "upstream_budget_exceeded",
                        crate::localization::error(
                            "upstream_account_budget_exceeded",
                            "上游账户预算不足",
                        ),
                    )
                });
            }
            _ => {
                limited = None;
                break;
            }
        }
    }
    if !queued {
        let _ = disk.delete_directory(&directory(&id)).await;
        return match limited {
            Some((code, message)) => PROTOCOL.error(StatusCode::TOO_MANY_REQUESTS, code, &message),
            None => unavailable(),
        };
    }
    // 任务记录先提交。即使队列暂时不可用，已接收的任务也可由派发命令恢复。
    if Box::pin(enqueue(store, &queue, &connection, &id))
        .await
        .is_err()
    {
        let _ = openrust::support::facades::Log::warning(
            "图片任务入队失败，等待重新派发",
            &serde_json::Map::from_iter([("task_id".into(), json!(id))]),
        );
    }
    let location = format!("/v1/images/tasks/{id}");
    Ok(Response::json(
        StatusCode::ACCEPTED,
        json!({
            "id":id,"task_id":id,"object":"image.generation.task","status":"processing",
            "created_at":at,"expires_at":at.saturating_add(86_400),"poll_url":location
        }),
    )?
    .header(
        http::header::LOCATION,
        location.parse().expect("固定任务路径"),
    )
    .header(
        http::header::RETRY_AFTER,
        http::HeaderValue::from_static("3"),
    )
    .header(
        http::header::CACHE_CONTROL,
        http::HeaderValue::from_static("no-store"),
    ))
}

pub(crate) fn register(queue: &QueueManager, gateway: Arc<Gateway>) -> QueueResult<()> {
    queue.register(JOB_NAME, Arc::new(ImageTaskJob(gateway)))
}

struct ImageTaskJob(Arc<Gateway>);

impl JobHandler for ImageTaskJob {
    fn handle<'a>(
        &'a self,
        _: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let id = payload
                .data()
                .as_str()
                .filter(|id| valid_id(id))
                .ok_or(QueueError::InvalidPayload)?;
            Box::pin(run(&self.0, id))
                .await
                .map_err(QueueError::execution)
        })
    }
}

fn worker_connection(gateway: &Gateway) -> QueueResult<(Arc<QueueManager>, String)> {
    let queue = Queue::manager()?;
    let connection = queue.connection(gateway.image_tasks_queue_connection.as_deref())?;
    let name = connection.get_connection_name();
    if !queue.connection_is_direct_worker_queue(&name)? {
        return Err(QueueError::InvalidConfiguration);
    }
    Ok((queue, name))
}

async fn enqueue(
    store: &crate::usage::UsageStore,
    queue: &QueueManager,
    connection: &str,
    id: &str,
) -> QueueResult<bool> {
    if !store
        .reserve_image_dispatch(id)
        .await
        .map_err(QueueError::execution)?
    {
        return Ok(false);
    }
    let payload = Payload::new(JOB_NAME, id)?.with_options(JobOptions {
        timeout: Some(Duration::from_secs(
            crate::usage::image_tasks::EXECUTION_SECONDS + 10,
        )),
        ..JobOptions::default()
    });
    queue
        .dispatch(
            payload,
            DispatchOptions {
                connection: Some(connection.to_owned()),
                queue: Some(QUEUE_NAME.into()),
                ..DispatchOptions::default()
            },
            None,
        )
        .await?;
    Ok(true)
}

pub(crate) async fn dispatch(gateway: &Gateway, limit: u64) -> QueueResult<u64> {
    let store = gateway
        .store_for(StorageFeature::ImageTasks)
        .ok_or(QueueError::InvalidConfiguration)?;
    let (queue, connection) = worker_connection(gateway)?;
    let mut dispatched = 0;
    for row in store
        .undispatched_image_tasks(limit)
        .await
        .map_err(QueueError::execution)?
    {
        let id = crate::managed_keys::text(&row, "id").map_err(QueueError::execution)?;
        dispatched += u64::from(enqueue(store, &queue, &connection, &id).await?);
    }
    Ok(dispatched)
}

async fn run(gateway: &Gateway, id: &str) -> DatabaseResult<()> {
    let Some(store) = gateway.store_for(StorageFeature::ImageTasks) else {
        return Ok(());
    };
    let disk = disk(gateway).ok_or(DatabaseError::InvalidScalar)?;
    let crypt = Crypt::get_facade_root().map_err(|_| DatabaseError::InvalidScalar)?;
    if !store.claim_image_task(id).await? {
        return Ok(());
    }
    let owner = store.image_task_owner(id).await?;
    let path = format!("{}/request", directory(id));
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(crate::usage::image_tasks::EXECUTION_SECONDS),
        async {
            let job = disk
                .get(&path)
                .await
                .ok()
                .flatten()
                .and_then(|bytes| {
                    std::str::from_utf8(&bytes)
                        .ok()
                        .and_then(|sealed| crypt.decrypt_string(sealed).ok())
                })
                .and_then(|bytes| serde_json::from_slice::<ImageRequest>(&bytes).ok())
                .filter(|job| job.id == id);
            execute(gateway, &disk, &owner, job?).await
        },
    )
    .await
    .ok()
    .flatten();
    let (status, body) = match result {
        Some(Ok(result)) => result,
        Some(Err(_)) => return Err(DatabaseError::InvalidQuery("图片任务结算失败")),
        None => (
            502,
            json!({
                "code":"image_task_failed","message":"图片任务未能完成"
            }),
        ),
    };
    store.settle_image_task(id, status, body).await?;
    if (200..300).contains(&status) {
        let _ = disk.delete(&path).await;
    } else {
        let _ = disk.delete_directory(&directory(id)).await;
    }
    Ok(())
}

pub(crate) async fn recover(gateway: &Gateway, limit: u64) -> DatabaseResult<u64> {
    let store = gateway
        .store_for(StorageFeature::ImageTasks)
        .ok_or(DatabaseError::InvalidScalar)?;
    let disk = disk(gateway).ok_or(DatabaseError::InvalidScalar)?;
    let at = crate::managed_keys::now();
    let mut recovered = 0;
    for row in store.interrupted_image_tasks(at, limit).await? {
        let id = crate::managed_keys::text(&row, "id")?;
        if !valid_id(&id) {
            continue;
        }
        let result = verify_checkpoint(&disk, &id, &row).await?;
        let completed = result.is_some();
        if store.close_interrupted_image_task(&id, at, result).await? {
            if completed {
                let _ = disk.delete(&format!("{}/request", directory(&id))).await;
            } else {
                let _ = disk.delete_directory(&directory(&id)).await;
            }
            recovered += 1;
        }
    }
    Ok(recovered)
}

async fn verify_checkpoint(
    disk: &FilesystemAdapter,
    id: &str,
    row: &openrust::database::Row,
) -> DatabaseResult<Option<(i64, Value)>> {
    use openrust::database::Value as SqlValue;
    let Some(status) = crate::managed_keys::integer(row, "http_status")?
        .filter(|status| (200..300).contains(status))
    else {
        return Ok(None);
    };
    let Some(SqlValue::Text(body)) = row.get("response") else {
        return Ok(None);
    };
    let Ok(checkpoint) = serde_json::from_str::<ResultCheckpoint>(body) else {
        return Ok(None);
    };
    if checkpoint.sha256.is_empty()
        || checkpoint.body["data"].as_array().map(Vec::len) != Some(checkpoint.sha256.len())
    {
        return Ok(None);
    }
    for (index, expected) in checkpoint.sha256.iter().enumerate() {
        let path = format!("{}/{index}", directory(id));
        let Some(bytes) = disk
            .get(&path)
            .await
            .map_err(|_| DatabaseError::InvalidQuery("无法读取图片结果"))?
        else {
            return Ok(None);
        };
        if format!("{:x}", Sha256::digest(bytes)) != *expected {
            return Ok(None);
        }
    }
    Ok(Some((status, checkpoint.body)))
}

pub(crate) async fn prune(gateway: &Gateway, limit: u64) -> DatabaseResult<(u64, u64)> {
    let store = gateway
        .store_for(StorageFeature::ImageTasks)
        .ok_or(DatabaseError::InvalidScalar)?;
    let disk = disk(gateway).ok_or(DatabaseError::InvalidScalar)?;
    let at = crate::managed_keys::now();
    let mut removed = 0;
    let mut failed = 0;
    for row in store.expired_image_tasks(at, limit).await? {
        let id = crate::managed_keys::text(&row, "id")?;
        if !valid_id(&id) {
            failed += 1;
            continue;
        }
        if crate::managed_keys::text(&row, "status")? != "expired"
            && !store.retire_image_task(&id, at).await?
        {
            continue;
        }
        let path = directory(&id);
        if !matches!(disk.delete_directory(&path).await, Ok(true))
            && !matches!(disk.directory_exists(&path).await, Ok(false))
        {
            failed += 1;
            continue;
        }
        removed += store.remove_expired_image_task(&id).await?;
    }
    Ok((removed, failed))
}

async fn execute(
    gateway: &Gateway,
    disk: &FilesystemAdapter,
    owner: &str,
    job: ImageRequest,
) -> Option<Result<(i64, Value), openrust::http::HttpError>> {
    let key = gateway.authorize(&job.token).await.ok()??;
    if key.usage_owner().invocation_scope("image-tasks") != owner {
        return None;
    }
    let (path, endpoint) = if job.edit {
        ("/v1/images/edits", TextEndpoint::ImagesEdits)
    } else {
        ("/v1/images/generations", TextEndpoint::ImagesGenerations)
    };
    let (content_type, body) = match job.multipart {
        Some(multipart) if job.edit => (
            multipart.content_type,
            Str::from_base64(&multipart.bytes).ok()?,
        ),
        Some(_) => return None,
        None => (
            "application/json".into(),
            serde_json::to_vec(&job.body).ok()?,
        ),
    };
    let raw = http::Request::post(path)
        .header(http::header::AUTHORIZATION, format!("Bearer {}", job.token))
        .header(http::header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .ok()?;
    let (parts, body) = raw.into_parts();
    let mut request = Request::from_parts(parts, body);
    let delivery = Delivery {
        gateway,
        disk,
        id: &job.id,
        request_id: job.id.strip_prefix("imgtask_")?,
    };
    let response = Box::pin(relay_request(
        &mut request,
        endpoint,
        None,
        None,
        Some(delivery),
    ))
    .await;
    let response = match response {
        Ok(response) => response,
        Err(error) => return Some(Err(error)),
    };
    let (parts, body) = response.into_parts();
    let bytes = axum::body::to_bytes(body, MAX_RESULT).await.ok()?;
    let mut body: Value = serde_json::from_slice(&bytes).ok()?;
    let status = i64::from(parts.status.as_u16());
    let result = if parts.status.is_success() {
        body
    } else {
        body.get_mut("error")?.take()
    };
    Some(Ok((status, result)))
}

#[derive(Clone, Copy)]
pub(super) struct Delivery<'a> {
    gateway: &'a Gateway,
    disk: &'a FilesystemAdapter,
    id: &'a str,
    request_id: &'a str,
}

impl Delivery<'_> {
    pub(super) fn id(&self) -> &str {
        self.id
    }

    pub(super) fn request_id(&self) -> &str {
        self.request_id
    }

    pub(super) async fn respond(
        self,
        status: StatusCode,
        body: Value,
        response_bytes: usize,
        mut call: super::Call,
    ) -> HttpResult {
        let checkpoint = match if response_bytes <= MAX_RESULT {
            self.store(body).await
        } else {
            None
        } {
            Some(checkpoint) => checkpoint,
            None => {
                call.outcome("image_delivery_failed");
                if !call.settle().await {
                    return super::usage_storage_failure(Protocol::OpenAi, &mut call).response;
                }
                return Protocol::OpenAi.error(
                    StatusCode::BAD_GATEWAY,
                    "image_task_failed",
                    "图片任务未能完成",
                );
            }
        };
        let snapshot = serde_json::to_value(&checkpoint).expect("图片检查点可序列化");
        if !call
            .complete_image_task(self.id, i64::from(status.as_u16()), snapshot)
            .await
        {
            // 保留任务处理状态，交由恢复流程判断检查点是否已经提交。
            return Err(openrust::http::HttpError::Internal {
                source: Box::new(DatabaseError::InvalidQuery("图片任务检查点结算失败")),
            });
        }
        Response::json(status, checkpoint.body)
    }

    async fn store(self, mut body: Value) -> Option<ResultCheckpoint> {
        let images = body["data"]
            .as_array_mut()
            .filter(|items| !items.is_empty())?;
        let mut sha256 = Vec::with_capacity(images.len());
        for (index, image) in images.iter_mut().enumerate() {
            let fields = image.as_object_mut()?;
            let encoded = fields.remove("b64_json").filter(|value| !value.is_null());
            let url = fields.remove("url");
            let bytes = match encoded {
                Some(encoded) => Str::from_base64(encoded.as_str()?).ok()?,
                None => download_result(self.gateway, url.as_ref()?.as_str()?).await?,
            };
            ImageAttachment::from_bytes(bytes.clone()).ok()?;
            sha256.push(format!("{:x}", Sha256::digest(&bytes)));
            let path = format!("{}/{index}", directory(self.id));
            if !put(self.disk, &path, bytes).await {
                return None;
            }
            fields.insert(
                "url".into(),
                format!("/v1/images/tasks/{}/files/{index}", self.id).into(),
            );
        }
        Some(ResultCheckpoint { body, sha256 })
    }
}

async fn download_result(gateway: &Gateway, source: &str) -> Option<Vec<u8>> {
    let url = super::trusted_media_url(&gateway.image_task_result_origins, source)?;
    let response = Http::pending_request()
        .ok()?
        .without_redirecting()
        .max_response_bytes(MAX_RESULT)
        .timeout(std::time::Duration::from_secs(30))
        .get(url.as_str())
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    Some(response.body().ok()?.to_vec())
}

pub(super) fn file(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(async move {
        let gateway = Gateway::get_facade_root()?;
        let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
            Ok(key) => key,
            Err(error) => return error,
        };
        let (Some(store), Some(disk)) = (
            gateway.store_for(StorageFeature::ImageTasks),
            disk(&gateway),
        ) else {
            return not_found();
        };
        let Some(id) = request.route("id").filter(|id| valid_id(id)) else {
            return not_found();
        };
        let Some(index) = request
            .route("index")
            .and_then(|index| index.parse::<usize>().ok())
        else {
            return not_found();
        };
        let owner = key.usage_owner().invocation_scope("image-tasks");
        match store.image_task(id, &owner).await {
            Ok(Some(task))
                if task["status"] == "completed" && task["result"]["data"].get(index).is_some() => {
            }
            Ok(_) => return not_found(),
            Err(_) => return unavailable(),
        }
        let Ok(Some(bytes)) = disk.get(&format!("{}/{index}", directory(id))).await else {
            return unavailable();
        };
        let Ok(image) = ImageAttachment::from_bytes(bytes) else {
            return unavailable();
        };
        Ok(
            Response::new(StatusCode::OK, Body::from(image.content().to_vec()))
                .header(
                    http::header::CONTENT_TYPE,
                    image.mime().parse().expect("图片媒体类型"),
                )
                .header(
                    http::header::CACHE_CONTROL,
                    http::HeaderValue::from_static("no-store"),
                ),
        )
    })
}

pub(super) fn get(request: &mut Request) -> HttpFuture<'_, HttpResult> {
    Box::pin(async move {
        let gateway = Gateway::get_facade_root()?;
        let key = match authorize(&gateway, PROTOCOL.token(request), PROTOCOL).await {
            Ok(key) => key,
            Err(error) => return error,
        };
        let Some(store) = gateway.store_for(StorageFeature::ImageTasks) else {
            return not_found();
        };
        let Some(id) = request.route("id").filter(|id| valid_id(id)) else {
            return not_found();
        };
        let owner = key.usage_owner().invocation_scope("image-tasks");
        match store.image_task(id, &owner).await {
            Ok(Some(mut task)) => {
                // 用读取请求的语言展示已保存的终态。
                let message = match task["error"]["code"].as_str() {
                    Some("image_task_failed") => Some(crate::localization::error(
                        "image_task_failed",
                        "图片任务未能完成",
                    )),
                    Some("image_task_interrupted") => Some(crate::localization::error(
                        "image_task_interrupted",
                        "图片任务执行中断，结果待核对",
                    )),
                    _ => None,
                };
                if let Some(message) = message {
                    task["error"]["message"] = message.into();
                }
                Response::json(StatusCode::OK, task).map(|response| {
                    response.header(
                        http::header::CACHE_CONTROL,
                        "no-store".parse().expect("固定缓存指令"),
                    )
                })
            }
            Ok(None) => not_found(),
            Err(_) => unavailable(),
        }
    })
}
