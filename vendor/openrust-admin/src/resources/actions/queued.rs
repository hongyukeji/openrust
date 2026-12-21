//! 使用框架批次存储一次原子操作的进度。队列只保存请求数据，不保存授权结论或登录凭据。
use super::{
    Resource, Selection, actor, bad_record, ids_from, invalid, parameters, transact, version,
};
use openrust::{
    auth::{Auth, AuthIdentifier},
    bus::Batch,
    contracts::queue::JobHandler,
    http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode},
    notifications::{Notifiable, Notification, NotificationResult, messages::DatabaseMessage},
    queue::{BatchId, JobContext, JobOptions, Payload, QueueError, QueueFuture, QueueResult},
    routing::RoutingError,
    support::facades::{Bus, Config, Gate, Queue},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{marker::PhantomData, sync::Arc};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Work {
    actor: i64,
    guard: String,
    provider: String,
    action: String,
    data: Value,
}

fn handler<R: Resource>() -> String {
    format!("admin.bulk.{}", R::PATH)
}
fn name<R: Resource>(actor: i64, action: &str) -> String {
    format!("admin:{}:{action}:{actor}", R::PATH)
}

pub(in crate::resources) fn register<R: Resource>() -> Result<(), RoutingError> {
    Bus::register_batch_callback(handler::<R>(), finished::<R>)
        .map_err(|e| RoutingError::ExtensionRegistration { source: e.into() })?;
    Queue::register(&handler::<R>(), Arc::new(Worker::<R>(PhantomData)))
        .map_err(|e| RoutingError::ExtensionRegistration { source: e.into() })
}

pub(in crate::resources) fn enqueue<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(super::dispatch::<R>(request, true, true))
}

pub(in crate::resources) fn unavailable(_: QueueError) -> HttpError {
    openrust::abort_with(503, "请检查异步队列连接和批次迁移").into()
}

pub(in crate::resources) fn account(user: &Value) -> Result<i64, HttpError> {
    user.as_i64()
        .filter(|id| *id > 0)
        .ok_or_else(|| openrust::abort(403).into())
}

pub(in crate::resources) fn identity() -> Result<(String, String), HttpError> {
    let guard = Config::get("auth.defaults.guard")?
        .and_then(|v| v.as_str().map(str::to_owned))
        .ok_or_else(bad_record)?;
    let config = Config::get("auth.guards")?.ok_or_else(bad_record)?;
    let current = &config[&guard];
    if current["driver"] != "session" {
        return Err(openrust::abort(403).into());
    }
    let provider = current["provider"].as_str().ok_or_else(bad_record)?;
    Ok((guard, provider.to_owned()))
}

fn status_label(batch: &Batch) -> &'static str {
    // failed_jobs 可能保留历史失败次数。重试成功后以仍待处理的失败编号为准。
    if batch.is_cancelled() {
        "cancelled"
    } else if !batch.failed_job_ids.is_empty() {
        "failed"
    } else if batch.is_finished() {
        "completed"
    } else {
        "pending"
    }
}

fn receipt(batch: &Batch) -> Value {
    json!({"id":batch.id,"status":status_label(batch)})
}

// 终态回调在框架写入批次结果后执行。通知写入失败不应引起业务动作重放。
struct Outcome {
    resource: &'static str,
    batch: String,
    title: &'static str,
}

impl Outcome {
    fn data(&self) -> Value {
        json!({"title":self.title, "body":self.batch, "resource":self.resource})
    }

    async fn deliver(&self, actor: i64, completed: bool) -> QueueResult<()> {
        let recipient = crate::AdminRecipient(actor);
        // 人工重试成功时更新原回执。重复回调不得覆盖已读状态或把成功改回失败。
        let mut query = recipient
            .route()
            .query()
            .map_err(QueueError::execution)?
            .use_write_pdo()
            .r#where("type", "=", "admin.bulk")
            .r#where("id", "=", self.batch.as_str());
        let Some(row) = query
            .clone_query()
            .select(["data"])
            .first_row()
            .await
            .map_err(QueueError::execution)?
        else {
            recipient
                .notify(self)
                .await
                .map_err(QueueError::execution)?;
            return Ok(());
        };
        let previous = row
            .try_get::<String>("data")
            .map_err(QueueError::execution)?;
        let data = self.data().to_string();
        if completed && previous != data {
            query
                .r#where("data", "=", previous)
                .update(
                    openrust::database::query::Values::new()
                        .set("data", data)
                        .set("read_at", openrust::database::Value::Null)
                        .set(
                            "updated_at",
                            openrust::time::Timestamp::now()
                                .strftime("%Y-%m-%d %H:%M:%S")
                                .to_string(),
                        ),
                )
                .await
                .map_err(QueueError::execution)?;
        }
        Ok(())
    }
}

impl Notification for Outcome {
    fn id(&self) -> Option<&str> {
        Some(&self.batch)
    }

    fn via(&self, _: &dyn Notifiable) -> NotificationResult<Vec<String>> {
        Ok(vec!["database".into()])
    }

