use super::*;
use openrust::{
    contracts::queue::JobHandler,
    queue::{JobContext, JobOptions, Payload, QueueError, QueueFuture, QueueResult},
};

pub(super) async fn dispatch<R: Resource>(work: &Work) -> Result<String, HttpError> {
    let payload = Payload::new(handler::<R>(work.export), work)
        .map_err(queued::unavailable)?
        .with_options(JobOptions {
            // 进程退出后允许重新领取并核对回执。处理器返回的业务错误仍立即失败。
            max_tries: Some(3),
            fail_on_timeout: true,
            ..Default::default()
        });
    let batch = Bus::batch([payload])
        .name(work.name::<R>())
        .track_members()
        .allow_failures()
        .finally(handler::<R>(work.export))
        .dispatch()
        .await
        .map_err(queued::unavailable)?;
    Ok(batch.id)
}

// 批次被管理员取消或 Worker 在执行前耗尽尝试时，处理器不会被调用。
pub(super) fn finished<'a, R: Resource>(
    batch: &'a openrust::bus::Batch,
    _: Option<&'a str>,
) -> QueueFuture<'a, QueueResult<()>> {
    Box::pin(async move {
        let status = if batch.is_cancelled() {
            "cancelled"
        } else if batch.failed_jobs > 0 {
            "failed"
        } else {
            return Ok(());
        };
        let mut ids = batch.name.rsplit(':');
        let mut next = || {
            ids.next()
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|id| *id > 0)
                .ok_or(QueueError::InvalidPayload)
        };
        let work = Work {
            attempt: next()?,
            transfer: next()?,
            actor: next()?,
            export: ids.next() == Some("export"),
        };
        if batch.name != work.name::<R>() {
            return Err(QueueError::InvalidPayload);
        }
        work.transition::<R>("queued", status)
            .await
            .map_err(|_| QueueError::InvalidPayload)?;
        Ok(())
    })
}

pub(super) struct Worker<R>(pub(super) PhantomData<R>);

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
            let batch = Bus::find_batch(payload.batch_id().ok_or(QueueError::InvalidPayload)?)
                .await?
                .filter(|b| b.name == work.name::<R>())
                .ok_or(QueueError::InvalidPayload)?;
            if batch.is_cancelled() {
                work.transition::<R>("queued", "cancelled")
                    .await
                    .map_err(|_| QueueError::InvalidPayload)?;
                return Ok(());
            }
            if payload.is_retry_delivery() {
                work.transition::<R>("failed", "queued")
                    .await
                    .map_err(|_| QueueError::InvalidPayload)?;
            }
            if run::<R>(&work, &batch.id).await.is_err() {
                work.transition::<R>("queued", "failed")
                    .await
                    .map_err(|_| QueueError::InvalidPayload)?;
                return Err(QueueError::execution(std::io::Error::other(
                    "导入导出未完成，请检查权限、文件及数据约束",
                )));
            }
            Ok(())
        })
    }
}

async fn run<R: Resource>(work: &Work, batch: &str) -> Result<(), HttpError> {
    let Some(row) = work
        .query::<R>()?
        .r#where("status", "=", "queued")
        .first_row()
        .await?
    else {
        return Ok(());
    };
    if row
        .try_get::<Option<String>>("batch_id")?
        .is_some_and(|id| id != batch)
    {
        return Err(conflict());
    }
    if row.try_get::<i64>("expires_at")? <= now() {
        work.transition::<R>("queued", "expired").await?;
        return remove_source(&row).await;
    }
    if work.export {
        return super::exports::execute::<R>(work, &row).await;
    }
    let actor = json!(work.actor);
    let gate = queued::authorize::<R>(
        work.actor,
        &row.try_get::<String>("guard")?,
        &row.try_get::<String>("provider")?,
        "import",
    )
    .await?;
    if !gate.allows(&format!("{}.create", R::ABILITY), &[]).await? {
        return Err(openrust::abort(403).into());
    }
    let access = FieldAccess::for_gate::<R>(&gate, true).await?;
    let disk = crate::uploads::private_disk(&row.try_get::<String>("disk")?)?;
    let bytes = disk
        .get(&path(&row.try_get::<String>("file_key")?)?)
        .await
        .map_err(|_| storage_error())?
        .ok_or_else(storage_error)?;
    if checksum(&bytes) != row.try_get::<String>("checksum")? {
        return Err(storage_error());
    }
    let csv = row.try_get::<String>("format")? == "csv";
    let inputs = super::super::parse::<R>(csv, bytes).await?;
    if inputs.len() as i64 != row.try_get::<i64>("total")? {
        return Err(storage_error());
    }
    let mut rows = Vec::with_capacity(inputs.len());
    for input in inputs {
        access.check(&input, false)?;
        rows.push(crate::resources::prepare::<R>(&actor, input, false).await?);
    }
    // 先用条件更新锁定当前尝试。重复投递、迟到的旧任务和取消操作都不能跨过相同的提交点。
    let mut tx = Db::table(TABLE)?.get_connection()?.begin().await?;
    let result = tx
        .scope(async |tx| {
            Ok(async {
                let changed = work
                    .query::<R>()?
                    .r#where("status", "=", "queued")
                    .r#where("expires_at", ">", now())
                    .update(
                        Values::new()
                            .set("status", "completed")
                            .set("batch_id", batch.to_owned()),
                    )
                    .await?;
                if changed == 1 {
                    write::insert::<R>(tx, &actor, rows).await?;
                }
                Ok::<_, HttpError>(changed == 1)
            }
            .await)
        })
        .await?;
    if write::finish(tx, result).await? && remove_source(&row).await.is_err() {
        openrust::report(std::io::Error::other("已完成的后台导入源文件待清理"));
    }
    Ok(())
}
