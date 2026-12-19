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
const RECEIPTS: &str = "queue_outbox_receipts";
const REPLAYS: &str = "queue_outbox_replays";

/// 人工重放的幂等请求与审计记录。业务键和请求键仅保留摘要。
pub struct ReplayTable;

impl Migration for ReplayTable {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create(REPLAYS, |table| {
                    table.string("request_key", 64).primary();
                    table.string("event_key", 64).index();
                    table.string("message_id", 36).index();
                    table.string("actor", 128);
                    table.string("reason", 255);
                    table.timestamp("staged_at", None).use_current();
                })
                .await
        })
    }
    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = context.query_table(REPLAYS)
                && query.exists().await?
            {
                return Err(DatabaseError::InvalidMigration("仍有发件箱重放记录"));
            }
            context.get_schema_builder().drop_if_exists(REPLAYS).await
        })
    }
}

/// 业务事务已提交的证据，不代表中继或下游已完成。
pub struct ReceiptTable;

impl Migration for ReceiptTable {
    fn up<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            context
                .get_schema_builder()
                .create(RECEIPTS, |table| {
                    table.string("event_key", 64).primary();
                    table.string("fingerprint", 64);
                    table.string("message_id", 36);
                    table.timestamp("staged_at", None).use_current();
                })
                .await
        })
    }
    fn down<'a>(
        &'a self,
        context: &'a mut MigrationContext,
    ) -> DatabaseFuture<'a, DatabaseResult<()>> {
        Box::pin(async move {
            if let Some(query) = context.query_table(RECEIPTS)
                && query.exists().await?
            {
                return Err(DatabaseError::InvalidMigration("仍有发件箱业务收据"));
            }
            context.get_schema_builder().drop_if_exists(RECEIPTS).await
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Staged {
    New(JobId),
    Existing(JobId),
}

fn digest(bytes: &[u8]) -> String {
    use aws_lc_rs::digest::{SHA256, digest};
    digest(&SHA256, bytes)
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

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
        self.enqueue(
            tx,
            super::new_id()?,
            serde_json::to_value(data).map_err(backend)?,
        )
        .await
    }

    fn identity(
        &self,
        key: &str,
        data: impl serde::Serialize,
    ) -> QueueResult<(String, String, serde_json::Value)> {
        if key.trim().is_empty() || key.len() > 1024 || key.chars().any(char::is_control) {
            return Err(QueueError::InvalidConfiguration);
        }
        let mut data = serde_json::to_value(data).map_err(backend)?;
        data.sort_all_objects();
        let fingerprint = digest(&serde_json::to_vec(&(&self.name, &data)).map_err(backend)?);
        Ok((digest(key.as_bytes()), fingerprint, data))
    }

    /// 提交结果未知时，从独立写库会话核对已提交收据，不发布任务。
    pub async fn receipt(
        &self,
        key: &str,
        data: impl serde::Serialize,
    ) -> QueueResult<Option<JobId>> {
        let (key, fingerprint, _) = self.identity(key, data)?;
        let manager = self
            .manager
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let row = manager
            .outbox_connection(&self.source)?
            .outside_transaction()
            .table(RECEIPTS)
            .use_write_pdo()
            .r#where("event_key", "=", key.as_str())
            .first_row()
            .await
            .map_err(backend)?;
        row.map(|row| Self::read_receipt(&row, &fingerprint))
            .transpose()
    }

    fn read_receipt(row: &crate::database::Row, fingerprint: &str) -> QueueResult<JobId> {
        use crate::database::Value;
        let (Some(Value::Text(saved)), Some(Value::Text(original))) =
            (row.get("fingerprint"), row.get("message_id"))
        else {
            return Err(QueueError::InvalidPayload);
        };
        if saved != fingerprint {
            return Err(QueueError::OutboxKeyConflict);
        }
        original.parse().map_err(backend)
    }

    /// 同库全局业务键。先领取再写业务数据，已有收据时跳过业务操作。
    pub async fn stage_once(
        &self,
        tx: &mut Transaction,
        key: &str,
        data: impl serde::Serialize,
    ) -> QueueResult<Staged> {
        let manager = self
            .manager
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        if tx.transaction_level() == 0 || !tx.belongs_to(&manager.outbox_connection(&self.source)?)
        {
            return Err(QueueError::InvalidConfiguration);
        }
        let (key, fingerprint, data) = self.identity(key, data)?;
        let id = super::new_id()?;
        let mut inner = tx.begin().await.map_err(backend)?;
        let row = Record::from([
            ("event_key".into(), key.as_str().into()),
            ("fingerprint".into(), fingerprint.as_str().into()),
            ("message_id".into(), id.as_str().into()),
        ]);
        // 只更新主键以串行化竞争者，保留首个事务的消息标识与内容摘要。
        inner
            .table(RECEIPTS)
            .upsert(&[row], &["event_key"], Some(&["event_key"]))
            .await
            .map_err(backend)?;
        let receipt = inner
            .table(RECEIPTS)
            .r#where("event_key", "=", key.as_str())
            .lock_for_update()
            .first_row()
            .await
            .map_err(backend)?
            .ok_or(QueueError::InvalidPayload)?;
        let original = match Self::read_receipt(&receipt, &fingerprint) {
            Ok(original) => original,
            Err(error) => {
                inner.rollback().await.map_err(backend)?;
                return Err(error);
            }
        };
        let result = if original.to_string() == id {
            Staged::New(self.enqueue(&mut inner, id, data).await?)
        } else {
            Staged::Existing(original)
        };
        inner.commit().await.map_err(backend)?;
        Ok(result)
    }

    /// 核对原收据后按全局请求键重放。重放保留原消息 UUID，不绕过消费者去重。
    pub async fn replay_once(
        &self,
        key: &str,
        data: impl serde::Serialize,
        request: &str,
        actor: &str,
        reason: &str,
    ) -> QueueResult<Staged> {
        use crate::database::Value;
        for (text, max) in [(request, 1024), (actor, 128), (reason, 255)] {
            if text.trim().is_empty() || text.len() > max || text.chars().any(char::is_control) {
                return Err(QueueError::InvalidConfiguration);
            }
        }
        let (key, fingerprint, data) = self.identity(key, data)?;
        let request = digest(request.as_bytes());
        let manager = self
            .manager
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let connection = manager
            .outbox_connection(&self.source)?
            .outside_transaction();
        let mut tx = connection.begin_transaction().await.map_err(backend)?;
        // 首条语句先获取写锁，避免 SQLite 的读事务升级与并发重放冲突。
        tx.table(RECEIPTS)
            .r#where("event_key", "=", key.as_str())
            .update(Record::from([("event_key".into(), key.as_str().into())]))
            .await
            .map_err(backend)?;
        let receipt = tx
            .table(RECEIPTS)
            .r#where("event_key", "=", key.as_str())
            .lock_for_update()
            .first_row()
            .await
            .map_err(backend)?
            .ok_or(QueueError::OutboxKeyConflict)?;
        let id = Self::read_receipt(&receipt, &fingerprint)?;
        let message = id.to_string();
        let fields = [
            ("request_key", request.as_str()),
            ("event_key", key.as_str()),
            ("message_id", message.as_str()),
            ("actor", actor),
            ("reason", reason),
        ];
        let existing = tx
            .table(REPLAYS)
            .r#where("request_key", "=", request.as_str())
            .lock_for_update()
            .first_row()
            .await
            .map_err(backend)?;
        if let Some(row) = existing {
            tx.rollback().await.map_err(backend)?;
            if fields
                .iter()
                .any(|(field, value)| row.get(field) != Some(&Value::from(*value)))
            {
                return Err(QueueError::OutboxKeyConflict);
            }
            return Ok(Staged::Existing(id));
        }
        tx.table(REPLAYS)
            .insert(&[fields
                .into_iter()
                .map(|(field, value)| (field.to_owned(), Value::from(value)))
                .collect()])
            .await
            .map_err(backend)?;
        self.enqueue(&mut tx, message, data).await?;
        tx.commit().await.map_err(backend)?;
        Ok(Staged::New(id))
    }

    /// 中继队列的待执行、延迟、已领取及最早等待时间；多个路由共享队列时返回合计。
    pub async fn backlog(&self) -> QueueResult<Option<super::QueueSizes>> {
        self.manager
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?
            .sizes(&self.source, &self.relay)
            .await
    }

    async fn enqueue(
        &self,
        tx: &mut Transaction,
        id: String,
        data: serde_json::Value,
    ) -> QueueResult<JobId> {
        let manager = self
            .manager
            .upgrade()
            .ok_or(QueueError::InvalidConfiguration)?;
        let payload = Payload::new(&self.name, serde_json::json!({"id":id,"data":data}))?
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