    fn to_database(&self, _: &dyn Notifiable) -> NotificationResult<Option<DatabaseMessage>> {
        Ok(Some(DatabaseMessage {
            kind: Some("admin.bulk".into()),
            data: self.data(),
            read_at: None,
        }))
    }
}

fn finished<'a, R: Resource>(
    batch: &'a Batch,
    _: Option<&'a str>,
) -> QueueFuture<'a, QueueResult<()>> {
    Box::pin(async move {
        // 操作期间权限可能已经变更，个人消息中只给出提交时已知的编号与处理结果。
        let actor = batch
            .name
            .rsplit_once(':')
            .and_then(|(_, id)| id.parse::<i64>().ok())
            .filter(|&id| {
                id > 0
                    && R::QUEUED_ACTIONS
                        .iter()
                        .any(|action| batch.name == name::<R>(id, action))
            })
            .ok_or(QueueError::InvalidPayload)?;
        let status = status_label(batch);
        let title = match status {
            "completed" => "批量操作已完成",
            "failed" => "批量操作失败",
            "cancelled" => "批量操作已取消",
            _ => return Err(QueueError::InvalidPayload),
        };
        Outcome {
            batch: batch.id.clone(),
            resource: R::PATH,
            title,
        }
        .deliver(actor, status == "completed")
        .await
    })
}

pub(crate) fn queue_identity(request: &Request) -> Result<(String, String), HttpError> {
    let (guard, provider) = identity()?;
    if Auth::guard_name(request, None)? != guard {
        return Err(openrust::abort(403).into());
    }
    let queue = Queue::manager().map_err(unavailable)?;
    if !queue
        .connection_is_direct_worker_queue(queue.default_connection())
        .map_err(unavailable)?
    {
        return Err(openrust::abort_with(503, "请配置可由 Worker 直接消费的异步队列").into());
    }
    Ok((guard, provider))
}

pub(super) async fn submit<R: Resource>(
    request: &Request,
    action: &str,
    user: &Value,
    data: Value,
) -> Result<Response, HttpError> {
    let actor = account(user)?;
    let (guard, provider) = queue_identity(request)?;
    let work = Work {
        actor,
        guard,
        provider,
        action: action.to_owned(),
        data,
    };
    let payload = Payload::new(handler::<R>(), work)
        .map_err(unavailable)?
        .with_options(JobOptions {
            max_tries: Some(1),
            fail_on_timeout: true,
            ..Default::default()
        });
    let batch = Bus::batch([payload])
        .name(name::<R>(actor, action))
        // 每个批次只有一个原子任务。首次失败不能等同管理员取消，否则无法人工重试。
        .allow_failures()
        .catch(handler::<R>())
        .then(handler::<R>())
        .dispatch()
        .await
        .map_err(unavailable)?;
    Response::json(StatusCode::ACCEPTED, ApiResult::success(receipt(&batch)))
        .map(|r| r.with_header("cache-control", "private, no-store"))
}

pub(in crate::resources) fn status<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let actor = account(&actor(request).await?)?;
        let action = R::QUEUED_ACTIONS
            .iter()
            .copied()
            .find(|&a| request.route("action") == Some(a))
            .ok_or_else(bad_record)?;
        Gate::authorize(request, &format!("{}.{}", R::ABILITY, action), &[]).await?;
        for ability in R::action_abilities(action) {
            Gate::authorize(request, ability, &[]).await?;
        }
        let id = request
            .route("batch")
            .and_then(|s| s.parse::<BatchId>().ok())
            .ok_or_else(bad_record)?;
        let batch = Bus::find_batch(&id.to_string())
            .await
            .map_err(unavailable)?
            .filter(|b| b.name == name::<R>(actor, action))
            .ok_or_else(bad_record)?;
        Response::json(StatusCode::OK, ApiResult::success(receipt(&batch)))
            .map(|r| r.with_header("cache-control", "private, no-store"))
    })
}

struct Worker<R>(PhantomData<R>);

impl<R: Resource> JobHandler for Worker<R> {
    fn handle<'a>(
        &'a self,
        ctx: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            ctx.fail_without_retry();
            let work: Work = serde_json::from_value(payload.data().clone())
                .map_err(|_| QueueError::InvalidPayload)?;
            let id = payload.batch_id().ok_or(QueueError::InvalidPayload)?;
            let batch = Bus::find_batch(id)
                .await?
                .filter(|b| b.name == name::<R>(work.actor, &work.action))
                .ok_or(QueueError::InvalidPayload)?;
            // 与 SkipIfBatchCancelled 一样正常确认已取消的任务，复用上面的批次读取。
            // 取消后不会触发 then。回执写入出错也不能将取消变为可重试的审核动作。
            if batch.is_cancelled() {
                if let Err(error) = finished::<R>(&batch, None).await {
                    openrust::report(error);
                }
                return Ok(());
            }
            if !batch.failed_job_ids.is_empty() {
                if !payload.is_retry_delivery()
                    || !batch.failed_job_ids.iter().any(|id| id == payload.uuid())
                {
                    return Err(QueueError::InvalidPayload);
                }
            } else if batch.is_finished() {
                return Ok(());
            }
            run::<R>(work).await.map_err(|_| {
                QueueError::execution(std::io::Error::other(
                    "后台批量操作失败，请核对权限、参数和记录版本",
                ))
            })
        })
    }
}

