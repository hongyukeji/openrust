use std::time::Duration;

use crate::database::{Connection, Row, Transaction, Value, query::Builder};

use super::{FailedJob, FailedJobProviderInterface, PrunableFailedJobProvider};
use crate::queue::{Payload, QueueError, QueueFuture, QueueResult, backend};

/// The database-uuids failed-job provider.
pub struct DatabaseUuidFailedJobProvider {
    connection: Connection,
    table: String,
}

impl DatabaseUuidFailedJobProvider {
    pub(crate) fn new(connection: Connection, table: String) -> QueueResult<Self> {
        connection.queue_table(&table).map_err(backend)?;
        Ok(Self { connection, table })
    }
}

impl PrunableFailedJobProvider for DatabaseUuidFailedJobProvider {
    fn prune(&self, before: jiff::Timestamp) -> QueueFuture<'_, QueueResult<u64>> {
        Box::pin(async move {
            let mut total = 0;
            loop {
                let deleted = self
                    .connection
                    .table(&self.table)
                    .r#where("failed_at", "<", super::timestamp(before))
                    .order_by_column("id", "asc")
                    .limit(1000)
                    .delete()
                    .await
                    .map_err(backend)?;
                if deleted == 0 {
                    return Ok(total);
                }
                total += deleted;
            }
        })
    }
}

async fn log_record(
    connection: &Connection,
    table: &str,
    job: &FailedJob,
) -> QueueResult<Option<String>> {
    let values = [
        ("uuid".into(), job.id.as_str().into()),
        ("connection".into(), job.connection.as_str().into()),
        ("queue".into(), job.queue.as_str().into()),
        ("payload".into(), job.payload.encode()?.into()),
        ("exception".into(), job.exception.as_str().into()),
        ("failed_at".into(), job.failed_at.as_str().into()),
    ]
    .into_iter()
    .collect();
    connection
        .table(table)
        .upsert(
            &[values],
            &["uuid"],
            Some(&["payload", "exception", "failed_at"]),
        )
        .await
        .map_err(backend)?;
    Ok(Some(job.id.clone()))
}

impl FailedJobProviderInterface for DatabaseUuidFailedJobProvider {
    fn countable(&self) -> Option<&dyn super::CountableFailedJobProvider> {
        Some(self)
    }

    fn prunable(&self) -> Option<&dyn PrunableFailedJobProvider> {
        Some(self)
    }

    fn log<'a>(&'a self, job: &'a FailedJob) -> QueueFuture<'a, QueueResult<Option<String>>> {
        #[cfg(windows)]
        {
            Box::pin(async move {
                let connection = self.connection.with_captured_routing();
                let table = self.table.clone();
                let job = job.clone();
                // Poll the write separately from the worker's reservation settlement stack.
                let write = tokio_util::task::AbortOnDropHandle::new(tokio::spawn(async move {
                    log_record(&connection, &table, &job).await
                }));
                write.await.map_err(backend)?
            })
        }
        #[cfg(not(windows))]
        Box::pin(log_record(&self.connection, &self.table, job))
    }

