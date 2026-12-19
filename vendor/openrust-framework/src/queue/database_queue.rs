use std::{
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

use crate::{
    contracts::queue::{ClearableQueue, Job, Queue as Contract, QueueMetrics},
    database::{Connection, Row, Transaction, Value},
};

use super::{
    Delay, JobContext, Payload, Queue, QueueError, QueueFuture, QueueResult, backend,
    events::JobQueued,
    jobs::{Reservation, ReservedJob},
    queue_name,
};

/// Stores and reserves jobs using a database connection.
#[derive(Clone)]
pub struct DatabaseQueue {
    pub(super) name: String,
    pub(super) queue: String,
    pub(super) table: String,
    pub(super) retry_after: i64,
    pub(super) connection: Connection,
    pub(super) registry: Arc<Queue>,
}

impl DatabaseQueue {
    fn table_sql(&self) -> QueueResult<String> {
        self.connection.queue_table(&self.table).map_err(backend)
    }

    fn clock(&self) -> &'static str {
        if self.connection.is_sqlite() {
            "unixepoch()"
        } else if self.connection.is_postgres() {
            "floor(extract(epoch from statement_timestamp()))::bigint"
        } else if self.connection.is_sql_server() {
            "datediff_big(second, '19700101', sysutcdatetime())"
        } else {
            "unix_timestamp()"
        }
    }

    fn insert(
        &self,
        queue: &str,
        payload: String,
        attempts: u32,
        delay: Delay,
    ) -> QueueResult<(String, Vec<Value>)> {
        let table = self.table_sql()?;
        let clock = self.clock();
        let (available_at, seconds) = match delay {
            Delay::For(duration) => (format!("{clock} + ?"), seconds(duration)?),
            Delay::Until(time) => (
                "?".to_owned(),
                seconds(time.duration_since(UNIX_EPOCH).unwrap_or_default())?,
            ),
        };
        let sql = format!(
            "insert into {table} (queue, payload, attempts, reserved_at, available_at, created_at) values (?, ?, ?, null, {available_at}, {clock})"
        );
        Ok((
            sql,
            vec![
                queue.into(),
                payload.into(),
                i64::from(attempts).into(),
                seconds.into(),
            ],
        ))
    }

    async fn enqueue(
        &self,
        delay: Delay,
        payload: &Payload,
        queue: Option<&str>,
        transaction: Option<&mut Transaction>,
    ) -> QueueResult<Option<String>> {
        let queue = queue_name(queue, &self.queue)?;
        let manager = self.registry.manager()?;
        let dispatched = payload.for_dispatch();
        let payload = dispatched.as_ref();
        let (mut sql, bindings) = self.insert(queue, payload.encode()?, 0, delay)?;
        if self.connection.is_postgres() {
            sql.push_str(" returning id");
        } else if self.connection.is_sql_server() {
            sql.push_str("; select cast(scope_identity() as bigint)");
        }
        let id =
            if let Some(transaction) = transaction.filter(|tx| tx.belongs_to(&self.connection)) {
                transaction.insert_get_id(&sql, &bindings).await
            } else {
                self.connection.insert_get_id(&sql, &bindings).await
            }
            .map_err(backend)?;
        let id = number(&id)?.to_string();
        if manager.observes_worker_event(JobQueued::NAME)? {
            manager
                .emit_control_event(JobQueued {
                    connection_name: self.name.clone(),
                    queue: queue.into(),
                    id: id.clone(),
                    job: payload.clone(),
                })
                .await?;
        }
        Ok(Some(id))
    }

    async fn reserve(&self, queue: &str) -> QueueResult<Option<Box<dyn Job>>> {
        let table = self.table_sql()?;
        let clock = self.clock();
        let ready = format!(
            "queue = ? and ((reserved_at is null and available_at <= {clock}) or reserved_at <= {clock} - ?)"
        );
        let bindings = [Value::from(queue), self.retry_after.into()];
        let returns_updated_attempts = self.connection.is_sqlite() || self.connection.is_postgres();
        let row = if returns_updated_attempts {
            let lock = if self.connection.is_postgres() {
                " for update skip locked"
            } else {
                ""
            };
            let sql = format!(
                "update {table} set reserved_at = {clock}, attempts = attempts + 1 where id = (select id from {table} where {ready} order by id limit 1{lock}) returning id, payload, attempts"
            );
            self.connection
                .reserve_queue_job(&sql, &bindings)
                .await
                .map_err(backend)?
        } else {
            let mut transaction = self.connection.begin_transaction().await.map_err(backend)?;
            let lock = if self.connection.is_mariadb() {
                "for update /*M!100600 skip locked */"
            } else {
                // MySQL evaluates the versioned clause on the server that owns this transaction.
                "for update /*!80001 skip locked */"
            };
            let sql = if self.connection.is_sql_server() {
                format!(
                    "select top (1) id, payload, attempts from {table} with (rowlock, updlock, readpast) where {ready} order by id"
                )
            } else {
                format!(
                    "select id, payload, attempts from {table} where {ready} order by id limit 1 {lock}"
                )
            };
            let row = transaction
                .select_one(&sql, &bindings)
                .await
                .map_err(backend)?;
            if let Some(row) = &row {
                let id = field(row, "id")?.clone();
                let sql = format!(
                    "update {table} set reserved_at = {clock}, attempts = attempts + 1 where id = ?"
                );
                transaction
                    .affecting_statement(&sql, &[id])
                    .await
                    .map_err(backend)?;
            }
            transaction.commit().await.map_err(backend)?;
            row
        };
        let Some(row) = row else { return Ok(None) };
        let raw = match field(&row, "payload")? {
            Value::Text(raw) => raw.clone(),
            _ => return Err(QueueError::InvalidPayload),
        };
        let payload = Payload::decode(&raw)?;
        let id = field(&row, "id")?.clone();
        let previous = number(field(&row, "attempts")?)?;
        let attempts = if returns_updated_attempts {
            previous
        } else {
            previous.checked_add(1).ok_or(QueueError::InvalidPayload)?
        };
        let attempts = u32::try_from(attempts).map_err(|_| QueueError::InvalidPayload)?;
        let storage = DatabaseReservation {
            driver: self.clone(),
            queue: queue.into(),
            id: id.clone(),
            attempts,
            raw,
        };
        Ok(Some(Box::new(ReservedJob {
            registry: self.registry.clone(),
            storage: Box::new(storage),
            id: number(&id)?.to_string(),
            context: JobContext {
                connection: self.name.clone(),
                queue: queue.into(),
                attempts,
                transaction: None,
                ..JobContext::default()
            },
            payload,
            deleted: false,
            released: false,
            failed: false,
        })))
    }

    fn deletion(&self, id: &Value, attempts: u32) -> QueueResult<(String, [Value; 3])> {
        let table = self.table_sql()?;
        let clock = self.clock();
        let sql = format!(
            "delete from {table} where id = ? and attempts = ? and reserved_at > {clock} - ?"
        );
        Ok((
            sql,
            [
                id.clone(),
                i64::from(attempts).into(),
                self.retry_after.into(),
            ],
        ))
    }
}