async fn run<R: Resource>(work: Work) -> Result<(), HttpError> {
    let Work {
        actor,
        guard,
        provider,
        action,
        mut data,
    } = work;
    if !R::QUEUED_ACTIONS.contains(&action.as_str()) {
        return Err(bad_record());
    }
    authorize::<R>(actor, &guard, &provider, &action).await?;
    let action = R::ACTIONS
        .iter()
        .find(|a| a.name == action)
        .ok_or_else(bad_record)?;
    let ids = ids_from(
        data.as_object_mut()
            .ok_or_else(|| invalid("body"))?
            .remove("ids")
            .as_ref(),
    )?;
    let versions = version::take::<R>(&mut data, ids.iter().copied())?;
    let values = parameters(action.fields, data).await?;
    transact::<R>(
        action,
        &json!(actor),
        Selection {
            patches: Default::default(),
            ids,
            versions,
            values,
        },
        false,
    )
    .await
}

// 后台任务只保存身份来源。每次执行必须重新加载账号和权限。
pub(in crate::resources) async fn authorize<R: Resource>(
    actor: i64,
    guard: &str,
    provider: &str,
    action: &str,
) -> Result<openrust::auth::access::Gate, HttpError> {
    let gate = worker_gate(actor, guard, provider).await?;
    for ability in [
        "admin.access".to_owned(),
        format!("{}.view_any", R::ABILITY),
        format!("{}.{action}", R::ABILITY),
    ] {
        if !gate.allows(&ability, &[]).await? {
            return Err(openrust::abort(403).into());
        }
    }
    if !super::super::permits_all(&gate, R::action_abilities(action)).await? {
        return Err(openrust::abort(403).into());
    }
    Ok(gate)
}

/// 模块可在自己的事务内保存预约。此上下文只允许存入服务端受保护字段。
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledAction {
    actor: i64,
    guard: String,
    provider: String,
    resource: String,
    action: String,
    record: i64,
}

impl ScheduledAction {
    // 仅用于有并发版本的无参数动作，不能绕过编辑字段权限。
    fn resolve<R: Resource>(name: &str) -> Result<&'static super::Action, HttpError> {
        R::ACTIONS
            .iter()
            .find(|a| {
                a.name == name
                    && a.fields.is_empty()
                    && R::VERSION_COLUMN.is_some()
                    && !R::EDIT_ACTIONS.contains(&a.name)
            })
            .ok_or_else(bad_record)
    }

    /// 在已授权的预约动作中检查目标动作并记录当前身份，不能从请求反序列化。
    pub async fn capture<R: Resource>(
        input: &crate::ActionInput,
        action: &str,
    ) -> Result<Self, HttpError> {
        Self::resolve::<R>(action)?;
        let actor = account(&input.actor)?;
        let (guard, provider) = identity()?;
        authorize::<R>(actor, &guard, &provider, action).await?;
        Ok(Self {
            actor,
            guard,
            provider,
            resource: R::PATH.to_owned(),
            action: action.to_owned(),
            record: input.id,
        })
    }

    /// 仅使用模块从可信数据库读取的预约，按当前范围、权限、动作状态和版本执行。
    pub async fn execute<R: Resource>(
        &self,
        name: &str,
        record: i64,
        version: i64,
    ) -> Result<(), HttpError> {
        if self.action != name
            || self.resource != R::PATH
            || self.record != record
            || record <= 0
            || version <= 0
        {
            return Err(bad_record());
        }
        let action = Self::resolve::<R>(name)?;
        authorize::<R>(self.actor, &self.guard, &self.provider, name).await?;
        transact::<R>(
            action,
            &json!(self.actor),
            Selection {
                patches: Default::default(),
                ids: [record].into(),
                versions: [(record, version)].into(),
                values: json!({}),
            },
            false,
        )
        .await
    }
}

// 资源动作与运营消息复用相同的账号来源与停权检查。
pub(crate) async fn worker_gate(
    actor: i64,
    guard: &str,
    provider: &str,
) -> Result<openrust::auth::access::Gate, HttpError> {
    if actor <= 0
        || identity()? != (guard.to_owned(), provider.to_owned())
        || crate::session::suspended_id(actor).await?
    {
        return Err(bad_record());
    }
    let user = Auth::manager()?
        .create_user_provider(provider)?
        .retrieve_by_id(&AuthIdentifier::Integer(actor))
        .await?
        .ok_or_else(bad_record)?;
    if !match user.get_auth_identifier() {
        AuthIdentifier::Integer(id) => id == actor,
        AuthIdentifier::UnsignedInteger(id) => id == actor as u64,
        _ => false,
    } {
        return Err(bad_record());
    }
    let gate = Gate::for_user(Some(user.into()))?;
    Ok(gate)
}