    fn all(&self) -> QueueFuture<'_, QueueResult<Vec<FailedJob>>> {
        self.page(0, u64::MAX)
    }

    fn page(&self, offset: u64, limit: u64) -> QueueFuture<'_, QueueResult<Vec<FailedJob>>> {
        self.filtered_page(super::FailedJobFilter::default(), offset, limit)
    }

    fn filtered_page(
        &self,
        filter: super::FailedJobFilter,
        offset: u64,
        limit: u64,
    ) -> QueueFuture<'_, QueueResult<Vec<FailedJob>>> {
        Box::pin(async move {
            let mut query = self
                .connection
                .table(&self.table)
                .use_write_pdo()
                .order_by_desc("id");
            if let Some(name) = filter.connection {
                query = query.where_exact_text("connection", &name);
            }
            if let Some(queue) = filter.queue {
                query = query.where_exact_text("queue", &queue);
            }
            if let Some(from) = filter.from {
                query = query.r#where("failed_at", ">=", super::timestamp(from));
            }
            if let Some(until) = filter.until {
                query = query.r#where("failed_at", "<", super::timestamp(until));
            }
            if let Some(job) = filter.job {
                // payload 是序列化文本，仅解析固定字段，名称作为绑定参数传入。
                let predicate = match self.connection.get_driver_name() {
                    "pgsql" => "(payload::jsonb ->> 'name') = ?",
                    "mysql" | "mariadb" => {
                        "BINARY JSON_UNQUOTE(JSON_EXTRACT(payload, '$.name')) = ?"
                    }
                    "sqlite" => "json_extract(payload, '$.name') = ?",
                    _ => return Err(QueueError::InvalidPayload),
                };
                query = query.where_raw(predicate, vec![job.into()]);
            }
            if limit != u64::MAX {
                query = query.offset(offset).limit(limit);
            }
            query
                .get_rows()
                .await
                .map_err(backend)?
                .into_iter()
                .map(decode)
                .collect()
        })
    }

    fn ids<'a>(&'a self, queue: Option<&'a str>) -> QueueFuture<'a, QueueResult<Vec<String>>> {
        Box::pin(async move {
            let mut query = self
                .connection
                .table(&self.table)
                .use_write_pdo()
                .order_by_desc("id");
            if let Some(queue) = queue {
                query = query.where_exact_text("queue", queue);
            }
            query
                .pluck_values("uuid")
                .await
                .map_err(backend)?
                .into_iter()
                .map(|value| match value {
                    Value::Text(id) => Ok(id),
                    _ => Err(QueueError::InvalidPayload),
                })
                .collect()
        })
    }

    fn find<'a>(&'a self, id: &'a str) -> QueueFuture<'a, QueueResult<Option<FailedJob>>> {
        Box::pin(async move {
            self.connection
                .table(&self.table)
                .use_write_pdo()
                .r#where("uuid", "=", id)
                .where_exact_text("uuid", id)
                .first_row()
                .await
                .map_err(backend)?
                .map(decode)
                .transpose()
        })
    }

    fn forget<'a>(&'a self, id: &'a str) -> QueueFuture<'a, QueueResult<bool>> {
        Box::pin(async move {
            Ok(self
                .connection
                .table(&self.table)
                .r#where("uuid", "=", id)
                .where_exact_text("uuid", id)
                .delete()
                .await
                .map_err(backend)?
                > 0)
        })
    }

    fn forget_retry<'a>(&'a self, job: &'a FailedJob) -> QueueFuture<'a, QueueResult<bool>> {
        Box::pin(async move {
            let canonical = job.payload.encode()?;
            let table = || self.connection.table(&self.table).use_write_pdo();
            if delete_retry_payload(table(), job, &canonical).await? {
                return Ok(true);
            }
            let Some(stored) = stored_retry_payload(table(), job, &canonical).await? else {
                return Ok(false);
            };
            delete_retry_payload(table(), job, &stored).await
        })
    }

    fn begin_retry<'a>(
        &'a self,
        _job: &'a FailedJob,
    ) -> QueueFuture<'a, QueueResult<Option<Transaction>>> {
        Box::pin(async move {
            self.connection
                .begin_transaction()
                .await
                .map(Some)
                .map_err(backend)
        })
    }

    fn forget_retry_in_transaction<'a>(
        &'a self,
        job: &'a FailedJob,
        transaction: &'a mut Transaction,
    ) -> QueueFuture<'a, QueueResult<Option<bool>>> {
        Box::pin(async move {
            if !transaction.belongs_to(&self.connection) {
                return Ok(None);
            }
            let canonical = job.payload.encode()?;
            if delete_retry_payload(transaction.table(&self.table), job, &canonical).await? {
                return Ok(Some(true));
            }
            let Some(stored) =
                stored_retry_payload(transaction.table(&self.table), job, &canonical).await?
            else {
                return Ok(Some(false));
            };
            delete_retry_payload(transaction.table(&self.table), job, &stored)
                .await
                .map(Some)
        })
    }

    fn flush(&self, older_than: Option<Duration>) -> QueueFuture<'_, QueueResult<()>> {
        self.flush_queue(older_than, None)
    }
    fn flush_queue<'a>(
        &'a self,
        older_than: Option<Duration>,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let before = older_than
                .filter(|age| !age.is_zero())
                .map(|age| {
                    let age = jiff::SignedDuration::try_from(age)
                        .map_err(|_| QueueError::InvalidConfiguration)?;
                    jiff::Timestamp::now()
                        .checked_sub(age)
                        .map_err(|_| QueueError::InvalidConfiguration)
                })
                .transpose()?;
            self.flush_before(before, queue).await
        })
    }
    fn flush_before<'a>(
        &'a self,
        before: Option<jiff::Timestamp>,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<()>> {
        Box::pin(async move {
            let mut query = self.connection.table(&self.table);
            if let Some(before) = before {
                query = query.r#where("failed_at", "<=", super::timestamp(before))
            }
            if let Some(queue) = queue {
                query = query.where_exact_text("queue", queue)
            }
            query.delete().await.map_err(backend)?;
            Ok(())
        })
    }
}