impl ClearableQueue for DatabaseQueue {
    fn clear<'a>(&'a self, queue: &'a str) -> QueueFuture<'a, QueueResult<u64>> {
        Box::pin(async move {
            let queue = queue_name(Some(queue), &self.queue)?;
            let sql = format!("delete from {} where queue = ?", self.table_sql()?);
            self.connection
                .affecting_statement(&sql, &[queue.into()])
                .await
                .map_err(backend)
        })
    }
}

impl Contract for DatabaseQueue {
    fn clearable(&self) -> Option<&dyn ClearableQueue> {
        Some(self)
    }

    fn get_connection_name(&self) -> String {
        self.name.clone()
    }

    fn default_queue(&self) -> &str {
        &self.queue
    }

    fn size<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<u64>> {
        Box::pin(async move {
            let queue = queue_name(queue, &self.queue)?;
            let sql = format!(
                "select count(*) as count from {} where queue = ?",
                self.table_sql()?
            );
            let rows = self
                .connection
                .select_from_write_connection(&sql, &[queue.into()])
                .await
                .map_err(backend)?;
            number(field(
                rows.first().ok_or(QueueError::InvalidPayload)?,
                "count",
            )?)
        })
    }

    fn metrics<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<QueueMetrics>> {
        Box::pin(async move {
            let queue = queue_name(queue, &self.queue)?;
            let clock = self.clock();
            let table = self.table_sql()?;
            let pending = format!(
                "((reserved_at is null and available_at <= {clock}) or reserved_at <= {clock} - ?)"
            );
            let sql = format!(
                "select count(*) as total_count,
                 count(case when {pending} then 1 end) as pending_count,
                 count(case when reserved_at is null and available_at > {clock} then 1 end) as delayed_count,
                 count(case when reserved_at > {clock} - ? then 1 end) as reserved_count,
                 (select created_at from {table} where queue = ? and {pending} order by id limit 1) as oldest_pending
                 from {table} where queue = ?"
            );
            let bindings = [
                self.retry_after.into(),
                self.retry_after.into(),
                queue.into(),
                self.retry_after.into(),
                queue.into(),
            ];
            let rows = self
                .connection
                .select_from_write_connection(&sql, &bindings)
                .await
                .map_err(backend)?;
            let row = rows.first().ok_or(QueueError::InvalidPayload)?;
            let oldest_pending = match field(row, "oldest_pending")? {
                Value::Null => None,
                value => Some(number(value)?),
            };
            Ok(QueueMetrics {
                size: number(field(row, "total_count")?)?,
                pending: Some(number(field(row, "pending_count")?)?),
                delayed: Some(number(field(row, "delayed_count")?)?),
                reserved: Some(number(field(row, "reserved_count")?)?),
                oldest_pending,
                approximate: false,
            })
        })
    }

