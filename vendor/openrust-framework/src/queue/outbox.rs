//! 可选的事务发件箱。复用数据库队列的持久化、租约、失败表及人工重试。

use std::{
    sync::{Arc, Weak},
    time::Duration,
};

use super::{
    DispatchOptions, DispatchResult, JobContext, JobId, JobOptions, Payload, QueueError,
    QueueFuture, QueueManager, QueueResult, backend,
};
use crate::{
    contracts::queue::JobHandler,
    database::{
        DatabaseError, DatabaseFuture, DatabaseResult, Driver, Transaction,
        migrations::{Migration, MigrationContext},
        query::Record,
    },
};

const PREFIX: &str = "queue.outbox.v1:";

/// 生产端和中继 Worker 注册相同的固定路由。消息正文不能选择处理器或目标队列。
pub struct Outbox {
    manager: Weak<QueueManager>,
    name: String,
    source: String,
    relay: String,
    destination: String,
    queue: String,
    job: String,
}

impl Outbox {
    pub fn register(
        manager: &Arc<QueueManager>,
        source: &str,
        relay: &str,
        destination: &str,
        queue: &str,
        job: &str,
    ) -> QueueResult<Arc<Self>> {
        let route = [source, relay, destination, queue, job];
        if route
            .iter()
            .any(|item| item.trim().is_empty() || item.chars().any(char::is_control))
            || job.starts_with(PREFIX)
            || (source == destination && relay == queue)
        {
            return Err(QueueError::InvalidConfiguration);
        }
        // 目标变更后，旧消息只能由仍注册旧路由的 Worker 接管。
        let name = format!(
            "{PREFIX}{}",
            serde_json::to_string(&route).map_err(backend)?
        );
        let outbox = Arc::new(Self {
            manager: Arc::downgrade(manager),
            name,
            source: source.into(),
            relay: relay.into(),
            destination: destination.into(),
            queue: queue.into(),
            job: job.into(),
        });
        manager.register(&outbox.name, outbox.clone())?;
        Ok(outbox)
    }

    /// 在业务事务内写入中继任务，返回稳定的下游消息标识。不得在此处连接远程队列。
    pub async fn stage(
        &self,
        tx: &mut Transaction,
        data: impl serde::Serialize,
    ) -> QueueResult<JobId> {
        let manager = self
            .manager
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let id = super::new_id()?;
        let payload = Payload::new(
            &self.name,
            serde_json::json!({"id":id,"data":serde_json::to_value(data).map_err(backend)?}),
        )?
        .with_options(JobOptions {
            max_tries: Some(12),
            backoff: vec![
                Duration::from_secs(1),
                Duration::from_secs(10),
                Duration::from_secs(60),
            ],
            ..Default::default()
        });
        let options = DispatchOptions {
            connection: Some(self.source.clone()),
            queue: Some(self.relay.clone()),
            ..Default::default()
        };
        match manager
            .dispatch_in_database_transaction(payload, options, tx)
            .await?
        {
            DispatchResult::Queued(_) => id.parse().map_err(backend),
            _ => Err(QueueError::InvalidConfiguration),
        }
    }
}

impl JobHandler for Outbox {
    fn handle<'a>(
        &'a self,
        context: &'a mut JobContext<'_>,
        payload: &'a Payload,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let manager = self
                .manager
                .upgrade()
                .ok_or(QueueError::InvalidConfiguration)?;
            let body = payload.data();
            let id = body
                .get("id")
                .and_then(|value| value.as_str())
                .and_then(|id| id.parse::<JobId>().ok());
            let (Some(id), Some(data)) = (id, body.get("data")) else {
                context.fail_without_retry();
                return Err(QueueError::InvalidPayload);
            };
            if context.connection() != self.source
                || context.queue() != self.relay
                || payload.name() != self.name
            {
                context.fail_without_retry();
                return Err(QueueError::InvalidConfiguration);
            }
            if !manager.connection_is_direct_worker_queue(&self.destination)? {
                return Err(QueueError::InvalidConfiguration);
            }
            let mut message = Payload::new(&self.job, data)?;
            message.uuid = id.to_string();
            let options = DispatchOptions {
                connection: Some(self.destination.clone()),
                queue: Some(self.queue.clone()),
                after_commit: Some(false),
                ..Default::default()
            };
            match manager.dispatch(message, options, None).await? {
                DispatchResult::Queued(_) => Ok(()),
                _ => Err(QueueError::InvalidConfiguration),
            }
        })
    }
}

/// 仅消费者需要的去重表。回滚前须确认历史消息不再重放。
pub struct InboxTable;

impl Migration for InboxTable {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create("queue_inbox", |table| {
                    table.string("consumer", 128);
                    table.string("message_id", 36);
                    table.primary(&["consumer", "message_id"], None);
                    table.timestamp("received_at", None).use_current();
                })
                .await
        })
    }

    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = context.query_table("queue_inbox")
                && query.exists().await?
            {
                return Err(DatabaseError::InvalidMigration("仍有消费去重记录"));
            }
            context
                .get_schema_builder()
                .drop_if_exists("queue_inbox")
                .await
        })
    }
}

/// 在写入业务数据的同一个事务中调用。返回 false 时跳过业务写入；回滚允许再次领取。
pub async fn claim(tx: &mut Transaction, consumer: &str, payload: &Payload) -> QueueResult<bool> {
    if tx.transaction_level() == 0
        || consumer.is_empty()
        || consumer.len() > 128
        || !consumer
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._:-".contains(&b))
    {
        return Err(QueueError::InvalidConfiguration);
    }
    let id = payload
        .uuid()
        .parse::<JobId>()
        .map_err(backend)?
        .to_string();
    let row = Record::from([
        ("consumer".into(), consumer.into()),
        ("message_id".into(), id.as_str().into()),
    ]);
    if tx.driver() == Driver::Postgres {
        return Ok(tx
            .table("queue_inbox")
            .insert_or_ignore(&[row])
            .await
            .map_err(backend)?
            == 1);
    }
    match tx.table("queue_inbox").insert(&[row]).await {
        Ok(_) => Ok(true),
        Err(error) if error.is_unique_violation() => Ok(false),
        Err(error) => Err(backend(error)),
    }
}