fn retry_row<'a>(query: Builder<'a>, job: &FailedJob) -> Builder<'a> {
    query
        .r#where("uuid", "=", job.id.as_str())
        .where_exact_text("uuid", &job.id)
        .where_exact_text("connection", &job.connection)
        .where_exact_text("queue", &job.queue)
        .r#where("failed_at", "=", job.failed_at.as_str())
        .where_exact_text("exception", &job.exception)
}

async fn delete_retry_payload(
    query: Builder<'_>,
    job: &FailedJob,
    payload: &str,
) -> QueueResult<bool> {
    Ok(retry_row(query, job)
        .where_exact_text("payload", payload)
        .delete()
        .await
        .map_err(backend)?
        > 0)
}

async fn stored_retry_payload(
    query: Builder<'_>,
    job: &FailedJob,
    canonical: &str,
) -> QueueResult<Option<String>> {
    let Some(row) = retry_row(query, job)
        .select(["payload"])
        .first_row()
        .await
        .map_err(backend)?
    else {
        return Ok(None);
    };
    let Some(Value::Text(raw)) = row.get("payload") else {
        return Err(QueueError::InvalidPayload);
    };
    // Old payloads may omit fields that the current serializer always writes.
    Ok((Payload::decode(raw)?.encode()? == canonical).then(|| raw.clone()))
}

fn decode(row: Row) -> QueueResult<FailedJob> {
    let text = |key| match row.get(key) {
        Some(Value::Text(value)) => Ok(value.clone()),
        _ => Err(QueueError::InvalidPayload),
    };
    Ok(FailedJob {
        id: text("uuid")?,
        connection: text("connection")?,
        queue: text("queue")?,
        payload: Payload::decode(&text("payload")?)?,
        exception: text("exception")?,
        failed_at: text("failed_at")?,
    })
}

impl super::CountableFailedJobProvider for DatabaseUuidFailedJobProvider {
    fn count<'a>(
        &'a self,
        connection: Option<&'a str>,
        queue: Option<&'a str>,
    ) -> QueueFuture<'a, QueueResult<u64>> {
        Box::pin(async move {
            let mut query = self.connection.table(&self.table).use_write_pdo();
            if let Some(connection) = connection.filter(|value| !value.is_empty() && *value != "0")
            {
                query = query.where_exact_text("connection", connection)
            }
            if let Some(queue) = queue.filter(|value| !value.is_empty() && *value != "0") {
                query = query.where_exact_text("queue", queue)
            }
            query.count_column("*").await.map_err(backend)
        })
    }
}
