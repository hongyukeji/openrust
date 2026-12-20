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

fn unavailable(_: QueueError) -> HttpError {
    openrust::abort_with(503, "请检查异步队列连接和批次迁移").into()
}

fn account(user: &Value) -> Result<i64, HttpError> {
    user.as_i64()
        .filter(|id| *id > 0)
        .ok_or_else(|| openrust::abort(403).into())
}

fn identity() -> Result<(String, String), HttpError> {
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
    if batch.has_failures() {
        "failed"
    } else if batch.is_cancelled() {
        "cancelled"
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
            data: json!({"title":self.title, "body":self.batch, "resource":self.resource}),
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
        let title = match status_label(batch) {
            "completed" => "批量操作已完成",
            "failed" => "批量操作失败",
            "cancelled" => "批量操作已取消",
            _ => return Err(QueueError::InvalidPayload),
        };
        crate::AdminRecipient(actor)
            .notify(&Outcome {
                batch: batch.id.clone(),
                resource: R::PATH,
                title,
            })
            .await
            .map_err(QueueError::execution)?;
        Ok(())
    })
}

pub(super) async fn submit<R: Resource>(
    request: &Request,
    action: &str,
    user: &Value,
    data: Value,
) -> Result<Response, HttpError> {
    let actor = account(user)?;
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
        .finally(handler::<R>())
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
                .filter(|b| !b.is_cancelled() && b.name == name::<R>(work.actor, &work.action))
                .ok_or(QueueError::InvalidPayload)?;
            if batch.is_finished() {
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
    if actor <= 0
        || !R::QUEUED_ACTIONS.contains(&action.as_str())
        || identity()? != (guard, provider.clone())
        || crate::session::suspended_id(actor).await?
    {
        return Err(bad_record());
    }
    let user = Auth::manager()?
        .create_user_provider(&provider)?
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
    for ability in [
        "admin.access".to_owned(),
        format!("{}.view_any", R::ABILITY),
        format!("{}.{action}", R::ABILITY),
    ] {
        if !gate.allows(&ability, &[]).await? {
            return Err(openrust::abort(403).into());
        }
    }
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
            ids,
            versions,
            values,
        },
        false,
    )
    .await
}