    fn bulk<'a>(&'a self, queue: &'a str, jobs: &'a [Payload]) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let queue = queue_name(Some(queue), &self.queue)?;
            // 监听器需要每行生成的实际主键。
            if self
                .registry
                .manager()?
                .observes_worker_event(JobQueued::NAME)?
            {
                for job in jobs {
                    self.push(job, Some(queue)).await?;
                }
                return Ok(());
            }
            let table = self.table_sql()?;
            let clock = self.clock();
            let row = format!("(?, ?, 0, null, {clock}, {clock})");
            for chunk in jobs.chunks(400) {
                let values = vec![row.as_str(); chunk.len()].join(", ");
                let sql = format!(
                    "insert into {table} (queue, payload, attempts, reserved_at, available_at, created_at) values {values}"
                );
                let mut bindings = Vec::<Value>::with_capacity(chunk.len() * 2);
                for payload in chunk {
                    bindings.push(queue.into());
                    bindings.push(payload.for_dispatch().encode()?.into());
                }
                self.connection
                    .statement(&sql, &bindings)
                    .await
                    .map_err(backend)?;
            }
            Ok(())
        })
    }

    fn push<'a>(
        &'a self,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        Box::pin(self.enqueue(Delay::For(Duration::ZERO), payload, queue, None))
    }

    fn later<'a>(
        &'a self,
        delay: Delay,
        payload: &'a Payload,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        Box::pin(self.enqueue(delay, payload, queue, None))
    }

    fn push_in_transaction<'a>(
        &'a self,
        payload: &'a Payload,
        queue: Option<&'a str>,
        delay: Option<Delay>,
        transaction: &'a mut Transaction,
    ) -> QueueFuture<'a, QueueResult<Option<String>>> {
        Box::pin(self.enqueue(
            delay.unwrap_or(Delay::For(Duration::ZERO)),
            payload,
            queue,
            Some(transaction),
        ))
    }

    fn pop<'a>(
        &'a self,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<Option<Box<dyn Job>>>> {
        Box::pin(async move {
            let queue = queue_name(queue, &self.queue)?;
            super::job_popper::complete_claim(self.reserve(queue)).await
        })
    }
}

struct DatabaseReservation {
    driver: DatabaseQueue,
    queue: String,
    id: Value,
    attempts: u32,
    raw: String,
}

impl Reservation for DatabaseReservation {
    fn delete(&mut self) -> QueueFuture<'_, QueueResult<()>> {
        Box::pin(async move {
            let (sql, bindings) = self.driver.deletion(&self.id, self.attempts)?;
            let deleted = self
                .driver
                .connection
                .affecting_statement(&sql, &bindings)
                .await
                .map_err(backend)?;
            require_one(deleted)
        })
    }

    fn release(&mut self, delay: Duration) -> QueueFuture<'_, QueueResult<()>> {
        Box::pin(async move {
            self.replace(
                &self.queue,
                self.raw.clone(),
                self.attempts,
                Delay::For(delay),
            )
            .await
        })
    }

    fn advance_chain<'a>(
        &'a mut self,
        next: &'a Payload,
        queue: Option<&'a str>,
        delay: Option<Delay>,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            self.replace(
                queue_name(queue, &self.queue)?,
                next.for_dispatch().encode()?,
                0,
                delay.unwrap_or(Delay::For(Duration::ZERO)),
            )
            .await
        })
    }
}

impl DatabaseReservation {
    async fn replace(
        &self,
        queue: &str,
        raw: String,
        attempts: u32,
        delay: Delay,
    ) -> QueueResult<()> {
        let (delete, delete_bindings) = self.driver.deletion(&self.id, self.attempts)?;
        let (insert, insert_bindings) = self.driver.insert(queue, raw, attempts, delay)?;
        let mut transaction = self
            .driver
            .connection
            .begin_transaction()
            .await
            .map_err(backend)?;
        let deleted = transaction
            .affecting_statement(&delete, &delete_bindings)
            .await
            .map_err(backend)?;
        require_one(deleted)?;
        transaction
            .statement(&insert, &insert_bindings)
            .await
            .map_err(backend)?;
        transaction.commit().await.map_err(backend)
    }
}

fn require_one(count: u64) -> QueueResult<()> {
    if count == 1 {
        Ok(())
    } else {
        Err(QueueError::LostReservation)
    }
}

fn field<'a>(row: &'a Row, name: &str) -> QueueResult<&'a Value> {
    row.get(name).ok_or(QueueError::InvalidPayload)
}

fn number(value: &Value) -> QueueResult<u64> {
    match *value {
        Value::Unsigned(value) => Ok(value),
        Value::Integer(value) => u64::try_from(value).map_err(|_| QueueError::InvalidPayload),
        _ => Err(QueueError::InvalidPayload),
    }
}

fn seconds(duration: Duration) -> QueueResult<i64> {
    let seconds = duration
        .as_secs()
        .saturating_add(u64::from(duration.subsec_nanos() != 0));
    i64::try_from(seconds).map_err(|_| QueueError::InvalidPayload)
}
